#!/usr/bin/env python3
"""Measure Frame selection on fresh anonymous Pen layers and their own Copy receipts."""

import argparse
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_menu_clipboard_reference import STATE
from layer_menu_order_reference import SNAPSHOT
from layer_parent_menu_reference import LayerParentReference, OBSERVE
from layer_paste_container_reference import hierarchy
from layer_paste_replace_reference import DESIGN, ReplaceReference
from layer_paste_viewport_reference import bounds

ITEM = "Frame selection"
BACK = ("Root Behind", "Rectangle", (482, 126), (515, 150))


class FrameSelectionReference(LayerParentReference):
    rotation = staticmethod(ReplaceReference.rotation)
    set_rotation = ReplaceReference.set_rotation

    def setup(self):
        self.prepare()
        assert all(self.js(probe) for probe in (SNAPSHOT, STATE, OBSERVE))
        for design in (BACK, *DESIGN):
            self.draw_named(*design)
        self.action("resize", self.env)
        until(lambda: self.js("[innerWidth,innerHeight,devicePixelRatio]"),
              lambda value: value == list(self.env.values()), "incorrect viewport")
        self.report.update(viewport=self.env, original=self.outline())
        self.snapshot("scratch")
        self.save(self.report)

    def receipt(self, name, tag):
        self.select_row(name)
        return self.node_receipt(tag)

    def case(self, tag, names, trigger, keyboard, modifiers=8, required=True):
        original = self.outline()
        before = {name: self.receipt(name, f"{tag}-{i}-before") for i, name in enumerate(names)}
        self.select_row(names[0])
        for name in names[1:]:
            self.click(self.row(name), modifiers=modifiers)
        sample = self.sample()
        if set(self.selected()) != set(names) and not required:
            self.report["cases"][tag] = {"unavailableCohort": self.selected(), "before": before,
                                         "expected": names, "actual": hierarchy(sample)}
            self.snapshot(tag + "-unavailable")
            self.save(self.report)
            return
        until(self.selected, lambda labels: set(labels) == set(names), f"incorrect selection for {tag}")
        self.snapshot(tag + "-before")
        open_trace = self.at(trigger, 199)
        menu = self.observe()
        parent, = menu["roots"]
        item, = [row for row in parent["rows"] if row["text"].startswith(ITEM)]
        assert {r["label"] for r in menu["selected"]} == set(names)
        self.snapshot(tag + "-menu")
        record = {"names": names, "trigger": trigger, "before": before, "outline": original,
                  "menu": menu, "open": open_trace, "keyboard": keyboard, "item": item}
        self.report["cases"][tag] = record
        self.save(self.report)
        if item["disabled"]:
            assert not required
            record["escape"] = self.close_root()
            self.save(self.report)
            return
        if keyboard:
            self.focus_item(ITEM)
            trace = self.observe_action("keydown", lambda: self.action("key", "Enter"))
        else:
            p = self.point("[role=menuitem]", ITEM)
            trace = self.observe_action("pointerdown", lambda: self.click(p))
        until(self.observe, lambda s: not s["roots"], "Frame selection did not close")
        sample = self.sample()
        after = hierarchy(sample)
        self.snapshot(tag + "-after")
        focused = [i for i, row in enumerate(after) if row["focus"]]
        picked = [row["path"] for row in after if row["selected"]]
        assert len(picked) == 1 and picked[0][-1] not in names
        result = self.node_receipt(tag + "-frame")
        assert result["node"]["type"] == "frame"
        record.update(result=result, activate=trace, after=after, focus=focused,
                      inspector=bounds(sample), active=sample["active"])
        self.save(self.report)
        self.action("key", "Meta+z")
        until(self.outline, lambda outline: outline == original, "one Undo did not restore the hierarchy")
        record["undoSelection"] = self.selected()
        self.snapshot(tag + "-undo")
        restored = {name: self.receipt(name, f"{tag}-{i}-undo") for i, name in enumerate(names)}
        record["oneUndo"] = all(before[name]["node"] == restored[name]["node"] for name in names)
        assert record["oneUndo"], restored
        self.save(self.report)
        node = result["node"]
        print(tag, picked[0], [node.get(k) for k in ("x", "y", "width", "height", "layout")],
              [(n["name"], n.get("x"), n.get("y"), n.get("rotation", 0)) for n in node["children"]],
              "focus", sample["active"]["role"], sample["active"]["label"],
              "undo selection", record["undoSelection"], flush=True)

    def run(self):
        self.setup()
        narrow = self.env["w"] == 820
        self.case("single-root", ["Root Target"], "Root Target", narrow)
        self.case("root-forward", ["Root Source", "Root Target"], "Root Target", narrow)
        self.case("root-reverse", ["Root Target", "Root Source"], "Root Source", not narrow)
        self.case("same-frame", ["Nested Source", "Nested Target"], "Nested Target", not narrow)
        self.case("nonadjacent", ["Root Source", "Root Neighbor"], "Root Source", narrow,
                  modifiers=4, required=False)
        self.case("complex-with-neighbor", ["Root Neighbor", "Replace Frame"], "Replace Frame",
                  narrow, required=False)
        self.set_rotation("Root Target", 90)
        time.sleep(.2)
        self.case("rotated", ["Root Target"], "Root Target", narrow, required=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--width", choices=("wide", "narrow"), required=True)
    args = parser.parse_args()
    probe = FrameSelectionReference(args.out, args.width == "narrow")
    try:
        probe.run()
    except Exception:
        probe.snapshot("failure")
        raise
    finally:
        probe.close()
