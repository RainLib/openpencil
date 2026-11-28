#!/usr/bin/env python3
"""Replay the Goodies dialog against actual local CanvasKit and a disk-backed daemon."""

import argparse
import json
import os
from pathlib import Path
import select
import shutil
import struct
import subprocess
import time
from urllib.request import urlopen
import zlib


ROOT = Path(__file__).resolve().parents[2]
TRIGGER, DIALOG, CLOSE = 42100, 42101, 42104
TABS = [42110, 42111, 42112, 42113, 42114]
CATEGORIES = [42120, 42121, 42122, 42123]
ADD_MATERIAL = 42130
FILE_TRIGGER, FILE_MENU, FILE_SAVE = 43540, 43541, 43564
EXPECTED_BOX = [16, 66, 1266, 897]
WIDE = {"w": 1298, "h": 1029, "dpr": 2, "scale": 1, "dark": True}
NARROW = {"w": 562, "h": 720, "dpr": 2, "scale": 1, "dark": True}


def orca(*args):
    call = subprocess.run(["orca", *args, "--json"], capture_output=True, text=True, timeout=25)
    response = json.loads(call.stdout)
    assert not call.returncode and response.get("ok"), response.get("error", call.stderr)
    return response["result"]


def until(read, predicate, label, seconds=15):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        value = read()
        if predicate(value):
            return value
        time.sleep(0.14)
    raise AssertionError(label)


def fills(document):
    return document["children"][0]["fill"]


def preview_pixels(path, roi=(220, 270, 460, 500)):
    """Decode just the needed RGB/RGBA scanlines of an Orca screenshot."""
    png = path.read_bytes()
    w, _, depth, color, _, _, interlace = struct.unpack_from(">IIBBBBB", png, 16)
    assert depth == 8 and color in {2, 6} and interlace == 0
    bpp = 3 if color == 2 else 4
    compressed = []
    pos = 8
    while pos < len(png):
        size, kind = struct.unpack_from(">I4s", png, pos)
        if kind == b"IDAT":
            compressed.append(png[pos + 8:pos + size + 8])
        pos += size + 12
    data = zlib.decompress(b"".join(compressed))
    stride = w * bpp
    previous = bytearray(stride)
    x0, y0, x1, y1 = roi
    result = bytearray()
    for y in range(y1):
        offset = y * (stride + 1)
        code = data[offset]
        row = bytearray(data[offset + 1:offset + 1 + stride])
        if code:
            for i, value in enumerate(row):
                a = row[i - bpp] if i >= bpp else 0
                b = previous[i]
                c = previous[i - bpp] if i >= bpp else 0
                if code == 1:
                    delta = a
                elif code == 2:
                    delta = b
                elif code == 3:
                    delta = (a + b) // 2
                else:
                    assert code == 4
                    pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                    delta = a if pa <= pb and pa <= pc else b if pb <= pc else c
                row[i] = (value + delta) & 255
        if y >= y0:
            result.extend(row[x0 * bpp:x1 * bpp])
        previous = row
    return result


class Replay:
    def __init__(self, args):
        self.args = args
        self.output = args.out.resolve()
        self.output.mkdir(parents=True, exist_ok=True)
        self.receipts = {}
        self.pages = []
        self.processes = []

    def launch(self, name, fixture):
        with (self.output / f"{name}-daemon.log").open("wb") as log:
            process = subprocess.Popen(
                [self.args.daemon, "--serve-web", "--managed", "--port", "0", "--host", "127.0.0.1",
                 "--file", fixture, "--config-root", self.output / f"{name}-config"],
                stdout=subprocess.PIPE, stdin=subprocess.PIPE, stderr=log,
                env={
                    **os.environ,
                    "OPENPENCIL_WEB_BUNDLE_DIR": str(self.args.bundle.resolve()),
                    "OPENPENCIL_CANVASKIT_DIR": str(ROOT / "crates/op-host-web/assets/canvaskit"),
                },
            )
        self.processes.append(process)
        assert select.select([process.stdout], [], [], 20)[0], "Daemon handshake missing"
        handshake = json.loads(process.stdout.readline())
        self.url = f"http://127.0.0.1:{handshake['port']}/"
        self.attach_page()
        until(self.ui, lambda u: str(TRIGGER) in u["ids"], "CanvasKit accessibility bridge not ready", 28)
        self.resize(WIDE)
        return self.document()

    def attach_page(self):
        self.page = orca("tab", "create", "--worktree", "current", "--url", self.url)["browserPageId"]
        self.pages.append(self.page)

    def input(self, *args):
        return orca(*args, "--page", self.page, "--expect-url", self.url)

    def js(self, source):
        return json.loads(self.input("eval", "--expression", source)["result"])

    def ui(self):
        return self.js("""(() => {
          const attrs = e => {
            const b = e.getAttribute('data-op-bounds')?.split(',').map(Number);
            return {name: e.getAttribute('aria-label'), role: e.getAttribute('role'),
                    modal: e.getAttribute('aria-modal'), selected: e.getAttribute('aria-selected'),
                    pressed: e.getAttribute('aria-pressed'), expanded: e.getAttribute('aria-expanded'),
                    box: b?.length === 4 ? [b[0], b[1], b[2]-b[0], b[3]-b[1]] : null};
          };
          const ids = {};
          for (const el of document.querySelectorAll('[data-op-a11y-id]')) {
            const id = el.getAttribute('data-op-a11y-id');
            ids[id] = attrs(el);
          }
          const focus = document.activeElement;
          return {ids, focusId: focus?.getAttribute('data-op-a11y-id') || focus?.id || focus?.tagName,
                  bounds: {w:innerWidth,h:innerHeight,dpr:devicePixelRatio,scale:visualViewport.scale,
                           dark:matchMedia('(prefers-color-scheme: dark)').matches},
                  hierarchy: !!document.querySelector('[role=dialog] > [role=tablist] > [role=tab]')};
        })()""")

    def resize(self, expected):
        orca("viewport", "--page", self.page, "--width", str(expected["w"]),
             "--height", str(expected["h"]), "--scale", str(expected["dpr"]))
        until(self.ui, lambda u: u["bounds"] == expected, "CSS / DPR / dark mismatch")

    def update(self, tag, predicate):
        state = until(self.ui, predicate, tag)
        self.receipts[tag] = state
        print(tag, flush=True)
        return state

    def shot(self, name, env):
        source = orca("screenshot", "--page", self.page)["path"]
        target = self.output / f"{name}.png"
        png = Path(source).read_bytes()
        assert struct.unpack_from(">II", png, 16) == (env["w"], env["h"])
        target.write_bytes(png)
        return target

    def move(self, x, y):
        self.input("mouse", "move", "--x", str(round(x)), "--y", str(round(y)))

    def click(self, x, y):
        self.move(x, y)
        self.input("mouse", "down", "--button", "left")
        self.input("mouse", "up", "--button", "left")

    def click_id(self, ident, move_only=False):
        x, y, w, h = self.ui()["ids"][str(ident)]["box"]
        (self.move if move_only else self.click)(x + w / 2, y + h / 2)

    def key(self, name):
        self.input("keypress", "--key", name)

    def open_file_menu(self):
        if str(FILE_TRIGGER) in self.ui()["ids"]:
            self.click_id(FILE_TRIGGER)
            until(self.ui, lambda u: str(FILE_MENU) in u["ids"], "File menu did not open")
            return True
        # Earlier bundled product snapshots precede the semantic File menu.
        self.click(*self.args.file_menu)
        return False

    def click_file_save(self, semantic):
        if semantic:
            self.click_id(FILE_SAVE)
        else:
            self.click(*self.args.save)

    def open(self, size, label):
        self.click_id(TRIGGER)
        state = self.update(label, lambda u: str(DIALOG) in u["ids"] and u["focusId"] == str(TRIGGER))
        assert state["ids"][str(DIALOG)]["modal"] == "true" and state["hierarchy"]
        assert all(state["ids"][str(i)]["role"] == "tab" for i in TABS)
        assert state["ids"][str(TRIGGER)]["expanded"] == "true"
        box = state["ids"][str(DIALOG)]["box"]
        if size == WIDE:
            assert box == EXPECTED_BOX, box
        else:
            assert box[0] >= 0 and box[1] >= 0 and box[0] + box[2] <= size["w"] and box[1] + box[3] <= size["h"], box
        time.sleep(0.24)
        self.shot(label, size)

    def switch(self, ident, label, size):
        self.click_id(ident)
        self.update(label, lambda u: u["ids"][str(ident)]["selected"] == "true" and u["focusId"] == str(ident))
        self.shot(label, size)

    def escape(self, target, tag):
        self.key("Escape")
        self.update(tag, lambda u: str(DIALOG) not in u["ids"] and u["focusId"] == str(target))

    def document(self):
        with urlopen(self.url + "api/mcp/document", timeout=4) as response:
            return json.load(response)["document"]

    def assert_json_fill(self, label, expected):
        value = until(self.document, lambda doc: fills(doc) == expected, f"{label} did not reach daemon")
        self.receipts[label] = fills(value)

    def run(self):
        disk = self.output / "editable.op"
        shutil.copyfile(ROOT / "docs/testing/fixtures/goodies-shader-shape.op", disk)
        original = fills(json.loads(disk.read_text()))
        self.launch("edit", disk)
        self.open(WIDE, "01-goodies-featured")
        self.escape(TRIGGER, "02-direct-escape")
        self.open(WIDE, "03-goodies-reopened")
        for ident, name in zip(TABS[1:4], ("04-styles", "05-design-systems", "06-scripts")):
            self.switch(ident, name, WIDE)
        self.switch(TABS[-1], "07-shaders-no-selection", WIDE)
        assert self.ui()["ids"][str(ADD_MATERIAL)]["name"] == "Use Shader Example · Iridescent Glass"
        self.escape("op-a11y-mirror", "08-shaders-escape")

        self.click(*self.args.shape)
        self.open(WIDE, "09-featured-with-selection")
        self.key("Tab")
        self.update("keyboard-tab-focus", lambda u: u["focusId"] == str(TABS[0]))
        self.key("ArrowLeft")
        self.update("keyboard-selects-shaders", lambda u: u["focusId"] == str(TABS[-1])
                    and u["ids"][str(TABS[-1])]["selected"] == "true")
        self.shot("10-shaders-two-columns", WIDE)
        self.click_id(CATEGORIES[1])
        self.update("materials", lambda u: u["ids"][str(CATEGORIES[1])]["pressed"] == "true")
        assert str(ADD_MATERIAL) in self.ui()["ids"] and str(ADD_MATERIAL + 1) not in self.ui()["ids"]
        self.click_id(ADD_MATERIAL, move_only=True)
        time.sleep(0.14)
        hover_first = self.shot("11-shader-hover-first", WIDE)
        time.sleep(0.16)
        hover_next = self.shot("12-shader-hover-next", WIDE)
        changes = sum(a != b for a, b in zip(preview_pixels(hover_first), preview_pixels(hover_next)))
        assert changes > 100, "The visible shader sample did not advance"
        self.receipts["hover-preview-bytes-changed"] = changes
        self.click_id(ADD_MATERIAL)
        self.update("applied-close", lambda u: str(DIALOG) not in u["ids"])
        after = until(self.document, lambda doc: len(fills(doc)) == 3, "Apply did not write")
        shader, *older = fills(after)
        assert shader["type"] == "shader" and shader["preset"] == "iridescent_glass" and older == original
        self.receipts["applied"] = fills(after)
        self.shot("13-added-shader", WIDE)

        if self.args.uniform:
            self.click(*self.args.uniform)
            self.key("Meta+a")
            self.input("type", "--input", "0.5, 0.5, 0.25, 1")
            self.key("Enter")
            after = until(self.document, lambda doc: fills(doc)[0].get("uniforms", {}).get("sphere") == [0.5, 0.5, 0.25, 1],
                          "Inspector edit did not reach daemon")
            self.receipts["parameter-adjusted"] = fills(after)
            self.shot("14-inspector-parameter", WIDE)
            self.key("Meta+z")
            self.assert_json_fill("undo-parameter", [shader, *original])
        self.key("Meta+z")
        self.assert_json_fill("undo-add", original)
        self.shot("15-undo-one-transaction", WIDE)
        self.key("Meta+Shift+z")
        self.assert_json_fill("redo-add", [shader, *original])
        if self.args.uniform:
            self.key("Meta+Shift+z")
            self.assert_json_fill("redo-parameter", fills(after))

        self.js("""(() => {
          const original = window.fetch;
          window.__goodiesSave = [];
          window.fetch = async function(resource, options) {
            const response = await original.apply(this, arguments);
            const u = new URL(typeof resource === 'string' ? resource : resource.url, location.href);
            if (u.origin === location.origin && u.pathname === '/api/file/save') {
              window.__goodiesSave.push({path: u.pathname, status: response.status});
            }
            return response;
          };
          const xhrOpen = XMLHttpRequest.prototype.open;
          XMLHttpRequest.prototype.open = function(method, resource) {
            const u = new URL(resource, location.href);
            if (u.origin === location.origin && u.pathname === '/api/file/save') {
              this.addEventListener('loadend', () => window.__goodiesSave.push(
                {path: u.pathname, status: this.status}), {once: true});
            }
            return xhrOpen.apply(this, arguments);
          };
          return true;
        })()""")
        semantic = self.open_file_menu()
        self.shot("16-file-menu", WIDE)
        self.click_file_save(semantic)
        self.receipts["save"] = until(lambda: self.js("window.__goodiesSave"),
                                      lambda a: a and a[-1]["status"] == 200, "Save POST not acknowledged")
        saved = until(lambda: json.loads(disk.read_text()), lambda d: fills(d) == fills(after), "Save did not persist to disk")
        self.receipts["saved"] = fills(saved)

        self.resize(NARROW)
        self.open(NARROW, "17-narrow-featured")
        self.switch(TABS[-1], "18-narrow-shaders", NARROW)
        box_on_open = self.ui()["ids"][str(ADD_MATERIAL)]["box"]
        self.move(250, 450)
        self.input("mouse", "wheel", "--dy", "460")
        self.update("19-narrow-scrolled", lambda u: u["ids"].get(str(ADD_MATERIAL), {}).get("box") != box_on_open)
        self.shot("19-narrow-scrolled", NARROW)
        self.escape("op-a11y-mirror", "20-narrow-escape")

        reopened_copy = self.output / "reopened.op"
        shutil.copyfile(disk, reopened_copy)
        boot = self.launch("reopen", reopened_copy)
        assert fills(boot) == fills(saved)
        self.receipts["reopened"] = fills(boot)
        self.click(*self.args.shape)
        self.shot("21-reopened-inspector", WIDE)

    def close(self):
        (self.output / "receipts.json").write_text(json.dumps(self.receipts, indent=2, ensure_ascii=False) + "\n")
        for page in self.pages:
            try:
                orca("tab", "close", "--page", page)
            except (AssertionError, subprocess.TimeoutExpired):
                pass
        for process in self.processes:
            process.stdin.close()
            try:
                process.wait(timeout=4)
            except subprocess.TimeoutExpired:
                process.terminate()
                process.wait(timeout=4)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--shape", type=float, nargs=2, default=[500, 305])
    parser.add_argument("--uniform", type=float, nargs=2)
    parser.add_argument("--file-menu", type=float, nargs=2, default=[32, 26])
    parser.add_argument("--save", type=float, nargs=2, default=[80, 196])
    replay = Replay(parser.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
    print("Goodies state, append, history, save and reopen passed", flush=True)


if __name__ == "__main__":
    main()
