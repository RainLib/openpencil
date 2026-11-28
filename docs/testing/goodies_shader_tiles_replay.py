#!/usr/bin/env python3
"""R91 probe for hit targets and motion, using disposable Chrome and editable rectangles."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import time
from urllib.request import urlopen

from goodies_asset_center_replay import (
    ADD_MATERIAL, CATEGORIES, DIALOG, ROOT, TABS, TRIGGER, fills, preview_pixels, until,
)
from layer_copy_png_reference import Scratch


MOTION = "matchMedia('(prefers-reduced-motion: reduce)').matches"
PRIMARY = [375, 345]
SECONDARY = [170, 622]
BACKDROP = [1150, 105]
MAIN_REGION = (240, 280, 430, 465)
SECONDARY_REGION = (135, 625, 236, 695)


class LocalChrome(Scratch):
    def __init__(self, out, url):
        self.out = out
        self.browser = subprocess.Popen(
            ["node", ROOT / "tools/replay-editor-menu-browser.mjs", url],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1,
        )
        assert json.loads(self.browser.stdout.readline()) == {"result": True}


@contextmanager
def local_daemon(args, *, blank=False, saved_document=None):
    copy = args.out / "editable.op"
    if saved_document is not None:
        assert not blank
        shutil.copyfile(saved_document, copy)
    elif blank:
        copy.write_text('{"version":"1.0","children":[]}\n')
    else:
        shutil.copyfile(ROOT / "docs/testing/fixtures/goodies-shader-shape.op", copy)
    with (args.out / "daemon.log").open("wb") as log:
        daemon = subprocess.Popen(
            [args.daemon.resolve(), "--serve-web", "--managed", "--port", "0", "--host", "127.0.0.1",
             "--file", copy, "--config-root", args.out / "config"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log,
            env={**os.environ, "OPENPENCIL_WEB_BUNDLE_DIR": str(args.bundle.resolve()),
                 "OPENPENCIL_CANVASKIT_DIR": str(ROOT / "crates/op-host-web/assets/canvaskit")},
        )
        try:
            assert select.select([daemon.stdout], [], [], 20)[0], "No daemon handshake"
            port = json.loads(daemon.stdout.readline())["port"]
            assert port not in range(4310, 4316), "Never drive the shared previews"
            yield f"http://127.0.0.1:{port}/"
        finally:
            daemon.stdin.close()
            try:
                daemon.wait(timeout=5)
            except subprocess.TimeoutExpired:
                daemon.terminate()
                daemon.wait(timeout=5)


def click(browser, point):
    browser.call("move", point)
    browser.call("down")
    browser.call("up")


def viewport(browser, reduced):
    browser.call("media-motion", reduced)
    value = browser.js(
        f"[innerWidth,innerHeight,devicePixelRatio,matchMedia('(prefers-color-scheme: dark)').matches,{MOTION}]"
    )
    assert value == [1298, 1029, 2, True, reduced], value
    return value


def pair(browser, tag):
    browser.snapshot(tag + "-a")
    time.sleep(0.34)
    browser.snapshot(tag + "-b")
    return [
        sum(a != b for a, b in zip(
            preview_pixels(browser.out / (tag + "-a.png"), roi),
            preview_pixels(browser.out / (tag + "-b.png"), roi),
        )) for roi in (MAIN_REGION, SECONDARY_REGION)
    ]


def local(browser, url, args, report):
    def controls():
        return browser.js("""Object.fromEntries([...document.querySelectorAll('[data-op-a11y-id]')].map(e=>[
          e.getAttribute('data-op-a11y-id'), {label:e.ariaLabel, role:e.getAttribute('role'),
          selected:e.getAttribute('aria-selected'), pressed:e.getAttribute('aria-pressed'),
          bounds:e.getAttribute('data-op-bounds')?.split(',').map(Number)}]))""")

    def target(state):
        return next((i for i, e in state.items()
                     if e["role"] == "treeitem" and e["label"] == "Goodies shader target"), None)

    def click_id(ident):
        entry = until(lambda: controls().get(str(ident)), bool, f"control {ident} missing")
        x0, y0, x1, y1 = entry["bounds"]
        click(browser, [(x0+x1)*.5, (y0+y1)*.5])

    def open_shaders():
        click_id(TRIGGER)
        dlg = until(controls, lambda ui: str(DIALOG) in ui, "Goodies did not open")
        assert dlg[str(DIALOG)]["role"] == "dialog"
        click_id(TABS[-1])
        click_id(CATEGORIES[1])
        until(controls, lambda ui: ui[str(TABS[-1])]["selected"] == "true"
              and ui.get(str(CATEGORIES[1]), {}).get("pressed") == "true", "Materials not selected")

    def doc():
        with urlopen(url + "api/mcp/document", timeout=4) as response:
            return json.load(response)["document"]

    def wait_closed():
        until(controls, lambda ui: str(DIALOG) not in ui, "Goodies did not close")

    def wait_fills(label, predicate):
        result = until(lambda: fills(doc()), predicate, label)
        report[label] = result
        return result

    def applied(label):
        wait_closed()
        result = wait_fills(label, lambda fs: len(fs) == 3)
        shader, *old = result
        assert shader == {"type": "shader", "preset": "iridescent_glass"}, shader
        assert old == original
        assert doc()["children"][0]["id"] == "goodies-shape" and len(doc()["children"]) == 1
        assert any(e["label"] == "Goodies shader target" and e["selected"] == "true"
                   for e in controls().values())
        browser.snapshot(label)
        return result

    report["viewport"] = viewport(browser, args.reduce)
    row = until(lambda: target(controls()), bool, "The scratch fixture did not load", 30)
    original = wait_fills("original", lambda fs: len(fs) == 2)
    open_shaders()
    if args.baseline:
        assert str(ADD_MATERIAL) not in controls()
        click(browser, SECONDARY)
        time.sleep(.2)
        report["no-eligible-target"] = str(DIALOG) in controls() and fills(doc()) == original
        assert report["no-eligible-target"]
        browser.call("key", "Escape")
        wait_closed()
    else:
        assert controls()[str(ADD_MATERIAL)]["label"] == "Use Shader Example · Iridescent Glass"
        click(browser, SECONDARY)
        wait_closed()
        roots = until(lambda: doc()["children"], lambda nodes: len(nodes) == 2, "No example frame")
        assert roots[0]["id"] == "goodies-shape" and roots[0]["fill"] == original
        example = roots[1]
        assert example["type"] == "frame" and [example["width"], example["height"]] == [512, 288]
        assert example["fill"][0] == {"type": "shader", "preset": "iridescent_glass"}
        assert any(e["label"] == example["name"] and e["selected"] == "true"
                   for e in controls().values())
        report["no-selection-example"] = example
        browser.call("key", "Meta+z")
        until(lambda: doc()["children"], lambda nodes: nodes == roots[:1], "Undo did not remove the example")

    click_id(row)
    until(controls, lambda ui: ui.get(row, {}).get("selected") == "true", "Cannot select scratch shape")
    open_shaders()
    items = [e for e in controls().values() if e["label"] == "Add Shader Fill · Iridescent Glass"]
    assert len(items) == 1 and items[0]["role"] == "button", items
    report["semantic-add"] = items[0]
    for tag, point in [("idle", BACKDROP), ("primary-hover", PRIMARY), ("secondary-hover", SECONDARY),
                       ("leave", BACKDROP)]:
        browser.call("move", point)
        time.sleep(.25)
        report[tag] = pair(browser, tag)
    moving = 0 if args.reduce else 100
    assert report["idle"] == report["leave"] == [0, 0]
    assert (report["primary-hover"][0] > moving if moving else report["primary-hover"][0] == 0)
    assert report["primary-hover"][1] == 0
    main, detail = report["secondary-hover"]
    if args.reduce:
        assert [main, detail] == [0, 0]
    elif args.baseline:
        assert main > moving and detail == 0
    else:
        assert main == 0 and detail > moving
    assert fills(doc()) == original, "Hover must not author a fill"

    click(browser, SECONDARY)
    if args.baseline:
        time.sleep(.24)
        assert str(DIALOG) in controls() and fills(doc()) == original
        report["secondary-direct"] = "no-op"
        browser.snapshot("secondary-click-no-op")
        click(browser, PRIMARY)
        time.sleep(.24)
        assert str(DIALOG) in controls() and fills(doc()) == original
        report["primary-direct"] = "no-op"
        click_id(ADD_MATERIAL)
    else:
        report["secondary-direct"] = "applied"
    after_apply = applied("applied")
    # Independent Inspector edit, not a serialized gallery-only sample.
    click(browser, [1170, 675])
    until(lambda: browser.js("document.activeElement.id === 'op-ime-input'"), bool,
          "The Shader parameter did not receive text input focus")
    browser.call("key", "Meta+a")
    browser.call("type", "0.5, 0.5, 0.25, 1")
    browser.call("key", "Enter")
    wait_fills("parameter", lambda fs: fs[0].get("uniforms", {}).get("sphere") == [0.5, 0.5, 0.25, 1])
    browser.snapshot("editable-parameter")
    browser.call("key", "Meta+z")
    wait_fills("undo-parameter", lambda fs: fs == after_apply)
    browser.call("key", "Meta+z")
    wait_fills("undo-apply", lambda fs: fs == original)

    if not args.baseline:
        open_shaders()
        click(browser, PRIMARY)
        report["primary-direct"] = "applied"
        applied("applied-primary")
        browser.call("key", "Meta+z")
        wait_fills("undo-primary", lambda fs: fs == original)

    open_shaders()
    for _ in range(11):
        if browser.js("document.activeElement.getAttribute('data-op-a11y-id')") == str(ADD_MATERIAL):
            break
        browser.call("key", "Tab")
        time.sleep(.08)
    else:
        raise AssertionError("Tab never focused the single accessible Apply action")
    browser.call("key", "Enter")
    applied("applied-keyboard")
    browser.call("key", "Meta+z")
    wait_fills("undo-keyboard", lambda fs: fs == original)


def pen(browser, args, report):
    report["viewport"] = viewport(browser, args.reduce)
    until(lambda: browser.find("button", "Sign In"), bool, "Public anonymous Pen did not open", 30)
    until(lambda: browser.js("[...document.querySelectorAll('canvas')].some(c=>c.width>500)"),
          bool, "No editable canvas")
    report["initially-unsynced"] = browser.js("document.body.innerText.includes('Not synced')")

    def presses(name):
        click(browser, browser.point("button,[role=tab]", name))

    def layers():
        return browser.js("[...document.querySelectorAll('[role=treeitem]')].map(e=>[e.ariaLabel,e.ariaSelected])")

    if not browser.find("button", "Layers"):
        presses("Sidebar")
    presses("Layers")
    presses("Rectangle")
    browser.call("move", [505, 230])
    browser.call("down")
    browser.call("move", [763, 469])
    browser.call("up")
    until(layers, lambda rows: rows == [["Rectangle", "true"]], "Scratch shape not selected")
    browser.snapshot("pen-before")
    presses("Goodies")
    presses("Shaders")
    browser.call("move", BACKDROP)
    picker = "Use shader example: ASCII Echo — " + ("Real usage scene" if args.reduce else "Shader only")
    selector = f"button[aria-label={json.dumps(picker, ensure_ascii=False)}]"
    button = f"document.querySelector({json.dumps(selector)})"
    until(lambda: browser.js(f"!!{button}"), bool, "Public shader tile unavailable")

    def media():
        return browser.js("""[...document.querySelectorAll('[role=dialog] video')].filter(e=>{
          const b=e.getBoundingClientRect();return b.top>122&&b.top<935&&b.width>1;
        }).slice(0,10).map(e=>[e.readyState,e.currentTime,e.paused])""")

    if not args.reduce:
        # Public media can take a while on a new profile. Record rather than
        # asserting availability if the poster is served but the clip is not.
        try:
            until(media, lambda ms: any(ready >= 2 and t > .1 and not paused for ready, t, paused in ms),
                  "No public clip started", 16)
        except AssertionError:
            pass
    report["idle-media-a"] = media()
    browser.snapshot("pen-idle-a")
    time.sleep(.48)
    report["idle-media-b"] = media()
    browser.snapshot("pen-idle-b")
    if args.reduce:
        assert report["idle-media-a"] == report["idle-media-b"] == []

    point = browser.js(f"(() => {{const r={button}.getBoundingClientRect();return [r.x+r.width*.55,r.y+r.height*.17]}})()")
    browser.call("move", point)
    time.sleep(.22)
    hit = browser.js(f"document.elementFromPoint(...{json.dumps(point)}).closest('button')?.ariaLabel")
    assert hit == picker, hit
    report["pointer-target"] = [point, hit]
    browser.snapshot("pen-hover")
    click(browser, point)
    until(lambda: browser.js("!document.querySelector('[role=dialog]')"), bool, "Tile did not apply")
    report["apply"] = until(lambda: browser.js("""[...document.querySelectorAll('[data-sonner-toast] [data-title]')]
        .map(e=>e.textContent).find(t=>t.startsWith('Applied ASCII Echo'))"""), bool, "No apply acknowledgement")
    assert layers() == [["Rectangle", "true"]]
    time.sleep(.6)
    browser.snapshot("pen-applied")

    # Shader-name badge above the selected rectangle drawn at x=505..763, y=230..469.
    click(browser, [719, 214])
    rows = "document.querySelector('input[aria-label=Rows]')"
    report["rows-before"] = until(lambda: browser.js(rows + "?.value"), bool, "Editable Rows did not appear")
    field = browser.js(f"(() => {{const r={rows}.getBoundingClientRect();return [r.right-5,r.y+r.height/2]}})()")
    click(browser, field)
    assert browser.js("document.activeElement.getAttribute('aria-label')") == "Rows"
    browser.call("key", "Meta+a")
    browser.call("type", "16")
    browser.call("key", "Enter")
    report["rows-after"] = until(lambda: browser.js(rows + "?.value"), lambda x: x == "16", "Rows did not commit")
    browser.snapshot("pen-parameter")
    browser.call("key", "Meta+z")
    report["rows-undo"] = until(lambda: browser.js(rows + "?.value"), lambda x: x == report["rows-before"],
                               "Undo did not restore Rows")
    browser.call("key", "Escape")
    browser.call("key", "Meta+z")
    report["fill-undo"] = until(lambda: browser.js("!document.body.innerText.includes('ascii-echo.glsl')"), bool,
                               "Undo did not remove the added layer fill")
    assert layers() == [["Rectangle", "true"]]
    browser.snapshot("pen-undo")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--daemon", type=Path)
    parser.add_argument("--bundle", type=Path)
    parser.add_argument("--pen", action="store_true")
    parser.add_argument("--reduce", action="store_true")
    parser.add_argument("--baseline", action="store_true", help="Expect the old chip-only local interaction")
    args = parser.parse_args()
    if not args.pen and not (args.daemon and args.bundle):
        parser.error("Local replay needs an already-built --daemon and --bundle")
    if args.pen and args.baseline:
        parser.error("--baseline only affects OpenPencil")
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    report = {}
    try:
        if args.pen:
            browser = Scratch(args.out, 2)
            try:
                pen(browser, args, report)
            finally:
                browser.close()
        else:
            with local_daemon(args) as url:
                browser = LocalChrome(args.out, url)
                try:
                    local(browser, url, args, report)
                finally:
                    browser.close()
    finally:
        (args.out / "receipts.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
