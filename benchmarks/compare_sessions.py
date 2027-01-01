"""Compare actual engine protocol and publication output across a refactor.

Run with two release executables built on the same host and with the same
fonts. This is a differential acceptance check, not a replacement for tests
of mathematical correctness or Qt behavior. Neither engine writes a file.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[1]


def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def invoke(engine, mode, language, requests):
    env = os.environ.copy()
    env["GRAPHTYPE_LANGUAGE"] = language
    env.pop("GRAPHTYPE_PROFILE_DIR", None)
    payload = "".join(encode(request) + "\n" for request in requests)
    result = subprocess.run(
        [str(engine), mode], input=payload.encode("utf-8"),
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env,
        timeout=120, check=True,
    )
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    if len(replies) != len(requests):
        raise AssertionError(f"{engine}: expected {len(requests)} replies, got {len(replies)}")
    return replies


def digest(value):
    return hashlib.sha256(encode(value).encode("utf-8")).hexdigest()


class Comparison:
    def __init__(self, baseline, candidate):
        self.baseline = baseline
        self.candidate = candidate
        self.count = 0
        self.publications = 0

    def run(self, label, requests, language="en", mode="--session", failures=()):
        before = invoke(self.baseline, mode, language, requests)
        after = invoke(self.candidate, mode, language, requests)
        for i, (request, old, new) in enumerate(zip(requests, before, after)):
            if old != new:
                keys = sorted(key for key in old.keys() | new.keys()
                              if key not in old or key not in new or old[key] != new[key])
                raise AssertionError(
                    f"{label} step {i + 1} {request.get('op', request.get('method'))}: "
                    f"different fields {keys}; baseline={digest(old)}, candidate={digest(new)}"
                )
            if mode == "--session":
                if old.get("ok") != (i not in failures):
                    raise AssertionError(f"{label} step {i + 1}: unexpected success/failure")
                if request.get("op") == "export" and old["ok"]:
                    self.publications += 1
            elif "error" in old or old.get("result", {}).get("isError"):
                raise AssertionError(f"{label} step {i + 1}: unexpected MCP failure")
            self.count += 1
        return before


def tool(i, name, arguments):
    return {"jsonrpc": "2.0", "id": i, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    comparison = Comparison(args.baseline.resolve(), args.candidate.resolve())
    formats = [{"op": "export", "format": fmt, "region": "auto", "width": 1200}
               for fmt in ("svg", "pdf", "emf", "tikz")]
    fixtures = sorted(p for p in (ROOT / "examples").iterdir()
                      if p.suffix in (".txt", ".gtype"))
    for fixture in fixtures:
        contents = fixture.read_text(encoding="utf-8")
        if fixture.suffix == ".gtype":
            opened = {"op": "open", "document": json.loads(contents)}
        else:
            opened = {"op": "new", "source": contents}
        responses = comparison.run(fixture.name, [opened, *formats])
        comparison.run(f"{fixture.name}/reopen",
                       [{"op": "open", "document": responses[0]["document"]}, *formats])
    complete = json.loads((ROOT / "examples" / "complete_quadrilateral.gtype").read_text(encoding="utf-8"))
    comparison.run("crossing degeneracy", [
        {"op": "open", "document": complete},
        {"op": "move", "name": "Q0", "x": 7, "y": 4, "preview": True},
        {"op": "move", "name": "Q0", "x": 7, "y": 4},
        {"op": "move", "name": "Q0", "x": 7, "y": 5},
        {"op": "inspect"}, *formats, {"op": "undo"}, {"op": "redo"},
        {"op": "inspect"},
    ])
    source = ("# UTF-8: \u03b1\nO=(0,0)\ncs=coords(O,-4,4,-3,3,1,1)"
              "\na=scalar(2)\nf=plot(cs,a*sin(x),-4,4)\ng=plot(cs,1/(x-0.123456),-4,4)")
    requests = [
        {"op": "new", "source": source},
        {"op": "apply", "source": source.replace("scalar(2)", "scalar(3)")},
        {"op": "move", "name": "O", "x": 1, "y": 2, "preview": True},
        {"op": "move", "name": "O", "x": 1, "y": 2},
        {"op": "undo"}, {"op": "redo"},
        {"op": "apply", "source": "a=scalar(2+)"},
        {"op": "apply", "source": "A=(0,0)\u2029B=(1,1)"},
        {"op": "inspect"}, *formats,
        {"op": "dependencies", "names": ["a", "O"]},
        {"op": "copy", "names": ["f", "g"]},
    ]
    for language in ("en", "zh_CN"):
        results = comparison.run(f"numerical/{language}", requests, language,
                                 failures=(6, 7))
        comparison.run(f"clipboard/{language}", [
            {"op": "open", "document": results[8]["document"]},
            {"op": "paste", "payload": results[-1]["payload"], "offset": [1, 2]},
            {"op": "undo"}, {"op": "redo"}, {"op": "inspect"},
        ], language)
        init = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-11-25", "capabilities": {},
                "clientInfo": {"name": "comparison", "version": "1"}}},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            tool(3, "scene.inspect", {}),
        ]
        responses = comparison.run(f"MCP/{language}/handshake", init, language, "--mcp")
        revision = json.loads(responses[-1]["result"]["content"][0]["text"])["revision"]
        batch = {"revision": revision, "preview": False,
                 "edits": [{"op": "apply", "source": source}]}
        comparison.run(f"MCP/{language}/commands", [
            *init, tool(4, "scene.apply", {**batch, "preview": True}),
            tool(5, "scene.apply", batch), tool(6, "scene.inspect", {}),
            tool(7, "render.preview", {}), tool(8, "scene.dependencies", {"name": "O"}),
        ], language, "--mcp")
    print(f"Matched {comparison.count} protocol replies, including "
          f"{comparison.publications} publication responses, across {len(fixtures)} examples.")


if __name__ == "__main__":
    main()
