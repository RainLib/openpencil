#!/usr/bin/env python3
"""Run Layers replacement through CanvasKit, File Save and a cold reopen."""

import argparse
from copy import deepcopy
import json
from pathlib import Path

from editor_menus_replay import NARROW, WIDE, ZOOM_100, ZOOM_MENU, ZOOM_TRIGGER
from goodies_asset_center_replay import ROOT, preview_pixels, until
from layer_copy_as_replay import OPENER, PARENT, box
from layer_menu_clipboard_replay import COPY, PASTE
from layer_paste_viewport_replay import ViewportReplay

FIXTURE = ROOT / "docs/testing/fixtures/layer-paste-replace.op"
REPLACE = 71_262
PREFIX = ("Wide", "Narrow")


def label(page, name):
    return f"{PREFIX[page]} {name}"


def test_pages(path):
    doc = json.loads(FIXTURE.read_text())
    base = doc["children"]
    doc["children"] = []
    doc["pages"] = []
    for i, name in enumerate(PREFIX):
        children = deepcopy(base)
        work = list(children)
        while work:
            node = work.pop()
            node["id"] = f"r57-{i}-{node['id']}"
            node["name"] = label(i, node["name"])
            work.extend(node.get("children", ()))
        doc["pages"].append({"id": f"r57-{i}", "name": name, "children": children})
    path.write_text(json.dumps(doc, indent=2) + "\n")
    return path


def group(doc, page, nested):
    nodes = doc["pages"][page]["children"]
    return nodes[3]["children"] if nested else nodes


def color_box(image, area, fill):
    x, y, right, bottom = map(round, area)
    stride = right - x
    data = preview_pixels(image, (x, y, right, bottom))
    n = len(data) // (stride * (bottom - y))
    rgb = bytes.fromhex(fill.lstrip("#"))
    assert n in (3, 4)
    points = [(x + i % stride, y + i // stride) for i in range(len(data) // n)
              if data[i * n:i * n + 3] == rgb]
    assert len(points) > 20, (image, area, fill, len(points))
    xs, ys = zip(*points)
    return [min(xs), min(ys), max(xs) + 1, max(ys) + 1]


class ReplaceReplay(ViewportReplay):
    def activate_page(self, page):
        x, y, w, _ = box(self.ui(), 1000)
        self.click(x + w / 2, y + 52 + 32 * page)
        self.row(label(page, "Replace Frame"))

    def deny(self, row, tag, doc, env, ordinary=False):
        self.root(row)
        assert self.disabled(REPLACE)
        if ordinary:
            assert not self.disabled(PASTE), "R53 ordinary Paste lost a supported case"
        self.shot(tag, env)
        self.click_id(REPLACE)
        assert box(self.ui(), PARENT)
        self.key("Escape")
        self.close_parent(row)
        self.doc_is(doc, f"{tag} wrote to the document")
        self.receipts[tag] = {"disabled": True, "unchanged": True, "focus": row}

    def guards(self):
        self.resize(NARROW)
        self.activate_page(1)
        source, target, frame, root = [self.row(label(1, name)) for name in
                                      ("Nested Source", "Nested Target", "Replace Frame", "Root Source")]
        old = self.document()
        self.select(target)
        self.key("ArrowRight")
        nudge = deepcopy(old)
        group(nudge, 1, True)[1]["x"] += 1
        self.doc_is(nudge, "actual seed edit did not reach the daemon")
        self.deny(target, "820-empty", nudge, NARROW)
        self.key("Meta+z")
        self.doc_is(old, "disabled empty clipboard action added history")
        self.root(root)
        self.invokes(COPY, "pointer", root)
        self.deny(target, "820-cross-group", old, NARROW, ordinary=True)

        self.root(source)
        self.invokes(COPY, "keyboard", source)
        for row, name, nested, index in ((target, "target", True, 1), (frame, "parent", False, 3),
                                          (source, "source", True, 2)):
            self.choose_named(row, "Toggle Lock")
            locked = until(self.document, lambda doc: group(doc, 1, nested)[index].get("locked") is True,
                           f"actual fixture {name} lock did not land")
            self.deny(target, f"820-locked-{name}", locked, NARROW)
            self.key("Meta+z")
            self.doc_is(old, f"disabled locked-{name} action added history")

        self.choose_named(source, "Delete")
        erased = group(old, 1, True)[2]["id"]
        deleted = until(self.document, lambda doc: all(n["id"] != erased for n in group(doc, 1, True)),
                        "actual fixture source deletion did not land")
        self.deny(target, "820-deleted-source", deleted, NARROW)
        self.key("Meta+z")
        self.doc_is(old, "disabled stale-source action added history")
        assert self.js("layerClipboardCalls.length") == 0

    def case(self, page, nested, env, gesture):
        kind = "Nested" if nested else "Root"
        tag = f"{env['w']}-{kind.lower()}"
        source = self.row(label(page, kind + " Source"))
        target = self.row(label(page, kind + " Target"))
        self.fit(target)
        self.click_id(ZOOM_TRIGGER)
        self.wait_id(ZOOM_100)
        self.click_id(ZOOM_100)
        self.gone(ZOOM_MENU)
        zoom = self.zoom_percent()
        baseline = self.document()
        old, src = group(baseline, page, nested)[1:3]
        self.select(source)
        area = self.aperture()
        before = self.shot(tag + "-before", env)
        old_color = old["fill"][0]["color"]
        old_box = color_box(before, area, old_color)

        self.root(source)
        copy = self.invokes(COPY, "pointer", source)
        self.doc_is(baseline, "ordinary copy altered the fixture")
        menu = self.root(target)
        assert not self.disabled(REPLACE)
        assert [menuname(menu, i) for i in (COPY, OPENER, PASTE, REPLACE)] == [
            "Copy", "Copy as", "Paste", "Paste to replace"]
        assert box(menu, PASTE)[1] + box(menu, PASTE)[3] == box(menu, REPLACE)[1]
        self.shot(tag + "-menu", env)
        trace = self.invokes(REPLACE, gesture, source)
        landed = until(self.document, lambda doc: group(doc, page, nested)[1]["id"] != old["id"],
                       "replacement did not reach the actual target slot")
        clone = group(landed, page, nested)[1]
        assert clone["id"] not in (old["id"], src["id"])
        xy = [68.0, 110.0] if nested else [102.0, 141.0]
        wanted = deepcopy(baseline)
        group(wanted, page, nested)[1] = {**src, "id": clone["id"], "x": xy[0], "y": xy[1]}
        assert landed == wanted, (clone, group(wanted, page, nested)[1])
        selected, = self.selected()
        assert selected not in (source, target) and not box(self.ui(), target)
        assert self.zoom_percent() == zoom
        self.shot(tag + "-selected", env)

        eye = self.js(f"""document.querySelector('[data-op-a11y-id="{source}"]')
                         .querySelector('[role=button]').dataset.opA11yId""")
        self.key("Tab")
        self.focus(eye)
        assert self.selected() == [selected]
        self.key("Meta+z")
        self.doc_is(baseline, "one Undo must restore the removed editable target")
        until(self.selected, lambda ids: ids == [target], "Undo did not restore target selection")
        self.shot(tag + "-undo", env)
        self.key("Meta+Shift+z")
        self.doc_is(landed, "Redo did not restore the same replacement and id")
        until(self.selected, lambda ids: ids == [selected], "Redo did not select the clone")

        # Select the untouched source for both pixel observations so the
        # replacement's small bounding corner is not under resize handles.
        self.select(source)
        painted = self.shot(tag + "-fill", env)
        new_box = color_box(painted, [old_box[0] - 3, old_box[1] - 3,
                                      old_box[2] + 3, old_box[3] + 3], src["fill"][0]["color"])
        assert all(abs(a - b) <= 1 for a, b in zip(old_box[:2], new_box[:2])), (old_box, new_box)
        self.doc_is(landed, "view observations changed the replacement")
        assert self.zoom_percent() == zoom and self.js("layerClipboardCalls.length") == 0
        receipt = {"viewport": env, "copy": copy, "replace": trace, "zoom": zoom, "nested": nested,
                   "target": old, "source": src, "clone": clone, "sourceRow": source, "cloneRow": selected,
                   "tabEye": eye, "rasterVisibleBounds": {"before": old_box, "after": new_box},
                   "singleUndoRedo": True, "clipboardHostCalls": 0}
        self.receipts[tag] = receipt
        print(tag, xy, clone["id"], "focus", source, "selected", selected, "pixels", old_box, new_box, flush=True)
        return receipt

    def run(self):
        self.guards()
        out = []
        for i, env in enumerate((WIDE, NARROW)):
            self.resize(env)
            self.activate_page(i)
            out.append([self.case(i, False, env, "pointer" if i == 0 else "keyboard"),
                        self.case(i, True, env, "keyboard" if i == 0 else "pointer")])
        return out

    def reopen(self, pages, cases):
        assert self.document()["pages"] == pages
        for i, group_cases in enumerate(cases):
            env = (WIDE, NARROW)[i]
            self.resize(env)
            self.activate_page(i)
            for case in group_cases:
                row, nested = case["cloneRow"], case["nested"]
                base = self.document()
                self.root(row)
                assert self.disabled(REPLACE)
                self.key("Escape")
                self.close_parent(row)
                assert group(base, i, nested)[1] == case["clone"]
                wanted = deepcopy(base)
                edited = group(wanted, i, nested)[1]
                edited["x"] += 1
                self.key("ArrowRight")
                self.doc_is(wanted, "saved replacement was not editable in the new process")
                tag = f"{env['w']}-cold-edit-{'nested' if nested else 'root'}"
                self.shot(tag, env)
                self.key("Meta+z")
                self.doc_is(base, "one Undo must reverse the cold-edit nudge")
                self.receipts[tag] = {"loaded": case["clone"], "editableX": edited["x"], "oneUndo": True}
        print("fresh daemon and profile reopened and edited all four saved replacements", flush=True)


def menuname(ui, ident):
    return ui["ids"][str(ident)]["name"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    args = parser.parse_args()
    args.headless = True
    ready = tuple(label(i, "Replace Frame") for i in range(2))
    first = ReplaceReplay(args)
    try:
        first.prepare(test_pages(first.output / "source.op"), ready)
        cases = first.run()
        pages = first.save()
    finally:
        first.close()
    args.out /= Path("reopened")
    cold = ReplaceReplay(args)
    try:
        cold.prepare(first.file, ready)
        cold.reopen(pages, cases)
    finally:
        cold.close()
