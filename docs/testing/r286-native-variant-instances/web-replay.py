#!/usr/bin/env python3
"""Place, edit, save and cold reopen native Pen instances in real CanvasKit."""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
from urllib.request import urlopen


R273 = Path(__file__).resolve().parents[1] / "r273-pen-variant-files"
_spec = importlib.util.spec_from_file_location("native_variant_replay", R273 / "web-replay.py")
_r273 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_r273)
VariantFileReplay, WIDE, NARROW, PROBE, until, preview_pixels = (
    _r273.VariantFileReplay, _r273.WIDE, _r273.NARROW, _r273.PROBE,
    _r273.until, _r273.preview_pixels,
)
SET = "Checkout states"
CARD = "Insert instance: " + SET
DROP = (805, 590)
BASE_REFS = {"default-instance", "large-instance"}


def refs(doc, field="pages"):
    return {node["id"]: node for node in doc[field][0]["children"]
            if node["type"] == "ref" and node["id"] not in BASE_REFS}


def without_insertions(source, ids):
    """Delete only the emitted native rows and their own commas, not trivia."""
    for ident in ids:
        start = source.index(f'{{"type":"ref","id":"{ident}"')
        _, end = json.JSONDecoder().raw_decode(source, start)
        if source[end:end + 1] == ",":
            end += 1
        else:
            assert source[start - 1:start] == ","
            start -= 1
        source = source[:start] + source[end:]
    return source


class Replay(VariantFileReplay):
    def added_refs(self):
        return refs(self.document())

    def pick_placed(self, ident, name):
        self.left_click("Layers")
        encoded = json.dumps(name)
        count = until(lambda: self.js(f"""[...document.querySelectorAll('[role=treeitem]')]
            .filter(e=>e.ariaLabel==={encoded} && e.dataset.opBounds).length"""), bool, name)
        for index in range(count):
            self.pick(name, index)
            if self.selected_ids() == [ident]:
                return
        raise AssertionError(f"placed layer {ident} has no visible selectable row")

    def run(self):
        source = (R273 / "variants.pen").read_text()
        file = self.output / "native-instances.pen"
        file.write_text(source)
        wasm = self.args.bundle / "op_host_web_bg.wasm"
        sha = hashlib.sha256(wasm.read_bytes()).hexdigest()
        self.launch("r286", file)
        assert self.envelope()["penFile"]["nativeSave"]
        self.localize()
        assert self.js(PROBE)

        self.pick(SET)
        self.left_click("Components")
        self.shot("01-native-set-card", WIDE)
        self.left_click(CARD)
        one = until(self.added_refs, lambda rows: len(rows) == 1, "the native set tile places a Ref")
        default_id, default = next(iter(one.items()))
        assert default["ref"] == "default-button" and self.selected_ids() == ["buttons"]

        card, _ = self.control(CARD, True)
        self.click_id(card, move_only=True)
        self.input("mouse", "down", "--button", "left")
        self.move(600, 520)
        self.move(*DROP)
        assert self.added_refs() == one, "the hover preview must not write the document"
        self.input("mouse", "up", "--button", "left")
        two = until(self.added_refs, lambda rows: len(rows) == 2, "the native drag places a second Ref")
        drag = next(iter(two.keys() - one.keys()))
        assert two[drag]["ref"] == "default-button"
        self.key("Meta+z")
        until(self.added_refs, lambda rows: rows == one, "one Undo removes only the drop")
        self.key("Meta+Shift+z")
        until(self.added_refs, lambda rows: rows == two, "Redo keeps the new instance ID")
        self.click(DROP[0] + 40, DROP[1] + 15)
        until(self.selected_ids, lambda ids: ids == [drag], "the dropped native Ref is selectable on canvas")
        blue = self.shot("02-default-placement", WIDE)

        self.choose(236, "End")
        until(self.added_refs, lambda rows: rows[drag]["ref"] == "large-fallback", "first matching Large rule")
        self.choose(206, "End")
        until(self.added_refs, lambda rows: rows[drag].get("explain") == "op:variant-choice 11",
              "Accent + Large selects the earlier wildcard, not the red exact origin")
        self.edit_field(287, "Confirm web checkout")
        switched = until(self.added_refs, lambda rows: rows[drag].get("descendants", {}).get("large-caption", {})
                         .get("content") == "Confirm web checkout", "visible instance text field edited")
        assert switched[default_id] == default and switched[drag]["ref"] == "large-fallback"
        green = self.shot("03-edited-first-match", WIDE)
        roi = (DROP[0] + 40, DROP[1] + 15, DROP[0] + 44, DROP[1] + 19)
        for shot, color in [(blue, "164eb4"), (green, "178051")]:
            assert preview_pixels(shot, roi) == bytes.fromhex(color) * 16, (shot, roi)
        assert file.read_text() == source, "nothing writes the native file before Save"
        first_save = self.save()
        saved = file.read_text()
        rows = refs(json.loads(saved), "children")
        assert rows[drag]["ref"] == rows[default_id]["ref"] == "buttons"
        assert rows[drag]["variant"] == {"Tone": "Accent", "Size": "Large"}
        assert "variant" not in rows[default_id] and "children" not in rows[drag]
        assert without_insertions(saved, rows) == source
        with urlopen(self.url + "pkg/op_host_web_bg.wasm", timeout=8) as response:
            assert hashlib.sha256(response.read()).hexdigest() == sha

        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10) == 0
        self.chrome = None
        cold = self.output / "reopened.pen"
        shutil.copyfile(file, cold)
        loaded = self.launch("r286-cold", cold)
        assert refs(loaded) == switched
        self.localize()
        assert self.js(PROBE)
        self.resize(NARROW)
        self.pick_placed(drag, switched[drag]["name"])
        self.shot("04-native-reopened", NARROW)
        self.edit_field(287, "Confirm and pay")
        until(self.added_refs, lambda rows: rows[drag]["descendants"]["large-caption"]["content"]
              == "Confirm and pay", "cold native Ref can edit the override again")
        cold_save = self.save()
        assert cold.read_text() == saved.replace("Confirm web checkout", "Confirm and pay", 1)

        (self.output / "product.json").write_text(json.dumps({
            "editorSha256": sha, "nativeVersion": "2.26", "viewports": [WIDE, NARROW],
            "set": "buttons", "tapId": default_id, "dragId": drag,
            "dropCssPoint": DROP, "firstMatch": switched[drag]["ref"],
            "oldAndNewFill": ["164eb4", "178051"], "interiorPixelSample": roi,
            "saveStatus": [first_save, cold_save], "sourceBytesUnchanged": True,
            "coldEditChangedOnlyOneContentValue": True,
        }, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    parser.set_defaults(headless=True)
    replay = Replay(parser.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
    print("Native card tap/drop, editable first-match Ref, two real Saves and cold reopen passed")
