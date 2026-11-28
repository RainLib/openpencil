#!/usr/bin/env python3
"""Replay viewport-aware Layers paste, guards, and editable save/reopen."""

import argparse
from copy import deepcopy
import json
import math
from pathlib import Path

from editor_menus_replay import NARROW, WIDE, ZOOM_100, ZOOM_MENU, ZOOM_TRIGGER
from goodies_asset_center_replay import preview_pixels, until
from layer_copy_as_replay import PARENT, box, labeled
from layer_menu_clipboard_replay import COPY, FIXTURE, PASTE, DocumentClipboardReplay

CANVAS, TOOLBAR = 4000, 3000


def roots(doc, page):
    return doc["pages"][page]["children"]


def synthetic_fixture(path):
    doc = json.loads(FIXTURE.read_text())
    narrow = deepcopy(doc["pages"][0])
    narrow.update(id="r49-narrow", name="Narrow root")
    for node in narrow["children"]:
        node["id"] = "narrow-" + node["id"]
        if node["name"] != "Rectangle":
            node["name"] = "Narrow " + node["name"]
    doc["pages"].insert(1, narrow)
    path.write_text(json.dumps(doc, indent=2) + "\n")
    return path


class ViewportReplay(DocumentClipboardReplay):
    def save(self):
        # The long gesture replay can fill Chromium's Resource Timing
        # buffer. Clear only that observation buffer before the real Save.
        assert self.js("(performance.clearResourceTimings(),true)")
        return super().save()

    def activate_page(self, page):
        x, y, w, _ = box(self.ui(), 1000)
        self.click(x + w / 2, y + 52 + 32 * page)
        mark = ("Ellipse", "Narrow Ellipse", "Outside reference")[page]
        self.row(mark)
        if page == 0:
            until(self.ui, lambda u: not labeled(u, "treeitem", "Outside reference"),
                  "root page did not open")

    def aperture(self):
        ui = self.ui()
        x, y, w, h = box(ui, CANVAS)
        tool_x, _, tool_w, _ = box(ui, TOOLBAR)
        return (tool_x + tool_w + 8, y, x + w, y + h)

    def drag(self, start, end):
        self.move(*start)
        self.input("mouse", "down", "--button", "left")
        for i in range(1, 5):
            self.move(*(start[k] + (end[k] - start[k]) * i / 4 for k in range(2)))
        self.input("mouse", "up", "--button", "left")
        self.js("new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)))")

    def pan(self, dx, dy):
        l, top, r, bottom = self.aperture()
        x, y = (l + r) / 2, (top + bottom) / 2
        count = max(1, math.ceil(abs(dx) / (r - l - 24)), math.ceil(abs(dy) / (bottom - top - 150)))
        self.key("h")
        for i in range(count):
            sx = round((i + 1) * dx / count) - round(i * dx / count)
            sy = round((i + 1) * dy / count) - round(i * dy / count)
            a = (round(x - sx / 2), round(y - sy / 2))
            self.drag(a, (a[0] + sx, a[1] + sy))
        self.key("v")

    def camera_ruler(self, page, target):
        self.select(target)
        base = self.document()
        l, _, r, _ = self.aperture()
        a = (round((l + r) / 2) - 22, 458)
        b = (a[0] + 46, a[1] + 54)
        ids = {n["id"] for n in roots(base, page)}
        self.key("r")
        self.drag(a, b)
        drawn = until(self.document, lambda d: len(roots(d, page)) == len(ids) + 1,
                      "actual canvas ruler was not drawn")
        fresh = next(n for n in roots(drawn, page) if n["id"] not in ids)
        assert fresh["type"] == "rectangle" and fresh["width"] > 0 and fresh["height"] > 0
        z = ((b[0] - a[0]) / fresh["width"] + (b[1] - a[1]) / fresh["height"]) / 2
        origin = [a[0] - fresh["x"] * z, a[1] - fresh["y"] * z]
        self.key("v")
        self.key("Meta+z")
        self.doc_is(base, "undoing the camera ruler must not change the document")
        return {"origin": origin, "zoom": z, "ruler": fresh, "drag": [a, b]}

    def position(self, node, camera):
        z = camera["zoom"]
        x, y = camera["origin"]
        return [x + node["x"] * z, y + node["y"] * z, node["width"] * z, node["height"] * z]

    def move_source(self, page, target, node, destination):
        camera = self.camera_ruler(page, target)
        b = self.position(node, camera)
        l, _, r, bottom = self.aperture()
        if destination == "above-window":
            dx, dy = (l + r - b[2]) / 2 - b[0], -75 - b[3] - b[1]
        else:
            x = r - 15 if destination == "partial" else r + 32
            dx, dy = x - b[0], (bottom - b[3]) / 2 - b[1]
        self.pan(dx, dy)
        return self.camera_ruler(page, target)

    def regular_copy(self, row, mode):
        self.root(row)
        return self.invokes(COPY, mode, row)

    def placement(self, env, page, source, target, source_node, mode, destination):
        camera = self.move_source(page, target, source_node, destination)
        self.select(target)
        l, t, r, b = self.aperture()
        initial = self.document()
        x, y, w, h = self.position(source_node, camera)
        if destination == "partial":
            assert l < x < r < x + w and t < y < b, (x, y, w, h)
        elif destination == "above-window":
            assert y + h < 0, (x, y, w, h)
        else:
            assert r < x < env["w"] and t < y and y + h < b, (x, y, w, h)
        tag = f"{env['w']}-{destination}"
        self.shot(tag + "-before", env)
        zoom = self.zoom_percent()
        self.root(target)
        assert not self.disabled(PASTE)
        self.shot(tag + "-menu", env)
        trace = self.invokes(PASTE, mode, target)
        landed = until(self.document, lambda d: len(roots(d, page)) == len(roots(initial, page)) + 1,
                       "paste did not insert exactly one clone")
        clone = roots(landed, page)[0]
        selected = until(self.selected, lambda ids: len(ids) == 1 and ids[0] != target,
                         "pasted clone is not the only selection")[0]
        assert clone["id"] != source_node["id"] and selected != source
        self.focus(target)
        expected = deepcopy(initial)
        new_node = {**source_node, "id": clone["id"], "x": clone["x"], "y": clone["y"]}
        if source_node["type"] == "rectangle":
            new_node["children"] = []
        roots(expected, page).insert(0, new_node)
        assert landed == expected
        screenshot = self.shot(tag + "-pasted", env)
        pasted_screen = self.position(clone, camera)
        centre = [(l + r) / 2, b / 2]
        if destination == "partial":
            assert [clone[k] for k in ("x", "y")] == [source_node[k] for k in ("x", "y")]
        else:
            assert [clone[k] for k in ("x", "y")] != [source_node[k] for k in ("x", "y")]
            assert all(abs(pasted_screen[k] + pasted_screen[k + 2] / 2 - centre[k]) < 1.5
                       for k in range(2)), (pasted_screen, centre)
            px, py = round(centre[0] + 16), round(centre[1] + 12)
            rgb = bytes.fromhex(source_node["fill"][0]["color"].lstrip("#"))
            assert preview_pixels(screenshot, (px, py, px + 1, py + 1))[:3] == rgb
        assert self.zoom_percent() == zoom and self.js("layerClipboardCalls.length") == 0
        self.key("Meta+z")
        self.doc_is(initial, "Undo must remove only the pasted node")
        assert self.selected() == [target]
        self.key("Meta+Shift+z")
        self.doc_is(landed, "Redo must restore the same id and placement")
        if destination == "partial":
            self.key("Meta+z")
            self.doc_is(initial, "leave only the relocated clone for persistence")
        receipt = {"viewport": env, "aperture": [l, t, r, b], "camera": camera,
                   "sourceScreen": [x, y, w, h], "pastedScreen": pasted_screen,
                   "expectedCentre": centre, "paste": trace, "clone": clone, "cloneRow": selected,
                   "targetRow": target, "oneUndoRedo": True, "zoomUnchanged": zoom}
        self.receipts[tag] = receipt
        print(tag, "source screen", receipt["sourceScreen"], "clone", [clone["x"], clone["y"]],
              "focus", target, "selected", selected, flush=True)
        return receipt

    def scenario(self, env, page):
        self.resize(env)
        self.activate_page(page)
        source_name, target_name = ("Rectangle", "Ellipse") if not page else (
            "Narrow Ellipse", "Rectangle")
        source, target = self.row(source_name), self.row(target_name)
        self.fit(target)
        self.click_id(ZOOM_TRIGGER)
        self.wait_id(ZOOM_100)
        self.click_id(ZOOM_100)
        self.gone(ZOOM_MENU)
        source_node = next(n for n in roots(self.document(), page) if n["name"] == source_name)
        self.receipts[f"{env['w']}-copy"] = self.regular_copy(source, "pointer")
        if page:
            self.placement(env, page, source, target, source_node, "pointer", "partial")
        return self.placement(env, page, source, target, source_node,
                              "keyboard" if page else "pointer",
                              "behind-inspector" if page else "above-window")

    def choose_named(self, row, name):
        self.root(row)
        if name in ("Rename", "Duplicate", "Toggle Lock", "Toggle Visibility"):
            self.open_layer_actions()
        action = labeled(self.ui(), "menuitem", name)
        assert action, name
        self.click_id(action)
        self.gone(PARENT)

    def guards(self):
        self.resize(NARROW)
        self.activate_page(2)
        source, target, parent = self.row("Ellipse"), self.row("Rectangle"), self.row("Frame 1")
        baseline = self.document()
        self.regular_copy(source, "pointer")
        for mode, row, action in (("locked-target", target, "Toggle Lock"),
                                  ("locked-parent", parent, "Toggle Lock"),
                                  ("deleted-source", source, "Delete")):
            self.choose_named(row, action)
            changed = until(self.document, lambda d: d != baseline, f"{action} never reached the document")
            self.root(target)
            assert self.disabled(PASTE), mode
            self.shot(mode, NARROW)
            self.click_id(PASTE)
            assert box(self.ui(), PARENT)
            self.key("Escape")
            self.close_parent(target)
            self.doc_is(changed, f"{mode} wrongly pasted")
            self.key("Meta+z")
            self.doc_is(baseline, f"{mode} left a phantom history entry")
            self.receipts[mode] = {"disabled": True, "wroteNothing": True, "focus": target}
            print(mode, "no write and no extra Undo", flush=True)
        assert self.js("layerClipboardCalls.length") == 0

    def reopen(self, pages, saved):
        self.resize(NARROW)
        assert self.document()["pages"] == pages
        for page, receipt in enumerate(saved):
            self.activate_page(page)
            clone = receipt["clone"]
            row = receipt["cloneRow"]
            self.root(row)
            assert self.disabled(PASTE)
            self.key("Escape")
            self.close_parent(row)
            initial = self.document()
            assert roots(initial, page)[0] == clone
            expected = deepcopy(initial)
            roots(expected, page)[0]["x"] += 1
            self.key("ArrowRight")
            self.doc_is(expected, "the fresh process could not edit the positioned clone")
            self.shot(f"reopened-{page}-edited", NARROW)
            self.key("Meta+z")
            self.doc_is(initial, "the fresh edit did not undo in one step")
            self.receipts[str(page)] = {"reopened": clone, "editedX": clone["x"] + 1}
        print("fresh daemon and browser retained both positions and edited both clones", flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon", type=Path, required=True)
    cli.add_argument("--bundle", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.set_defaults(headless=True)
    args = cli.parse_args()
    first = ViewportReplay(args)
    try:
        first.prepare(synthetic_fixture(first.output / "source.op"))
        first.guards()
        saved = [first.scenario(WIDE, 0), first.scenario(NARROW, 1)]
        pages = first.save()
    finally:
        first.close()
    args.out /= Path("reopened")
    cold = ViewportReplay(args)
    try:
        cold.prepare(first.file)
        cold.reopen(pages, saved)
    finally:
        cold.close()
