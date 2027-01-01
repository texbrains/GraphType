"""Synthetic traces exercise actual paint evidence, including broken markers."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from profile_report import summarize_qt


def event(phase, ts, request=0, inp=0, frame=0, duration=0, **extra):
    return dict(phase=phase, qtPid=11, session=1 if request else 0,
                generation=1 if request else 0, request=request, input=inp,
                frame=frame, start_ns=ts * 1_000_000,
                duration_ns=duration * 1_000_000, **extra)


def begin():
    return event("benchmark_latency_begin", 0, value=511)


def finish(ts=1000):
    return event("benchmark_latency_end", ts)


def input_at(i, ts, dispatch=True, frame=None, modern=False):
    rows = [event("qt_input_send_move", ts, inp=i, duration=1)]
    if dispatch:
        rows += [event("request_dispatch", ts + 2, i, i)]
        if frame is not None:
            rows += [event("qt_canvas_display", ts + 3, i, i, frame, duration=2)]
            if modern:
                rows += [event("benchmark_preview_applied", ts + 6, i, i, frame)]
    return rows


class ProfileReportTests(unittest.TestCase):
    def report(self, rows, legacy=False):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "qt-11.jsonl"
            path.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
            result = list(summarize_qt(path, {}, False, legacy))
            self.assertEqual(len(result), 1)
            # Also exercise the CLI, not just the imported helper.
            args = [sys.executable, str(Path(__file__).with_name("profile_report.py")), d]
            if legacy:
                args.append("--legacy-approximation")
            cli = subprocess.check_output(args, text=True)
            self.assertEqual(json.loads(cli), result[0])
            return result[0]

    def test_modern_trace_confirmed_coalesced_missing_stale_duplicate_and_non_target(self):
        rows = [begin(), event("benchmark_target_paint_protocol", 1, value=1)]
        rows += input_at(1, 10, frame=101, modern=True)
        rows += [event("qt_paint", 17, 1, 1, 101, duration=2),  # ordinary BEFORE marker
                 event("benchmark_paint_match", 20, 1, 1, 101),
                 event("qt_paint", 21, 1, 1, 101, duration=3),
                 event("benchmark_paint_match", 25, 1, 1, 101),  # duplicate
                 event("qt_paint", 26, 1, 1, 101, duration=1)]
        rows += input_at(2, 30, frame=102, modern=True)
        rows += [event("qt_paint", 37, 2, 2, 102, duration=1)]  # no target marker, superseded
        rows += input_at(3, 40, frame=103, modern=True)
        rows += [event("benchmark_paint_match", 47, 3, 3, 103),
                 event("qt_paint", 48, 3, 3, 103, duration=2)]
        rows += input_at(4, 60, dispatch=False)  # superseded before dispatch
        rows += input_at(5, 70, frame=105, modern=True)
        rows += [event("benchmark_paint_match", 77, 5, 5, 999),  # wrong frame
                 event("qt_paint", 78, 5, 5, 105, duration=2)]
        rows += input_at(6, 90, frame=106, modern=True)
        rows += [event("benchmark_paint_match", 97, 6, 6, 106),
                 event("qt_paint", 98, 5, 5, 105, duration=1),  # wrong paint immediately following marker
                 event("qt_paint", 100, 6, 6, 106, duration=1)]  # later ordinary repaint cannot rescue
        rows += input_at(7, 110, frame=107, modern=True)
        rows += [event("qt_paint", 117, 7, 7, 107, duration=1)]  # final application, missing target
        rows += input_at(8, 130, dispatch=True, frame=None)
        rows += input_at(9, 140, dispatch=False)
        rows += [event("benchmark_paint_match", 150, 99, 99, 199), finish()]
        # File records are often appended on scope destruction, not time order.
        rows.reverse()
        result = self.report(rows, legacy=True)
        counts = result["counts"]
        self.assertEqual(result["paint_evidence"], "target_marker")
        self.assertEqual(counts["input"], 9)
        self.assertEqual(counts["issued"], 7)
        self.assertEqual(counts["applied"], 6)
        self.assertEqual(counts["painted"], 2)
        self.assertEqual(counts["target_paint_marked"], 3)
        self.assertEqual(counts["duplicate_target_markers"], 1)
        self.assertEqual(counts["stale_target_markers"], 1)
        self.assertEqual(counts["mismatched_marked_paint"], 1)
        self.assertEqual(counts["orphan_target_markers"], 1)
        self.assertEqual(counts["applied_superseded"], 3)
        self.assertEqual(counts["applied_missing_target"], 1)
        self.assertEqual(counts["superseded_unissued"], 1)
        self.assertEqual(counts["missing_dispatch"], 1)
        self.assertEqual(counts["missing_apply"], 1)
        self.assertEqual(counts["approximate_painted"], 0)
        self.assertEqual(result["phases_ms"]["input_to_paint_end"]["n"], 2)
        self.assertEqual(result["phases_ms"]["input_to_paint_end"]["max"], 14.0)
        self.assertNotIn("legacy_input_to_paint_end_approx", result["phases_ms"])

    def test_superseded_frame_marker_and_stale_paint_cannot_resurrect_preview(self):
        rows = [begin(), event("benchmark_target_paint_protocol", 1, value=1),
                *input_at(1, 10, frame=101, modern=True),
                *input_at(2, 20, frame=102, modern=True),
                event("benchmark_paint_match", 27, 1, 1, 101),
                event("qt_paint", 28, 1, 1, 101, duration=1),
                event("benchmark_paint_match", 30, 2, 2, 102),
                event("qt_paint", 31, 2, 2, 102, duration=1),
                *input_at(3, 40, frame=103, modern=True),
                event("benchmark_paint_match", 47, 3, 3, 103), finish(50),
                event("qt_paint", 51, 3, 3, 103, duration=1)]
        result = self.report(rows)
        self.assertEqual(result["counts"]["painted"], 1)
        self.assertEqual(result["counts"]["stale_target_markers"], 1)
        self.assertEqual(result["counts"]["missing_marked_paint"], 1)
        self.assertEqual(result["counts"]["applied_superseded"], 1)
        self.assertEqual(result["counts"]["applied_missing_target"], 1)

    def test_markerless_trace_never_confirms_ordinary_repaint(self):
        rows = [begin(), *input_at(1, 10, frame=101),
                event("qt_paint", 17, 1, 1, 101, duration=2), finish()]
        result = self.report(rows)
        self.assertEqual(result["paint_evidence"], "markerless_unverified")
        self.assertEqual(result["counts"]["painted"], 0)
        self.assertNotIn("input_to_paint_end", result["phases_ms"])
        legacy = self.report(rows, legacy=True)
        self.assertEqual(legacy["paint_evidence"], "legacy_approximate")
        self.assertEqual(legacy["counts"]["painted"], 0)
        self.assertEqual(legacy["counts"]["approximate_painted"], 1)
        self.assertEqual(legacy["phases_ms"]["legacy_input_to_paint_end_approx"]["max"], 9.0)

    def test_historical_real_marker_retains_exact_meaning(self):
        rows = [begin(), *input_at(1, 10, frame=101),
                event("benchmark_paint_match", 17, 1, 1, 101),
                event("qt_paint", 18, 1, 1, 101, duration=3), finish()]
        result = self.report(rows)
        self.assertEqual(result["counts"]["painted"], 1)
        self.assertEqual(result["phases_ms"]["input_to_paint_end"]["median"], 11.0)

    def test_modern_zero_markers_and_failed_display_are_not_legacy(self):
        rows = [begin(), event("benchmark_target_paint_protocol", 1, value=1),
                *input_at(1, 10, frame=101, modern=True),
                event("qt_paint", 17, 1, 1, 101, duration=2),
                *input_at(2, 30, frame=102),  # display span, but no successful apply marker
                event("qt_paint", 37, 2, 2, 102, duration=2), finish()]
        result = self.report(rows, legacy=True)
        self.assertEqual(result["paint_evidence"], "target_marker")
        self.assertEqual(result["counts"]["applied"], 1)
        self.assertEqual(result["counts"]["missing_apply"], 1)
        self.assertEqual(result["counts"]["applied_missing_target"], 1)
        self.assertEqual(result["counts"]["painted"], 0)
        self.assertEqual(result["counts"]["approximate_painted"], 0)


if __name__ == "__main__":
    unittest.main()
