#!/usr/bin/env python3
"""Recompute the R29 rule from the captured public face and actual paint."""
import json
import sys
from pathlib import Path

root = Path(sys.argv[1]) if len(sys.argv) == 2 else Path("docs/testing/editor-auto-leading-r29")


def load(name):
    return [json.loads(line) for line in (root / name).read_text().splitlines()]


def cases(name):
    return {
        v.get("spec", v)["id"]: v
        for v in load(name)
        if v["stage"] == "case"
    }


def metrics(size):
    # Integer half-up rounding of the published TTF's hhea metrics.
    return (size * 1984 + 1024) // 2048, (size * 2478 + 1024) // 2048


reference = cases("pen/warm/pen-leading.ndjson")
extra = cases("pen/warm-extra/pen-leading.ndjson")
for r in [*reference.values(), *extra.values()]:
    _, pitch = metrics(r["size"])
    if r["explicit"]:
        pitch = r["size"] * 1.5
    assert r["observed"]["height"] == r["count"] * pitch, r["id"]
    assert len(r["pixels"]["bands"]) == r["count"], r["id"]

guides = []
for g in load("pen/guides.ndjson"):
    if "auto" not in g["id"]:
        continue
    baseline, pitch = metrics(g["size"])
    guides.append(g["id"])
    assert [band[0]["offset"] for band in g["stripes"]] == [
        baseline + i * pitch for i in range(len(g["stripes"]))
    ], g["id"]
assert len(guides) == 14, guides

face = next(r["sha256"] for r in load("pen/warm/pen-leading.ndjson")
            if r["stage"] == "public-font-response" and r["mimeType"] == "font/ttf")
for stamp in ("before", "after"):
    assert all(v["fontRegistry"]["inter"] == face
               for v in load(f"{stamp}/canvas/receipts.ndjson") if v["stage"] == "environment")

web_before = cases("before/canvas/receipts.ndjson")
web_after = cases("after/canvas/receipts.ndjson")
skia_before = cases("before/skia/receipts.ndjson")
skia_after = cases("after/skia/receipts.ndjson")
assert web_before.keys() == web_after.keys() == skia_before.keys() == skia_after.keys()
for case_id, r in reference.items():
    web = web_after[case_id]
    skia = skia_after[case_id]
    assert r["observed"]["height"] == web["layoutHeight"] == skia["layoutHeight"], case_id
    assert web["initial"] == web["undo"] and skia["initial"] == skia["undo"], case_id
    assert [chunk["key"] for chunk in web["rasters"]] == ["bundled:inter"] * r["count"], case_id
    if r["explicit"]:
        assert web["lines"] == web_before[case_id]["lines"], case_id
        assert skia["paintRows"] == skia_before[case_id]["paintRows"], case_id
    else:
        baseline, pitch = metrics(r["size"])
        assert [p["y"] - web["y"] for p in web["lines"]] == [
            baseline + i * pitch for i in range(r["count"])
        ], case_id
        assert skia["autoLineBox"] == [baseline, pitch], case_id

cold = cases("pen/cold/pen-leading.ndjson")
assert cold["16-r25-72-auto"]["observed"]["height"] == 44
assert reference["16-r25-72-auto"]["observed"]["height"] == 38
for trace in (web_before, web_after, skia_before, skia_after):
    assert trace["16-r25-92-roboto"]["layoutHeight"] == 19
assert len(web_after["16-r25-92-roboto"]["lines"]) == 1
print(f"PASS: {len(reference)} loaded Pen cases, {len(extra)} extended cases, "
      f"{len(guides)} guide samples, both product hosts and R25 W=92")
