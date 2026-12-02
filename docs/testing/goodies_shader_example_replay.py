#!/usr/bin/env python3
"""Replay shader example placement in an already-built local editor and empty .op."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
import time
from urllib.request import urlopen

from goodies_asset_center_replay import (
    ADD_MATERIAL, DIALOG, FILE_SAVE, FILE_TRIGGER, TABS, TRIGGER, preview_pixels, until,
)
from goodies_shader_tiles_replay import LocalChrome, click, local_daemon


CANVAS, TOOLS, INSPECTOR, DISCLOSURE = "4000", "3000", "2000", "2010"


def setup_viewport(browser, size, reduced):
    w, h = size
    motion = "matchMedia('(prefers-reduced-motion: reduce)').matches"
    browser.call("media-motion", reduced)
    browser.call("resize", dict(w=w, h=h, dpr=2))
    viewport = browser.js(f"[innerWidth,innerHeight,devicePixelRatio,{motion}]")
    assert viewport == [w, h, 2, reduced], viewport
    return viewport


def controls(browser):
    return browser.js("""Object.fromEntries([...document.querySelectorAll('[data-op-a11y-id]')]
      .map(e => [e.dataset.opA11yId, {
        label:e.ariaLabel, role:e.getAttribute('role'), selected:e.getAttribute('aria-selected'),
        box:e.getAttribute('data-op-bounds')?.split(',').map(Number)
      }]))""")


def document(url):
    with urlopen(url + "api/mcp/document", timeout=4) as response:
        return json.load(response)["document"]


def replay(browser, url, args, size):
    w, h = size
    viewport = setup_viewport(browser, size, args.reduce)

    def ui():
        return controls(browser)

    def click_id(ident):
        item = until(lambda: ui().get(str(ident)), bool, f"Missing control {ident}", 30)
        l, t, r, b = item["box"]
        click(browser, [(l+r)*.5, (t+b)*.5])

    def doc():
        return document(url)

    def focus():
        return browser.js("[document.activeElement.tagName, document.activeElement.id]")

    def chrome(nodes):
        return {label: nodes[ident]["box"] if ident in nodes else None for label, ident in [
            ("canvas", CANVAS), ("tools", TOOLS), ("inspector", INSPECTOR), ("disclosure", DISCLOSURE)
        ]}

    def stage_center(placement):
        l, _, r, _ = placement["canvas"]
        tools = placement["tools"]
        return [(tools[2] + 8 + r) / 2 if tools else (l + r) / 2, h / 2]

    before = doc()
    assert not before["children"], "Expected only the disposable empty document"
    ready = until(ui, lambda nodes: CANVAS in nodes and str(TRIGGER) in nodes, "Editor did not mount")
    before_chrome = chrome(ready)
    click_id(TRIGGER)
    click_id(TABS[-1])
    items = until(ui, lambda nodes: nodes.get(str(TABS[-1]), {}).get("selected") == "true",
                  "Shaders did not open")
    box = items[str(DIALOG)]["box"]
    assert box == [16, 66, w-16, h-66], box
    report = {"viewport": viewport, "dialog-edges": box, "focus-before": focus(),
              "before-chrome": before_chrome}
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
    after_chrome = chrome(ui())
    report["after-chrome"] = after_chrome
    # The blank fixture's initial 100% camera is anchored to the working
    # band's origin when opened. Never use the post-selection rail as pan.
    l, t, _, _ = before_chrome["canvas"]
    projected = [frame["x"] + 256 + l, frame["y"] + 144 + t]
    preselection = stage_center(before_chrome)
    expected = stage_center(after_chrome) if args.r123 and w < 650 else preselection
    report["canvas-center"] = {"preselection": preselection, "projected-frame": projected}
    assert all(math.isclose(a, b, abs_tol=.05) for a, b in zip(projected, expected)), report
    browser.snapshot("after")

    # With the old full narrow Inspector the preselection centre is under
    # chrome. Expose its paint in this scratch window using the existing
    # disclosure, leaving the authored position alone and restoring the
    # prior disclosure state. A common responsive fix can leave it closed.
    had_narrow_inspector = w < 650 and after_chrome["inspector"] is not None
    if args.expect_responsive_inspector:
        assert not had_narrow_inspector, "The full Inspector opened in the narrow workspace"
    if had_narrow_inspector and not args.r123:
        click_id(DISCLOSURE)
        collapsed = until(ui, lambda nodes: INSPECTOR not in nodes, "Inspector did not collapse")
        report["narrow-inspector-manual-collapse"] = chrome(collapsed)
        assert doc()["children"] == [frame]
        browser.snapshot("manual-collapse")
    time.sleep(.4)
    browser.snapshot("motion-a")
    time.sleep(.45)
    browser.snapshot("motion-b")
    roi = (665, 410, 965, 600) if w >= 650 else (
        (260, 260, 335, 460) if args.r123 else (430, 260, 539, 460))
    changes = sum(a != b for a, b in zip(
        preview_pixels(browser.out / "motion-a.png", roi),
        preview_pixels(browser.out / "motion-b.png", roi),
    ))
    report["canvas-motion"] = {"region": roi, "changed-rgb-bytes": changes}
    assert changes > 100, "The authored ambient shader did not advance"

    if had_narrow_inspector:
        if args.r123:
            click_id(DISCLOSURE)
            collapsed = until(ui, lambda nodes: INSPECTOR not in nodes, "Inspector did not collapse")
            report["narrow-inspector-manual-collapse"] = chrome(collapsed)
            assert doc()["children"] == [frame]
            browser.snapshot("manual-collapse")
        click_id(DISCLOSURE)
        until(ui, lambda nodes: INSPECTOR in nodes, "Inspector state was not restored")
        assert doc()["children"] == [frame]

    # Follow File > Save, not a test-only write, then freeze the exact bytes
    # for startup in another daemon and another browser profile.
    browser.call("watch-local-save")
    click_id(FILE_TRIGGER)
    click_id(FILE_SAVE)
    statuses = until(lambda: browser.call("local-save-status"), lambda rows: 200 in rows,
                     "The real File action did not save with HTTP 200")
    disk = browser.out / "editable.op"
    saved = browser.out / "saved.op"
    assert json.loads(disk.read_bytes())["children"] == [frame]
    shutil.copyfile(disk, saved)
    report["save"] = {"statuses": statuses, "sha256": hashlib.sha256(saved.read_bytes()).hexdigest()}

    browser.call("key", "Meta+z")
    restored = until(doc, lambda d: not d["children"], "One Undo did not restore the empty canvas")
    assert restored == before, restored
    assert not any(e["role"] == "treeitem" and e["selected"] == "true" for e in ui().values())
    report["undo"] = "empty document and no selection"
    browser.snapshot("undo")
    return report


def cold_reopen(args, size, report):
    saved = args.out / "saved.op"
    args.out = args.out / "cold"
    args.out.mkdir(exist_ok=True)
    with local_daemon(args, source=saved) as url:
        browser = LocalChrome(args.out, url)
        try:
            setup_viewport(browser, size, args.reduce)
            assert document(url)["children"] == [report["authored"]]
            row = until(lambda: next((entry for entry in controls(browser).values()
                                     if entry["role"] == "treeitem"
                                     and entry["label"] == report["authored"]["name"]), None),
                        bool, "The saved frame did not open in the workspace")
            browser.snapshot("reopened")
            report["cold-reopen"] = {"layer": row["label"], "all-authored-fields-match": True}
        finally:
            browser.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    version = parser.add_mutually_exclusive_group()
    version.add_argument("--baseline", action="store_true", help="Expect no insertion")
    version.add_argument("--r123", action="store_true", help="Expect the old R123 narrow recentering")
    parser.add_argument("--reduce", action="store_true", help="Set reduced motion in Chrome")
    parser.add_argument("--expect-responsive-inspector", action="store_true",
                        help="Require the common narrow Inspector fix instead of toggling it for motion")
    args = parser.parse_args()
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    bundle_sha = hashlib.sha256((args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest()
    report = {"bundle-sha256": bundle_sha, "baseline": args.baseline, "r123": args.r123}
    try:
        for tag, size in [("wide", (1298, 1029)), ("narrow", (562, 720))]:
            case = argparse.Namespace(**vars(args))
            case.out = args.out / tag
            case.out.mkdir(exist_ok=True)
            with local_daemon(case, blank=True) as url:
                browser = LocalChrome(case.out, url)
                try:
                    report[tag] = replay(browser, url, case, size)
                finally:
                    browser.close()
            if not args.baseline:
                cold_reopen(case, size, report[tag])
    finally:
        (args.out / "receipts.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
