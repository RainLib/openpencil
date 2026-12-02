#!/usr/bin/env python3
"""Record the anonymous Pen Tailwind copy action without opening its output."""

import argparse
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_html_probe import own_text
from layer_copy_html_reference import NARROW, Reference

ITEM = "Copy as HTML + Tailwind"
CAPTION = "Selected TW R33"


class Markup(HTMLParser):
    def __init__(self, raw):
        super().__init__()
        self.tags = Counter()
        self.classes = []
        self.inline_styles = []
        self.resources = []
        self.stylesheets = []
        self._style = False
        self.feed(raw)
        self.close()

    def handle_starttag(self, tag, attrs):
        self.tags[tag] += 1
        self._style = tag == "style"
        for key, value in attrs:
            if key == "class" and value:
                self.classes += value.split()
            if key == "style":
                self.inline_styles.append(value)
            if key in ("src", "href"):
                self.resources.append([tag, key, value])

    def handle_endtag(self, tag):
        if tag == "style":
            self._style = False

    def handle_data(self, data):
        if self._style:
            self.stylesheets.append(data)

    def evidence(self):
        return {name: getattr(self, name) for name in
                ("tags", "classes", "inline_styles", "resources", "stylesheets")}


class TailwindReference(Reference):
    def enter_item(self, mode):
        if mode == "pointer":
            self.action("move", self.point("[role=menuitem]", "Copy as"))
            self.point("[role=menuitem]", ITEM)
            time.sleep(.18)
            self.action("move", self.point("[role=menuitem]", ITEM))
        else:
            self.navigate_html()
            self.action("key", "ArrowDown")
        return until(self.focus, lambda f:f["text"] == ITEM, "Tailwind item was not focused")

    def capture(self, report, name, tag, mode):
        self.open_for(name)
        index = self.js("htmlClipboardAudit.writes.length")
        entry = {"before": self.enter_item(mode), "menus": self.menu_items()}
        entry["viewport"] = self.js("({w:innerWidth,h:innerHeight,dpr:devicePixelRatio,offline:!navigator.onLine})")
        self.snapshot(tag + "-menu")
        if mode == "pointer":
            self.click(self.point("[role=menuitem]", ITEM))
        else:
            self.action("key", "Enter" if mode == "enter" else " ")
        receipt, content = own_text(self.js, self.out, tag, index)
        entry["receipt"] = receipt
        entry["markup"] = Markup(content["text/plain"]).evidence()
        entry["after"] = self.closed()
        entry["selection"] = self.selected()
        assert entry["selection"] == [name], entry
        report[tag] = entry
        self.snapshot(tag + "-closed")
        self.save(report)

    def run(self):
        self.prepare()
        report = {}
        self.click(self.point("button", "Frame"))
        self.draw_rect([510,192], [803,422])
        self.row("Frame 1")
        self.draw(True, [548,244], [728,350])
        self.row("Rectangle")
        self.click(self.point("button", "Text"))
        self.click([566,266])
        self.action("type", CAPTION)
        self.action("key", "Escape")
        self.row(CAPTION)
        self.snapshot("scratch-frame")
        self.capture(report, "Frame 1", "1298-frame-pointer", "pointer")
        self.capture(report, "Rectangle", "1298-rectangle-space", "space")

        self.click([1015,585])
        until(self.selected, lambda rows:not rows, "clear selection before drawing the closed vector")
        before = self.rows()
        self.click([412,462])
        for point in ([867,444], [966,507], [822,551], [867,444]):
            self.click(point)
            time.sleep(.08)
        self.action("key", "Enter")
        self.click([412,375])
        rows = until(self.rows, lambda labels:len(labels)>len(before), "closed vector layer missing")
        new = [label for label in rows if label not in before]
        assert len(new) == 1, (before, rows)
        self.snapshot("scratch-vector")
        self.capture(report, new[0], "1298-vector-pointer", "pointer")
        self.action("resize", NARROW)
        until(lambda:self.js("innerWidth"), lambda w:w==820, "narrow resize")
        self.capture(report, "Frame 1", "820-frame-enter", "enter")

        self.open_for("Frame 1")
        self.enter_item("enter")
        before = self.js("htmlClipboardAudit.writes.length")
        self.action("key", "Escape")
        report["childEscape"] = until(self.focus, lambda f:f["menuCount"]==1 and f["text"]=="Copy as",
                                      "first Escape did not return to Copy as")
        self.action("key", "Escape")
        report["parentEscape"] = self.closed()
        assert self.js("htmlClipboardAudit.writes.length") == before and self.selected() == ["Frame 1"]
        self.save(report)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out", type=Path)
    run = TailwindReference(cli.parse_args().out, 2)
    try:
        run.run()
    finally:
        run.close()
