#!/usr/bin/env python3
"""Use the managed Web canvas to author and cold reopen a native Pen file."""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
from urllib.request import urlopen

_spec = importlib.util.spec_from_file_location(
    "r271_cards", Path(__file__).resolve().parents[1] / "r271-variant-placement/replay.py")
_cards = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_cards)
CatalogReplay, NARROW, PROBE, WIDE, until = (
    _cards.CatalogReplay, _cards.NARROW, _cards.PROBE, _cards.WIDE, _cards.until)
preview_pixels = _cards.preview_pixels

SET = "Checkout states"
INSTANCE = "Accent large instance"


def layer(doc, ident):
    return next(node for node in doc["pages"][0]["children"] if node["id"] == ident)


def descriptor(doc):
    marker = layer(doc, "buttons")["explain"]
    return json.loads(marker.removeprefix("op:component-variants "))


class VariantFileReplay(CatalogReplay):
    def envelope(self):
        with urlopen(self.url + "api/mcp/document", timeout=5) as response:
            return json.load(response)

    def instance(self):
        return layer(self.document(), "large-instance")

    def localize(self):
        assert self.js("(window.r273BeforeLocaleReload = true)")
        self.switch_locale()
        until(lambda: self.js("!window.r273BeforeLocaleReload"), bool, "locale reloaded")
        self.control("File menu", True)

    def save(self):
        count = self.js("r14.saves.length")
        self.keyboard_file_save()
        receipt = until(lambda: self.js(f"r14.saves[{count}] || null"), bool, "actual native Save HTTP receipt")
        assert receipt["status"] == 200, receipt
        return receipt["status"]

    def run(self):
        native = Path(__file__).with_name("variants.pen").read_text()
        file = self.output / "variant-test.pen"
        file.write_text(native)
        wasm = self.args.bundle / "op_host_web_bg.wasm"
        sha = hashlib.sha256(wasm.read_bytes()).hexdigest()
        initial = self.launch("r273", file)
        assert not initial.get("imports")
        binding = self.envelope()["penFile"]
        assert binding["nativeSave"] and binding["canvas"] is None
        assert layer(initial, "default-instance")["ref"] == "default-button"
        assert layer(initial, "large-instance")["ref"] == "large-fallback"
        assert descriptor(initial)["native_order"]
        assert [axis["name"] for axis in descriptor(initial)["axes"]] == ["Tone", "Size"]
        self.localize()
        assert self.js(PROBE)
        self.pick(INSTANCE)
        before = self.shot("01-native-any-rule", WIDE)

        # Real Inspector dropdowns: Tone above Size. Choose Neutral, then Small.
        self.choose(206, "Home")
        until(self.instance, lambda node: node["ref"] == "large-fallback" and "explain" not in node,
              "explicit Tone changed while the same wildcard supplies the instance")
        self.choose(236, "Home")
        chosen = until(self.instance, lambda node: node["ref"] == "default-button", "select native Small rule")
        assert chosen["descendants"]["large-caption"]["content"] == "Keep this override"
        assert file.read_text() == native, "the edit has not written before Save"
        after = self.shot("02-native-small", WIDE)
        # This patch is within the instance but below its text. The red
        # exact-rule source is elsewhere on the canvas and cannot satisfy it.
        colors = [bytes(preview_pixels(path, (745,268,755,274))) for path in (before, after)]
        assert colors[0] == bytes.fromhex("178051") * 60
        assert colors[1] == bytes.fromhex("164eb4") * 60
        first_save = self.save()
        expected = native.replace('"variant":{"Tone":"Accent","Size":"Large"}',
                                  '"variant":{"Tone":"Neutral","Size":"Small"}')
        assert file.read_text() == expected, "only the native selector should change"

        self.pick(SET)
        self.inspector(193, 78)
        group = until(lambda: descriptor(self.document()), lambda spec: len(spec["axes"]) == 3,
                      "add a native property from the Inspector")
        assert group["axes"][2] == {"name": "property", "values": ["value"]}
        assert all(member["choices"][2] == 255 for member in group["members"])
        self.shot("03-native-property", WIDE)
        group_save = self.save()
        expected = expected.replace('"reusable": {"Tone": ["Neutral", "Accent"], "Size": ["Small", "Large"]}',
                                    '"reusable": {"Tone":["Neutral","Accent"],"Size":["Small","Large"],"property":["value"]}')
        assert file.read_text() == expected, "only the authored selector and axis definitions should change"
        with urlopen(self.url + "pkg/op_host_web_bg.wasm", timeout=8) as response:
            assert hashlib.sha256(response.read()).hexdigest() == sha

        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10) == 0
        self.chrome = None
        cold_file = self.output / "reopened.pen"
        shutil.copyfile(file, cold_file)
        reopened = self.launch("r273-cold", cold_file)
        assert descriptor(reopened) == group
        assert layer(reopened, "large-instance")["ref"] == "default-button"
        self.localize()
        assert self.js(PROBE)
        self.resize(NARROW)
        self.pick(INSTANCE)
        self.choose(236, "End")
        reselected = until(self.instance, lambda node: node["ref"] == "large-fallback", "return to the first native Large rule")
        assert reselected["descendants"]["large-caption"]["content"] == "Keep this override"
        self.shot("04-reopened-wildcard", NARROW)
        cold_save = self.save()
        assert cold_file.read_text() == expected.replace('"variant":{"Tone":"Neutral","Size":"Small"}',
            '"variant":{"Tone":"Neutral","Size":"Large"}')
        result = {
            "editorSha256": sha, "viewports": [WIDE, NARROW], "nativeVersion": "2.26",
            "firstMatch": "large-fallback", "selectedTarget": chosen["ref"],
            "unqualifiedNativeRefRetained": "buttons", "addedAxis": group["axes"][2],
            "originalOverrideRetained": reselected["descendants"]["large-caption"]["content"],
            "instancePixelProbe": {"bounds":[745,268,755,274], "any":"178051", "small":"164eb4"},
            "saveStatus": [first_save, group_save, cold_save],
            "onlySpecifiedNativeFieldsChanged": True,
            "independentColdDocument": True,
        }
        (self.output / "product.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    parser.set_defaults(headless=True)
    replay = VariantFileReplay(parser.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
    print("Native variant selection, rule editing, byte-preserving Save and cold reopen passed")
