"""No-build structural checks for the editable bundled starter."""

import hashlib
import json
import subprocess
import sys
import unittest
from pathlib import Path


TOOLS = Path(__file__).resolve().parent
ASSET = TOOLS.parent / "crates/op-host-desktop/assets/starter-library.op"
LEGACY_SHA256 = "b278b633877e66817cad215b96243e8a47fcdf8b330a83aba9ca41f74eccfba8"


def walk(roots):
    for node in roots:
        yield node
        yield from walk(node.get("children", []))


class StarterCatalogTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.doc = json.loads(ASSET.read_text(encoding="utf-8"))
        cls.page, = cls.doc["pages"]
        cls.legacy, cls.catalog = cls.page["children"]
        cls.catalog_nodes = list(walk([cls.catalog]))
        cls.node_list = list(walk(cls.page["children"]))
        cls.index = {node["id"]: node for node in cls.node_list}

    def test_generated_source_is_reproducible(self):
        subprocess.run([sys.executable, str(TOOLS / "generate-starter-catalog.py"), "--check"],
                       check=True)
        self.assertLessEqual(len(ASSET.read_bytes().splitlines()), 800)

    def test_legacy_board_geometry_and_anchors_remain_on_page_one(self):
        self.assertEqual(self.page["name"], "Components")
        self.assertEqual(self.page["id"], "starter-components")
        self.assertEqual(self.page["backgroundColor"], "#F5F5F5")
        self.assertEqual(self.doc["children"], [])
        self.assertNotIn("comments", self.doc)
        legacy = {key: value for key, value in self.doc.items() if key != "pages"}
        legacy["children"] = [self.legacy]
        canonical = json.dumps(legacy, sort_keys=True, ensure_ascii=False,
                               separators=(",", ":")).encode("utf-8")
        self.assertEqual(hashlib.sha256(canonical).hexdigest(), LEGACY_SHA256)
        self.assertEqual(self.legacy["id"], "starter-overview")

    def test_refs_use_real_local_masters_and_valid_descendant_keys(self):
        self.assertEqual(len(self.node_list), len(self.index), "authored IDs must be unique")
        masters = {node["id"]: node for node in self.catalog_nodes if node.get("reusable")}
        refs = [node for node in self.catalog_nodes if node["type"] == "ref"]
        self.assertEqual(len(masters), 22)
        self.assertEqual(len(refs), 20)
        for node in self.node_list:
            if node["type"] != "ref":
                continue
            with self.subTest(ref=node["id"]):
                master = self.index[node["ref"]]
                self.assertEqual(master["type"], "frame")
                self.assertTrue(master["reusable"])
                self.assertNotIn("children", node, "instances must not be baked clones")
                valid = {c["id"] for c in walk(master.get("children", []))}
                self.assertLessEqual(node.get("descendants", {}).keys(), valid)
        self.assertEqual(set(m["name"].split(" / ")[0] for m in masters.values()),
                         {"Tables", "Cards", "Forms", "Dialogs", "Surfaces", "Actions"})

        def check_graph(master, path):
            self.assertNotIn(master["id"], path, "component refs must be acyclic")
            path = (*path, master["id"])
            for child in walk(master.get("children", [])):
                if child["type"] == "ref":
                    check_graph(self.index[child["ref"]], path)

        for master in masters.values():
            check_graph(master, ())

    def test_variant_groups_have_live_member_and_override_links(self):
        groups = [node for node in self.catalog_nodes if node["type"] == "group"]
        self.assertEqual(len(groups), 3)
        for group in groups:
            with self.subTest(group=group["id"]):
                prefix = "op:component-variants "
                self.assertTrue(group["explain"].startswith(prefix))
                spec = json.loads(group["explain"][len(prefix):])
                self.assertEqual(spec["version"], 1)
                axis, = spec["axes"]
                self.assertEqual(len(axis["values"]), len(group["children"]))
                ids = [member["componentId"] for member in spec["members"]]
                self.assertEqual(ids, [child["id"] for child in group["children"]])
                roles = set(spec["members"][0]["links"])
                self.assertTrue(roles)
                for i, (entry, node) in enumerate(zip(spec["members"], group["children"])):
                    self.assertTrue(node["reusable"])
                    self.assertEqual(entry["choices"], [i])
                    self.assertEqual(set(entry["links"]), roles)
                    linked = {c["id"] for c in node["children"] if c["type"] == "text"}
                    self.assertLessEqual(set(entry["links"].values()), linked)
        action = self.index["cat-action-demo"]
        self.assertEqual(action["ref"], "cat-action-primary")
        self.assertEqual(action["descendants"], {"cat-action-primary-label": {"content": "Add record"}})

    def test_specimens_fit_columns_at_40_percent_and_continue_below_the_fold(self):
        absolute = {}

        def visit(node, parent=None, x=0, y=0):
            target = self.index[node["ref"]] if node["type"] == "ref" else node
            w, h = target["width"], target["height"]
            if parent:
                self.assertLessEqual(node["x"] + w, parent["width"], node["id"])
                self.assertLessEqual(node["y"] + h, parent["height"], node["id"])
            nx, ny = x + node["x"], y + node["y"]
            absolute[node["id"]] = (nx, ny, w, h)
            for child in node.get("children", []):
                visit(child, node, nx, ny)

        visit(self.catalog)
        self.assertEqual(absolute["starter-catalog"], (0, 800, 1652, 3140))
        left_x, _, left_w, _ = absolute["cat-data"]
        right_x, _, right_w, _ = absolute["cat-forms"]
        self.assertLess(left_x + left_w, right_x)
        self.assertLessEqual(right_x + right_w, self.catalog["width"])
        pan_x, pan_y = 438.4, -339.1
        for key in ("cat-table", "cat-card", "cat-surface-set"):
            with self.subTest(node=key):
                x, y, w, h = absolute[key]
                self.assertGreater(pan_x + 0.4 * x, 430, "clear the tool rail")
                self.assertLess(pan_x + 0.4 * (x + w), 992, "clear the comments dock")
                self.assertGreater(pan_y + 0.4 * y, 52, "clear the header")
                self.assertLess(pan_y + 0.4 * (y + h), 1130, "above the initial fold")
        x, y, w, h = absolute["cat-table"]
        for got, expected in zip((pan_x + x * 0.4, pan_y + y * 0.4, w * 0.4, h * 0.4),
                                 (456, 298.5, 278.4, 152)):
            self.assertAlmostEqual(got, expected)
        self.assertAlmostEqual(pan_x + right_x * 0.4, 886.4)
        for key in ("cat-search", "cat-select", "cat-code", "cat-choice", "cat-alert-caution"):
            x, y, w, h = absolute[key]
            self.assertLess(pan_x + 0.4 * x, 992, "show the start of the form")
            self.assertGreater(pan_x + 0.4 * (x + w), 992, "comments cover the right edge")
            self.assertLess(pan_x + 0.4 * (x + w), 1280, "fit the form with comments closed")
            self.assertGreater(pan_y + 0.4 * y, 52)
            self.assertLess(pan_y + 0.4 * (y + h), 1130)
        _, y, _, h = absolute["cat-modal-example"]
        self.assertGreater(pan_y + 0.4 * (y + h), 1130, "vertical navigation has more specimens")
        for node in self.catalog_nodes:
            self.assertIn(node["type"], {"frame", "group", "rectangle", "ellipse", "text", "ref", "path"})
            self.assertFalse({"events", "bindings", "state", "image", "imageSearchQuery"} & node.keys())
        slot = self.index["cat-table-scaffold-slot"]
        self.assertTrue(slot["clipContent"])
        hatch, = slot["children"]
        self.assertEqual(hatch["type"], "path")
        self.assertGreater(hatch["d"].count("M"), 100)


if __name__ == "__main__":
    unittest.main()
