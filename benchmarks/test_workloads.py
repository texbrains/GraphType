"""Static load generation and audit regression (no engine or timing needed)."""
import json
from pathlib import Path
import re
import subprocess
import sys
import unittest

from workloads import (WORKLOADS, assert_valid_audit, audit, curve_work, generate,
                       graph_statistics, origin_of)


def literal_point(line):
    match = re.fullmatch(r"(\w+)=\(([^,]+),([^)]+)\)", line)
    return (match[1], tuple(float(v) for v in match.groups()[1:])) if match else None


class WorkloadsTests(unittest.TestCase):
    def test_overlap_legacy_source_and_capacity(self):
        self.assertEqual(generate("overlap", 1).source, "\n".join([
            "StressP0=midpoint(P0,X0)", "StressCircle0=circle(StressP0,I00)",
            "StressEdge0=segment(StressP0,V01)", 'StressLabel0=formula(StressP0,"z_{0}^2")',
            "StressMeasure0=measure(StressCircle0)"]))
        self.assertEqual(len(generate("overlap", 371).lines), 1855)
        self.assertEqual(generate("overlap", 0).source, "")
        with self.assertRaises(ValueError):
            generate("overlap", 372)

    def test_dispersed_centres_and_rims_unique_at_capacity(self):
        work = generate("dispersed", 265)
        self.assertEqual(len(work.lines), 1855)
        self.assertEqual(work.manifest(), generate("dispersed", 265).manifest())
        points = dict(p for line in work.lines if (p := literal_point(line)))
        centers = []
        for i in range(work.blocks):
            x, y = points[f"StressAnchor{i}"]
            center = ((x - 3) / 2, y / 2)
            centers.append(center)
            rim = points[f"StressRim{i}"]
            self.assertAlmostEqual(rim[0] - center[0], .8)
            self.assertAlmostEqual(rim[1], center[1])
            self.assertIn(f"StressP{i}=midpoint(P0,StressAnchor{i})", work.lines)
        self.assertEqual(len(set(centers)), 265)
        # Different cells are at least 3.5 world units apart, and local disks
        # of radius .8 remain disjoint under the bounded P0 trajectory.
        self.assertGreaterEqual(min(abs(a[0] - b[0]) + abs(a[1] - b[1])
                                    for i, a in enumerate(centers) for b in centers[:i]), 3.5)
        with self.assertRaises(ValueError):
            generate("dispersed", 266)

    def test_deep_chain_transports_y_and_fanout_is_independent(self):
        work = generate("deep", 460)
        self.assertEqual(len(work.lines), 1843)
        for i in range(work.blocks):
            parent = "P0" if not i else f"StressP{i-1}"
            self.assertIn(f"StressLevel{i}=parallel({parent},StressBase)", work.lines)
            self.assertIn(f"StressP{i}=intersect(StressGuide{i},StressLevel{i})", work.lines)
        self.assertEqual(len(work.hide), 1383)
        fanout = generate("fanout", 928)
        self.assertEqual(len(fanout.lines), 1856)
        for i in range(fanout.blocks):
            self.assertIn(f"StressP{i}=midpoint(P0,StressAnchor{i})", fanout.lines)
        with self.assertRaises(ValueError):
            generate("fanout", 929)

    def test_curves_are_distinct_and_slider_motion_changes_values(self):
        work = generate("curves", 64)
        self.assertEqual(len(work.lines), 66)
        self.assertEqual(work.lines[0], "StressA=slider(1,0.5,1.5,0.01)")
        curves = work.lines[2:]
        self.assertEqual(len(set(curves)), 64)
        self.assertTrue(all("StressA" in line for line in curves))
        self.assertEqual(sum("=plot(" in line for line in curves), 22)
        self.assertEqual(sum("=parametric(" in line for line in curves), 21)
        self.assertEqual(sum("=polar(" in line for line in curves), 21)
        self.assertEqual(work.request([1.15], True),
                         {"op": "setSlider", "name": "StressA", "value": 1.15, "preview": True})
        with self.assertRaises(ValueError):
            generate("curves", 0)
        with self.assertRaises(ValueError):
            generate("curves", 1856)

    def test_actual_graph_audit_forward_refs_duplicate_arcs_and_strokes(self):
        rows = [{"id": 3, "name": "c", "inputs": [2, 2]},
                {"id": 1, "name": "P0", "inputs": []},
                {"id": 2, "name": "a", "inputs": [1]},
                {"id": 4, "name": "b", "inputs": [1, 2]}]
        stats = graph_statistics(rows, ["a", "b", "c"], "P0")
        self.assertEqual(stats["reference_slots"], 5)
        self.assertEqual(stats["distinct_arcs"], 4)
        self.assertEqual(stats["max_dependency_depth_edges"], 2)
        self.assertEqual(stats["drag_direct_fanout"], 2)
        self.assertEqual(stats["generated_drag_descendants"], 3)
        stats = curve_work({"upsert": [
            {"id": 1, "body": {"strokes": [[0, 1, 2, 3], [4, 5, 6, 7, 8, 9]]}},
            {"id": 2, "body": {"strokes": [[[0, 1], [2, 3]]]}},
            {"id": 3, "body": {"strokes": [[0, 0, 1, 1]]}}]}, {1, 2})
        self.assertEqual(stats["rendered_curves"], 2)
        self.assertEqual(stats["stroke_paths"], 3)
        self.assertEqual(stats["stroke_vertices"], 7)
        self.assertEqual(stats["stroke_segments"], 4)
        self.assertIsNone(stats["sampler_evaluations"])

    def test_audit_rejects_coincident_stress_geometry(self):
        work = generate("fanout", 2)
        objects = [{"id": 1, "name": "P0", "kind": "point", "measure": [0, 0]},
                   {"id": 2, "name": "StressAnchor0", "kind": "point", "measure": [2, 2]},
                   {"id": 3, "name": "StressP0", "kind": "midpoint", "measure": [1, 1], "inputs": [1, 2]},
                   {"id": 4, "name": "StressAnchor1", "kind": "point", "measure": [2, 2]},
                   {"id": 5, "name": "StressP1", "kind": "midpoint", "measure": [1, 1], "inputs": [1, 4]}]
        result = audit({"objects": objects}, work)
        self.assertEqual(result["unique_stress_point_coordinates"], 1)
        with self.assertRaises(ValueError):
            assert_valid_audit(result, work)

    def test_manifest_cli_needs_no_engine_and_fixture_not_modified(self):
        fixture = Path(__file__).resolve().parents[1] / "examples" / "complete_quadrilateral.gtype"
        before = fixture.read_bytes()
        self.assertEqual(origin_of(json.loads(before)), (-3.0, 0.0))
        for kind in WORKLOADS:
            output = subprocess.check_output([
                sys.executable, str(Path(__file__).with_name("scene.py")),
                "--workload", kind, "--blocks", "3", "--manifest-only"], text=True)
            manifest = json.loads(output)
            self.assertEqual(manifest["status"], "static_manifest_only")
            self.assertEqual(manifest["source_sha256"], generate(kind, 3).manifest()["source_sha256"])
            self.assertNotIn("preview_ms", manifest)
        self.assertEqual(fixture.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
