"""Summarize opt-in GraphType trace files. Durations are milliseconds.

Qt spans share a process-local steady clock; Rust phases are durations, not
timestamps on that clock. Nested phases are intentionally non-additive.
"""
import argparse
from collections import defaultdict
import json
import math
from pathlib import Path
import statistics


def read(path):
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            yield json.loads(line)


def quantiles(values):
    values = sorted(values)
    n = len(values)
    return {"n": n, "median": round(statistics.median(values), 3),
            "p95": round(values[math.ceil(n * .95) - 1], 3),
            "p99": round(values[math.ceil(n * .99) - 1], 3),
            "max": round(values[-1], 3)}


def ms(values_ns):
    return {phase: quantiles([x / 1_000_000 for x in values])
            for phase, values in sorted(values_ns.items()) if values}


def key(event):
    return tuple(event.get(field, 0) for field in ("qtPid", "session", "generation", "request"))


def start(event):
    return event["start_ns"]


def end(event):
    return start(event) + event["duration_ns"]


def rust_total(phases):
    return sum(phases.get(name, 0) for name in ("rust_request_parse", "rust_session",
                                                "rust_response_encode_write", "rust_response_flush"))


def summarize_qt(path, rust, all_modes):
    events = list(read(path))
    if any(e["phase"] == "trace_dropped" for e in events):
        raise RuntimeError(f"Trace limit exceeded in {path}")
    by_request, by_input = defaultdict(list), defaultdict(list)
    for event in events:
        if event.get("request"):
            by_request[key(event)].append(event)
        if event.get("input"):
            by_input[event["input"]].append(event)
    markers = sorted((e for e in events if e["phase"].startswith("benchmark_") and e["phase"].endswith(("_begin", "_end"))), key=start)
    for begin, finish in zip(markers[::2], markers[1::2], strict=True):
        mode = begin["phase"].removeprefix("benchmark_").removesuffix("_begin")
        if finish["phase"] != f"benchmark_{mode}_end":
            raise RuntimeError("Mismatched benchmark trace markers")
        if mode != "latency" and not all_modes:
            continue
        samples = defaultdict(list)
        sizes = defaultdict(list)
        counts = defaultdict(int)
        inputs = sorted((ev for ev in events if ev["phase"] == "qt_input_send_move" and
                         start(begin) <= start(ev) <= start(finish)), key=start)
        for event in inputs:
            counts["input"] += 1
            related = by_input[event["input"]]
            dispatch = next((e for e in related if e["phase"] == "request_dispatch"), None)
            samples["qt_input_send_move"].append(event["duration_ns"])
            for snap in (e for e in related if e["phase"] == "qt_snap"):
                samples["qt_snap"].append(snap["duration_ns"])
            if not dispatch:
                counts["coalesced_or_unissued"] += 1
                continue
            counts["issued"] += 1
            request = key(dispatch)
            phases = by_request[request]
            rust_row = rust.get(request)
            if not rust_row:
                counts["missing_rust"] += 1
            else:
                counts["rust_matched"] += 1
                for name, elapsed in rust_row["phases_ns"].items():
                    samples[name].append(elapsed)
                samples["rust_tracked_total"].append(rust_total(rust_row["phases_ns"]))
            canvas = next((e for e in phases if e["phase"] == "qt_canvas_display"), None)
            if canvas:
                counts["applied"] += 1
            # Prefer PaintCounter's target-region mark, captured before the
            # actual paintEvent. Older traces can still use the first paint.
            match = next((e for e in phases if e["phase"] == "benchmark_paint_match"), None)
            if match:
                counts["target_paint_marked"] += 1
            earliest = max(end(canvas), start(match)) if canvas and match else end(canvas) if canvas else None
            paint = min((e for e in phases if e["phase"] == "qt_paint" and
                         earliest is not None and start(e) >= earliest), key=start, default=None)
            if paint:
                counts["painted"] += 1
                samples["input_to_paint_end"].append(end(paint) - start(event))
                samples["display_to_paint_wait"].append(start(paint) - end(canvas))
            spans = defaultdict(int)
            rasterized = direct = 0
            for phase in phases:
                name = phase["phase"]
                if name in ("ipc_reply_bytes", "qt_request_json", "qt_frame_decode", "qt_frame_merge") and "value" in phase:
                    units = {"ipc_reply_bytes": "response_bytes", "qt_request_json": "request_bytes",
                             "qt_frame_decode": "upserts", "qt_frame_merge": "dirty_rectangles"}
                    sizes[units[name]].append(phase["value"])
                if not phase["duration_ns"]:
                    continue
                if (name.startswith("qt_paint") or name.startswith("qt_label")) and (
                        not paint or start(phase) < start(paint) or end(phase) > end(paint)):
                    continue
                rasterized += name == "qt_label_raster"
                direct += name == "qt_label_direct"
                spans[name] += phase["duration_ns"]
            if paint:
                sizes["label_rasterizations"].append(rasterized)
                sizes["direct_label_draws"].append(direct)
            for name, elapsed in spans.items():
                samples[name].append(elapsed)
            # Inter-phase waits use only timestamps from the *same* Qt clock.
            when = {e["phase"]: start(e) for e in [*related, *phases] if not e["duration_ns"]}
            for name, first, last in (
                    ("drag_queue_wait", "drag_enqueue", "request_dispatch"),
                    ("dispatch_to_wire_start", "request_dispatch", "ipc_write_start"),
                    ("ipc_write_to_first_byte", "ipc_write_start", "ipc_first_byte"),
                    ("ipc_first_to_last_byte", "ipc_first_byte", "ipc_reply_bytes"),
                    ("ipc_request_wall", "ipc_write_start", "ipc_reply_bytes"),
                    ("worker_to_gui_wait", "ipc_worker_emit", "gui_reply")):
                if first in when and last in when and when[last] >= when[first]:
                    samples[name].append(when[last] - when[first])
            encoded = next((e for e in phases if e["phase"] == "qt_request_json"), None)
            if encoded:
                samples["worker_queue_to_encode_start"].append(start(encoded) - start(dispatch))
        yield {"qt_file": path.name, "mode": mode, "objects": begin.get("value"),
               "counts": dict(counts), "phases_ms": ms(samples),
               "measurements": {name: quantiles(values) for name, values in sorted(sizes.items())}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace_dir", type=Path)
    parser.add_argument("--all-modes", action="store_true", help="Include Qt pipeline and burst, where frames can be coalesced")
    parser.add_argument("--headless-warmup", type=int, default=5)
    args = parser.parse_args()
    rust = {}
    for path in sorted(args.trace_dir.glob("rust-*.jsonl")):
        standalone = []
        for record in read(path):
            correlation = record["key"]
            if correlation.get("qtPid"):
                rust[key(correlation)] = record
            elif record["preview"]:
                standalone.append(record)
        if standalone:
            samples = defaultdict(list)
            for row in standalone[args.headless_warmup:]:
                for name, elapsed in row["phases_ns"].items():
                    samples[name].append(elapsed)
                samples["rust_tracked_total"].append(rust_total(row["phases_ns"]))
            print(json.dumps({"rust_file": path.name, "mode": "headless",
                              "phases_ms": ms(samples)}), flush=True)
    for path in sorted(args.trace_dir.glob("qt-*.jsonl")):
        for result in summarize_qt(path, rust, args.all_modes):
            print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
