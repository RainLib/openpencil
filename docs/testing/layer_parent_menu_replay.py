#!/usr/bin/env python3
"""Replay the professional Layers parent and real operations in CanvasKit."""

import argparse
from copy import deepcopy
import json
from pathlib import Path

from editor_menus_replay import NARROW, WIDE, ZOOM_MENU, ZOOM_SELECTION, ZOOM_TRIGGER
from goodies_asset_center_replay import ROOT, preview_pixels, until
from layer_copy_as_replay import ACTIONS_CHILD, LAYER_ACTIONS, PARENT, box, center, labeled
from layer_menu_order_replay import MENU
from layer_paste_replace_replay import color_box
from layer_paste_viewport_replay import ViewportReplay

PLACE = 71_262
PASTE = 71_259


def workfile(path):
    doc = json.loads((ROOT / "docs/testing/fixtures/layer-paste-replace.op").read_text())
    doc["children"].insert(0, doc["children"].pop())
    for i in range(28):
        doc["children"].append({"type": "rectangle", "name": f"Scroll Ruler {i:02d}",
                                 "id": f"r61-ruler-{i}", "x": 840 + i * 12, "y": -1800,
                                 "width": 8, "height": 8})
    path.write_text(json.dumps(doc, indent=2) + "\n")
    return path


class ParentReplay(ViewportReplay):
    def at(self, row, x):
        _, y = center(box(self.ui(), row))
        self.right(x, y)
        ui = until(self.ui, lambda u: box(u, PARENT) and box(u, PARENT)[2] == 176.4375,
                   "Layers parent did not settle")
        px, py, w, h = box(ui, PARENT)
        assert abs(px - (x + 2)) < .06
        assert abs(py - min(y - 5, ui["bounds"]["h"] - h - 5)) < 1.1
        assert w == 176.4375
        return ui, [x, y]

    def measured_parent(self, row, tag, x, env):
        opened, pointer = self.at(row, x)
        root = box(opened, PARENT)
        rows = sorted((entry["box"][1], entry["name"], ident, entry["box"])
                      for ident, entry in opened["ids"].items() if entry["role"] == "menuitem")
        assert [r[1] for r in rows] == MENU, rows
        assert [r[3][3] for r in rows] == [28] * len(MENU)
        assert root[3] == 482 and rows[0][3][:2] == [root[0] + 4, root[1] + 4]
        groups = [rows[i + 1][0] - row[0] - 28 for i, row in enumerate(rows[:-1])]
        assert groups == [0, 0, 0, 9, 0, 9, 0, 0, 9, 9, 0, 9, 9, 0], groups
        self.shot(tag + "-menu", env)
        self.receipts[tag] = {"pointer": pointer, "box": root, "groups": groups, "rows": rows,
                              "disabled": [r[1] for r in rows if self.disabled(r[2])]}
        return opened

    def rgb(self, path, x, y):
        return list(preview_pixels(path, (int(x), int(y), int(x) + 1, int(y) + 1))[:3])

    def open_and_return(self, row, env):
        tag = str(env["w"])
        root = self.measured_parent(row, tag + "-center", 199, env)
        front = labeled(root, "menuitem", "Bring to Front")
        _, sy = center(box(root, row))
        hover = self.record("pointermove", lambda: self.move(*center(box(root, front))))
        assert hover["frames"][-1]["focus"] == front, hover["frames"][-1]
        snapshot = self.shot(tag + "-hover", env)
        x, y, _, _ = box(root, front)
        assert self.rgb(snapshot, x + 3, y + 14) == [59, 130, 246]
        assert self.rgb(snapshot, 22, sy) == [40, 55, 81]
        self.key("Escape")
        self.close_parent(row)
        self.measured_parent(row, tag + "-left", 83, env)
        self.key("Escape")
        self.close_parent(row)

        self.root(row)
        if env["w"] == 1298:
            self.key("End")
            self.focus(71_256)  # Settings is the new last root row.
            self.key("ArrowUp")
            self.focus(LAYER_ACTIONS)
            self.key("ArrowRight")
            expected_focus = 71_281
        else:
            self.click_id(LAYER_ACTIONS, move_only=True)
            expected_focus = LAYER_ACTIONS
        child = until(self.ui, lambda u: box(u, ACTIONS_CHILD) and box(u, ACTIONS_CHILD)[3] == 120,
                      "live actual child did not settle")
        self.focus(expected_focus)
        names = [child["ids"][str(i)]["name"] for i in range(71_281, 71_285)]
        assert names == ["Rename", "Duplicate", "Toggle Lock", "Toggle Visibility"]
        child_box = box(child, ACTIONS_CHILD)
        px, _, pw, _ = box(child, PARENT)
        assert abs(child_box[0] - (px + pw + 4)) < .05
        assert child_box[3] == 120
        self.shot(tag + "-tools", env)
        self.key("Escape")
        self.gone(ACTIONS_CHILD)
        self.focus(LAYER_ACTIONS)
        assert box(self.ui(), PARENT)
        self.key("Escape")
        self.close_parent(row)
        self.receipts[tag + "-tools"] = {"box": child_box, "names": names,
                                         "firstFocus": expected_focus, "twoEsc": [LAYER_ACTIONS, row]}

    def one_flip(self, frame, horizontal, env):
        tag = f"{env['w']}-flip-{'x' if horizontal else 'y'}"
        self.select(frame)
        self.click_id(ZOOM_TRIGGER)
        self.wait_id(ZOOM_SELECTION)
        self.click_id(ZOOM_SELECTION)
        self.gone(ZOOM_MENU)
        before = self.document()
        area = self.aperture()
        before_paint = self.shot(tag + "-before", env)
        original = color_box(before_paint, area, "#178C57")
        self.root(frame)
        ident = 71_264 if horizontal else 71_265
        assert not self.disabled(ident)
        gesture = "pointer" if horizontal == (env["w"] == 1298) else "keyboard"
        trace = self.invokes(ident, gesture, frame)
        wanted = deepcopy(before)
        flag = "flipX" if horizontal else "flipY"
        wanted["children"][0][flag] = True
        self.doc_is(wanted, "flip changed more than the selected Frame's axis flag")
        painted = self.shot(tag + "-after", env)
        result = color_box(painted, area, "#178C57")
        axis = 0 if horizontal else 1
        assert result[axis] >= original[axis] + 10 and abs(result[1 - axis] - original[1 - axis]) <= 1
        self.key("Meta+z")
        self.doc_is(before, "one Undo did not restore the entire frame")
        self.key("Meta+Shift+z")
        self.doc_is(wanted, "Redo did not restore the mirror")
        self.key("Meta+z")
        self.doc_is(before, "baseline after visual evidence")
        self.receipts[tag] = {"trace": trace, "sourcePixels": original, "mirroredPixels": result,
                              "exactSingleStep": True, "flag": flag}

    def menu_tools(self, row, env):
        old = self.document()
        tag = str(env["w"])
        for action, prop, value in (("Toggle Lock", "locked", True),
                                    ("Toggle Visibility", "visible", False),
                                    ("Rename", "name", "Renamed in Layer actions"),
                                    ("Duplicate", None, None)):
            self.root(row)
            active = self.open_layer_actions()
            item = labeled(active, "menuitem", action)
            assert item and not self.disabled(item)
            self.click_id(item)
            self.gone(ACTIONS_CHILD)
            self.gone(PARENT)
            if action == "Rename":
                self.key("Meta+a")
                self.input("type", "--text", value)
                self.key("Enter")
            if prop is not None:
                until(self.document, lambda d: d["children"][0].get(prop) == value, action + " did not write")
            else:
                until(self.document, lambda d: len(d["children"]) == len(old["children"]) + 1,
                      "Duplicate must add one editable node")
            self.shot(tag + "-operation-" + action.lower().replace(" ", "-"), env)
            self.key("Meta+z")
            self.doc_is(old, "existing " + action + " must remain undoable in one action")
        self.receipts[tag + "-existing-actions"] = ["lock", "visibility", "rename", "duplicate"]

    def group(self, target, source, env):
        before = self.document()
        self.select(source)
        self.move(*center(box(self.ui(), target)))
        self.browser("down", 8)
        self.browser("up", 8)
        until(self.selected, lambda ids: set(ids) == {target, source}, "live Shift-click range missing")
        self.root(target)
        ident = labeled(self.ui(), "menuitem", "Group Selection")
        assert ident and not self.disabled(ident)
        self.shot(f"{env['w']}-multi", env)
        self.focus_parent_item(ident)
        self.key("Enter")
        done = until(self.document, lambda d: len(d["children"]) + 1 == len(before["children"]), "group did not land")
        wanted = deepcopy(before)
        idx = next(i for i, n in enumerate(done["children"]) if n["type"] == "group")
        group = done["children"][idx]
        assert group["children"] == before["children"][idx:idx + 2]
        wanted["children"][idx:idx + 2] = [group]
        assert done == wanted
        self.key("Meta+z")
        self.doc_is(before, "group Undo changed its original cohort")
        self.receipts[str(env["w"]) + "-group"] = [n["id"] for n in group["children"]]

    def width(self, env):
        self.resize(env)
        frame, src, target, nested = [self.row(label) for label in
                                      ("Replace Frame", "Root Source", "Root Target", "Nested Target")]
        self.open_and_return(nested, env)
        for horizontal in (True, False):
            self.one_flip(frame, horizontal, env)
        self.menu_tools(frame, env)
        self.group(target, src, env)
        self.select(src)
        self.key("Meta+c")
        self.root(target)
        assert not self.disabled(PASTE) and not self.disabled(PLACE)
        self.key("Escape")
        self.close_parent(target)
        self.move(146, env["h"] - 200)
        self.browser("wheel", 1400)
        bottom = self.row("Scroll Ruler 27")
        _, y = center(box(self.ui(), bottom))
        assert y > env["h"]*.68
        opened = self.measured_parent(bottom, f"{env['w']}-bottom", 199, env)
        rb = box(opened, PARENT)
        assert rb[1] + rb[3] == env["h"] - 5
        self.key("Escape")
        self.close_parent(bottom)
        self.move(146, env["h"] - 200)
        self.browser("wheel", -1400)
        self.row("Replace Frame")
        assert self.js("layerClipboardCalls.length") == 0
        print(env["w"], "parent anchors, tone, two Esc, four existing ops, actual flips and group", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    args = parser.parse_args()
    args.headless = True
    replay = ParentReplay(args)
    try:
        replay.prepare(workfile(replay.output / "source.op"), ("Replace Frame",))
        for env in (WIDE, NARROW):
            replay.width(env)
    finally:
        replay.close()
