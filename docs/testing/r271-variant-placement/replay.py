#!/usr/bin/env python3
"""Exercise the mounted CanvasKit component cards with actual pointer and key input."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys
from urllib.request import urlopen

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "r270-component-variants"))
from replay import FIRST, NARROW, PROBE, ROOT, Replay, WIDE, property_set, until
from goodies_asset_center_replay import preview_pixels


SOURCE = "Small / Default"
CARD = "Insert instance: Variants"
DROP = (790, 560)
TARGETS = ["Insert instance: Large / Default", "Insert instance: Large / Disabled", CARD]


def references(doc):
    return {n["id"]: n for n in doc["children"] if n["type"] == "ref"}


class CatalogReplay(Replay):
    def named(self, label, left=False):
        for key, node in self.ui()["ids"].items():
            rect = node["box"]
            if rect and node["name"] == label and (not left or rect[0] < 385):
                return key, rect
        return None

    def control(self, label, left=False):
        return until(lambda: self.named(label, left), bool, f"visible control {label}")

    def left_click(self, label):
        self.click_id(self.control(label, True)[0])

    def selected_layer(self, name):
        return self.js(f"""[...document.querySelectorAll('[role=treeitem]')]
          .some(e => e.ariaLabel === {json.dumps(name)} && e.getAttribute('aria-selected') === 'true')""")

    def query(self, text):
        self.left_click("Search components")
        self.actual_ime("real component search")
        self.key("Meta+a")
        self.input("type", "--input", text)

    def run(self):
        file = self.output / "fixture.op"
        seed = json.loads((ROOT / "docs/testing/fixtures/component-variants.op").read_text())
        seed["children"] = [n for n in seed["children"] if n["id"] in {FIRST, "large-default", "large-disabled"}]
        source = seed["children"][0]
        source.pop("reusable")
        source.update(x=160, y=285)
        file.write_text(json.dumps(seed))
        wasm = self.args.bundle / "op_host_web_bg.wasm"
        sha = hashlib.sha256(wasm.read_bytes()).hexdigest()
        self.launch("r271", file)
        self.switch_locale()
        assert self.js(PROBE)
        self.pick(SOURCE)
        self.left_click("Components")
        self.left_click("Create Component")
        until(self.document, lambda d: any(n["id"] == FIRST and n.get("reusable") for n in d["children"]),
              "the real rail button should promote the selected frame")
        self.inspector(111, 128)
        group, meta = self.wait_set(lambda g,m: len(m["members"]) == 2, "two canonical members")
        assert group["name"] == "Variants" and meta["axes"] == [{"name":"variant", "values":[SOURCE, SOURCE + "-2"]}]
        alt = group["children"][1]
        self.left_click("Layers")
        until(self.selected_ids, lambda ids: ids == [alt["id"]], "Create Variants must focus the new member")
        self.shot("01-created-member", WIDE)
        self.left_click("Components")
        areas = {name:self.control(name, True)[1] for name in TARGETS}
        first, second, variant = [areas[x] for x in TARGETS]
        search = self.control("Search components", True)[1]
        create = self.control("Create Component", True)[1]
        assert search == [20,159,354,32] and create == [20,199,354,32], (search,create)
        assert first == [20,243,173,193], first  # square preview plus its shared label target
        assert first[1] == second[1] and abs(second[0] - first[0] - first[2] - 8) < .1
        assert first[0] == variant[0] and variant[1] > first[1]
        assert self.named("Insert instance: " + SOURCE, True) is None
        assert self.named("Insert instance: " + alt["name"], True) is None
        shot = self.shot("02-component-grid", WIDE)
        x, y, width, _ = variant
        # The real default source is blue with a pale indicator and white label.
        px = preview_pixels(shot, (int(x+20), int(y+width/2)-4, int(x+35), int(y+width/2)+4))
        assert bytes.fromhex("1568ba") in px or bytes.fromhex("8749e6") in px, "thumbnail did not paint the source fill"

        self.left_click(CARD)
        one = until(lambda: references(self.document()), lambda r: len(r) == 1, "card tap produces one link")
        picked = next(iter(one.values()))
        assert picked["ref"] == FIRST and picked["name"] == SOURCE
        self.left_click("Layers")
        until(self.selected_ids, lambda ids: ids == [alt["id"]], "tap keeps the origin selected")
        self.left_click("Components")
        self.query("vArIaNtS")
        until(lambda: self.named(TARGETS[0], True), lambda row: row is None, "case-insensitive search filters the other cards")
        card_id, _ = self.control(CARD, True)
        self.resize(NARROW)
        self.shot("03-filtered-narrow", NARROW)
        self.resize(WIDE)
        self.click_id(card_id, move_only=True)
        self.input("mouse", "down", "--button", "left")
        self.move(550, 515)
        self.move(*DROP)
        assert references(self.document()) == one, "drag mutated the document before release"
        self.shot("04-armed-drag", WIDE)
        self.input("mouse", "up", "--button", "left")
        two = until(lambda: references(self.document()), lambda r: len(r) == 2, "card drag produces one new link")
        drag_id = next(iter(two.keys() - one.keys()))
        assert two[drag_id]["ref"] == FIRST and two[drag_id]["name"] == SOURCE
        assert (two[drag_id]["x"], two[drag_id]["y"]) == (341.0, 488.0), "the 126 × 40 link must center under the pointer"
        self.key("Meta+z")
        until(lambda: references(self.document()), lambda r: r == one, "one Undo removes just the dragged link")
        self.key("Meta+Shift+z")
        until(lambda: references(self.document()), lambda r: r == two, "Redo restores the same authored link")
        # The link contains a label exactly at its center. Hit its frame, not
        # the descendant text, and confirm using the mounted layer tree.
        self.click(DROP[0]+48, DROP[1]+12)
        self.left_click("Layers")
        until(self.selected_ids, lambda ids: ids == [drag_id], "the dropped Ref is hit near its right edge")
        self.shot("04-dropped-selected", WIDE)
        self.inspector(148, 224)
        self.shot("04-variant-menu", WIDE)
        self.key("End")
        self.key("Enter")
        switched = until(lambda: references(self.document()), lambda r: r.get(drag_id,{}).get("ref") == alt["id"],
                         "the actually dropped instance can choose the other member")
        assert switched[picked["id"]] == picked
        assert property_set(self.document())[0] == group
        self.shot("05-linked-variant-switched", WIDE)
        self.keyboard_file_save()
        save = until(lambda: self.js("r14.saves.at(-1) || null"), bool, "actual Save HTTP receipt")
        assert save["status"] == 200 and references(json.loads(file.read_text())) == switched
        with urlopen(self.url+"pkg/op_host_web_bg.wasm", timeout=8) as engine:
            assert hashlib.sha256(engine.read()).hexdigest() == sha == hashlib.sha256(wasm.read_bytes()).hexdigest()

        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10) == 0
        self.chrome = None
        copy = self.output / "reopened.op"
        shutil.copyfile(file, copy)
        cold = self.launch("r271-cold", copy)
        assert references(cold) == switched and property_set(cold)[0] == group
        # CDP navigation can return before replacing the current document.
        # Do not send the Components click into the pre-reload canvas.
        assert self.js("(window.r271BeforeLocaleReload = true)")
        self.switch_locale()
        until(lambda: self.js("!window.r271BeforeLocaleReload"), bool, "cold locale document committed")
        self.left_click("Components")
        self.query("Variants")
        self.resize(NARROW)
        self.shot("06-cold-components", NARROW)
        self.left_click(CARD)
        cold_refs = until(lambda: references(self.document()), lambda r: len(r) == 3, "cold card remains insertable")
        inserted_after_reopen = next(iter(cold_refs.keys() - switched.keys()))
        assert cold_refs[inserted_after_reopen]["ref"] == FIRST
        report = dict(editorSha256=sha, viewports=[WIDE, NARROW], gridCardBounds=areas,
                      searchBounds=search, createBounds=create,
                      initialFocus=alt["id"], setId=group["id"], members=meta["members"],
                      pickedId=picked["id"], dropId=drag_id, droppedVariant=switched[drag_id]["ref"],
                      previewPainted=True, noEditsBeforeDrop=True, dropAt=list(DROP),
                      worldBounds=[two[drag_id]["x"],two[drag_id]["y"],126,40], savedStatus=save["status"],
                      insertedAfterColdReopen=inserted_after_reopen)
        (self.output / "product.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    parser.set_defaults(headless=True)
    replay = CatalogReplay(parser.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
    print("Real component cards, default links, drag, switch, reopen and new insert passed")
