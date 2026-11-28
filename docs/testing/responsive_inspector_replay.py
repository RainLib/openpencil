#!/usr/bin/env python3
"""R130 trusted browser replay against supplied, already-built loopback assets."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import time
from urllib.request import urlopen

from goodies_asset_center_replay import ADD_MATERIAL, DIALOG, TABS, TRIGGER, preview_pixels, until
from goodies_shader_tiles_replay import LocalChrome, click, local_daemon


PANE, HEADER, SIDEBAR, TOOLS, CANVAS, ZOOM = "2000", "2010", "3010", "3000", "4000", "43510"


class Replay:
    def __init__(self, browser, url, width, legacy, *, expect_r134=False):
        self.b = browser
        self.url = url
        self.w = width
        self.h = 720
        self.legacy = legacy
        self.expect_r134 = expect_r134
        self.receipt = {}
        self.size(width)
        self.b.call("goto")  # Start the workspace at its actual CSS viewport.
        self.wait(lambda s: self.has(s, CANVAS, SIDEBAR, str(TRIGGER)), "canvas")

    def size(self, width):
        self.w = width
        self.b.call("resize", dict(w=width, h=self.h, dpr=2))

    def state(self):
        return self.b.js("""(() => {
          const nodes = Object.fromEntries([...document.querySelectorAll('[data-op-a11y-id]')]
            .map(e => [e.dataset.opA11yId, {
              label:e.ariaLabel, role:e.getAttribute('role'), selected:e.getAttribute('aria-selected'),
              expanded:e.getAttribute('aria-expanded'), pressed:e.getAttribute('aria-pressed'),
              box:e.getAttribute('data-op-bounds')?.split(',').map(Number)
            }]));
          const a=document.activeElement;
          return {nodes,viewport:[innerWidth,innerHeight,devicePixelRatio],
            active:[a.id,a.dataset.opA11yId||null]};
        })()""")

    @staticmethod
    def has(s, *ids):
        return all(i in s["nodes"] for i in ids)

    @staticmethod
    def mode(s):
        return "full" if PANE in s["nodes"] else "header" if HEADER in s["nodes"] else "hidden"

    @staticmethod
    def selection(s):
        return [e["label"] for e in s["nodes"].values()
                if e["role"] == "treeitem" and e["selected"] == "true"]

    @staticmethod
    def box(s, ident):
        return s["nodes"][str(ident)]["box"]

    def wait(self, test, label):
        return until(self.state, test, f"Missing {label} at {self.w}px", 20)

    def doc(self):
        with urlopen(self.url + "api/mcp/document", timeout=4) as response:
            return json.load(response)["document"]

    def hit(self, point):
        self.b.js("""window.r130Press = null;
          document.addEventListener('pointerdown', e => {
            window.r130Press = [e.isTrusted,e.clientX,e.clientY];
          }, {capture:true,once:true});""")
        click(self.b, point)
        actual = self.b.js("r130Press")
        assert actual and actual[0], actual
        return actual

    def control(self, ident):
        s = self.wait(lambda s: self.has(s, str(ident)), f"control {ident}")
        l, t, r, b = self.box(s, ident)
        return self.hit([(l+r)*.5, (t+b)*.5])

    def measure(self, tag, mode, sidebar, *, take=True):
        def matches(s):
            if self.mode(s) != mode or not self.has(s, CANVAS, SIDEBAR):
                return False
            left, _, right, _ = self.box(s, CANVAS)
            if (left > 0) != sidebar:
                return False
            if mode != "full":
                return right == self.w
            pane = self.box(s, PANE)
            return pane[0] == right and math.isclose(pane[2], self.w-8, abs_tol=.05)

        s = self.wait(matches, tag)
        assert s["viewport"] == [self.w, self.h, 2], s["viewport"]
        canvas = self.box(s, CANVAS)
        assert s["nodes"][SIDEBAR]["pressed"] == str(sidebar).lower()
        assert self.box(s, PANE)[0] == canvas[2] if mode == "full" else canvas[2] == self.w
        if mode != "hidden":
            button = s["nodes"][HEADER]
            attr = "pressed" if self.legacy else "expanded"
            assert button[attr] == str(mode == "full").lower(), button
            if not self.legacy and (mode == "header" or self.w < 768):
                assert button["box"] == [self.w-46,60,self.w-22,84], button
        summary = {k: s["nodes"].get(k) for k in (CANVAS, SIDEBAR, PANE, HEADER, ZOOM, TOOLS)}
        summary["selection"] = self.selection(s)
        summary["focus"] = s["active"]
        self.receipt[tag] = summary
        if take:
            self.b.snapshot(tag)
        return s

    def pixel(self, tag, x, y):
        return list(preview_pixels(self.b.out/f"{tag}.png", (x,y,x+1,y+1))[:3])

    def resize_to(self, width):
        self.size(width)
        self.wait(lambda s: s["viewport"][0] == width and self.has(s, CANVAS, SIDEBAR)
                  and self.box(s, CANVAS)[2] <= width, "resized canvas")

    def center(self, s):
        l, _, r, _ = self.box(s, CANVAS)
        start = self.box(s, TOOLS)[2]+8 if self.has(s, TOOLS) else l
        return [(start+r)*.5, self.h*.5]

    def shader(self):
        blank = self.doc()
        assert not blank["children"]
        self.wait(lambda s: not any(e["role"] == "treeitem" for e in s["nodes"].values()),
                  "blank fixture, not bootstrap art")
        before = self.measure("blank", "hidden", True)
        self.control(TRIGGER)
        self.control(TABS[-1])
        self.wait(lambda s: self.has(s, str(ADD_MATERIAL))
                  and s["nodes"][str(TABS[-1])]["selected"] == "true", "Shader gallery")
        # The installed Iridescent Glass preview has 1 column at 562px
        # and 2 at 760px. These are image pixels, not a semantic action.
        tile = [166, 586] if self.w == 562 else [135, 453]
        self.b.call("move", tile)
        time.sleep(.25)
        self.b.snapshot("tile")
        self.receipt["click"] = self.hit(tile)
        self.wait(lambda s: str(DIALOG) not in s["nodes"], "gallery dismisses")
        [frame] = until(lambda: self.doc()["children"], bool, "inserted Frame")
        self.receipt["authored"] = frame
        assert frame["type"] == "frame" and [frame["width"], frame["height"]] == [512, 288]
        assert frame["fill"][0] == {"type":"shader","preset":"iridescent_glass"}
        mode = "full" if self.legacy else "hidden"
        after = self.measure("inserted", mode, True)
        assert self.selection(after) == [frame["name"]]
        assert after["active"] == ["op-a11y-mirror", None], after["active"]
        pre = self.center(before)
        l, t, _, _ = self.box(before, CANVAS)
        projected = [frame["x"]+256+l, frame["y"]+144+t]
        self.receipt["placement"] = {"preselection":pre, "authored-projection":projected}
        expect = self.center(after) if self.legacy else pre
        assert all(math.isclose(a, b, abs_tol=.05) for a, b in zip(projected, expect)), self.receipt["placement"]
        if self.expect_r134:
            # Separate from Inspector presentation, check the observed
            # absolute rail and projected centre, not just self-consistency.
            edges = (l, self.box(before, TOOLS)[2])
            assert edges == (386,430), (self.w, edges)
            assert pre == [(438+self.w)/2,360.0], pre
        if not self.legacy:
            assert self.box(before, CANVAS) == self.box(after, CANVAS), "Insertion added a rail"
        x = round(projected[0])
        roi = (x-25,275,x+25,440)
        time.sleep(.4)
        self.b.snapshot("motion-a")
        time.sleep(.43)
        self.b.snapshot("motion-b")
        frames = (preview_pixels(self.b.out/f"motion-{name}.png", roi) for name in ("a", "b"))
        self.receipt["motion-rgb-changes"] = sum(a != b for a, b in zip(*frames))
        assert self.receipt["motion-rgb-changes"] > 100
        self.b.call("key", "Meta+z")
        assert until(self.doc, lambda d: not d["children"], "one Undo") == blank
        self.measure("undo", "hidden", True)

    def ordinary(self):
        compact = self.w < 768
        initial = self.w
        doc = self.doc()
        [rectangle] = doc["children"]
        assert rectangle["type"] == "rectangle"
        def layer(s):
            return next((i for i,e in s["nodes"].items() if e["role"] == "treeitem"
                         and e["label"] == rectangle["name"]), None)
        s = self.wait(layer, "editable fixture layer")
        self.measure("no-selection", "hidden", True)
        self.control(layer(s))
        self.wait(lambda s: self.selection(s) == [rectangle["name"]], "selected Rectangle")
        s = self.measure("selected", "hidden" if compact and not self.legacy else "full", True)
        assert self.selection(s) == [rectangle["name"]]
        if not compact:
            if not self.legacy:
                self.hit([self.box(s, PANE)[0]+54, 73])
                self.wait(lambda s: s["active"][0] == "op-ime-input", "Inspector name editor")
                self.b.call("key", "Meta+a")
                self.b.call("type", "Unsubmitted Inspector draft")
            self.resize_to(767)
            self.measure("wide-shrunk", "full" if self.legacy else "hidden", True)
            if not self.legacy:
                self.wait(lambda s: s["active"][0] != "op-ime-input", "discarded hidden IME")
                assert self.doc() == doc
            self.resize_to(768)
            self.measure("restored-at-768", "full", True)
            self.resize_to(1100)
            self.measure("restored-wide", "full", True)
            self.control(HEADER)
            self.measure("wide-explicit-fold", "header", True)
            self.resize_to(760)
            self.measure("folded-shrunk", "header" if self.legacy else "hidden", True)
            self.resize_to(initial)
            self.measure("folded-return", "header", True)
        else:
            if not self.legacy:
                self.hit([self.w-34, 72])  # Hidden Inspector doesn't own this canvas pixel.
                self.wait(lambda s: not self.selection(s), "canvas press in former Inspector")
                self.hit([487, 282])
                self.wait(lambda s: self.selection(s) == [rectangle["name"]], "selected Rectangle")
            self.resize_to(820)
            self.measure("fresh-compact-then-wide", "full" if self.legacy else "header", True)
            self.resize_to(initial)
            self.control(SIDEBAR)
            if self.legacy:
                self.measure("sidebar-closed-legacy", "full", False)
                self.control(HEADER)
            self.measure("sidebar-closed", "header", False)
            x = self.w-70
            header, under = [self.pixel("sidebar-closed", x, y) for y in (66, 110)]
            self.receipt["header-and-under-pixels"] = [header, under]
            assert sum(abs(a-b) for a,b in zip(header,under)) > 8
            self.hit([self.w-156, 74])  # Header surface, not its trailing disclosure.
            self.measure("header-body-press", "header", False)
            self.receipt["disclosure-pointer"] = self.control(HEADER)
            self.measure("disclosed", "full", False)
            assert self.doc() == doc
            self.control(SIDEBAR)
            self.measure("disclosed-but-sidebar-reopened", "full" if self.legacy else "hidden", True)
            self.control(SIDEBAR)
            self.measure("disclosed-and-sidebar-reclosed", "full", False)
            self.control(HEADER)
            self.measure("folded", "header", False)
            # Anchor keyboard focus without dispatching an artificial click.
            self.b.js(f"""document.querySelector('[data-op-a11y-id="{HEADER}"]').focus();
              window.r130Key=null;
              document.addEventListener('keydown',e => {{
                window.r130Key=[e.isTrusted,e.key,e.target.dataset.opA11yId];
              }},{{capture:true,once:true}});""")
            self.b.call("key", "Enter")
            self.receipt["disclosure-key"] = self.b.js("r130Key")
            assert self.receipt["disclosure-key"] == [True, "Enter", HEADER]
            self.measure("keyboard-disclosed", "full", False)
            self.control(HEADER)
            self.hit([80, 350])
            self.measure("deselected", "hidden", False)
            self.hit([487, 282])
            self.measure("canvas-reselected", "header", False)
            self.control(SIDEBAR)
            self.measure("sidebar-reopened", "header" if self.legacy else "hidden", True)
            self.resize_to(1100)
            self.measure("explicit-fold-at-wide", "header", True)
        assert self.doc() == doc, "Inspector presentation changed authored data"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    version = parser.add_mutually_exclusive_group()
    version.add_argument("--legacy", action="store_true", help="Expect the old R123-only package")
    version.add_argument("--expect-r134", action="store_true",
                         help="Also assert R134's absolute sidebar and shader geometry")
    parser.add_argument("--case", choices=("all", "shader562", "shader760", "shape562", "shape760", "shape820"),
                        default="all")
    args = parser.parse_args()
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    report = {"bundle-sha256": hashlib.sha256((args.bundle/"op_host_web_bg.wasm").read_bytes()).hexdigest(),
              "legacy": args.legacy, "expect-r134": args.expect_r134, "lanes": {}}
    try:
        for kind, width in (("shader",562), ("shader",760), ("shape",562), ("shape",760), ("shape",820)):
            label = f"{kind}{width}"
            if args.case not in ("all", label):
                continue
            case = argparse.Namespace(**vars(args))
            case.out = args.out/label
            case.out.mkdir(exist_ok=True)
            with local_daemon(case, blank=kind == "shader") as url:
                assert int(url.split(":")[-1].strip("/")) not in range(4310,4317)
                browser = LocalChrome(case.out, url)
                try:
                    run = Replay(browser, url, width, args.legacy, expect_r134=args.expect_r134)
                    report["lanes"][label] = run.receipt
                    (run.shader if kind == "shader" else run.ordinary)()
                finally:
                    browser.close()
    finally:
        (args.out/"receipt.json").write_text(json.dumps(report, indent=2)+"\n")


if __name__ == "__main__":
    main()
