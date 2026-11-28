#!/usr/bin/env python3
"""Replay R123 in an already-built local editor with fresh Chrome and an empty .op."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import time
from urllib.request import urlopen

from goodies_asset_center_replay import ADD_MATERIAL, DIALOG, TABS, TRIGGER, preview_pixels, until
from goodies_shader_tiles_replay import LocalChrome, click, local_daemon


def replay(browser, url, args, size):
    w, h = size
    motion = "matchMedia('(prefers-reduced-motion: reduce)').matches"
    browser.call("media-motion", args.reduce)
    browser.call("resize", dict(w=w, h=h, dpr=2))
    viewport = browser.js(f"[innerWidth,innerHeight,devicePixelRatio,{motion}]")
    assert viewport == [w, h, 2, args.reduce], viewport

    def ui():
        return browser.js("""Object.fromEntries([...document.querySelectorAll('[data-op-a11y-id]')]
          .map(e => [e.dataset.opA11yId, {
            label:e.ariaLabel, role:e.getAttribute('role'), selected:e.getAttribute('aria-selected'),
            box:e.getAttribute('data-op-bounds')?.split(',').map(Number)
          }]))""")

    def click_id(ident):
        item = until(lambda: ui().get(str(ident)), bool, f"Missing control {ident}", 30)
        l, t, r, b = item["box"]
        click(browser, [(l+r)*.5, (t+b)*.5])

    def doc():
        with urlopen(url + "api/mcp/document", timeout=4) as response:
            return json.load(response)["document"]

    def focus():
        return browser.js("[document.activeElement.tagName, document.activeElement.id]")

    before = doc()
    assert not before["children"], "Expected only the disposable empty document"
    click_id(TRIGGER)
    click_id(TABS[-1])
    items = until(ui, lambda nodes: nodes.get(str(TABS[-1]), {}).get("selected") == "true",
                  "Shaders did not open")
    box = items[str(DIALOG)]["box"]
    assert box == [16, 66, w-16, h-66], box
    report = {"viewport": viewport, "dialog-edges": box, "focus-before": focus()}
    point = [170, 622] if w >= 650 else [166, 586]
    time.sleep(.3)
    browser.call("move", point)
    time.sleep(.2)
    browser.snapshot("gallery")
    browser.js("""document.addEventListener('pointerdown', e=> {
        window.r123PointerDown = [e.isTrusted,e.clientX,e.clientY]
    },{capture:true,once:true})""")
    click(browser, point)
    report["pointer"] = browser.js("r123PointerDown")
    assert report["pointer"] == [True, *point]
    if args.baseline:
        assert str(ADD_MATERIAL) not in items
        time.sleep(.4)
        assert str(DIALOG) in ui() and doc() == before
        report["result"] = "open, no layers"
        browser.snapshot("after")
        return report

    assert items[str(ADD_MATERIAL)]["label"] == "Use Shader Example · Iridescent Glass"
    until(ui, lambda nodes: str(DIALOG) not in nodes, "Click did not close Goodies")
    [frame] = until(lambda: doc()["children"], bool, "No authored example")
    assert frame["type"] == "frame" and [frame["width"], frame["height"]] == [512, 288], frame
    assert all(math.isfinite(frame[k]) for k in ("x", "y")), frame
    assert frame["fill"][0] == {"type": "shader", "preset": "iridescent_glass"}, frame
    report["selection"] = until(
        lambda: [e["label"] for e in ui().values()
                 if e["role"] == "treeitem" and e["selected"] == "true"],
        lambda rows: rows == [frame["name"]], "Inserted example is not selected",
    )
    report["authored"] = frame
    report["focus-after"] = until(focus, lambda value: value[1] == "op-a11y-mirror",
                                  "Focus did not return to the editor keyboard domain")
    # Test the canvas, not the removed gallery or an entrance animation.
    time.sleep(.4)
    browser.snapshot("after")
    time.sleep(.45)
    browser.snapshot("after-motion")
    roi = (665, 410, 965, 600) if w >= 650 else (260, 260, 335, 460)
    changes = sum(a != b for a, b in zip(
        preview_pixels(browser.out / "after.png", roi),
        preview_pixels(browser.out / "after-motion.png", roi),
    ))
    report["canvas-motion"] = {"region": roi, "changed-rgb-bytes": changes}
    assert changes > 100, "The authored ambient shader did not advance"
    browser.call("key", "Meta+z")
    restored = until(doc, lambda d: not d["children"], "One Undo did not restore the empty canvas")
    assert restored == before, restored
    assert not any(e["role"] == "treeitem" and e["selected"] == "true" for e in ui().values())
    report["undo"] = "empty document and no selection"
    browser.snapshot("undo")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--baseline", action="store_true", help="Expect no insertion")
    parser.add_argument("--reduce", action="store_true", help="Set reduced motion in Chrome")
    args = parser.parse_args()
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    bundle_sha = hashlib.sha256((args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest()
    report = {"bundle-sha256": bundle_sha, "baseline": args.baseline}
    try:
        for tag, size in [("wide", (1298, 1029)), ("narrow", (562, 720))]:
            case = argparse.Namespace(**vars(args))
            case.out = args.out / tag
            case.out.mkdir(exist_ok=True)
            with local_daemon(case, blank=True) as url:
                browser = LocalChrome(case.out, url)
                try:
                    report[tag] = replay(browser, url, args, size)
                finally:
                    browser.close()
    finally:
        (args.out / "receipts.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
