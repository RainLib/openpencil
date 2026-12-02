#!/usr/bin/env python3
"""Check the live WebKit wire, the cold-reopened editable .op, and scroll restoration."""

import argparse
import json
from pathlib import Path


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def read_wire(path):
    with path.open() as f:
        return json.loads(f.readline()), json.load(f)


def scan_workspace(snapshot):
    nodes = list(walk(snapshot["root"]))
    start, end = [next(n["rect"]["y"] for n in nodes if n.get("text", "").startswith(title))
                  for title in ("Your dev loop", "Bring your own")]
    part = [n for n in nodes if start - 12 <= n["rect"]["y"] < end]
    return {n["text"] for n in part if "text" in n}, [n for n in part if n.get("svgCapture") == "vector"]


def canvas_icons(path, snapshot_icons):
    def positioned(node, x, y):
        x += node.get("x", 0)
        y += node.get("y", 0)
        yield node, x, y
        for child in node.get("children", []):
            yield from positioned(child, x, y)

    design = json.loads(path.read_text())
    actual = [(node, x, y) for board in design["children"]
              for node, x, y in positioned(board, -board.get("x", 0), -board.get("y", 0))
              if node.get("name") in {"svg", "img"} and node.get("children")]
    result = []
    for icon in snapshot_icons:
        rect = icon["rect"]
        mapped = next((node for node, x, y in actual if abs(x - rect["x"]) < 0.1
                       and abs(y - rect["y"]) < 0.1 and node.get("width") == rect["w"]), None)
        if mapped:
            result.append((icon, mapped))
    return design, result


def verify_fixture(path):
    manifest, full = read_wire(path / "host.wire")
    _, picked = read_wire(path / "picked.wire")
    assert len(manifest["assets"]) == 1
    assert {b["weight"] for b in manifest["bindings"].values()} == {400, 430, 700}
    assert "AABB" not in [n.get("text") for n in walk(full["root"])
                         if n.get("styles", {}).get("font-family") in manifest["bindings"]]
    nodes = list(walk(full["root"]))
    texts = {n["text"] for n in nodes if "text" in n}
    assert {"Temporary workspace conversation", "Task row after the reveal", "Address validation passed",
            "Latest persistent screen", "Footer after the workspace"} <= texts, texts
    assert not {"Explicitly hidden child", "Explicitly hidden sibling", "First screen must not reappear",
                "An unstable slot should not cover the next section"} & texts, texts
    assert sum(n.get("svgCapture") == "vector" for n in nodes) == 1
    assert full.get("truncated") is True, "unstable geometry should report a partial import"
    assert "Temporary workspace conversation" not in {n.get("text") for n in walk(picked["root"])}
    before, after = json.loads((path / "mount-state.json").read_text())
    for field in ("x", "y", "slots", "htmlStyle", "bodyStyle"):
        assert before[field] == after[field], field
    assert before["y"] > 0 and after["slots"] == [0, 0]
    assert before["stats"]["mounts"] == 0 < after["stats"]["mounts"]
    assert after["stats"]["mounts"] == after["stats"]["unmounts"]
    if after["hidden"]:
        assert after["stats"]["transitionEnds"] == 0, "sampling must not finish the page animation"
    return {"scrollRestored": True, "pickedScopeIndependent": True, "fixtureFontWeights": [400, 430, 700]}


def verify_site(baseline, final, lane):
    _, before = read_wire(baseline / f"final-{lane}/host.wire")
    _, after = read_wire(final / f"final-{lane}/host.wire")
    old_text, old_icons = scan_workspace(before)
    new_text, new_icons = scan_workspace(after)
    message = "Address validation is tightened and 27 tests pass."
    assert message not in old_text and message in new_text
    assert {"Projects", "checkout-flow-v2", "acme-web", "Tighten address validation"} <= new_text
    _, old_saved = canvas_icons(baseline / f"final-{lane}/orca-imported.op", old_icons)
    design, new_saved = canvas_icons(final / f"final-{lane}/orca-imported.op", new_icons)
    assert len(new_saved) > len(old_saved)
    # The unmodified wire used to mark these as vectors, even though the
    # converter discarded the layer. Check the saved compound paths, too.
    for prefix in ('d="M4.709 15.955', 'd="M9.205 8.658'):
        assert any(prefix in icon["svgMarkup"] and any(layer.get("type") == "path" for layer in walk(saved))
                   for icon, saved in new_saved), prefix
    fonts = design.get("browserFontAssets", {}).get("assets", {})
    assert len(fonts) >= 2
    nodes = [n for root in design.get("children", []) for n in walk(root)]
    assert any(n.get("type") == "text" and n.get("content") == message for n in nodes)
    assert any(n.get("type") == "path" for n in nodes)
    return {"workspaceVectorIconsBefore": len(old_saved), "workspaceVectorIconsAfter": len(new_saved),
            "embeddedFontFiles": len(fonts), "windowTextEditable": True}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("baseline", type=Path)
    p.add_argument("final", type=Path)
    args = p.parse_args()
    report = {"fixture": verify_fixture(args.final / "fixture")}
    for lane in ("desktop", "mobile"):
        report[lane] = verify_site(args.baseline, args.final, lane)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
