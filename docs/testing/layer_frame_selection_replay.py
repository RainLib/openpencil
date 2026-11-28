#!/usr/bin/env python3
"""Frame real Layers selections through CanvasKit and reopen the saved result."""

import argparse
from copy import deepcopy
import json
from pathlib import Path

from editor_menus_replay import NARROW, WIDE, ZOOM_MENU, ZOOM_SELECTION, ZOOM_TRIGGER
from goodies_asset_center_replay import ROOT, until
from layer_copy_as_replay import PARENT, box, labeled
from layer_paste_replace_replay import color_box
from layer_paste_viewport_replay import ViewportReplay

FIXTURE = ROOT / "docs/testing/fixtures/layer-frame-selection.op"
FRAME = 71_266
VIEWS = (WIDE, NARROW)
KINDS = ("Wide", "Narrow")


def label(page, name):
    return name if name == "Frame 1" else f"{KINDS[page]} {name}"


def test_pages(path):
    doc = json.loads(FIXTURE.read_text())
    base = doc.pop("children")
    doc.update(pages=[], children=[])
    for i, name in enumerate(KINDS):
        children = deepcopy(base)
        work = list(children)
        while work:
            node = work.pop()
            node["id"] = f"r65-{i}-{node['id']}"
            node["name"] = label(i, node["name"])
            work.extend(node.get("children", ()))
        doc["pages"].append({"id": f"r65-{i}", "name": name, "children": children})
    path.write_text(json.dumps(doc, indent=2) + "\n")
    return path


def siblings(doc, page, nested):
    root = doc["pages"][page]["children"]
    return root[0]["children"] if nested else root


class FrameReplay(ViewportReplay):
    def activate_page(self, page):
        x, y, w, _ = box(self.ui(), 1000)
        self.click(x + w / 2, y + 52 + 32 * page)
        self.row(label(page, "Existing Frame"))

    def select_cohort(self, rows):
        self.select(rows[0])
        if len(rows) == 2:
            self.click_id(rows[1], move_only=True)
            self.browser("down", 8)  # CDP Shift while pressing the second row.
            self.browser("up", 8)
        until(self.selected, lambda ids: set(ids) == set(rows), "trusted click cohort did not land")

    def frame_fit(self):
        self.click_id(ZOOM_TRIGGER)
        self.wait_id(ZOOM_SELECTION)
        self.click_id(ZOOM_SELECTION)
        self.gone(ZOOM_MENU)
        return self.zoom_percent()

    def deny(self, row, tag, doc):
        self.root(row)
        assert self.disabled(FRAME), tag
        self.shot(tag, NARROW)
        self.click_id(FRAME)
        assert box(self.ui(), PARENT)
        self.key("Escape")
        self.close_parent(row)
        self.doc_is(doc, f"{tag} wrote to the document")
        self.receipts[tag] = {"disabled": True, "unchanged": True, "focus": row}

    def guards(self):
        self.resize(NARROW)
        self.activate_page(1)
        parent = self.row(label(1, "Existing Frame"))
        child = self.row(label(1, "Nested Source"))
        rotated = self.row(label(1, "Frame 1"))
        baseline = self.document()
        self.deny(rotated, "820-rotated-disabled", baseline)
        self.deny(parent, "820-container-disabled", baseline)
        for which, locked_row in (("leaf", child), ("parent", parent)):
            self.choose_named(locked_row, "Toggle Lock")
            locked = until(self.document, lambda doc: (
                siblings(doc, 1, True)[2] if which == "leaf" else siblings(doc, 1, False)[0]
            ).get("locked") is True, f"real {which} lock did not land")
            self.deny(child, f"820-locked-{which}", locked)
            self.key("Meta+z")
            self.doc_is(baseline, f"disabled locked {which} added history")
        assert self.js("layerClipboardCalls.length") == 0

    def expanded(self, row):
        return self.ui()["ids"][str(row)].get("expanded")

    def level(self, row):
        return int(self.js(f"""document.querySelector('[data-op-a11y-id="{row}"]').getAttribute('aria-level')"""))

    def expand(self, row, nested):
        if self.expanded(row) == "false":
            x, y, _, h = box(self.ui(), row)
            self.click(x + (31 if nested else 19), y + h / 2)
        until(lambda: self.expanded(row), lambda value: value == "true", "frame did not expand")

    def case(self, page, nested, single, mode, reverse=False):
        env = VIEWS[page]
        kind = "Nested" if nested else "Root"
        tag = f"{env['w']}-{kind.lower()}" + ("-single" if single else "")
        names = [label(page, kind + " Target")]
        if not single:
            names += [label(page, kind + " Source")]
        rows = list(map(self.row, names))
        cohort = rows[::(-1 if reverse else 1)]
        self.select_cohort(cohort)
        zoom = self.frame_fit()
        assert set(self.selected()) == set(cohort)
        original = self.document()
        area = self.aperture()
        start = 1 if nested else 2
        old = siblings(original, page, nested)[start:start + len(names)]
        assert [node["name"] for node in old] == names
        self.shot(tag + "-before", env)
        # Same unrelated selection on both rasters, so shape and frame
        # selection outlines do not hide different edge pixels.
        sentinel = self.row(label(page, kind + " Front"))
        self.select(sentinel)
        neutral_before = self.shot(tag + "-pixels-before", env)
        paint_before = [color_box(neutral_before, area, node["fill"][0]["color"]) for node in old]
        self.select_cohort(cohort)

        menu = self.root(cohort[-1])
        assert "Frame selection" == menu["ids"][str(FRAME)]["name"] and not self.disabled(FRAME)
        group = labeled(menu, "menuitem", "Group Selection")
        component = labeled(menu, "menuitem", "Create Component")
        x, y, w, h = box(menu, FRAME)
        assert h == 28 and box(menu, group)[1] + box(menu, group)[3] == y
        component_top = box(menu, component)[1]
        # Preserve the existing Boolean rows when eligible; they share
        # the structure group, followed by the usual component divider.
        group_rows = sorted(row["box"][1] for row in menu["ids"].values()
                            if row["role"] == "menuitem" and y <= row["box"][1] < component_top)
        assert group_rows == [y + i * h for i in range(len(group_rows))]
        assert component_top - (group_rows[-1] + h) == 9
        self.shot(tag + "-menu", env)
        assert set(self.selected()) == set(cohort)
        if mode == "keyboard":
            self.focus_parent_item(FRAME)
            self.shot(tag + "-keyboard-focus", env)
        if mode == "semantic":
            self.js(f"""(document.querySelector('[data-op-a11y-id="{FRAME}"]').click(),true)""")
            trace = {"mode": "semantic"}
        else:
            trace = self.record("keydown" if mode == "keyboard" else "mousedown",
                                lambda: self.key("Enter") if mode == "keyboard" else self.click_id(FRAME))
        landed = until(self.document, lambda doc: siblings(doc, page, nested)[start]["type"] == "frame",
                       "the authoritative file did not acquire a frame")
        wrap = siblings(landed, page, nested)[start]
        assert wrap["id"] not in [node["id"] for node in old]
        xywh = [18.25, 31.5, 103.0, 126.0] if nested else (
            [87.25, 121.5, 53, 60] if single else [30.25, 60.5, 110.0, 121.0])
        local = [(49.0, 73.0), (0, 0)] if nested else (
            [(0, 0)] if single else [(57.0, 61.0), (0, 0)])
        children = [{**node, "x": cx, "y": cy} for node, (cx, cy) in zip(old, local)]
        expected = deepcopy(original)
        expected_wrap = dict(zip(("x", "y", "width", "height"), xywh))
        name = "Frame 3" if nested else "Frame 2"
        expected_wrap.update(type="frame", id=wrap["id"], name=name, layout="none", children=children)
        siblings(expected, page, nested)[start:start + len(names)] = [expected_wrap]
        assert expected == landed, (expected_wrap, wrap)
        new_row = self.row(name)
        settled = self.focus(new_row)
        self.gone(PARENT)
        if mode != "semantic":
            final = trace["frames"][-1]
            assert final["focus"] == new_row and final["parent"] is None and final["child"] is None, final
        else:
            trace["focus"] = new_row
        assert settled["ids"][new_row]["selected"] == "true" and self.expanded(new_row) == "false"
        assert self.level(new_row) == (2 if nested else 1)
        assert all(box(settled, row) is None for row in rows)
        self.shot(tag + "-selected", env)
        self.select(sentinel)
        neutral_after = self.shot(tag + "-pixels-after", env)
        paint_after = [color_box(neutral_after, area, node["fill"][0]["color"]) for node in old]
        assert all(abs(a - b) <= 1 for p, q in zip(paint_before, paint_after) for a, b in zip(p, q)), (
            paint_before, paint_after)
        assert self.zoom_percent() == zoom and self.aperture() == area
        self.select(new_row)
        self.expand(new_row, nested)
        assert [self.row(name) for name in names] == rows  # Existing semantic IDs survive reparenting.
        assert all(self.level(row) == (3 if nested else 2) for row in rows)
        self.shot(tag + "-expanded", env)

        self.key("Meta+z")
        self.doc_is(original, "one Undo must restore the exact original sibling document")
        until(self.selected, lambda ids: set(ids) == set(cohort), "Undo did not select the original cohort")
        self.key("Meta+Shift+z")
        self.doc_is(landed, "Redo did not restore the same frame, children and IDs")
        until(self.selected, lambda ids: ids == [new_row], "Redo did not select the new frame")
        assert self.js("layerClipboardCalls.length") == 0
        self.receipts[tag] = {
            "trigger": cohort[-1], "clickOrder": cohort, "mode": trace, "frameRow": new_row, "viewport": env,
            "actualFrame": wrap, "itemCss": [x, y, w, h], "childRows": rows, "zoom": zoom,
            "rasterVisibleBounds": {"before": paint_before, "after": paint_after},
            "singleUndoRedo": True, "clipboardCalls": 0,
        }
        print(tag, mode, "actual Frame", xywh, "children", local, "focus", new_row, flush=True)
        return {"page": page, "nested": nested, "frame": wrap, "row": new_row}

    def run(self):
        self.guards()
        cases = []
        for page, env in enumerate(VIEWS):
            self.resize(env)
            self.activate_page(page)
            if page == 0:
                single = self.case(page, False, True, "semantic")
                self.key("Meta+z")
                until(self.document, lambda d: all(n["id"] != single["frame"]["id"]
                                                     for n in siblings(d, page, False)),
                      "single sample should leave the fixture for adjacent siblings")
            cases.append(self.case(page, False, False, "pointer" if page == 0 else "keyboard", page == 0))
            cases.append(self.case(page, True, False, "keyboard" if page == 0 else "pointer", page == 1))
        return cases

    def reopen(self, pages, cases):
        assert self.document()["pages"] == pages
        for case in cases:
            page, nested, wrap = case["page"], case["nested"], case["frame"]
            env = VIEWS[page]
            self.resize(env)
            self.activate_page(page)
            row = self.row(wrap["name"])
            assert row == case["row"]
            self.expand(row, nested)
            first_child = self.row(wrap["children"][0]["name"])
            self.select(first_child)
            before = self.document()
            expected = deepcopy(before)
            edited = next(n for n in siblings(expected, page, nested) if n["id"] == wrap["id"])
            assert edited == wrap
            edited["children"][0]["x"] += 1
            self.key("ArrowRight")
            self.doc_is(expected, "saved Frame must still contain editable rectangles")
            tag = f"{env['w']}-cold-edit-{'nested' if nested else 'root'}"
            self.shot(tag, env)
            self.key("Meta+z")
            self.doc_is(before, "one Undo should reverse the persisted child's actual keyboard edit")
            self.receipts[tag] = {"frame": wrap["id"], "editableX": edited["children"][0]["x"], "oneUndo": True}
        print("fresh daemon and browser profile reopened and edited children in all four Frames", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    args = parser.parse_args()
    args.headless = True
    ready = tuple(label(i, "Existing Frame") for i in range(2))
    first = FrameReplay(args)
    try:
        first.prepare(test_pages(first.output / "source.op"), ready)
        cases = first.run()
        pages = first.save()
    finally:
        first.close()
    args.out /= Path("reopened")
    cold = FrameReplay(args)
    try:
        cold.prepare(first.file, ready)
        cold.reopen(pages, cases)
    finally:
        cold.close()
