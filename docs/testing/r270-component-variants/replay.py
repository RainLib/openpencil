#!/usr/bin/env python3
"""Actual CanvasKit variant inspector input, linked results and disk round trip."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys
from urllib.request import urlopen

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sequential_exploration_replay import PROBE, SequentialReplay
from goodies_asset_center_replay import ROOT, until


WIDE = {"w": 1298, "h": 1029, "dark": True, "scale": 1, "dpr": 2}
NARROW = {**WIDE, "w": 820, "h": 760}
DESCRIPTOR = "op:component-variants "
INSTANCE = "checkout-button"
FIRST = "small-default"
LABEL = "Continue"
ANY = 255


def property_set(document):
    for root in document.get("children", []):
        explain = root.get("explain", "")
        if explain.startswith(DESCRIPTOR):
            return root, json.loads(explain[len(DESCRIPTOR):])
    return None, None


def instance(document):
    return next(node for node in document["children"] if node["id"] == INSTANCE)


def rule(set_meta, component):
    return next(member["choices"] for member in set_meta["members"] if member["componentId"] == component)


def is_link(node, target, override_key):
    override = node.get("descendants", {}).get(override_key, {})
    return node.get("type") == "ref" and node.get("ref") == target and override.get("content") == LABEL


class Replay(SequentialReplay):
    def selected_ids(self):
        with urlopen(self.url + "api/mcp/selection", timeout=5) as response:
            return json.load(response)["selectedIds"]

    def pick(self, label, occurrence=0):
        encoded = json.dumps(label)
        item = f"""[...document.querySelectorAll('[role=treeitem]')]
          .filter(e=>e.ariaLabel==={encoded} && e.dataset.opBounds)[{occurrence}]"""
        bounds = until(lambda: self.js(f"({item})?.dataset.opBounds || null"), bool, f"live layer {label}")
        x, y, x1, y1 = map(float, bounds.split(","))
        self.click(x + min(127, (x1 - x) * .47), (y + y1) * .5)
        until(lambda: self.js(f"({item})?.getAttribute('aria-selected')"),
              lambda active: active == "true", f"selected {label}")
        self.js("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))")

    def inspector(self, x, y):
        panel = until(lambda: self.ui()["ids"].get("2000", {}).get("box"), bool, "visible Inspector")
        self.click(panel[0] + x, panel[1] + y)

    def edit_field(self, y, value):
        self.inspector(77, y)
        self.actual_ime(f"field-{value}")
        self.key("Meta+a")
        self.input("type", "--input", value)
        self.key("Enter")

    def wait_set(self, condition, name):
        return until(lambda: property_set(self.document()),
                     lambda pair: pair[1] and condition(*pair), name)

    def choose(self, y, key):
        self.inspector(148, y)
        self.js("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))")
        self.key(key)
        self.key("Enter")

    def switch_locale(self):
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto", "--url", self.url)
        self.resize(WIDE)

    def run(self):
        file = self.output / "fixture.op"
        shutil.copyfile(ROOT / "docs/testing/fixtures/component-variants.op", file)
        wasm = self.args.bundle / "op_host_web_bg.wasm"
        sha = hashlib.sha256(wasm.read_bytes()).hexdigest()
        self.launch("r270", file)
        self.switch_locale()
        assert self.js(PROBE)
        self.pick("Small / Default")
        self.inspector(111, 128)  # Create Variants.
        group, meta = self.wait_set(lambda root, m: len(root["children"]) == len(m["members"]) == 2,
                                    "Create Variants did not land two linked origins")
        initial_members = [n["id"] for n in group["children"]]
        alternate = initial_members[1]
        alternate_label = group["children"][1]["name"]
        self.pick(group["name"])
        self.shot("01-initial-variant-set", WIDE)
        self.inspector(193, 78)  # Add property in the visible header.
        self.wait_set(lambda root,m: m["axes"][1]["values"] == ["value"] if len(m["axes"]) == 2 else False,
                      "adding a property should create one value and no origin")
        self.edit_field(199, "Size")
        self.wait_set(lambda root,m: m["axes"][1]["name"] == "Size", "real property label commit")
        for count in (2, 3):
            self.inspector(193, 199)  # Add value beside Size, not in the group header.
            self.wait_set(lambda _,m: len(m["axes"][1]["values"]) == count, f"add value #{count}")
        for index, (y, label) in enumerate(zip((230, 255, 280), ("Regular", "Compact", "Loose"))):
            self.edit_field(y, label)
            self.wait_set(lambda _,m: m["axes"][1]["values"][index] == label, f"rename value to {label}")
        group, meta = self.wait_set(lambda _,m: all(row["choices"][1] == ANY for row in m["members"]),
                                    "existing origins should both match Any on the new property")
        assert [n["id"] for n in group["children"]] == initial_members
        self.shot("02-visual-properties-wide", WIDE)

        self.pick(alternate_label, occurrence=int(alternate_label == group["children"][0]["name"]))
        until(self.selected_ids, lambda ids: ids == [alternate], "the second source, not its same-named sibling")
        baseline = self.document()
        self.inspector(148, 164)  # Size on a member origin.
        self.shot("03-origin-any-wide", WIDE)
        self.key("End")
        self.key("Escape")
        assert self.document() == baseline, "Escape leaked an uncommitted menu choice"
        self.choose(164, "Home")  # No-op on Any.
        self.inspector(148, 164)
        self.key("Home")
        self.key("ArrowDown")
        self.key("ArrowDown")
        self.key("Enter")
        self.wait_set(lambda _,m: rule(m, alternate)[1] == 1, "member picks Compact")
        self.choose(134, "Home")  # Match Any on the original Variant axis.
        self.wait_set(lambda _,m: rule(m, alternate) == [ANY,1], "alternate wildcard rule")
        self.pick("Small / Default")
        until(self.selected_ids, lambda ids: ids == [FIRST], "the original source")
        self.choose(134, "Home")
        self.wait_set(lambda _,m: rule(m, FIRST) == [ANY,ANY], "all-values fallback rule")

        self.pick("Checkout instance")
        self.inspector(148, 236)  # Size on a linked instance.
        self.key("Home")
        self.key("ArrowDown")
        self.key("Enter")
        alternate_label_id = next(m["links"]["sd-label"] for m in meta["members"] if m["componentId"] == alternate)
        exact = until(lambda: instance(self.document()), lambda r: is_link(r, alternate, alternate_label_id),
                      "specific Compact source and text override")
        assert exact["descendants"][alternate_label_id]["content"] == LABEL
        self.shot("04-exact-instance-wide", WIDE)

        self.resize(NARROW)
        self.choose(236, "End")
        fallback = until(lambda: instance(self.document()), lambda r: is_link(r, FIRST, "sd-label")
                         and r.get("explain", "").splitlines()[0] == "op:variant-choice 02",
                         "Loose remains selected while Any supplies the rendered source")
        self.shot("05-loose-fallback-narrow", NARROW)
        assert fallback["descendants"]["sd-label"]["content"] == LABEL
        with urlopen(self.url + "api/mcp/document", timeout=4) as served:
            live = json.load(served)
        assert instance(live["document"]) == fallback
        self.keyboard_file_save()
        save = until(lambda: self.js("r14.saves.at(-1) || null"), bool, "File Save HTTP receipt")
        assert save["status"] == 200, save
        saved = json.loads(file.read_text())
        assert instance(saved) == fallback
        _, persisted = property_set(saved)
        assert persisted["axes"][1]["values"] == ["Regular", "Compact", "Loose"]
        assert rule(persisted, FIRST) == [ANY, ANY] and rule(persisted, alternate) == [ANY, 1]
        with urlopen(self.url+"pkg/op_host_web_bg.wasm", timeout=8) as engine:
            assert hashlib.sha256(engine.read()).hexdigest() == sha == hashlib.sha256(wasm.read_bytes()).hexdigest()

        self.chrome.stdin.close()
        assert self.chrome.wait(timeout=10) == 0
        self.chrome = None
        copy = self.output / "reopened.op"
        shutil.copyfile(file, copy)
        cold = self.launch("r270-cold", copy)
        assert instance(cold) == fallback
        assert property_set(cold)[1] == persisted
        self.switch_locale()
        # A fresh browser starts on its saved default rail. Ensure Layers is
        # visible before resolving the named row for the cold interaction.
        if not self.js("!!document.querySelector('[role=treeitem]')"):
            layer_tab = self.js("""[...document.querySelectorAll('[data-op-a11y-id]')]
                .find(e=>e.ariaLabel==='Layers' && e.dataset.opBounds)?.dataset.opA11yId || null""")
            if layer_tab:
                self.click_id(layer_tab)
            else:
                self.click(269, 82)
        self.shot("06-cold-start", WIDE)
        self.pick("Checkout instance")
        self.resize(NARROW)
        self.shot("06-cold-reopened-narrow", NARROW)
        self.inspector(148, 236)
        self.key("ArrowUp")
        self.key("Enter")
        until(lambda: instance(self.document()), lambda r: is_link(r, alternate, alternate_label_id),
              "reopened selector really starts at saved Loose and can go back to Compact")
        report = dict(editorSha256=sha, viewports=[WIDE,NARROW], origins=initial_members,
                      sparseRules={FIRST:rule(persisted,FIRST), alternate:rule(persisted,alternate)},
                      userChoices=persisted["axes"][1]["values"], compactSource=alternate,
                      looseSource=FIRST, overrideText=LABEL, saveStatus=save["status"],
                      looseSelectionSurvivedColdReopen=True, escapeMadeNoEdit=True)
        (self.output / "product.json").write_text(json.dumps(report, indent=2) + "\n")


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
    print("Visible variant properties, Any, exact match, linked override and cold reopen passed")
