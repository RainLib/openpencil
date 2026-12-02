"""Inspect unmodified Pen/desktop/Web SVG files for the Layer Blur receipt."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import xml.etree.ElementTree as ET

NS = {"s": "http://www.w3.org/2000/svg"}


def region(element):
    return [float(element.get(key)) for key in ("x", "y", "width", "height")]


def read(root, name):
    raw = (root / f"{name}.svg").read_bytes()
    svg = ET.fromstring(raw)
    assert svg.tag == f"{{{NS['s']}}}svg"
    assert not svg.findall(".//s:image", NS), name
    assert not any(k.split("}")[-1] == "href" for node in svg.iter() for k in node.attrib), name
    return raw, svg


def outline(raw, svg):
    return {"sha256": hashlib.sha256(raw).hexdigest(), "bytes": len(raw), "root": svg.attrib,
            "paths": len(svg.findall(".//s:path", NS)), "images": 0}


def pen(root, name, radius, snapshot, leaf=False, turned=False):
    raw, svg = read(root, name)
    inspector = json.loads((root / f"{snapshot}.json").read_text())["result"]["snapshot"]
    effect = inspector.split('StaticText "Blur"')[-1]
    actual_radius = float(re.search(r'textbox \[ref=e\d+\]: ([0-9.]+)', effect).group(1))
    assert actual_radius == radius
    assert len(svg.findall(".//s:path", NS)) == (0 if leaf else 1)
    matches = svg.findall(".//s:filter", NS)
    assert len(matches) == (1 if radius else 0)
    receipt = outline(raw, svg) | {"radius": actual_radius, "rotationDegrees": 27 if turned else 0}
    if not radius:
        assert not any("filter" in node.attrib for node in svg.iter())
        source, = (node for node in svg.findall(".//s:rect", NS) if node.get("width") == "195")
        assert source.get("height") == "120" and source.get("transform") == "translate(314 125)"
        receipt.update(source=source.attrib, transform=source.get("transform"), sigma=0)
        return receipt
    filter_node, = matches
    target, = (node for node in svg.iter() if node.get("filter") == f"url(#{filter_node.get('id')})")
    source, = target.findall("s:rect", NS)
    deviation = float(filter_node.find("s:feGaussianBlur", NS).get("stdDeviation"))
    assert deviation == radius / 2
    assert filter_node.get("filterUnits") == "userSpaceOnUse"
    assert filter_node.get("primitiveUnits", "userSpaceOnUse") == "userSpaceOnUse"
    assert filter_node.get("color-interpolation-filters") == "sRGB"
    p = 3 * deviation
    assert region(filter_node) == [-p, -p, 195 + 2 * p, 120 + 2 * p]
    assert (source.get("width"), source.get("height")) == ("195", "120")
    transform = target.get("transform")
    if turned:
        assert transform.startswith("matrix(")
        a, b, c, d, _, _ = map(float, transform[7:-1].split())
        cosine, sine = math.cos(math.radians(27)), math.sin(math.radians(27))
        for observed, expected in zip((a, b, c, d), (cosine, -sine, sine, cosine)):
            assert abs(observed - expected) < 0.00001
        if leaf:
            _, _, width, height = region(filter_node)
            assert abs(float(svg.get("width")) - (width * cosine + height * sine)) < 0.001
            assert abs(float(svg.get("height")) - (width * sine + height * cosine)) < 0.001
    else:
        assert transform == "translate(314 125)"
    receipt.update(filter=filter_node.attrib, sigma=deviation, source=source.attrib, transform=transform)
    return receipt


def openpencil(root, name):
    raw, svg = read(root, name)
    parents = {child: parent for parent in svg.iter() for child in parent}

    def ancestors(node):
        while node in parents:
            node = parents[node]
            yield node

    by_id = {node.get("id"): node for node in svg.iter() if "id" in node.attrib}
    leaf = name.endswith("-leaf")
    page = name.endswith("-page")
    filters = {}
    expected = [("small-blur", 3.0)] if leaf else [("small-blur", 3.0), ("wide-blur", 7.75)]
    assert len(svg.findall(".//s:filter", NS)) == len(expected), name
    for id_, sigma in expected:
        node = by_id[id_]
        filter_group, = (p for p in ancestors(node) if "filter" in p.attrib)
        definition = by_id[filter_group.get("filter")[5:-1]]
        assert definition.get("filterUnits") == definition.get("primitiveUnits") == "userSpaceOnUse"
        assert definition.get("color-interpolation-filters") == "sRGB"
        actual_sigma = float(definition.find("s:feGaussianBlur", NS).get("stdDeviation"))
        assert actual_sigma == sigma
        x, y, width, height = region(node)
        h = 3 * sigma
        assert region(definition) == [x - h, y - h, width + 2 * h, height + 2 * h]
        assert any("clip-path" in p.attrib for p in ancestors(filter_group))
        transform = next((p.get("transform") for p in ancestors(filter_group) if "transform" in p.attrib), None)
        assert bool(transform) == (id_ == "wide-blur")
        filters[id_] = {"filter": definition.attrib, "sigma": sigma, "transform": transform}
    if leaf:
        assert svg.get("viewBox") == "171 121 108 72"
        assert "wide-blur" not in by_id and "plain-path" not in by_id
    else:
        for id_ in ("zero-blur", "plain-path", "overlay"):
            assert not any("filter" in p.attrib for p in ancestors(by_id[id_])), id_
        assert by_id["plain-path"].tag.endswith("}path")
        assert list(svg.iter()).index(by_id["overlay"]) > list(svg.iter()).index(by_id["wide-blur"])
    assert ("page-only" in by_id) == page
    return outline(raw, svg) | {"filters": filters}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipts", type=Path)
    args = parser.parse_args()
    root = args.receipts
    report = {"pen": {}, "openpencil": {}}
    samples = [("pen-r00", 0, "pen-r00-verified-effect-dialog", False, False),
               ("pen-r06", 6, "pen-r06-verified-values", False, False),
               ("pen-r155", 15.5, "pen-r155-verified-effect-dialog", False, False),
               ("pen-r12-rot", 12, "pen-r12-rot-verified-effect-dialog", False, True),
               ("pen-r12-rot-leaf", 12, "pen-r12-rot-verified-effect-dialog", True, True)]
    for name, radius, inspector, leaf, turned in samples:
        report["pen"][name] = pen(root, name, radius, inspector, leaf, turned)
    for name in ("web-page", "desktop-page", "web-board", "desktop-board", "desktop-leaf"):
        report["openpencil"][name] = openpencil(root, name)
    report["matchingScopeBytes"] = {scope: report["openpencil"][f"web-{scope}"]["sha256"] ==
                                    report["openpencil"][f"desktop-{scope}"]["sha256"]
                                    for scope in ("page", "board")}
    (root / "svg-layer-blur-xml.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report["matchingScopeBytes"], indent=2))


if __name__ == "__main__":
    main()
