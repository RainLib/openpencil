#!/usr/bin/env python3
"""Replay cross-frame Layers paste, its guards, and a cold editable reopen."""

import argparse
from copy import deepcopy
import json
from pathlib import Path

from editor_menus_replay import NARROW, WIDE
from goodies_asset_center_replay import ROOT, preview_pixels, until
from layer_copy_as_replay import PARENT, box
from layer_menu_clipboard_replay import COPY, PASTE
from layer_paste_viewport_replay import ViewportReplay

FIXTURE = ROOT / "docs/testing/fixtures/layer-paste-containers.op"
PREFIX = ("Wide", "Narrow")


def label(page, name):
    return f"{PREFIX[page]} {name}"


def make_pages(path):
    doc = json.loads(FIXTURE.read_text())
    authored = doc["children"]
    doc["children"] = []
    doc["pages"] = []
    for i, name in enumerate(PREFIX):
        children = deepcopy(authored)
        work = list(children)
        while work:
            node = work.pop()
            node["id"] = f"r53-{i}-{node['id']}"
            node["name"] = label(i, node["name"])
            work.extend(node.get("children", ()))
        doc["pages"].append({"id": f"r53-{i}", "name": name, "children": children})
    doc["editorMeta"] = {"activePageIndex": 0}
    path.write_text(json.dumps(doc, indent=2) + "\n")
    return path


def find_named(doc, page, name):
    work = list(doc["pages"][page]["children"])
    while work:
        node = work.pop(0)
        if node["name"] == label(page, name):
            return node
        work.extend(node.get("children", ()))
    raise AssertionError((page, name))


def count_swatch(image, area, hex_color):
    x, y, r, b = (round(v) for v in area)
    data = preview_pixels(image, (x, y, r, b))
    pitch = len(data) // ((r - x) * (b - y))
    rgb = bytes.fromhex(hex_color.lstrip("#"))
    assert pitch in (3, 4)
    return sum(data[i:i + 3] == rgb for i in range(0, len(data), pitch))


class ContainerReplay(ViewportReplay):
    def activate_page(self, page):
        x, y, w, _ = box(self.ui(), 1000)
        self.click(x + w / 2, y + 52 + 32 * page)
        self.row(label(page, "Frame B"))

    def case(self, page, env, tag, source, target, mode, keep=False):
        source_row, target_row = [self.row(label(page, name)) for name in (source, target)]
        self.fit(target_row)
        old = self.document()
        src = find_named(old, page, source)
        dst = find_named(old, page, "Frame B")
        assert self.js("layerClipboardCalls.length") == 0
        self.root(source_row)
        copy = self.invokes(COPY, "pointer", source_row)
        self.doc_is(old, "Copy must not edit the document")
        self.select(target_row)
        self.receipts[tag] = {"width": env, "copy": copy, "target": target_row}
        before = self.shot(tag + "-before", env)
        area = self.aperture()
        zoom = self.zoom_percent()
        self.root(target_row)
        assert not self.disabled(PASTE), (tag, mode)
        self.shot(tag + "-menu", env)
        paste = self.invokes(PASTE, mode, target_row)
        landed = until(self.document, lambda doc: len(find_named(doc, page, "Frame B")["children"])
                       == len(dst["children"]) + 1, "no single insertion in the actual Frame B")
        clone = find_named(landed, page, "Frame B")["children"][0]
        assert clone["id"] != src["id"]
        local = [(dst[k] - src[k]) / 2 for k in ("width", "height")]
        assert [clone[k] for k in ("x", "y")] == local
        expected = deepcopy(old)
        exact = {**src, "id": clone["id"], "x": local[0], "y": local[1], "children": []}
        find_named(expected, page, "Frame B")["children"].insert(0, exact)
        if landed != expected:
            for kind, value in (("old", old), ("wanted", expected), ("actual", landed)):
                (self.output / f"{tag}-{kind}.json").write_text(json.dumps(value, indent=2) + "\n")
            raise AssertionError(f"{tag} changed unexpected document data")
        selected = until(self.selected, lambda ids: len(ids) == 1 and ids[0]
                         not in (target_row, source_row), "clone was not selected")[0]
        assert self.ui()["ids"][selected]["name"] == label(page, source)
        self.focus(target_row)
        assert self.zoom_percent() == zoom and self.js("layerClipboardCalls.length") == 0
        self.shot(tag + "-pasted", env)

        self.key("Meta+z")
        self.doc_is(old, "one Undo must remove only the new clone")
        until(self.selected, lambda ids: ids == [target_row], "selection after Undo did not restore")
        self.key("Meta+Shift+z")
        self.doc_is(landed, "Redo did not restore the identical placement")
        if not keep:
            self.key("Meta+z")
            self.doc_is(old, "non-persistence case left a duplicate behind")
        painted = None
        if keep:
            # At narrow fit the selection handles can cover most of a small
            # rectangle. Sample its unobstructed fill after the independent
            # selection, focus and history checks above.
            self.key("Escape")
            until(self.selected, lambda ids: not ids, "selection handles could not be cleared")
            paint = self.shot(tag + "-fill", env)
            fill = src["fill"][0]["color"]
            painted = [count_swatch(path, area, fill) for path in (before, paint)]
            assert painted[1] > painted[0] + 32, (tag, painted)
            self.select(selected)
            self.doc_is(landed, "sampling the fill and restoring selection edited the document")
        receipt = {**self.receipts[tag], "paste": paste, "frameId": dst["id"],
                   "siblings": [n["id"] for n in find_named(landed, page, "Frame B")["children"]],
                   "clone": clone, "cloneRow": selected, "local": local, "world":
                       [dst[k] + clone[k] for k in ("x", "y")], "zoom": zoom,
                   "oneUndoRedo": True, "swatchPixelsBeforeAfter": painted}
        self.receipts[tag] = receipt
        print(tag, local, "destination", dst["id"], "focus", target_row, "clone", clone["id"], flush=True)
        return receipt

    def unavailable(self, row, label, env, expect):
        self.root(row)
        assert self.disabled(PASTE), label
        self.shot(label, env)
        self.click_id(PASTE)
        assert box(self.ui(), PARENT)
        self.key("Escape")
        self.close_parent(row)
        self.doc_is(expect, f"{label} wrote to the document")
        self.receipts[label] = {"disabled": True, "noMutation": True, "focus": row}

    def guards(self):
        page = 1
        self.resize(NARROW)
        self.activate_page(page)
        old = self.document()
        src, frame, child, root = [self.row(label(page, name)) for name in
                                   ("Source Near", "Frame B", "Target Back", "Root Shape")]
        self.root(src)
        self.invokes(COPY, "pointer", src)
        self.unavailable(root, "outward-scope", NARROW, old)
        self.choose_named(frame, "Toggle Lock")
        locked = until(self.document, lambda d: find_named(d, page, "Frame B").get("locked") is True,
                       "Frame lock did not reach the live document")
        assert locked != old
        self.unavailable(frame, "locked-direct-frame", NARROW, locked)
        self.unavailable(child, "locked-target-parent", NARROW, locked)
        self.key("Meta+z")
        self.doc_is(old, "locks or their paste guards added a spurious history entry")
        self.choose_named(src, "Delete")
        deleted = until(self.document, lambda d: len(find_named(d, page, "Frame A")["children"]) == 1,
                        "the copied specimen was not deleted")
        self.unavailable(frame, "removed-copy-source", NARROW, deleted)
        self.key("Meta+z")
        self.doc_is(old, "stale copy guard added a spurious history entry")
        assert self.js("layerClipboardCalls.length") == 0
        print("locked frame, its child, and the removed source all refused without a write", flush=True)

    def run(self):
        self.guards()
        persisted = []
        for i, env in enumerate((WIDE, NARROW)):
            self.resize(env)
            self.activate_page(i)
            base = PREFIX[i].lower()
            self.case(i, env, f"{base}-from-root", "Root Shape", "Frame B", "pointer")
            if not i:
                self.case(i, env, f"{base}-frame", "Source Far", "Frame B", "keyboard")
                persisted.append(self.case(i, env, f"{base}-child", "Source Near", "Target Back",
                                           "pointer", keep=True))
            else:
                self.case(i, env, f"{base}-child", "Source Near", "Target Back", "pointer")
                persisted.append(self.case(i, env, f"{base}-frame", "Source Far", "Frame B",
                                           "keyboard", keep=True))
        return persisted

    def reopen(self, pages, cases):
        self.resize(NARROW)
        assert self.document()["pages"] == pages
        for i, case in enumerate(cases):
            self.activate_page(i)
            row = case["cloneRow"]
            self.root(row)
            assert self.disabled(PASTE)
            self.key("Escape")
            self.close_parent(row)
            before = self.document()
            clone = find_named(before, i, "Frame B")["children"][0]
            assert clone == case["clone"]
            expected = deepcopy(before)
            find_named(expected, i, "Frame B")["children"][0]["x"] += 1
            self.key("ArrowRight")
            self.doc_is(expected, "the saved nested clone cannot be edited")
            self.shot(f"page-{i}-cold-edit", NARROW)
            self.key("Meta+z")
            self.doc_is(before, "the fresh edit did not undo in one step")
            self.receipts[str(i)] = {"clone": clone, "frame": case["frameId"], "editedX": clone["x"] + 1}
        print("fresh daemon/profile reopened the two nested clones and edited both", flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon", type=Path, required=True)
    cli.add_argument("--bundle", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.set_defaults(headless=True)
    args = cli.parse_args()
    ready = ("Wide Frame B", "Narrow Frame B")
    first = ContainerReplay(args)
    try:
        first.prepare(make_pages(first.output / "source.op"), ready)
        cases = first.run()
        pages = first.save()
    finally:
        first.close()
    args.out /= Path("reopened")
    second = ContainerReplay(args)
    try:
        second.prepare(first.file, ready)
        second.reopen(pages, cases)
    finally:
        second.close()
