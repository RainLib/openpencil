#!/usr/bin/env python3
"""Observe Layers Paste to replace on disposable anonymous Pen rectangles."""

import argparse
import base64
import json
import math
from pathlib import Path
import re
import time

from goodies_asset_center_replay import until
from layer_copy_html_probe import own_text
from layer_menu_clipboard_reference import STATE
from layer_menu_order_reference import SNAPSHOT
from layer_paste_container_reference import ContainerReference, hierarchy
from layer_paste_viewport_reference import bounds

DESIGN = [
    ("Root Source", "Rectangle", (487, 180), (532, 218)),
    ("Root Target", "Rectangle", (520, 264), (573, 323)),
    ("Root Neighbor", "Rectangle", (492, 357), (524, 384)),
    ("Replace Frame", "Frame", (456, 458), (754, 723)),
    ("Nested Source", "Rectangle", (474, 489), (515, 522)),
    ("Nested Target", "Rectangle", (523, 562), (577, 615)),
    ("Nested Neighbor", "Rectangle", (482, 641), (517, 675)),
]
ITEM = "Paste to replace"


class ReplaceReference(ContainerReference):
    def setup(self):
        self.prepare()
        assert self.js(SNAPSHOT) and self.js(STATE)
        for entry in DESIGN:
            self.draw_named(*entry)
        for name, fill in (("Root Source", "E54937"), ("Root Target", "305DD9"),
                           ("Nested Source", "178C57"), ("Nested Target", "AA3DDD")):
            self.select_row(name)
            point = until(lambda: self.js("""(() => {
              const e=[...document.querySelectorAll('input')].find(e=>e.value.toUpperCase()==='CCCCCC');
              const b=e?.getBoundingClientRect();
              return b?.width && [b.x+b.width/2,b.y+b.height/2];
            })()"""), bool, "visible Fill hex field missing")
            self.click(point)
            self.action("key", "Meta+a")
            self.action("type", fill)
            self.action("key", "Enter")
            until(self.sample, lambda s: any(f["value"].upper() == fill for f in s["fields"]),
                  "scratch fill did not change")
        for name in ("Root Target", "Nested Source"):
            self.select_row(name)
            self.click(self.point("button", "Rotate 90° right"))
            until(self.sample, lambda s: self.rotation(s) != "0°", "rotation did not apply")
        self.action("resize", self.env)
        until(lambda: self.js("[innerWidth,innerHeight,devicePixelRatio]"),
              lambda value: value == list(self.env.values()), "viewport resize did not apply")
        assert self.outline() == [["Replace Frame"], ["Replace Frame", "Nested Neighbor"],
                                  ["Replace Frame", "Nested Target"], ["Replace Frame", "Nested Source"],
                                  ["Root Neighbor"], ["Root Target"], ["Root Source"]]
        self.report.update(viewport=self.env, outline=self.outline(), zoom=self.zoom())
        self.snapshot("scratch-setup")
        self.save(self.report)

    @staticmethod
    def rotation(sample):
        return [f["value"] for f in sample["fields"] if f["near"] == "X\nY"][2]

    def set_rotation(self, name, degrees):
        self.select_row(name)
        point = until(lambda: self.js(r"""(() => {
          const e=[...document.querySelectorAll('input')].find(e=>
            e.parentElement?.parentElement?.innerText==='X\nY' && e.value.endsWith('°'));
          const b=e?.getBoundingClientRect();
          return b?.width && [b.x+b.width/2,b.y+b.height/2];
        })()"""), bool, "visible rotation field missing")
        self.click(point)
        self.action("key", "Meta+a")
        self.action("type", str(degrees))
        self.action("key", "Enter")
        until(self.sample, lambda s: self.rotation(s) == f"{degrees}°", "rotation edit missed")

    def open_selected(self):
        # Locate the one selected row by ARIA state even when two rows now
        # have the same name. Do not inspect the editor's internal store.
        row, = [r for r in self.js("r40.rows()") if r["selected"] == "true"]
        x, y, w, h = row["box"]
        self.click([x + w * .65, y + h / 2], "right")
        self.point("[role=menuitem]", ITEM)

    def copy_selected(self, tag):
        self.open_selected()
        index = self.js("htmlClipboardAudit.writes.length")
        trace = self.choose("Copy", False)
        receipt, payload = own_text(self.js, self.out, tag, index)
        match = re.search(r'data-pen-node-clipboard="([A-Za-z0-9+/=]+)"', payload["text/html"])
        assert match, "normal Copy did not expose a scratch-layer receipt"
        node, = json.loads(base64.b64decode(match[1]))["remoteData"]["nodes"]
        assert payload["text/plain"] == f"Node ID: {node['id']}" and node["type"] == "rectangle"
        return {"receipt": receipt, "node": node, "trace": trace}

    def control_empty(self):
        self.open_for("Root Target")
        time.sleep(.17)
        before = self.sample()
        menu = self.js("r40.menu()")
        self.snapshot("empty-menu")
        writes = self.js("htmlClipboardAudit.writes.length")
        trace = self.choose(ITEM, False)
        after = self.sample()
        assert [(r["name"], r["selected"]) for r in before["rows"]] == [
            (r["name"], r["selected"]) for r in after["rows"]]
        assert self.outline() == self.report["outline"] and bounds(before) == bounds(after)
        assert self.js("htmlClipboardAudit.writes.length") == writes == 0
        self.report["controls"]["empty"] = {"menu": menu, "before": before,
                                              "after": after, "trace": trace}

    @staticmethod
    def visible_origin(node):
        # Pen's public clipboard expresses a corner anchor. Solve the four
        # displayed corners, independently of the result's authored origin.
        radians = math.radians(-node.get("rotation", 0))
        c, s = math.cos(radians), math.sin(radians)
        w, h = node["width"], node["height"]
        return [node["x"] + min(0, w*c, -h*s, w*c-h*s),
                node["y"] + min(0, w*s, h*c, w*s+h*c)]

    def run_case(self, tag, prefix, enter):
        source, target = f"{prefix} Source", f"{prefix} Target"
        initial = self.outline()
        target_state = self.select_row(target)
        target_clip = self.copy_selected(f"{tag}-old-target")
        source_state = self.select_row(source)
        source_clip = self.copy_selected(f"{tag}-source")
        self.open_for(target)
        time.sleep(.19)
        menu = self.js("r40.menu()")
        self.snapshot(f"{tag}-menu")
        trace = self.choose(ITEM, enter)
        sample = self.sample()
        after = hierarchy(sample)
        self.snapshot(f"{tag}-after")
        at = next(i for i, path in enumerate(initial) if path[-1] == target)
        source_at = next(i for i, path in enumerate(initial) if path[-1] == source)
        wanted = [*initial]
        wanted[at] = [*initial[at][:-1], source]
        assert [r["path"] for r in after] == wanted
        assert [i for i, n in enumerate(after) if n["selected"]] == [at]
        assert [i for i, n in enumerate(after) if n["focus"]] == [source_at]
        new = self.copy_selected(f"{tag}-replacement")
        original_row = self.js("r40.rows()")[source_at]
        x, y, w, h = original_row["box"]
        self.click([x + w * .65, y + h / 2])
        until(lambda: self.js("r40.rows()"),
              lambda rows: [i for i, n in enumerate(rows) if n["selected"] == "true"] == [source_at],
              "old source row could not be selected separately from replacement")
        original = self.copy_selected(f"{tag}-original-still-there")
        assert original["node"] == source_clip["node"], (original["node"], source_clip["node"])
        new_node, old_node = new["node"], target_clip["node"]
        assert new_node["id"] not in (old_node["id"], original["node"]["id"])
        assert {k: v for k, v in new_node.items() if k not in ("id", "x", "y")} == {
            k: v for k, v in original["node"].items() if k not in ("id", "x", "y")}
        origins = list(map(self.visible_origin, (old_node, new_node)))
        assert all(math.isclose(a, b, abs_tol=1e-8) for a, b in zip(*origins)), origins
        assert bounds(sample)[:2] == bounds(target_state)[:2]
        assert bounds(sample)[2:] == bounds(source_state)[2:]
        case = {"gesture": "enter" if enter else "pointer", "source": source_clip,
                "sourceInspector": source_state, "target": target_clip, "targetInspector": target_state,
                "before": initial, "menu": menu, "trace": trace, "after": after,
                "afterInspector": sample, "result": new, "originalAfter": original,
                "visibleOrigins": origins, "zoomAfter": self.zoom()}
        self.report["cases"][tag] = case
        self.save(self.report)
        print(tag, source_clip["node"], target_clip["node"], new and new["node"],
              "focus", sample["active"], "rows", after, flush=True)
        self.action("key", "Meta+z")
        until(self.outline, lambda path: path == initial, "one Undo did not restore the old target slot")
        restored = self.select_row(target)
        assert bounds(restored) == bounds(target_state) and self.rotation(restored) == self.rotation(target_state)
        case["undoInspector"] = restored
        case["undoTarget"] = self.copy_selected(f"{tag}-undo-target")
        assert case["undoTarget"]["node"] == target_clip["node"]
        self.snapshot(f"{tag}-undo")
        self.save(self.report)

    def run(self):
        self.setup()
        self.control_empty()
        self.run_case("root", "Root", self.env["w"] == 820)
        self.run_case("nested", "Nested", self.env["w"] != 820)
        self.set_rotation("Root Target", 0)
        self.run_case("straight", "Root", self.env["w"] != 820)
        self.set_rotation("Nested Target", 90)
        self.run_case("rotated-both", "Nested", self.env["w"] == 820)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out", type=Path)
    cli.add_argument("--width", choices=("wide", "narrow"), required=True)
    args = cli.parse_args()
    replay = ReplaceReference(args.out, args.width == "narrow")
    try:
        replay.run()
    except Exception:
        replay.snapshot("failure")
        raise
    finally:
        replay.close()
