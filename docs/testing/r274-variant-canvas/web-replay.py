#!/usr/bin/env python3
"""Exercise variant paint and both canvas Add paths in the actual Web editor."""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
from urllib.request import urlopen

script = Path(__file__).resolve()
spec = importlib.util.spec_from_file_location(
    "variant_cards", script.parents[1] / "r271-variant-placement/replay.py")
cards = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cards)
from replay import property_set

SEED = "source"
VIEWPORTS = [cards.WIDE, cards.NARROW]


def sample(path, roi):
    x0, y0, x1, y1 = map(round, roi)
    raw = cards.preview_pixels(path, (x0, y0, x1, y1))
    pixel_size = len(raw) // ((x1-x0) * (y1-y0))
    return [tuple(raw[i:i+3]) for i in range(0, len(raw), pixel_size)]


def violet(pixel):
    r, g, b = pixel
    return r > 95 and b > r and b - g > 40


def top_edge(path, bounds):
    x, y, w, _ = bounds
    pixels = sample(path, (x+25, y-1, x+w-25, y+2))
    width = round(x+w-25) - round(x+25)
    active = [any(violet(pixels[row * width + i]) for row in range(3))
              for i in range(width)]
    starts = [i for i in range(1, width) if active[i] and not active[i-1]]
    return dict(length=width, violet=sum(active), periods=[b-a for a,b in zip(starts, starts[1:])])


class VariantCanvasReplay(cards.CatalogReplay):
    def select_confirmed(self, name, ident, occurrence=0):
        self.pick(name, occurrence)
        cards.until(self.selected_ids, lambda ids: ids == [ident], f"actual selected ID {ident}")

    def plus_box(self):
        return self.control("Add variant")[1]

    def append_on_down(self, count):
        self.click_id(self.control("Add variant")[0], move_only=True)
        self.input("mouse", "down", "--button", "left")
        try:
            group, data = self.wait_set(lambda g,m: len(g["children"]) == len(m["members"]) == count,
                                        "new source committed before mouseup")
            child = group["children"][-1]
            cards.until(self.selected_ids, lambda ids: ids == [child["id"]], "new source gets selection")
        finally:
            self.input("mouse", "up", "--button", "left")
        self.js("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))")
        assert property_set(self.document()) == (group, data), "mouseup must not create another layer"
        return group, data

    def run(self):
        file = self.output / "variant-canvas.op"
        seed = json.loads(script.with_name("source.op").read_text())
        old_ref = {"id":"original-ref", "type":"ref", "ref":SEED, "name":"Existing instance",
                   "x":170, "y":540}
        seed["children"].append(old_ref)
        file.write_text(json.dumps(seed))
        wasm = self.args.bundle / "op_host_web_bg.wasm"
        sha = hashlib.sha256(wasm.read_bytes()).hexdigest()
        self.launch("variant-canvas", file)
        self.switch_and_probe()
        if not self.named("Frame 1", True):
            self.left_click("Layers")
        self.select_confirmed("Frame 1", SEED)
        self.left_click("Components")
        self.left_click("Create Component")
        cards.until(self.document, lambda doc: doc["children"][0].get("reusable") is True, "reusable source")
        self.inspector(111, 128)
        original, model = self.wait_set(lambda g,m: len(m["members"]) == 2, "initial variant group")
        origin, clone = original["children"]
        assert origin["name"] == clone["name"] == "Frame 1"
        assert original["layout"] == "horizontal" and original["padding"] == 20 and original["gap"] == 20
        assert original["cornerRadius"] == 5 and original["width"] == original["height"] == "fit_content"
        assert original["stroke"]["dashPattern"] == [4, 2]
        assert model["axes"][0]["values"] == ["Frame 1", "Frame 1-2"]
        cards.until(self.selected_ids, lambda ids: ids == [clone["id"]], "initial clone is selected")
        self.plus_box()
        self.shot("01-created-member", cards.WIDE)

        self.left_click("Layers")
        self.select_confirmed("Variants", original["id"])
        plus = self.plus_box()
        assert plus[2:] == [19, 19], plus
        bounds = [plus[0]-191, plus[1]-118, 334, 112]
        selected = self.shot("02-selected-group", cards.WIDE)
        assert bytes.fromhex("d480ff") == bytes(sample(selected, (
            plus[0]+4, plus[1]+4, plus[0]+5, plus[1]+5))[0])
        solid = top_edge(selected, bounds)
        assert solid["violet"] >= solid["length"] - 2, solid

        self.key("Escape")
        cards.until(self.selected_ids, lambda ids: not ids, "Escape clears canvas selection")
        cards.until(lambda: self.named("Add variant"), lambda control: control is None, "unselected group has no Add control")
        dashed_path = self.shot("03-dashed-group", cards.WIDE)
        dashed = top_edge(dashed_path, bounds)
        assert 0.45 * dashed["length"] <= dashed["violet"] <= 0.85 * dashed["length"], dashed
        assert len(dashed["periods"]) > 30 and max(abs(d - 6) for d in dashed["periods"]) <= 1, dashed
        # The title is independently visible above the unselected box.
        x, y, _, _ = bounds
        assert sum(map(violet, sample(dashed_path, (x, y-23, x+74, y-4)))) > 35

        # Hit the actual purple title, not the Layers panel.
        self.click(x+28, y-14)
        cards.until(self.selected_ids, lambda ids: ids == [original["id"]], "unselected title can select its group")
        after, after_model = self.append_on_down(3)
        new = after["children"][2]
        assert new["type"] == "frame" and new["name"] == "Frame 1" and new["reusable"]
        assert after["children"][:2] == [origin, clone]
        assert after_model["axes"][0]["values"] == ["Frame 1", "Frame 1-2", "Frame 1-3"]
        assert new["children"][0]["id"] not in {layer["children"][0]["id"] for layer in [origin, clone]}
        self.shot("04-added-from-group", cards.WIDE)
        self.key("Meta+z")
        self.wait_set(lambda g,m: g == original and m == model, "undo restores exact document structure")
        cards.until(self.selected_ids, lambda ids: ids == [original["id"]], "undo focus returns to group")
        self.key("Meta+Shift+z")
        self.wait_set(lambda g,m: g == after and m == after_model, "redo restores exact IDs")
        self.select_confirmed("Frame 1", clone["id"], occurrence=1)
        branch, branch_model = self.append_on_down(4)
        assert branch_model["axes"][0]["values"][-1] == "Frame 1-2-2"
        assert branch["children"][3]["type"] == "frame"
        assert cards.references(self.document()) == {"original-ref": old_ref}

        self.keyboard_file_save()
        save = cards.until(lambda: self.js("r14.saves.at(-1) || null"), bool, "document Save receipt")
        assert save["status"] == 200
        written = json.loads(file.read_text())
        assert property_set(written) == (branch, branch_model)
        assert cards.references(written) == {"original-ref": old_ref}
        with urlopen(self.url + "pkg/op_host_web_bg.wasm", timeout=8) as response:
            assert hashlib.sha256(response.read()).hexdigest() == sha

        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10) == 0
        self.chrome = None
        copy = self.output / "reopened.op"
        shutil.copyfile(file, copy)
        reopened = self.launch("variant-canvas-cold", copy)
        assert property_set(reopened) == (branch, branch_model)
        self.switch_and_probe()
        self.resize(cards.NARROW)
        if not self.named("Variants", True):
            self.left_click("Layers")
        # The last authored origin may lie behind the narrow inspector;
        # the original member remains a usable canvas target.
        self.select_confirmed("Frame 1", SEED)
        self.key("Shift+2")  # Fit the member in the narrow usable canvas.
        cold_box = self.plus_box()
        assert cold_box[2:] == [19, 19]
        self.shot("05-cold-narrow", cards.NARROW)
        fifth, cold_model = self.append_on_down(5)
        assert cold_model["axes"][0]["values"][-1] == "Frame 1-4"
        assert fifth["children"][:4] == branch["children"]
        self.select_confirmed("Frame 1", SEED)
        plus_id = self.control("Add variant")[0]
        assert self.js(f"""(() => {{
          const button = document.querySelector('[data-op-a11y-id="{plus_id}"]');
          button.focus({{preventScroll:true}});
          return document.activeElement === button;
        }})()""")
        assert property_set(self.document()) == (fifth, cold_model), "focus alone must not add a variant"
        self.key("Enter")
        sixth, keyboard_model = self.wait_set(lambda g,m: len(m["members"]) == 6,
                                              "keyboard activates the semantic Add control")
        assert keyboard_model["axes"][0]["values"][-1] == "Frame 1-5"
        assert sixth["children"][:5] == fifth["children"]
        assert copy.read_bytes() == file.read_bytes(), "cold edit remains unsaved"
        result = dict(editorSha256=sha, viewports=VIEWPORTS, groupBounds=bounds,
                      groupPlus=plus, narrowPlus=cold_box, selectedTopEdge=solid,
                      unselectedTopEdge=dashed, originalRef=old_ref, saveStatus=save["status"],
                      groupAdded=new["id"], memberAdded=branch["children"][-1]["id"],
                      coldAdded=fifth["children"][-1]["id"], keyboardAdded=sixth["children"][-1]["id"],
                      variantValues=keyboard_model["axes"][0]["values"])
        (self.output / "product.json").write_text(json.dumps(result, indent=2) + "\n")

    def switch_and_probe(self):
        assert self.js("(window.r274PreReload = true)")
        self.switch_locale()
        cards.until(lambda: self.js("!window.r274PreReload"), bool, "English editor is mounted")
        assert self.js(cards.PROBE)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("daemon", "bundle", "out"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.set_defaults(headless=True)
    arguments = parser.parse_args()
    arguments.daemon = arguments.daemon.resolve()
    replay = VariantCanvasReplay(arguments)
    try:
        replay.run()
    finally:
        replay.close()
    print("Real canvas variant group, Add, Undo, Save and cold reopen passed")
