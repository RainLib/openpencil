#!/usr/bin/env python3
"""Sample the real Chrome canvas after moving unchanged preset text out of Wasm."""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path

module = importlib.util.spec_from_file_location(
    "variant_canvas_replay", Path(__file__).with_name("web-replay.py"))
helper = importlib.util.module_from_spec(module)
module.loader.exec_module(helper)

PRESETS = [
    ("candlesticks_3d", {
        "bars": [100,110,90,105,105,115,100,112],
        "pathSmoothness": 1,
        "viewPath": [0,0,12,1,500,900,2,1,9,2,450,800],
        "cameraPath": [0,.2,.1,1000,1,2,.4,.3,1200,1.5],
    }),
    ("spark_burst", {"burst": [0,2,65,10]}),
    ("iridescent_glass", {}),
]


def check(args):
    replay = helper.VariantCanvasReplay(args)
    try:
        seed = {"version": "1.0.0", "name": "Sampled motion presets", "children": []}
        coords = {}
        for col, (preset, params) in enumerate(PRESETS):
            coords[preset] = []
            for row, seconds in enumerate((.1, .9)):
                x, y = 80 + 190 * col, 200 + 190 * row
                seed["children"].append({
                    "type": "rectangle", "name": preset, "id": f"{preset}-{row}",
                    "x": x, "y": y, "width": 128, "height": 128,
                    "fill": [{"type": "shader", "preset": preset,
                              "uniforms": dict(params, sampleTime=seconds)}],
                })
                coords[preset].append((386+x+4, 52+y+4, 386+x+124, 52+y+124))
        file = replay.output / "motion-samples.op"
        file.write_text(json.dumps(seed))
        replay.launch("motion-presets", file)
        replay.switch_and_probe()
        helper.cards.until(lambda: replay.named("candlesticks_3d", True), bool,
                           "the real motion document is mounted after reload")
        assert replay.js("performance.getEntriesByType('resource').some("
                         "e=>e.name.endsWith('/assets/editor-text-assets.js'))")
        replay.js("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))")
        shot = replay.shot("sampled-runtime-presets", helper.cards.WIDE)
        results = {}
        for preset, boxes in coords.items():
            frames = [helper.sample(shot, area) for area in boxes]
            colors = [len(set(pixels)) for pixels in frames]
            changed = sum(max(abs(a[i]-b[i]) for i in range(3)) > 12
                          for a, b in zip(*frames))
            assert min(colors) > 16 and changed > 100, (preset, colors, changed)
            results[preset] = dict(uniqueRgb=colors, pixelsChangedByMoreThan12=changed, samples=boxes)
        wasm = args.bundle / "op_host_web_bg.wasm"
        receipt = dict(editorSha256=hashlib.sha256(wasm.read_bytes()).hexdigest(),
                       view=helper.cards.WIDE, sampledSeconds=[.1,.9], presets=results)
        (replay.output / "motion.json").write_text(json.dumps(receipt, indent=2) + "\n")
    finally:
        replay.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("daemon", "bundle", "out"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.set_defaults(headless=True)
    check(parser.parse_args())
