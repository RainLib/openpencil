#!/usr/bin/env python3
"""Measure ordinary Layers Paste across and into frames in anonymous Pen."""

import argparse
import json
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_feedback_reference import NARROW, WIDE
from layer_copy_html_probe import own_text
from layer_menu_clipboard_reference import STATE
from layer_menu_order_reference import SNAPSHOT
from layer_paste_viewport_reference import ViewportReference, bounds

DESIGN = [
    ("Frame A", "Frame", (462, 172), (695, 405)),
    ("Source Near", "Rectangle", (500, 209), (545, 242)),
    ("Source Far", "Rectangle", (534, 315), (569, 355)),
    ("Frame B", "Frame", (478, 478), (726, 705)),
    ("Target Back", "Rectangle", (504, 519), (540, 549)),
    ("Target Front", "Rectangle", (536, 622), (575, 656)),
    ("Root Shape", "Rectangle", (523, 429), (556, 454)),
]


def hierarchy(sample):
    """A visible root-to-row path reconstructed from real ARIA levels."""
    path = []
    result = []
    for item in sample["rows"]:
        depth = int(item["level"]) - 1
        path = path[:depth] + [item["name"]]
        result.append({"path": path, "selected": item["selected"] == "true", "focus": item["active"]})
    return result


class ContainerReference(ViewportReference):
    def __init__(self, out, narrow):
        super().__init__(out, False, narrow)
        self.report.update(shapes={}, menus={}, controls={})

    def draw_named(self, name, tool, start, end):
        count = len(self.rows())
        for _ in range(3):
            self.click(self.point("button", tool))
            time.sleep(.12)
            self.draw_rect(start, end)
            time.sleep(.2)
            if len(self.rows()) > count:
                break
        state = until(self.sample, lambda s: len(s["rows"]) == count + 1
                      and any(r["selected"] == "true" for r in s["rows"]), f"no new {tool}")
        default = next(r["name"] for r in state["rows"] if r["selected"] == "true")
        name_point = until(lambda: self.js(f"""(() => {{
          const e=[...document.querySelectorAll('input')].find(e=>e.value==={json.dumps(default)});
          const b=e?.getBoundingClientRect();
          return b?.width && [b.x+b.width/2,b.y+b.height/2];
        }})()"""), bool, "editable layer name input missing")
        self.click(name_point)
        self.action("key", "Meta+a")
        self.action("type", name)
        self.action("key", "Enter")
        renamed = until(self.sample, lambda s: any(r["name"] == name for r in s["rows"]), "rename missed")
        path = next(r["path"] for r in hierarchy(renamed) if r["path"][-1] == name)
        self.report["shapes"][name] = {"path": path, "rect": bounds(renamed),
                                       "rotation": [f["value"] for f in renamed["fields"]
                                                    if f["near"] == "X\nY"][2],
                                       "draw": [start, end]}

    def setup(self):
        self.prepare()
        assert self.js(SNAPSHOT) and self.js(STATE)
        for entry in DESIGN:
            self.draw_named(*entry)
        initial = hierarchy(self.sample())
        assert [r["path"] for r in initial] == [
            ["Root Shape"], ["Frame B"], ["Frame B", "Target Front"], ["Frame B", "Target Back"],
            ["Frame A"], ["Frame A", "Source Far"], ["Frame A", "Source Near"]], initial
        assert all(s["rotation"] == "0°" for s in self.report["shapes"].values())
        self.action("resize", self.env)
        until(lambda: self.js("[innerWidth,innerHeight,devicePixelRatio]"),
              lambda v: v == list(self.env.values()), "resize failed")
        self.report["viewport"] = self.env
        self.report["outline"] = [r["path"] for r in initial]
        self.snapshot("scratch-setup")
        self.save(self.report)

    def copy(self, name, tag):
        self.open_for(name)
        count = self.js("htmlClipboardAudit.writes.length")
        self.choose("Copy", False)
        receipt, _ = own_text(self.js, self.out, tag + "-source", count)
        return receipt

    def outline(self):
        return [r["path"] for r in hierarchy(self.sample())]

    def world(self, path, box):
        x, y, w, h = box
        if len(path) == 2:
            px, py = self.report["shapes"][path[0]]["rect"][:2]
            x += px
            y += py
        return [x, y, w, h]

    def zoom(self):
        return self.js('document.querySelector(\'button[aria-label="Zoom level"]\').textContent.trim()')

    def paste(self, tag, source, target, mode, may_noop=False):
        before = self.outline()
        target_sample = self.select_row(target)
        target_local = bounds(target_sample) if target_sample["fields"] else None
        zoom = self.zoom()
        menu = []
        if mode == "shortcut":
            trace = self.record("keydown", lambda: self.action("key", "Meta+v"))
        else:
            self.open_for(target)
            time.sleep(.2)
            menu = self.js("r40.menu()")
            self.snapshot(tag + "-menu")
            paste = next(r for m in menu for r in m["rows"] if r["text"] == "Paste")
            trace = self.choose("Paste", mode == "enter") if not paste["disabled"] else None
            if paste["disabled"]:
                self.action("key", "Escape")
        sample = self.sample() if may_noop else until(
            self.sample, lambda s: len(s["rows"]) == len(before) + 1, "no new row from Paste")
        if may_noop:
            time.sleep(.35)
            sample = self.sample()
        tree = hierarchy(sample)
        pasted = None
        if len(tree) == len(before) + 1:
            item = next(r for r in tree if r["selected"])
            path = item["path"]
            assert path[-1] == source, (source, path)
            local = bounds(sample)
            group = [r["path"][-1] for r in tree if r["path"][:-1] == path[:-1]]
            pasted = {"path": path, "group": group, "index": group.index(source),
                      "local": local, "world": self.world(path, local)}
        else:
            assert may_noop and len(tree) == len(before), tree
        self.snapshot(tag + "-after")
        entry = {"source": source, "target": target, "mode": mode, "targetLocal": target_local,
                 "before": before, "menu": menu, "trace": trace, "after": tree, "pasted": pasted,
                 "focus": sample["active"], "zoom": [zoom, self.zoom()], "events": self.js("r45.events")}
        self.report["cases"][tag] = entry
        self.save(self.report)
        print(tag, "→", pasted, "focus", sample["active"]["label"], flush=True)
        if pasted:
            self.action("key", "Meta+z")
            until(self.outline, lambda p: p == before, "ordinary Paste did not undo in one action")
            entry["undo"] = True
            self.save(self.report)
        return entry

    def run(self):
        self.setup()
        for source, suffix, target, mode in (
            ("Source Near", "near", "Target Back", "pointer"),
            ("Source Far", "far", "Target Front", "enter"),
        ):
            self.report["menus"][suffix + "-copy"] = self.copy(source, suffix)
            self.paste(suffix + "-b-child", source, target, mode)
            self.paste(suffix + "-b-frame", source, "Frame B", "enter" if mode == "pointer" else "pointer")
        self.paste("ordinary-shortcut-b-child", "Source Far", "Target Back", "shortcut", may_noop=True)
        self.paste("ordinary-shortcut-b-frame", "Source Far", "Frame B", "shortcut", may_noop=True)
        self.report["menus"]["root-copy"] = self.copy("Root Shape", "root")
        self.paste("root-b-child", "Root Shape", "Target Back", "pointer")
        self.paste("root-b-frame", "Root Shape", "Frame B", "enter")
        self.report["menus"]["reverse-copy"] = self.copy("Target Back", "reverse")
        self.paste("reverse-a-frame", "Target Back", "Frame A", "pointer")
        self.report["menus"]["controls-copy"] = self.copy("Source Near", "controls")
        self.paste("same-parent-child", "Source Near", "Source Far", "enter")
        self.paste("same-parent-frame", "Source Near", "Frame A", "pointer")
        self.paste("a-child-to-root-row", "Source Near", "Root Shape", "pointer", may_noop=True)
        self.controls()
        for tag, entry in self.report["cases"].items():
            if tag.startswith(("near-b-", "far-b-", "root-b-", "reverse-a-")):
                parent = "Frame A" if tag.startswith("reverse") else "Frame B"
                expected = [(a - b) / 2 for a, b in zip(self.report["shapes"][parent]["rect"][2:],
                                                        self.report["shapes"][entry["source"]]["rect"][2:])]
                pasted = entry["pasted"]
                assert pasted["path"] == [parent, entry["source"]] and pasted["index"] == 0, pasted
                assert pasted["local"][:2] == expected, (tag, pasted, expected)
        self.save(self.report)

    def controls(self):
        # Check the visible public affordances before claiming any Pen lock
        # behavior. No model injection into the browser.
        self.select_row("Frame B")
        self.open_for("Frame B")
        self.report["controls"]["frameMenu"] = self.js("r40.menu()")
        self.action("key", "Escape")
        self.closed()
        self.click(self.point("button", "Command palette"))
        until(lambda: self.js("document.activeElement.getAttribute('role')"), lambda role: role == "combobox",
              "command search did not focus")
        self.action("type", "lock")
        time.sleep(.22)
        self.report["controls"]["lockSearch"] = self.js("""({
          query:document.activeElement.value,
          results:[...document.querySelectorAll('[role=option]')].map(e=>e.textContent.trim())
        })""")
        self.snapshot("lock-search")
        self.action("key", "Escape")
        self.report["menus"]["stale-copy"] = self.copy("Source Near", "stale")
        before = self.outline()
        self.open_for("Source Near")
        self.choose("Delete", False)
        until(self.outline, lambda rows: ["Frame A", "Source Near"] not in rows, "source was not deleted")
        self.paste("removed-source", "Source Near", "Frame B", "pointer", may_noop=True)
        self.action("key", "Meta+z")
        until(self.outline, lambda rows: rows == before, "could not undo the source deletion")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out", type=Path)
    cli.add_argument("--width", choices=("wide", "narrow"))
    args = cli.parse_args()
    for width in ("wide", "narrow"):
        if args.width and args.width != width:
            continue
        ref = ContainerReference(args.out / width, width == "narrow")
        try:
            ref.run()
        except Exception:
            ref.snapshot("failure")
            raise
        finally:
            ref.close()
