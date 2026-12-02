#!/usr/bin/env python3
"""Measure Pen's Layers paste against independent on-canvas rulers."""

import argparse
import math
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_feedback_reference import NARROW, WIDE
from layer_copy_html_probe import own_text
from layer_menu_clipboard_reference import ClipboardReference, STATE
from layer_menu_order_reference import SNAPSHOT

CHROME = r"""(() => {
  const rect=e=>e?.getBoundingClientRect().toJSON();
  const a=label=>document.querySelector('button[aria-label="'+label+'"]');
  const ancestry=e=>{
    const out=[];
    for(let n=e;n&&out.length<8;n=n.parentElement)out.push({
      tag:n.tagName,label:n.ariaLabel,slot:n.dataset.slot,role:n.getAttribute('role'),box:rect(n)});
    return out;
  };
  const xy=[...document.querySelectorAll('input')].find(e=>e.parentElement?.parentElement?.innerText==='X\nY');
  return {size:[innerWidth,innerHeight,devicePixelRatio],app:rect(document.querySelector('[role=application]')),
    canvas:rect(document.querySelector('canvas')),zoom:a('Zoom level').textContent.trim(),
    tool:ancestry(a('Move')),layers:ancestry(document.querySelector('[role=tree]')),
    inspector:ancestry(xy),online:navigator.onLine};
})()"""


def bounds(sample):
    xy = [v["value"] for v in sample["fields"] if v["near"] == "X\nY"][:2]
    wh = [v["value"] for v in sample["fields"] if v["near"] == "W\nH"][:2]
    assert len(xy) == len(wh) == 2, sample["fields"]
    return [float(v.replace(",", "")) for v in xy + wh]


class ViewportReference(ClipboardReference):
    def __init__(self, out, nested, narrow, rectangle_source=False):
        super().__init__(out, 2)
        self.nested = nested
        self.env = NARROW if narrow else WIDE
        self.level = "2" if nested else "1"
        self.shape = "Rectangle" if rectangle_source else "Ellipse"
        self.report = {"cases": {}}

    def draw_from_toolbar(self, name, start, end):
        for _ in range(3):
            self.click(self.point("button", name))
            time.sleep(.14)
            self.draw_rect(start, end)
            time.sleep(.2)
            if self.find("[role=treeitem]", name):
                return
        self.row(name)

    def copy_source(self):
        self.prepare()
        assert self.js(SNAPSHOT) and self.js(STATE)
        if self.nested:
            self.draw_from_toolbar("Frame", [515, 212], [1014, 608])
        self.draw_from_toolbar("Rectangle", [540, 252], [738, 385])
        # Use the measured Primitives disclosure to select the second tool.
        self.draw(False, [610, 287], [800, 420])
        if not self.find("[role=treeitem]", "Ellipse"):
            self.draw_from_toolbar("Ellipse", [770, 287], [920, 420])
        self.parent = bounds(self.select_row("Frame 1"))[:2] if self.nested else [0, 0]
        if self.shape == "Ellipse":
            self.place_ruler([897, 484], [945, 522])
        rows = [(r["name"], r["level"]) for r in self.js("r40.rows()")]
        want = ([("Frame 1", "1")] if self.nested else []) + (
            [("Rectangle", self.level)] if self.shape == "Ellipse" else [])
        want.extend([("Ellipse", self.level), ("Rectangle", self.level)])
        assert rows == want, rows
        self.source = bounds(self.select_row(self.shape))
        self.report.update(source=self.source, shape=self.shape, parent=self.parent, initialRows=rows)
        self.open_for(self.shape)
        index = self.js("htmlClipboardAudit.writes.length")
        self.report["copyTrace"] = self.choose("Copy", False)
        self.report["clipboard"], _ = own_text(self.js, self.out, "scratch-copy", index)
        self.action("resize", self.env)
        until(lambda: self.js("[innerWidth,innerHeight,devicePixelRatio]"),
              lambda v: v == list(self.env.values()), "viewport resize")
        self.save(self.report)

    def place_ruler(self, start, end):
        count = len(self.rows())
        # Transfer focus to the actual editor surface before the R shortcut.
        for dx in (0, 9, 17):
            self.click([start[0] + dx, start[1] + 134])
            self.action("key", "r")
            time.sleep(.07)
            self.draw_rect(start, end)
            time.sleep(.18)
            if len(self.rows()) > count:
                break
        return until(self.sample, lambda s: len(s["rows"]) == count + 1
                     and any(f["near"] == "W\nH" for f in s["fields"])
                     and any(r["name"] == "Rectangle" and r["selected"] == "true" for r in s["rows"]),
                     "calibration rectangle did not mount")

    def chrome(self):
        chrome = self.js(CHROME)
        # Inspect a real row so the right rail exists in every observation.
        inspector = next(e["box"] for e in chrome["inspector"] if e.get("slot") == "card-content")
        tool = chrome["tool"][0]["box"]
        # The tool button ends 4px inside its card. The 8px canvas gutter
        # on the card's right mirrors the measured 8px between rail and card.
        rail_right = chrome["layers"][2]["box"]["right"]
        chrome["bandCandidate"] = [tool["right"] + tool["left"] - rail_right,
                                   chrome["app"]["top"], inspector["left"], chrome["app"]["bottom"]]
        chrome["contentTop"] = inspector["top"]
        return chrome

    def calibrate(self):
        # A newly drawn rectangle is a UI ruler, not a peek at editor state.
        # Its on-screen drag and inspector coordinates recover the pre-Paste
        # camera independently of the pasted position and any zoom it causes.
        left, _, right, _ = self.chrome()["bandCandidate"]
        mid = (left + right) / 2
        start, end = [math.floor(mid - 32), 483], [math.floor(mid - 32) + 64, 539]
        sample = self.place_ruler(start, end)
        ruler = bounds(sample)
        row = next(r for r in sample["rows"] if r["selected"] == "true")
        local_parent = self.parent if row["level"] == "2" else [0, 0]
        sx, sy = 64 / ruler[2], 56 / ruler[3]
        assert abs(sx - sy) < 0.016, (ruler, sx, sy)
        z = (sx + sy) / 2
        offset = [start[i] - (ruler[i] + local_parent[i]) * z for i in range(2)]
        return {"ruler": ruler, "level": row["level"], "drag": [start, end], "zoom": z, "origin": offset}

    def pan(self, dx, dy):
        self.click(self.point("button", "Hand"))
        left, _, right, _ = self.chrome()["bandCandidate"]
        count = max(1, math.ceil(abs(dx) / 85), math.ceil(abs(dy) / 430))
        cx, cy = (left + right) / 2, self.env["h"] / 2 + 36
        for index in range(count):
            x = round((index + 1) * dx / count) - round(index * dx / count)
            y = round((index + 1) * dy / count) - round(index * dy / count)
            self.draw_rect([round(cx - x / 2), round(cy - y / 2)],
                           [round(cx - x / 2) + x, round(cy - y / 2) + y])
        self.click(self.point("button", "Move"))

    def to_screen(self, box, measure):
        origin, zoom = measure["origin"], measure["zoom"]
        return [(box[i] + self.parent[i]) * zoom + origin[i] for i in range(2)] + [
            box[2] * zoom, box[3] * zoom]

    def paste(self, tag, alternate=False, by_key=False, verify=True):
        measure = self.calibrate()
        name = "Rectangle" if self.shape == "Ellipse" else "Ellipse"
        anchors = [r for r in self.js("r40.rows()") if r["name"] == name and r["level"] == self.level]
        anchor = anchors[-2 if alternate else -1]
        x, y, w, h = anchor["box"]
        click = [x + w * (0.32 if alternate else 0.63), y + h / 2]
        self.click(click)
        until(lambda: self.js("r40.rows()"),
              lambda rows: any(r["name"] == name and r["selected"] == "true"
                               and abs(r["box"][1] - y) < 1 for r in rows),
              "the real target row did not take the selection")
        self.js("new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)))")
        anchor_bounds = bounds(self.sample())
        self.click(click, "right")
        self.point("[role=menuitem]", "Paste")
        chrome = self.chrome()
        count = len(self.rows())
        self.snapshot(tag + "-menu")
        trace = self.choose("Paste", by_key)
        result = until(self.sample, lambda s: len(s["rows"]) == count + 1, "paste did not add a scratch layer")
        pasted = bounds(result)
        post_chrome = self.chrome()
        box = self.to_screen(self.source, measure)
        pc = self.to_screen(pasted, measure)
        center = [pc[i] + pc[i + 2] / 2 for i in range(2)]
        left, top, right, bottom = chrome["bandCandidate"]
        candidate = [(left + right) / 2, (top + bottom) / 2]
        self.report["cases"][tag] = {"before": chrome, "calibration": measure,
            "sourceScreenBounds": box, "pastedAtOldCamera": pc, "pastedCenterAtOldCamera": center,
            "bandCenterCandidate": candidate,
            "target": anchor_bounds, "rightClick": click, "trace": trace,
            "selectionAfter": result["rows"], "focusAfter": result["active"], "pasted": pasted,
            "zoomAfter": post_chrome["zoom"]}
        self.snapshot(tag + "-pasted")
        self.save(self.report)
        if not self.nested and verify:
            intersects = box[0] < right and box[0] + box[2] > left and (
                box[1] < bottom and box[1] + box[3] > chrome["contentTop"])
            keeps_position = tag.startswith(("visible", "partial"))
            assert intersects == keeps_position, (tag, box, chrome["bandCandidate"])
            if keeps_position:
                assert pasted == self.source, (tag, pasted, self.source)
            else:
                assert all(abs(a - b) <= 1 for a, b in zip(center, candidate)), (tag, center, candidate)
            if tag == "topbar-only":
                assert 0 <= box[1] < box[1] + box[3] <= chrome["contentTop"]
            if tag == "offscreen-target-b":
                first = self.report["cases"]["offscreen-target-a"]
                assert first["target"] != anchor_bounds and first["rightClick"] != click
                assert all(abs(a - b) <= 1 for a, b in zip(first["sourceScreenBounds"], box))
                assert pasted == first["pasted"], (tag, pasted, first["pasted"])
        print(tag, "source", [round(v, 2) for v in box], "paste", pasted,
              "center", [round(v, 2) for v in center], "vs", candidate,
              chrome["zoom"], "→", post_chrome["zoom"], flush=True)

    def approach_right_edge(self, corner):
        current = self.to_screen(self.source, self.calibrate())
        chrome = self.chrome()
        _, _, right, bottom = chrome["bandCandidate"]
        y = chrome["contentTop"] + 4 - current[3] if corner else (bottom - current[3]) / 2
        self.pan(round(right - 4 - current[0]), round(y - current[1]))

    def run(self):
        self.copy_source()
        if self.shape == "Rectangle":
            self.paste("visible-rectangle")
            self.pan(0, -980)
            self.paste("offscreen-rectangle", by_key=True)
            self.approach_right_edge(corner=True)
            self.paste("rectangle-corner", by_key=True, verify=False)
            self.approach_right_edge(corner=False)
            self.paste("rectangle-thin-side", verify=False)
        elif self.env == WIDE:
            self.paste("visible")
            self.pan(0, -297)
            self.paste("partial-at-top")
            self.pan(0, -680)
            self.paste("offscreen-target-a")
            self.paste("offscreen-target-b", alternate=True, by_key=True)
            self.pan(120, -95)
            self.paste("offscreen-after-pan")
            self.click(self.point("button", "Zoom Out"))
            self.paste("offscreen-after-zoom", alternate=True)
            if not self.nested:
                self.click(self.point("button", "Zoom Out"))
                current = self.to_screen(self.source, self.calibrate())
                left, _, right, _ = self.chrome()["bandCandidate"]
                dx = (left + right - current[2]) / 2 - current[0]
                self.pan(round(dx), round(8 - current[1]))
                self.paste("topbar-only")
                self.approach_right_edge(corner=True)
                self.paste("ellipse-corner", verify=False)
                self.approach_right_edge(corner=False)
                self.paste("ellipse-thin-side", verify=False)
        else:
            self.paste("inspector-only")
            current = self.to_screen(self.source, self.calibrate())
            right = self.chrome()["bandCandidate"][2]
            self.pan(round(right - 24 - current[0]), 0)
            self.paste("partial-at-inspector", alternate=True)
            current = self.to_screen(self.source, self.calibrate())
            left = self.chrome()["layers"][2]["box"]["right"]
            self.pan(round(left - current[2] - 24 - current[0]), 0)
            self.paste("layers-only", by_key=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out", type=Path)
    cli.add_argument("--case", choices=("root-wide", "root-narrow", "nested-wide", "nested-narrow"))
    cli.add_argument("--rectangle-source", action="store_true")
    args = cli.parse_args()
    if args.rectangle_source and args.case != "root-wide":
        cli.error("the rectangle control uses --case root-wide")
    for family in ("root", "nested"):
        for width in ("wide", "narrow"):
            tag = family + "-" + width
            if args.case and args.case != tag:
                continue
            reference = ViewportReference(args.out / tag, family == "nested", width == "narrow",
                                          args.rectangle_source)
            try:
                reference.run()
            except Exception:
                reference.snapshot("failure")
                raise
            finally:
                reference.close()
