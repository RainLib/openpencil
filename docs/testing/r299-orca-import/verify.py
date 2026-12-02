#!/usr/bin/env python3
"""Inspect the live native capture and its saved editable page."""

import json
import sys
from pathlib import Path


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def read_capture(path):
    _, data = path.read_text().split("\n", 1)
    snapshot = json.loads(data)
    return snapshot, list(walk(snapshot["root"]))


def has_text(nodes, word):
    return next((n for n in nodes if word in n.get("text", "")), None)


def vectors(nodes, tag=None):
    return [n for n in nodes if n.get("svgCapture") == "vector" and (not tag or n.get("tag") == tag)]


root = Path(sys.argv[1])
_, fixture = read_capture(root / "fixture" / "host.wire")
plain = has_text(fixture, "Scaled plain label")["styles"]
assert [plain[key] for key in ("font-size", "line-height", "letter-spacing")] == ["9px", "12px", "0.3px"]
rich = has_text(fixture, "Scaled rich")
assert [run["styles"]["font-size"] for run in rich["segments"]] == ["9px", "6px"]
assert has_text(fixture, "In-flight reveal label")
assert not has_text(fixture, "Permanently hidden label")
_, picked = read_capture(root / "fixture" / "picked.wire")
assert has_text(picked, "Scaled plain label")["styles"]["font-size"] == "9px"
assert not has_text(picked, "In-flight reveal label")
logos = [n["svgMarkup"] for n in vectors(fixture, "img")]
assert len(logos) == 2
assert any('fill="#ff4d38"' in xml and 'fill="#4fffe0"' in xml for xml in logos)
assert any('fill="#ffffff"' in xml and 'width="32"' in xml for xml in logos)
assert not any("<style" in xml or 'class=' in xml for xml in logos)
assert any(n.get("tag") == "img" and n.get("src", "").startswith("data:image/png") for n in fixture)
assert any('fill="rgba(255,255,255,0.65' in n["svgMarkup"] for n in vectors(fixture, "svg"))

results = {}
for lane in ("desktop", "mobile"):
    _, before = read_capture(root / f"baseline-{lane}" / "host.wire")
    final, after = read_capture(root / f"final-{lane}" / "host.wire")
    assert not has_text(before, "Orchestrate agents")
    assert has_text(after, "Orchestrate agents")
    assert has_text(after, "checkout-flow-v2")
    assert any(n.get("tag") == "footer" for n in after)
    assert len(vectors(after)) > len(vectors(before))
    assert any(n["rect"]["y"] < 70 for n in vectors(after, "img")), "navigation logo is editable"
    document = json.loads((root / f"final-{lane}" / "orca-imported.op").read_text())
    placed = (document.get("children") or document["pages"][0]["children"])[0]
    assert placed["name"] == "orca.dev"
    assert placed["height"] > 10000
    assert any(n.get("content") == "Orchestrate agents" for n in walk(placed))
    results[lane] = {
        "viewport": final["viewport"], "height": placed["height"],
        "capturedNodesBefore": len(before), "capturedNodesAfter": len(after),
        "editableSvgBefore": len(vectors(before)), "editableSvgAfter": len(vectors(after)),
        "sweepReportedIncomplete": final.get("truncated", False),
    }
results["fixture"] = {"scaledFontSize": 9, "scaledLineHeight": 12, "styledSvgCount": 2}
(root / "receipt.json").write_text(json.dumps(results, indent=2) + "\n")
print(json.dumps(results, indent=2))
