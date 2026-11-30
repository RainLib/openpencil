#!/usr/bin/env python3
"""Append real native Pen sources using the CanvasKit button and keyboard."""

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
OPAQUE = r'{"number":0.123456789012345678901,"escaped":"\u00e9"}'


def raw_parts(raw):
    rows = json.loads(raw)["children"][0]["children"]
    return rows[0], rows[1:]


class Replay(VariantFileReplay):
    def save(self):
        assert self.js("""(() => {
          const send = XMLHttpRequest.prototype.send;
          window.r287LastSave = null;
          XMLHttpRequest.prototype.send = function(body) {
            if (this.r14Path === '/api/file/save') {
              this.addEventListener('loadend', () => {
                window.r287LastSave = {status:this.status, response:this.responseText,
                                        request:JSON.parse(body).document};
              }, {once:true});
            }
            return send.apply(this, arguments);
          };
          return true;
        })()""")
        try:
            return super().save()
        except AssertionError:
            receipt = self.js("r287LastSave")
            if receipt:
                (self.output / "failed-save.json").write_text(json.dumps(receipt, indent=2) + "\n")
            raise

    def variant_group(self):
        return _r273.layer(self.document(), "buttons")

    def size(self, count):
        return until(self.variant_group, lambda group: len(group["children"]) == count,
                     f"exactly {count} editable members")

    def pick_layer(self, label, ident):
        self.pick(label)
        until(self.selected_ids, lambda ids: ids == [ident], f"selected {ident}")

    def open_layers(self):
        self.left_click("Layers")
        self.pick_layer("Any large", "large-fallback")

    def button(self):
        self.key("Shift+2")
        ident, rect = self.control("Add variant")
        assert rect[2:] == [19, 19], rect
        return ident, rect

    def run(self):
        source = (R273 / "variants.pen").read_text()
        for ident in ("default-button", "large-fallback"):
            source = source.replace(f'"id":"{ident}",', f'"id":"{ident}","future":{OPAQUE},', 1)
        original, old_refs = raw_parts(source)
        file = self.output / "native-variant-members.pen"
        file.write_text(source)
        sha = hashlib.sha256((self.args.bundle / "op_host_web_bg.wasm").read_bytes()).hexdigest()
        doc = self.launch("r287", file)
        assert self.envelope()["penFile"]["nativeSave"]
        assert _r273.layer(doc, "large-instance")["ref"] == "large-fallback"
        self.localize()
        assert self.js(PROBE)
        self.pick_layer(SET, "buttons")
        plus, wide_rect = self.button()
        before = self.variant_group()
        shot = self.shot("01-native-set-add", WIDE)
        x, y = [round(v) for v in wide_rect[:2]]
        assert bytes(preview_pixels(shot, (x + 4, y + 4, x + 5, y + 5))) == bytes.fromhex("d480ff")
        self.click_id(plus, move_only=True)
        self.input("mouse", "down", "--button", "left")
        try:
            after = self.size(4)
            clone = after["children"][3]
            until(self.selected_ids, lambda ids: ids == [clone["id"]], "new source selected on pointer down")
        finally:
            self.input("mouse", "up", "--button", "left")
        assert self.variant_group() == after, "pointer up did not append a second source"
        assert after["children"][:3] == before["children"]
        assert clone["type"] == "frame" and clone["name"] == "Neutral small"
        assert clone["children"][0]["id"] != before["children"][0]["children"][0]["id"]
        self.key("Meta+z")
        assert self.size(3) == before
        assert self.selected_ids() == ["buttons"]
        self.key("Meta+Shift+z")
        assert self.size(4) == after
        self.button()
        self.shot("02-appended-and-selected", WIDE)
        assert file.read_text() == source, "the edit stays in memory until Save"
        first_save = self.save()
        saved = file.read_text()
        group, refs = raw_parts(saved)
        assert group["type"] == "variants" and refs == old_refs
        assert group["children"][:3] == original["children"]
        assert group["reusable"] == {"Tone": ["Neutral", "Accent", "Neutral-2"], "Size": ["Small", "Large"]}
        added = group["children"][3]
        assert added["reusable"] == {"Tone": "Neutral-2", "Size": "Small"}
        assert added["fill"] == "#164eb4" and added["children"][0]["content"] == "Start"
        assert added["id"] == clone["id"] and saved.count(OPAQUE) == 3
        assert "nativeTemplate" not in saved
        with urlopen(self.url + "pkg/op_host_web_bg.wasm", timeout=8) as response:
            assert hashlib.sha256(response.read()).hexdigest() == sha
        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10) == 0
        self.chrome = None

        copy = self.output / "reopened.pen"
        shutil.copyfile(file, copy)
        reopened = self.launch("r287-cold", copy)
        assert len(_r273.descriptor(reopened)["members"]) == 4
        assert _r273.layer(reopened, "large-instance")["ref"] == "large-fallback"
        self.localize()
        assert self.js(PROBE)
        self.resize(NARROW)
        self.open_layers()
        assert [self.variant_group()[key] for key in ("x", "y")] == [before["x"], before["y"]]
        key, narrow_rect = self.button()
        self.shot("03-reopened-add", NARROW)
        assert self.js(f"""(() => {{
          const button = document.querySelector('[data-op-a11y-id="{key}"]');
          button.focus({{preventScroll:true}});
          return document.activeElement === button;
        }})()""")
        assert self.size(4)["children"] == after["children"]
        self.key("Enter")
        cold = self.size(5)
        new = cold["children"][4]
        until(self.selected_ids, lambda ids: ids == [new["id"]], "keyboard activates the same Add")
        assert new["name"] == "Any large"
        second_save = self.save()
        written = copy.read_text()
        final, refs = raw_parts(written)
        assert final["children"][:4] == group["children"] and refs == old_refs
        assert final["reusable"]["Size"] == ["Small", "Large", "Large-2"]
        assert final["children"][4]["reusable"] == {"Size": "Large-2"}
        assert final["children"][4]["children"][0]["content"] == "Continue"
        assert final["children"][4]["fill"] == "#178051" and written.count(OPAQUE) == 4
        with urlopen(self.url + "pkg/op_host_web_bg.wasm", timeout=8) as response:
            assert hashlib.sha256(response.read()).hexdigest() == sha
        (self.output / "product.json").write_text(json.dumps({
            "editorSha256": sha, "viewports": [WIDE, NARROW], "nativeVersion": "2.26",
            "set": "buttons", "pointerPlus": wide_rect, "keyboardPlus": narrow_rect,
            "groupAdded": added["id"], "memberAdded": new["id"],
            "rules": [added["reusable"], final["children"][4]["reusable"]],
            "firstMatch": "large-fallback", "saveStatus": [first_save, second_save],
            "singleUndoAndRedo": True, "independentColdDocument": True,
            "originalSourcesAndRefsUnchanged": True, "rawOpaqueValuesCount": written.count(OPAQUE),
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
    print("Native variant canvas Add, Undo/Redo, two Saves and independent cold open passed")
