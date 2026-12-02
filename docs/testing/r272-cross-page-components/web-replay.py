#!/usr/bin/env python3
"""Drive real off-page cards on a three-page CanvasKit document."""

import argparse
import hashlib
import importlib.util
import json
import shutil
from pathlib import Path
from urllib.request import urlopen

_spec = importlib.util.spec_from_file_location(
    "r271_cards", Path(__file__).resolve().parents[1] / "r271-variant-placement/replay.py")
_cards = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_cards)
CARD, CatalogReplay = _cards.CARD, _cards.CatalogReplay
WIDE, NARROW, PROBE, preview_pixels, until = (
    _cards.WIDE, _cards.NARROW, _cards.PROBE, _cards.preview_pixels, _cards.until)


HINT = "Select an element to create a component."
BLUE, ORANGE, GREEN = (bytes.fromhex(s) for s in ("165fce", "ff842a", "34d58d"))


def descendants(nodes):
    for node in nodes:
        yield node
        yield from descendants(node.get("children",[]))


class CrossPageReplay(CatalogReplay):
    def show_layers(self):
        if "1000" not in self.ui()["ids"]:
            self.left_click("Layers")
        return until(lambda:self.ui()["ids"].get("1000",{}).get("box"), bool, "live Layers rail")

    def show_page(self, index, layer=None):
        rect = self.show_layers()
        # The three actual Page rows are painted in the Layers footer, and
        # don't currently have individual accessibility bounds in CanvasKit.
        x,y,_,height = rect
        self.click(x+32,y+height-8-32*(3-index-.5))
        if layer:
            self.control(layer, True)
        else:
            until(lambda:self.named("Auto-layout context",True), lambda value:value is None, "empty Screens page")
        return self.ui()

    def card_crop(self, label, image, size=WIDE):
        card = self.control(label, True)[1]
        left, top, width, _ = card
        shot = self.shot(image, size)
        # Use a CSS-pixel ROI inside the thumbnail, excluding the hover border,
        # card label and neighbouring card. The screenshot action is real CDP.
        edge = 6
        area = tuple(map(int,(left+edge,top+edge,left+width-edge,top+width-edge)))
        return card, bytes(preview_pixels(shot,area))

    def open_card(self):
        if self.named("Search components",True) is None:
            self.left_click("Components")
        until(lambda:self.ui()["ids"], lambda ids:"1000" not in ids, "Layers finished closing")
        self.control(CARD,True)

    def run(self):
        output = self.output
        file = output / "fixture.op"
        shutil.copyfile(Path(__file__).with_name("cross-page.op"),file)
        wasm = self.args.bundle / "op_host_web_bg.wasm"
        editor = hashlib.sha256(wasm.read_bytes()).hexdigest()
        self.launch("r272", file)
        self.switch_locale()
        assert self.js(PROBE)
        # No source page has been visited as this first card paints.
        self.control("File menu",True)
        self.open_card()
        self.show_layers()
        assert self.named("Auto-layout context",True) is None
        self.open_card()
        assert self.control(HINT,True)[1] == [22,239,350,19.5]
        first = self.control("Insert instance: Badge symbol",True)[1]
        assert first == [20,270.5,173,193], first
        bounds, cold = self.card_crop(CARD,"01-cold-off-page")
        assert bounds == [20,471.5,173,193], bounds
        assert all(color in cold for color in (BLUE,ORANGE,GREEN,bytes.fromhex("ffffff")))
        _, flow = self.card_crop("Insert instance: Flow banner", "02-off-page-layout-context")
        assert bytes.fromhex("e19b32") in flow

        self.show_page(1,"Auto-layout context")
        self.open_card()
        source_bounds, source = self.card_crop(CARD,"03-active-source")
        assert source_bounds == bounds and source == cold
        _, flow_source = self.card_crop("Insert instance: Flow banner", "04-active-layout-context")
        assert flow_source == flow

        self.show_layers()
        self.pick("Image chip")
        self.key("Backspace")
        revised = until(self.document,
            lambda d: all(n["id"]!="art-tile" for n in descendants(d["pages"][1]["children"])),
            "actual image removed from the reusable source")
        self.show_page(0)
        self.open_card()
        _, refreshed = self.card_crop(CARD,"05-refreshed-after-source-edit")
        assert refreshed != cold and ORANGE not in refreshed and BLUE in refreshed and GREEN in refreshed

        self.left_click(CARD)
        placed = until(self.document, lambda d: bool(d["pages"][0]["children"]), "inserted on Screens")
        roots = placed["pages"][0]["children"]
        assert len(roots)==1 and roots[0]["ref"]=="default-body" and roots[0]["type"]=="ref"
        assert placed["pages"][1:]==revised["pages"][1:]
        self.shot("06-linked-instance", WIDE)
        self.keyboard_file_save()
        saved = until(lambda:self.js("r14.saves.at(-1) || null"), bool, "real file Save")
        assert saved["status"]==200 and json.loads(file.read_text())["pages"]==placed["pages"]
        with urlopen(self.url+"pkg/op_host_web_bg.wasm",timeout=8) as response:
            assert hashlib.sha256(response.read()).hexdigest()==editor

        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10)==0
        self.chrome=None
        copy=output/"reopened.op"
        shutil.copyfile(file,copy)
        reopened=self.launch("r272-reopen",copy)
        assert reopened["pages"]==placed["pages"]
        self.switch_locale()
        self.open_card()
        self.resize(NARROW)
        narrow, pixels=self.card_crop(CARD,"07-cold-narrow",NARROW)
        assert BLUE in pixels and GREEN in pixels and ORANGE not in pixels
        digest=lambda b:hashlib.sha256(b).hexdigest()
        (output/"product.json").write_text(json.dumps({
            "editorSha256":editor,"viewports":[WIDE,NARROW],"firstCardBounds":first,"variantCardBounds":bounds,
            "offPageBeforeVisitingSha256":digest(cold),"sourcePageSha256":digest(source),
            "autoLayoutPreviewSha256":digest(flow),"sourceEditSha256":digest(refreshed),
            "coldNarrowCardBounds":narrow,"coldNarrowSha256":digest(pixels),
            "nestedRefImageAndTextPainted":True,"inserted":roots[0]["id"],"target":roots[0]["ref"],
            "savedStatus":saved["status"],
        },indent=2)+"\n")


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon","bundle","out"):
        parser.add_argument(f"--{arg}",type=Path,required=True)
    parser.set_defaults(headless=True)
    replay=CrossPageReplay(parser.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
    print("Cold cross-page thumbnails, source edit refresh, actual linked placement and reopen passed")
