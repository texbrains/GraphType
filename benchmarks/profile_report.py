"""Summarize opt-in GraphType trace files. Durations are milliseconds.

Qt spans share a process-local steady clock; Rust phases are durations, not
timestamps on that clock. Nested phases are intentionally non-additive.
"""
import argparse
from bisect import bisect_left, bisect_right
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


def frame_key(event):
    """A request key alone does not identify a rendered frame."""
    return (*key(event), event.get("input", 0), event.get("frame", 0))


def summarize_qt(path, rust, all_modes, legacy_approximation=False):
    events = list(read(path))
    if any(e["phase"] == "trace_dropped" for e in events):
        raise RuntimeError(f"Trace limit exceeded in {path}")
    by_request, by_input = defaultdict(list), defaultdict(list)
    for event in events:
        if event.get("request"):
            by_request[key(event)].append(event)
        if event.get("input"):
            by_input[event["input"]].append(event)
    # A modern trace with zero matches must not be treated as an older trace.
    # Historical marker-aware traces have no capability event, but any valid
    # marker in the file establishes that the producer knew the protocol.
    marked_trace = any(e["phase"] in ("benchmark_target_paint_protocol",
                                       "benchmark_paint_match") for e in events)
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
        # Explicit zeroes make missing evidence distinguishable from old reports.
        for name in ("input", "issued", "applied", "painted", "target_paint_marked",
                     "coalesced_or_unissued", "superseded_unissued", "missing_dispatch",
                     "missing_rust", "missing_apply", "applied_superseded",
                     "applied_missing_target", "invalid_target_markers",
                     "duplicate_target_markers", "orphan_target_markers",
                     "stale_target_markers", "missing_marked_paint", "mismatched_marked_paint",
                     "non_target_paint_events", "approximate_painted"):
            counts[name] = 0
        in_mode = lambda ev: start(begin) <= start(ev) <= start(finish)
        inputs = sorted((ev for ev in events if ev["phase"] == "qt_input_send_move" and
                         in_mode(ev)), key=start)
        paints = sorted((ev for ev in events if ev["phase"] == "qt_paint" and
                         in_mode(ev) and end(ev) <= start(finish)), key=start)
        paint_starts = [start(ev) for ev in paints]
        canvases = sorted((ev for ev in events if ev["phase"] == "qt_canvas_display"
                           and in_mode(ev) and end(ev) <= start(finish)), key=start)
        capability = any(ev["phase"] == "benchmark_target_paint_protocol"
                         and in_mode(ev) for ev in events)
        applied_markers = defaultdict(list)
        for ev in events:
            if ev["phase"] == "benchmark_preview_applied" and in_mode(ev):
                applied_markers[frame_key(ev)].append(start(ev))
        # Future harnesses explicitly mark successful application. Older
        # traces have only the display span; keep that historical evidence.
        if capability:
            canvases = [ev for ev in canvases if any(
                t >= end(ev) for t in applied_markers.get(frame_key(ev), []))]
        canvas_frames = {frame_key(ev) for ev in canvases}
        applied_timeline = defaultdict(list)
        for ev in canvases:
            applied_at = min((t for t in applied_markers.get(frame_key(ev), []) if t >= end(ev)),
                             default=end(ev))
            applied_timeline[key(ev)[:3]].append((applied_at, frame_key(ev)))
        applied_times = {}
        for scope, timeline in applied_timeline.items():
            timeline.sort()
            applied_times[scope] = [t for t, _ in timeline]

        def current_frame_at(ev, timestamp):
            scope = key(ev)[:3]
            i = bisect_right(applied_times.get(scope, []), timestamp) - 1
            return applied_timeline[scope][i][1] if i >= 0 else None

        latest_canvas = {}
        for ev in canvases:
            scope = key(ev)[:3]
            prior = latest_canvas.get(scope)
            if prior is None or (ev.get("frame", 0), start(ev)) > (prior.get("frame", 0), start(prior)):
                latest_canvas[scope] = ev
        used_paints, seen_markers, seen_inputs = set(), set(), set()
        last_issued_input = max((start(ev) for ev in inputs if any(
            rel["phase"] == "request_dispatch" and in_mode(rel)
            for rel in by_input[ev["input"]])), default=-1)
        for event in inputs:
            if event["input"] in seen_inputs:
                counts["duplicate_inputs"] += 1
                continue
            seen_inputs.add(event["input"])
            counts["input"] += 1
            related = by_input[event["input"]]
            dispatch = next((e for e in related if e["phase"] == "request_dispatch" and
                             in_mode(e) and start(e) >= start(event)), None)
            samples["qt_input_send_move"].append(event["duration_ns"])
            for snap in (e for e in related if e["phase"] == "qt_snap"):
                samples["qt_snap"].append(snap["duration_ns"])
            if not dispatch:
                counts["coalesced_or_unissued"] += 1
                counts["superseded_unissued" if last_issued_input > start(event)
                       else "missing_dispatch"] += 1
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
            canvas = next((e for e in phases if e["phase"] == "qt_canvas_display"
                           and e.get("input") == event["input"] and e.get("frame", 0) > 0
                           and frame_key(e) in canvas_frames and in_mode(e)
                           and end(e) <= start(finish) and start(e) >= start(dispatch)), None)
            if canvas:
                counts["applied"] += 1
            else:
                counts["missing_apply"] += 1
            # The event filter runs immediately before paintEvent. Do not
            # search ahead past a different paint, since that would wrongly
            # associate a stale marker with a later ordinary repaint.
            marks = sorted((e for e in phases if e["phase"] == "benchmark_paint_match"
                            and in_mode(e)), key=start)
            paint = None
            valid_mark = False
            for mark in marks:
                seen_markers.add(id(mark))
                if (not canvas or frame_key(mark) != frame_key(canvas) or start(mark) < end(canvas)
                        or current_frame_at(mark, start(mark)) != frame_key(mark)
                        or (capability and not any(end(canvas) <= t <= start(mark)
                                                 for t in applied_markers.get(frame_key(canvas), [])))):
                    counts["invalid_target_markers"] += 1
                    counts["stale_target_markers"] += 1
                    continue
                if valid_mark:
                    counts["duplicate_target_markers"] += 1
                    continue
                valid_mark = True
                counts["target_paint_marked"] += 1
                i = bisect_left(paint_starts, start(mark))
                candidate = paints[i] if i < len(paints) else None
                if (candidate and frame_key(candidate) == frame_key(mark)
                        and current_frame_at(candidate, start(candidate)) == frame_key(mark)
                        and candidate["duration_ns"] > 0 and id(candidate) not in used_paints):
                    paint = candidate
                    used_paints.add(id(paint))
                else:
                    counts["invalid_target_markers"] += 1
                    counts["missing_marked_paint" if candidate is None else "mismatched_marked_paint"] += 1
            if paint:
                counts["painted"] += 1
                samples["input_to_paint_end"].append(end(paint) - start(event))
                samples["display_to_paint_wait"].append(start(paint) - end(canvas))
            elif canvas and marked_trace:
                # A frame superseded by a newer application is not missing a
                # request; its target paint was coalesced or never reached.
                newest = latest_canvas.get(key(canvas)[:3])
                newer = (newest is not None and newest.get("frame", 0) > canvas.get("frame", 0)
                         and start(newest) >= end(canvas))
                counts["applied_superseded" if newer else "applied_missing_target"] += 1
            elif canvas and legacy_approximation and not marked_trace:
                approximate = next((e for e in paints if frame_key(e) == frame_key(canvas)
                                    and start(e) >= end(canvas)), None)
                if approximate:
                    counts["approximate_painted"] += 1
                    samples["legacy_input_to_paint_end_approx"].append(end(approximate) - start(event))
                    samples["legacy_display_to_paint_wait_approx"].append(start(approximate) - end(canvas))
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
        counts["orphan_target_markers"] = sum(
            ev["phase"] == "benchmark_paint_match" and in_mode(ev) and id(ev) not in seen_markers
            for ev in events)
        counts["non_target_paint_events"] = len(paints) - len(used_paints)
        evidence = ("target_marker" if marked_trace else
                    "legacy_approximate" if legacy_approximation else "markerless_unverified")
        yield {"qt_file": path.name, "mode": mode, "objects": begin.get("value"),
               "paint_evidence": evidence,
               "counts": dict(counts), "phases_ms": ms(samples),
               "measurements": {name: quantiles(values) for name, values in sorted(sizes.items())}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace_dir", type=Path)
    parser.add_argument("--all-modes", action="store_true", help="Include Qt pipeline and burst, where frames can be coalesced")
    parser.add_argument("--headless-warmup", type=int, default=5)
    parser.add_argument("--legacy-approximation", action="store_true",
                        help="For markerless legacy traces only, report separately labelled ordinary-paint approximations (never confirmed target paints).")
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
        for result in summarize_qt(path, rust, args.all_modes, args.legacy_approximation):
            print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
