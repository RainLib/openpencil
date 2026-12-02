#!/usr/bin/env python3
"""R128 selected-layer Goodies replay in a disposable, already-built CanvasKit editor."""

import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import time
from urllib.request import urlopen

from goodies_asset_center_replay import ADD_MATERIAL, DIALOG, ROOT, TABS, TRIGGER, until
from goodies_shader_tiles_replay import SECONDARY, LocalChrome, click, local_daemon


FIXTURE = ROOT / "docs/testing/fixtures/goodies-shader-selection.op"
SHADER = {"type": "shader", "preset": "iridescent_glass"}
CASES = {
    "multi": (("Visible A", "Visible B"), ("visible-a", "visible-b")),
    "hidden": (("Hidden Rectangle",), ("hidden-rect",)),
    "mixed-visible-hidden": (("Visible B", "Hidden Rectangle"), ("visible-b", "hidden-rect")),
    "mixed-group": (("Visible A", "Skipped Group"), ("visible-a",)),
    "group-only": (("Skipped Group",), ()),
    "locked": (("Locked Rectangle",), ()),
    "mixed-locked": (("Locked Rectangle", "Visible A"), ()),
    "mixed-text": (("Visible A", "Unsupported Text"), ("visible-a", "unsupported-text")),
}


def replay(browser, url, args, report):
    def ui():
        return browser.js("""Object.fromEntries([...document.querySelectorAll('[data-op-a11y-id]')]
          .map(e => [e.dataset.opA11yId, {
            label:e.ariaLabel, role:e.getAttribute('role'), selected:e.getAttribute('aria-selected'),
            box:e.getAttribute('data-op-bounds')?.split(',').map(Number)
          }]))""")

    def doc():
        with urlopen(url + "api/mcp/document", timeout=4) as response:
            return json.load(response)["document"]

    def point(item):
        l, t, r, b = item["box"]
        return [(l + r) / 2, (t + b) / 2]

    def click_id(ident):
        item = until(lambda: ui().get(str(ident)), bool, f"Missing control {ident}")
        click(browser, point(item))

    def selected():
        return sorted(e["label"] for e in ui().values()
                      if e["role"] == "treeitem" and e["selected"] == "true")

    def layer(label):
        return next((e for e in ui().values() if e["role"] == "treeitem" and e["label"] == label), None)

    def capture(tag, case):
        browser.snapshot(tag)
        path = browser.out / (tag + ".png")
        case["screenshots"][path.name] = hashlib.sha256(path.read_bytes()).hexdigest()

    browser.call("media-motion", args.reduce)
    report["viewport"] = browser.js("[innerWidth,innerHeight,devicePixelRatio]")
    assert report["viewport"] == [1298, 1029, 2]
    until(lambda: layer("Visible A"), bool, "Scratch fixture layers never became visible", 30)
    initial = doc()
    assert {n["id"] for n in initial["children"]} == {
        n["id"] for n in json.loads(FIXTURE.read_text())["children"]
    }, initial
    for key in args.case or CASES:
        rows, targets = CASES[key]
        desired_rows = sorted(rows)
        for i, name in enumerate(rows):
            p = point(layer(name))
            browser.call("move", p)
            # Cmd-click toggles even a non-adjacent row and doesn't select its siblings.
            browser.call("down", 4 if i else 0)
            browser.call("up", 4 if i else 0)
        until(selected, lambda s: s == desired_rows, f"{key} selection not established")
        case = {"selection-before": selected(), "screenshots": {}}
        report[key] = case
        capture(f"{key}-before", case)
        before = doc()
        assert before == initial, "Selecting rows unexpectedly changed authored data"
        click_id(TRIGGER)
        click_id(TABS[-1])
        items = until(ui, lambda nodes: nodes.get(str(TABS[-1]), {}).get("selected") == "true",
                      "Shaders did not open")
        expect_write = bool(targets) and not args.before_r128 and not (
            key == "mixed-text" and args.before_text_fills
        )
        add = items.get(str(ADD_MATERIAL))
        case["gallery-action"] = add["label"] if add else None
        assert case["gallery-action"] == ("Add Shader Fill · Iridescent Glass" if expect_write else None)
        browser.js("""document.addEventListener('pointerdown', e=>{
          window.r128PointerDown=[e.isTrusted,e.clientX,e.clientY]
        },{capture:true,once:true})""")
        click(browser, SECONDARY)
        case["pointer"] = browser.js("r128PointerDown")
        assert case["pointer"] == [True, *SECONDARY]
        if not expect_write:
            time.sleep(.35)
            assert str(DIALOG) in ui() and doc() == before, key
            capture(f"{key}-blocked", case)
            browser.call("key", "Escape")
            until(ui, lambda nodes: str(DIALOG) not in nodes, "Escape did not close Goodies")
            assert selected() == desired_rows
            case["result"] = "blocked, same layers and selection"
            continue

        expected = deepcopy(before)
        for node in expected["children"]:
            if node["id"] in targets:
                node["fill"] = [SHADER, *node["fill"]]
        until(ui, lambda nodes: str(DIALOG) not in nodes, "Successful apply did not return to the editor")
        after = until(doc, lambda d: d == expected, f"{key} did not write only its target fills")
        assert selected() == desired_rows
        case["selection-after"] = selected()
        case["new-fills"] = {node["id"]: node["fill"] for node in after["children"]
                             if node["id"] in targets}
        capture(f"{key}-applied", case)
        browser.call("key", "Meta+z")
        until(doc, lambda d: d == before, f"{key}: one Undo did not restore all the original fills")
        assert selected() == desired_rows
        case["undo"] = "original document and same selection"
        capture(f"{key}-undo", case)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--daemon", type=Path, required=True)
    ap.add_argument("--bundle", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--case", action="append", choices=CASES, help="Run only the given case, repeatable")
    ap.add_argument("--reduce", action="store_true")
    ap.add_argument("--before-r128", action="store_true", help="Expect R123 to block all these selections")
    ap.add_argument("--before-text-fills", action="store_true", help="Expect only the pre-R142 text guard")
    args = ap.parse_args()
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    report = {
        "bundle-sha256": hashlib.sha256((args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest(),
        "before-r128": args.before_r128,
        "before-text-fills": args.before_text_fills,
    }
    try:
        with local_daemon(args, source=FIXTURE) as url:
            browser = LocalChrome(args.out, url)
            try:
                replay(browser, url, args, report)
            finally:
                browser.close()
    finally:
        (args.out / "receipts.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
