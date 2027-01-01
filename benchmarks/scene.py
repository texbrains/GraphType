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

from workloads import WORKLOADS, assert_valid_audit, audit, curve_work, generate, origin_of, response_audit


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
    """Historical overlapping workload (kept for callers of scene.py)."""
    return generate("overlap", blocks).source


def run(engine, fixture, blocks, frames, manual=False, trajectory=None, profile_dir=None,
        workload=None, validate_only=False):
    origin = origin_of(fixture)
    work = workload or generate("overlap", blocks, origin, len(fixture["objects"]))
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
            if work.lines:
                _, append, _ = request({"op": "append", "source": work.source})
            else:
                append = 0
            full, _, _ = request({"op": "inspect"})
            initial = full["document"]
            setup_reopen = 0
            if manual:
                for row in full["objects"]:
                    name = row["name"]
                    if (name == "M" or (name[0] in "IPQVX" and name[1:].isdigit())
                            or name.startswith(("StressP", "StressLabel", "StressMeasure"))):
                        # Avoid assigning a label offset to non-annotation
                        # declarations (e.g. generated StressPolar curves).
                        if row["kind"] in ("point", "midpoint", "intersect", "foot", "formula", "measure"):
                            initial["objects"][name]["offset"] = [12.0, -12.0]
            if work.hide:
                for name in work.hide:
                    initial["objects"][name]["hidden"] = True
            if work.fit:
                initial.pop("frame", None)
            if manual or work.hide or work.fit:
                full, setup_reopen, _ = request({"op": "open", "document": initial})
                initial = full["document"]
            count = len(initial["objects"])
            initial_audit = audit(full, work)
            assert_valid_audit(initial_audit, work)
            if count != len(fixture["objects"]) + len(work.lines):
                raise RuntimeError("Loaded declaration count differs from manifest")
            curve_ids = {row["id"] for row in full["objects"] if row["name"] in work.names
                         and row["kind"] in ("plot", "parametric", "polar")}
            curve_delta = {k: [] for k in ("rendered_curves", "stroke_paths", "stroke_vertices", "stroke_segments")}
            initial_svg = request({"op": "export", "format": "svg"})[0]["svg"]
            # Keep the historical world trajectory for overlap. New slider
            # workloads use distinct typed values (not GUI snapping).
            latency, payload, upserts = [], [], []
            digest = hashlib.sha256()
            if trajectory is None:
                warmup = 0 if validate_only else 5
                if work.drag_op == "setSlider":
                    steps = warmup + frames
                    moves = [[1.01 + .4 * (i + 1) / (steps + 1), True] for i in range(steps)]
                else:
                    ox, oy = origin
                    moves = [[ox + 0.03 + j % 20 * 0.006, oy + 0.02 + (j // 20) * 0.004, True]
                             for j in range(warmup + frames)]
                moves.append([*moves[-1][:-1], False])
            else:
                warmup, moves = trajectory["warmup"], trajectory["moves"]
            for i, position in enumerate(moves[:-1]):
                assert position[-1], "Non-preview step before trajectory release"
                reply, elapsed, size = request(work.request(position[:-1], True))
                if i >= warmup:
                    latency.append(elapsed)
                    payload.append(size)
                    upserts.append(len(reply.get("upsert", [])))
                    digest.update(json.dumps([reply.get("upsert"), reply.get("remove")], sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode())
                    if curve_ids:
                        delta_work = curve_work(reply, curve_ids)
                        for metric in curve_delta:
                            curve_delta[metric].append(delta_work[metric])
            assert not moves[-1][-1], "Trajectory must end with a release"
            _, commit, _ = request(work.request(moves[-1][:-1], False))
            committed, _, _ = request({"op": "inspect"})
            committed_audit = audit(committed, work)
            assert_valid_audit(committed_audit, work)
            motion_audit = response_audit(full, committed, work)
            assert committed["document"]["source"] != initial["source"], "Commit did not change source"
            warnings = len(committed.get("warnings", []))
            export, export_time, export_bytes = request({"op": "export", "format": "svg"})
            assert export["svg"] != initial_svg, "Commit did not change SVG"
            _, undo, _ = request({"op": "undo"})
            restored, _, _ = request({"op": "inspect"})
            assert restored["document"] == initial, "One undo did not restore source and style"
            assert request({"op": "export", "format": "svg"})[0]["svg"] == initial_svg
            evidence = {**work.manifest(), "objects": count, "frames": frames, "manual_labels": manual,
                        "engine_pid": p.pid, "trace_dir": str(profile_dir.resolve()) if profile_dir else None,
                        "trajectory": "qt_recorded" if trajectory else "headless_default",
                        "trajectory_digest": hashlib.sha256(json.dumps(moves, separators=(",", ":")).encode()).hexdigest(),
                        "initial_audit": initial_audit, "committed_audit": committed_audit, "motion_audit": motion_audit,
                        "frame_digest": digest.hexdigest(),
                        "svg_digest": hashlib.sha256(export["svg"].encode()).hexdigest(),
                        "undo_document_exact": True, "undo_svg_exact": True}
            if curve_ids:
                evidence["preview_curve_delta_work"] = {k: summary(v) for k, v in curve_delta.items() if v}
            if validate_only:
                return {**evidence, "status": "correctness_only"}
            return {**evidence, "load_ms": round(load, 3), "append_ms": round(append, 3),
                    "setup_reopen_ms": round(setup_reopen, 3),
                    "open_bytes": open_bytes, "preview_ms": summary(latency),
                    "response_bytes": summary(payload), "upserts": summary(upserts),
                    "commit_ms": round(commit, 3), "undo_ms": round(undo, 3),
                    "svg_export_ms": round(export_time, 3), "svg_response_bytes": export_bytes,
                    "commit_warnings": warnings, "peak_working_set_mib": peak_working_set(p)}
        finally:
            p.stdin.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path, nargs="?", help="Release engine executable (not needed for --manifest-only)")
    parser.add_argument("--baseline", type=Path, help="Optional old executable for interleaved A/B runs")
    parser.add_argument("--fixture", type=Path, default=Path(__file__).resolve().parents[1] /
                        "examples" / "complete_quadrilateral.gtype")
    parser.add_argument("--frames", type=int, default=100)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--workload", choices=WORKLOADS, default="overlap",
                        help="overlap preserves the historical 5-object block; other workloads use independent budgets")
    parser.add_argument("--blocks", type=int, nargs="+", help="Workload block counts; overlap defaults 0 32 64, curves 32 64")
    parser.add_argument("--manifest-only", action="store_true", help="Generate audited source counts and digests without running an engine")
    parser.add_argument("--validate-only", action="store_true", help="Run one preview/commit/undo for correctness; emit audits, not timing results")
    parser.add_argument("--baseline-capacity", type=int, default=512, help="Skip old variants above their confirmed object limit")
    parser.add_argument("--trajectory", type=Path, help="Replay actual Qt world coordinates recorded by --trajectory-out")
    parser.add_argument("--profile-dir", type=Path, help="Enable per-request Rust trace files in this directory")
    parser.add_argument("--manual-labels", action="store_true", help="Diagnostic: bypass automatic placement with fixed offsets")
    args = parser.parse_args()
    if args.frames < 1 or args.rounds < 1:
        parser.error("frames and rounds must be positive")
    if not args.engine and not args.manifest_only:
        parser.error("engine is required unless --manifest-only")
    if args.validate_only:
        args.frames, args.rounds = 1, 1
    fixture = json.loads(args.fixture.read_text(encoding="utf-8"))
    trajectory = None
    blocks_list = args.blocks or ([32, 64] if args.workload == "curves" else [0, 32, 64])
    if args.trajectory:
        if args.workload != "overlap" or args.validate_only:
            parser.error("Recorded Qt trajectory applies only to the historical overlap timing workload")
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
    try:
        origin = origin_of(fixture)
        workloads = {blocks: generate(args.workload, blocks, origin, len(fixture["objects"]))
                     for blocks in blocks_list}
        for work in workloads.values():
            if set(work.names) & fixture["objects"].keys():
                raise ValueError("Generated declaration collides with native fixture")
    except ValueError as error:
        parser.error(str(error))
    if args.manifest_only:
        for work in workloads.values():
            print(json.dumps({**work.manifest(), "expected_objects": len(fixture["objects"]) + len(work.lines),
                              "status": "static_manifest_only"}), flush=True)
        return
    for repeat in range(args.rounds):
        for blocks in blocks_list:
            work = workloads[blocks]
            variants = [("new", args.engine)]
            if args.baseline:
                variants = [("old", args.baseline), *variants]
                if repeat % 2:
                    variants.reverse()
            for variant, engine in variants:
                label = {"variant": variant} if args.baseline else {}
                expected = len(fixture["objects"]) + len(work.lines)
                if variant == "old" and expected > args.baseline_capacity:
                    print(json.dumps({"round": repeat + 1, **label, "objects": expected, "blocks": blocks,
                                      "status": "skipped_baseline_capacity", "capacity": args.baseline_capacity}), flush=True)
                    continue
                result = run(engine.resolve(), fixture, blocks, args.frames, args.manual_labels,
                             trajectory, args.profile_dir, work, args.validate_only)
                print(json.dumps({"round": repeat + 1, **label, **result}), flush=True)


if __name__ == "__main__":
    main()
