"""Deterministic GraphType benchmark workloads and audit helpers.

No fixture is modified. Generated declarations use the existing engine grammar;
manifest statistics describe the requested load, while audit() inspects the
actual engine response. Curve vertices are *rendered* work, not evaluations.
"""
from collections import Counter, defaultdict, deque
from dataclasses import dataclass
import hashlib
import math
import re

MAX_DECLARATIONS = 2048
SAMPLE_LIMITS = {"evaluations_per_curve": 32768, "evaluations_per_frame": 200000,
                 "ast_work_per_curve": 1000000, "ast_work_per_frame": 4000000}
WORKLOADS = ("overlap", "dispersed", "deep", "fanout", "curves")


@dataclass
class Workload:
    name: str
    blocks: int
    lines: list
    drag_name: str = "P0"
    drag_op: str = "move"
    hide: tuple = ()
    fit: bool = False

    @property
    def source(self):
        return "\n".join(self.lines)

    @property
    def names(self):
        return tuple(line.split("=", 1)[0] for line in self.lines)

    def manifest(self):
        return {"workload": self.name, "blocks": self.blocks,
                "requested_added_objects": len(self.lines),
                "source_sha256": hashlib.sha256(self.source.encode()).hexdigest(),
                "drag_op": self.drag_op, "drag_name": self.drag_name,
                "hidden_generated_objects": len(self.hide), "fit_after_append": self.fit,
                "sampler_project_limits": SAMPLE_LIMITS if self.name == "curves" else None}

    def request(self, values, preview):
        if self.drag_op == "setSlider":
            return {"op": "setSlider", "name": self.drag_name,
                    "value": values[0], "preview": preview}
        return {"op": "move", "name": self.drag_name,
                "x": values[0], "y": values[1], "preview": preview}


def origin_of(fixture):
    match = re.search(r"^\s*P0\s*=\s*\(\s*([^,]+),\s*([^)]+)\)", fixture["source"], re.M)
    if not match:
        raise ValueError("Workload requires the free point P0 in the native fixture")
    origin = tuple(float(v) for v in match.groups())
    if not all(math.isfinite(v) for v in origin):
        raise ValueError("Non-finite fixture origin")
    return origin


def grid(i, columns):
    return 20 + 3.5 * (i % columns), -20 - 3.5 * (i // columns)


def generate(name, blocks, origin=(-3, 0), base_count=191):
    if name not in WORKLOADS or blocks < 0:
        raise ValueError("Invalid workload or block count")
    overhead = {"overlap": 0, "dispersed": 0, "deep": 3, "fanout": 0, "curves": 2}[name]
    per_block = {"overlap": 5, "dispersed": 7, "deep": 4, "fanout": 2, "curves": 1}[name]
    # Reject before allocating lists. Zero-block variants have no stress input.
    expected = overhead + per_block * blocks if blocks else 0
    if base_count + expected > MAX_DECLARATIONS:
        raise ValueError(f"{name}: {base_count + expected} declarations exceed {MAX_DECLARATIONS}")
    source, hidden = [], []
    work = Workload(name, blocks, source)
    if not blocks:
        if name == "curves":
            raise ValueError("curves requires at least one curve")
        return work
    if name == "overlap":
        # The historical recurrence is deliberately retained byte-for-byte.
        previous = "P0"
        for i in range(blocks):
            point, circle = f"StressP{i}", f"StressCircle{i}"
            source.extend([
                f"{point}=midpoint({previous},X{i % 16})",
                f"{circle}=circle({point},I{i % 4}0)",
                f"StressEdge{i}=segment({point},V01)",
                f'StressLabel{i}=formula({point},"z_{{{i}}}^2")',
                f"StressMeasure{i}=measure({circle})",
            ])
            previous = point
    elif name in ("dispersed", "fanout"):
        # Independent anchor positions preserve the P0 dependency while
        # preventing midpoint recurrence from collapsing onto a handful of
        # float coordinates. Dispersed disks have independent short radii.
        columns = math.ceil(math.sqrt(blocks))
        for i in range(blocks):
            x, y = grid(i, columns)
            ax, ay = 2*x-origin[0], 2*y-origin[1]
            point, anchor = f"StressP{i}", f"StressAnchor{i}"
            source.extend([f"{anchor}=({ax:g},{ay:g})",
                           f"{point}=midpoint(P0,{anchor})"])
            if name == "dispersed":
                rim, circle = f"StressRim{i}", f"StressCircle{i}"
                source.extend([f"{rim}=({x+.8:g},{y:g})",
                               f"{circle}=circle({point},{rim})",
                               f"StressEdge{i}=segment({point},{rim})",
                               f'StressLabel{i}=formula({point},"z_{{{i}}}^2")',
                               f"StressMeasure{i}=measure({circle})"])
        work.fit = True
    elif name == "deep":
        # Horizontal transport preserves P0.y at every depth (rather than
        # attenuating it by 1/2 per node). A new guide gives each point a
        # different x coordinate. Hide auxiliary geometry, not its dependency.
        source.extend(["StressBaseA=(0,-50)", "StressBaseB=(1,-50)",
                       "StressBase=line(StressBaseA,StressBaseB)"])
        hidden.extend(("StressBaseA", "StressBaseB", "StressBase"))
        previous = "P0"
        for i in range(blocks):
            top, guide = f"StressTop{i}", f"StressGuide{i}"
            level, point = f"StressLevel{i}", f"StressP{i}"
            source.extend([f"{top}=({20+i*.5:g},-50)",
                           f"{guide}=perpendicular({top},StressBase)",
                           f"{level}=parallel({previous},StressBase)",
                           f"{point}=intersect({guide},{level})"])
            hidden.extend((top, guide, level))
            previous = point
        work.hide = tuple(hidden)
        work.fit = True
    else:
        # Parameter motion really invalidates sampling, unlike translating an
        # unchanged curve and potentially reusing its cached local samples.
        source.extend(["StressA=slider(1,0.5,1.5,0.01)",
                       "StressCS=coords(P0,-6,6,-4,4,1,1)"])
        for i in range(blocks):
            phase = i * .037
            if i % 3 == 0:
                expression = f"0.8*sin({1+i%7}*x+{phase:.6g}+StressA)"
                source.append(f"StressCurve{i}=plot(StressCS,{expression},-6,6)")
            elif i % 3 == 1:
                source.append(f"StressCurve{i}=parametric(StressCS,(1.2+StressA/3)*cos(t)+{(i%11-5)/10:g},"
                              f"sin(t+{phase:.6g}),0,6.283185307179586)")
            else:
                source.append(f"StressCurve{i}=polar(StressCS,(1+StressA/4)*(1+0.2*cos({2+i%5}*theta+{phase:.6g})),"
                              "0,6.283185307179586)")
        work.drag_name, work.drag_op, work.fit = "StressA", "setSlider", True
    assert len(source) == expected
    if len(set(work.names)) != len(work.names):
        raise ValueError("Generator produced duplicate declaration names")
    return work


def graph_statistics(rows, generated, root):
    """Measure the actual compiled DAG (distinct arcs and reference slots)."""
    names = {row["id"]: row["name"] for row in rows}
    references = {row["name"]: [names[i] for i in row.get("inputs", [])] for row in rows}
    remaining = {name: len(set(refs)) for name, refs in references.items()}
    outgoing = defaultdict(set)
    for name, refs in references.items():
        for parent in refs:
            outgoing[parent].add(name)
    pending = deque(name for name, count in remaining.items() if count == 0)
    depth = {name: 0 for name in pending}
    while pending:
        parent = pending.popleft()
        for child in outgoing[parent]:
            depth[child] = max(depth.get(child, 0), depth[parent] + 1)
            remaining[child] -= 1
            if remaining[child] == 0:
                pending.append(child)
    if any(remaining.values()) or len(depth) != len(references):
        raise ValueError("Engine graph is not an acyclic complete declaration graph")
    descendants = set()
    pending = [root]
    while pending:
        for child in outgoing[pending.pop()]:
            if child not in descendants:
                descendants.add(child)
                pending.append(child)
    generated = set(generated)
    return {"reference_slots": sum(map(len, references.values())),
            "distinct_arcs": sum(map(len, outgoing.values())),
            "max_dependency_depth_edges": max(depth.values(), default=0),
            "generated_max_depth_edges": max((depth[n] for n in generated), default=0),
            "max_direct_fanout": max(map(len, outgoing.values()), default=0),
            "drag_direct_fanout": len(outgoing[root]),
            "drag_descendants": len(descendants),
            "generated_drag_descendants": len(descendants & generated)}


def curve_work(frame, curve_ids):
    """Count actual drawable stroke work reported in this (full or delta) frame.

    Evaluation counts, interval enclosure work and sampler cache hits are not
    serialized by the current protocol, and cannot be reconstructed from this.
    """
    parts, paths, vertices, segments = 0, 0, 0, 0
    rendered = set()
    for part in frame.get("upsert", []):
        if part.get("id") not in curve_ids:
            continue
        strokes = part.get("body", {}).get("strokes", [])
        if not strokes:
            continue
        parts += 1
        rendered.add(part["id"])
        paths += len(strokes)
        # The protocol uses flat coordinate pairs for each stroke.
        for path in strokes:
            count = len(path) // 2 if path and isinstance(path[0], (int, float)) else len(path)
            vertices += count
            segments += max(0, count - 1)
    return {"rendered_curves": len(rendered), "curve_parts": parts,
            "stroke_paths": paths, "stroke_vertices": vertices, "stroke_segments": segments,
            "sampler_evaluations": None, "sampler_ast_work": None, "sampler_cache_hits": None}


def audit(frame, workload):
    rows = frame.get("objects", [])
    by_name = {row["name"]: row for row in rows}
    generated = set(workload.names)
    if not generated <= by_name.keys():
        raise ValueError("Workload declaration missing from engine response")
    stress_points = [row for row in rows if row["name"] in generated
                     and row["name"].startswith("StressP") and row["kind"] in ("point", "midpoint", "intersect")]
    coords = [tuple(row["measure"]) for row in stress_points
              if isinstance(row.get("measure"), list) and len(row["measure"]) == 2]
    unique = len(set(coords))
    last_point = next((row for row in stress_points[::-1] if isinstance(row.get("measure"), list)), None)
    circles = [row for row in rows if row["name"] in generated and row["kind"] in
               ("circle", "incircle", "circumcircle")]
    circle_ids = {row["id"] for row in circles}
    circle_bodies = [tuple(part["body"]["circle"]) for part in frame.get("upsert", [])
                     if part.get("id") in circle_ids and "circle" in part.get("body", {})]
    curve_ids = {row["id"] for row in rows if row["name"] in generated
                 and row["kind"] in ("plot", "parametric", "polar")}
    graphics = Counter(row["kind"] for row in rows if row["name"] in generated)
    diagnostics = Counter(d.get("code", "unknown") for d in frame.get("geometryDiagnostics", []))
    stats = {"actual_objects": len(rows), "actual_generated_objects": len(generated),
             "generated_kinds": dict(sorted(graphics.items())),
             "hidden_generated": sum(bool(by_name[n].get("hidden")) for n in generated),
             "stress_points": len(stress_points), "defined_stress_points": len(coords),
             "unique_stress_point_coordinates": unique,
             "stress_point_coordinate_sha256": hashlib.sha256(repr(coords).encode()).hexdigest(),
             "last_stress_point": ({"name": last_point["name"], "coordinates": last_point["measure"]}
                                   if last_point else None),
             "stress_point_bounds_world": ([min(p[0] for p in coords), min(p[1] for p in coords),
                                             max(p[0] for p in coords), max(p[1] for p in coords)]
                                            if coords else None),
             "stress_circles": len(circles), "defined_stress_circles": sum(
                 isinstance(row.get("measure"), (int, float)) for row in circles),
             "unique_drawn_stress_circles": len(set(circle_bodies)),
             "generated_curves": len(curve_ids),
             "diagnostic_counts": dict(sorted(diagnostics.items())),
             "warning_count": len(frame.get("warnings", [])),
             **graph_statistics(rows, generated, workload.drag_name)}
    if curve_ids:
        stats["curve_render_work"] = curve_work(frame, curve_ids)
    return stats


def assert_valid_audit(stats, work):
    """Fail closed: undefined/coincident stress geometry cannot stand in for load."""
    if stats["actual_generated_objects"] != len(work.lines):
        raise ValueError("Engine object count differs from generated manifest")
    if work.name in ("dispersed", "fanout", "deep") and work.blocks:
        if stats["defined_stress_points"] != work.blocks or stats["unique_stress_point_coordinates"] != work.blocks:
            raise ValueError(f"{work.name}: missing or coincident generated points")
        if work.name == "dispersed" and (stats["defined_stress_circles"] != work.blocks or
                                         stats["unique_drawn_stress_circles"] != work.blocks):
            raise ValueError("Dispersed disks are missing or coincident")
    if work.name in ("dispersed", "fanout", "deep") and stats["warning_count"]:
        raise ValueError(f"{work.name}: unexpected geometry warning in stress workload: {stats['diagnostic_counts']}")
    if stats["hidden_generated"] != len(work.hide):
        raise ValueError("Generated visibility differs from manifest")
    if work.name == "curves":
        if stats["generated_curves"] != work.blocks:
            raise ValueError("Missing declared curves")
        if not stats["curve_render_work"]["rendered_curves"]:
            raise ValueError("No actual rendered curve load (check domain and sample budget)")
        unexpected = set(stats["diagnostic_counts"]) - {"plot_budget", "plot_undefined", "plot_discontinuity"}
        if unexpected:
            raise ValueError(f"Unexpected curve workload diagnostics: {unexpected}")


def response_audit(before, after, work):
    """Verify that apparent stress geometry really responds to the chosen edit."""
    def points(frame):
        return {row["name"]: tuple(row["measure"]) for row in frame["objects"]
                if row["name"].startswith("StressP") and row["name"] in work.names
                and isinstance(row.get("measure"), list) and len(row["measure"]) == 2}
    initial, committed = points(before), points(after)
    common = initial.keys() & committed.keys()
    changed = sum(initial[n] != committed[n] for n in common)
    result = {"defined_stress_points_before_and_after": len(common),
              "changed_stress_point_coordinates": changed}
    if work.name in ("dispersed", "deep", "fanout") and work.blocks:
        if len(common) != work.blocks or changed != work.blocks:
            raise ValueError(f"{work.name}: stress points did not all respond to the actual edit")
    if work.name == "deep" and work.blocks:
        root_before = next(row["measure"] for row in before["objects"] if row["name"] == work.drag_name)
        root_after = next(row["measure"] for row in after["objects"] if row["name"] == work.drag_name)
        expected_y = root_after[1] - root_before[1]
        end = f"StressP{work.blocks-1}"
        dx, dy = (committed[end][i] - initial[end][i] for i in range(2))
        if not math.isclose(dy, expected_y, rel_tol=1e-9, abs_tol=1e-10) or abs(dx) > 1e-10 or expected_y == 0:
            raise ValueError("Deep-chain endpoint failed to transport root y motion")
        result["deep_endpoint_response"] = {"name": end, "delta": [dx, dy], "expected_y_delta": expected_y}
    return result
