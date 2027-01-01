"""Headless mixed-scene benchmark (engine evaluation, rendering and JSON IPC).

Run the desktop benchmark separately: this does not measure Qt painting.
Uses only the Python standard library; no fixture input is changed.
"""
import argparse
import ctypes
import hashlib
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import time


def summary(values):
    values = sorted(values)
    return {"median": round(statistics.median(values), 3),
            "p95": round(values[math.ceil(0.95 * len(values)) - 1], 3),
            "p99": round(values[math.ceil(0.99 * len(values)) - 1], 3),
            "max": round(values[-1], 3)}


def peak_working_set(process):
    if hasattr(ctypes, "windll"):
        class Counters(ctypes.Structure):
            _fields_ = [("cb", ctypes.c_ulong), ("faults", ctypes.c_ulong)] + [
                (name, ctypes.c_size_t) for name in
                ("peak", "working", "quota_peak_paged", "quota_paged",
                 "quota_peak_nonpaged", "quota_nonpaged", "pagefile", "peak_pagefile")]
        from ctypes import wintypes
        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        function = ctypes.windll.psapi.GetProcessMemoryInfo
        function.argtypes = [wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD]
        function.restype = wintypes.BOOL
        if function(int(process._handle), ctypes.byref(counters), counters.cb):
            return round(counters.peak / (1024 * 1024), 2)
    return None


def extend_scene(blocks):
    source = []
    previous = "P0"
    for i in range(blocks):
        # Each block depends on its predecessor and draws/labels distinct
        # geometry. Free inputs still belong to the same native drawing.
        p = f"StressP{i}"
        c = f"StressCircle{i}"
        source.extend([
            f"{p}=midpoint({previous},X{i % 16})",
            f"{c}=circle({p},I{i % 4}0)",
            f"StressEdge{i}=segment({p},V01)",
            f'StressLabel{i}=formula({p},"z_{{{i}}}^2")',
            f"StressMeasure{i}=measure({c})",
        ])
        previous = p
    return "\n".join(source)


def run(engine, fixture, blocks, frames, manual=False, trajectory=None, profile_dir=None):
    env = os.environ.copy()
    if profile_dir:
        env["GRAPHTYPE_PROFILE_DIR"] = str(profile_dir.resolve())
    with subprocess.Popen([str(engine), "--session"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env) as p:
        def request(value):
            start = time.perf_counter_ns()
            p.stdin.write(json.dumps(value, separators=(",", ":")).encode("utf-8") + b"\n")
            p.stdin.flush()
            data = p.stdout.readline()
            elapsed = (time.perf_counter_ns() - start) / 1e6
            if not data:
                raise RuntimeError("Engine returned no response")
            result = json.loads(data)
            if not result.get("ok"):
                raise RuntimeError(result.get("error", "Engine error"))
            return result, elapsed, len(data)

        try:
            opened, load, open_bytes = request({"op": "open", "document": fixture})
            if blocks:
                _, append, _ = request({"op": "append", "source": extend_scene(blocks)})
            else:
                append = 0
            full, _, _ = request({"op": "inspect"})
            initial = full["document"]
            if manual:
                for name, item in initial["objects"].items():
                    if name == "M" or (name[0] in "IPQVX" and name[1:].isdigit()) or name.startswith(("StressP", "StressLabel", "StressMeasure")):
                        item["offset"] = [12.0, -12.0]
                initial = request({"op": "open", "document": initial})[0]["document"]
            count = len(initial["objects"])
            initial_svg = request({"op": "export", "format": "svg"})[0]["svg"]
            # The fixture's P0 is (-3,0); a bounded non-repeating path near it.
            latency, payload, upserts = [], [], []
            digest = hashlib.sha256()
            if trajectory is None:
                warmup = 5
                moves = [[-3 + 0.03 + (i + 5) % 20 * 0.006, 0.02 + ((i + 5) // 20) * 0.004, True]
                         for i in range(-warmup, frames)]
                moves.append([*moves[-1][:2], False])
            else:
                warmup, moves = trajectory["warmup"], trajectory["moves"]
            for i, (x, y, preview) in enumerate(moves[:-1]):
                assert preview, "Non-preview step before trajectory release"
                move = {"op": "move", "name": "P0", "x": x, "y": y, "preview": True}
                reply, elapsed, size = request(move)
                if i >= warmup:
                    latency.append(elapsed)
                    payload.append(size)
                    upserts.append(len(reply.get("upsert", [])))
                    digest.update(json.dumps([reply.get("upsert"), reply.get("remove")], sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode())
            x, y, preview = moves[-1]
            assert not preview, "Trajectory must end with a release"
            _, commit, _ = request({"op": "move", "name": "P0", "x": x, "y": y, "preview": False})
            committed, _, _ = request({"op": "inspect"})
            assert committed["document"]["source"] != initial["source"], "Commit did not change source"
            warnings = len(committed.get("warnings", []))
            export, export_time, export_bytes = request({"op": "export", "format": "svg"})
            assert export["svg"] != initial_svg, "Commit did not change SVG"
            _, undo, _ = request({"op": "undo"})
            restored, _, _ = request({"op": "inspect"})
            assert restored["document"] == initial, "One undo did not restore source and style"
            assert request({"op": "export", "format": "svg"})[0]["svg"] == initial_svg
            return {"objects": count, "blocks": blocks, "frames": frames, "manual_labels": manual,
                    "engine_pid": p.pid, "trace_dir": str(profile_dir.resolve()) if profile_dir else None,
                    "trajectory": "qt_recorded" if trajectory else "headless_default",
                    "trajectory_digest": hashlib.sha256(json.dumps(moves, separators=(",", ":")).encode()).hexdigest(),
                    "load_ms": round(load, 3), "append_ms": round(append, 3),
                    "open_bytes": open_bytes, "preview_ms": summary(latency),
                    "response_bytes": summary(payload), "upserts": summary(upserts),
                    "commit_ms": round(commit, 3), "undo_ms": round(undo, 3),
                    "svg_export_ms": round(export_time, 3), "svg_response_bytes": export_bytes,
                    "commit_warnings": warnings, "peak_working_set_mib": peak_working_set(p),
                    "frame_digest": digest.hexdigest(), "svg_digest": hashlib.sha256(export["svg"].encode()).hexdigest()}
        finally:
            p.stdin.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("--baseline", type=Path, help="Optional old executable for interleaved A/B runs")
    parser.add_argument("--fixture", type=Path, default=Path(__file__).resolve().parents[1] /
                        "examples" / "complete_quadrilateral.gtype")
    parser.add_argument("--frames", type=int, default=100)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--blocks", type=int, nargs="+", help="Mixed scene scales; default 0 32 64 (191/351/511)")
    parser.add_argument("--baseline-capacity", type=int, default=512, help="Skip old variants above their confirmed object limit")
    parser.add_argument("--trajectory", type=Path, help="Replay actual Qt world coordinates recorded by --trajectory-out")
    parser.add_argument("--profile-dir", type=Path, help="Enable per-request Rust trace files in this directory")
    parser.add_argument("--manual-labels", action="store_true", help="Diagnostic: bypass automatic placement with fixed offsets")
    args = parser.parse_args()
    if args.frames < 1 or args.rounds < 1:
        parser.error("frames and rounds must be positive")
    fixture = json.loads(args.fixture.read_text(encoding="utf-8"))
    trajectory = None
    blocks_list = args.blocks or [0, 32, 64]
    if args.trajectory:
        trajectory = json.loads(args.trajectory.read_text(encoding="utf-8"))
        recorded = trajectory["blocks"]
        if args.blocks is not None and args.blocks != [recorded]:
            parser.error("--blocks must match the recorded Qt trajectory")
        blocks_list = [recorded]
        args.frames = len(trajectory["moves"]) - trajectory["warmup"] - 1
        if args.frames < 1 or trajectory["warmup"] < 0:
            parser.error("Invalid recorded trajectory")
    if any(b < 0 for b in blocks_list) or args.baseline_capacity < 1:
        parser.error("Invalid block count or baseline capacity")
    for repeat in range(args.rounds):
        for blocks in blocks_list:
            variants = [("new", args.engine)]
            if args.baseline:
                variants = [("old", args.baseline), *variants]
                if repeat % 2:
                    variants.reverse()
            for variant, engine in variants:
                label = {"variant": variant} if args.baseline else {}
                expected = len(fixture["objects"]) + blocks * 5
                if variant == "old" and expected > args.baseline_capacity:
                    print(json.dumps({"round": repeat + 1, **label, "objects": expected, "blocks": blocks,
                                      "status": "skipped_baseline_capacity", "capacity": args.baseline_capacity}), flush=True)
                    continue
                result = run(engine.resolve(), fixture, blocks, args.frames, args.manual_labels,
                             trajectory, args.profile_dir)
                print(json.dumps({"round": repeat + 1, **label, **result}), flush=True)


if __name__ == "__main__":
    main()
