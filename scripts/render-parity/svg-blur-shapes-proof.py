"""Verify the original Inspector and File SVGs for the R39 shape probes."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import re
import xml.etree.ElementTree as ET

NS = {"s": "http://www.w3.org/2000/svg"}


def read(root, name):
    raw = (root / f"{name}.svg").read_bytes()
    svg = ET.fromstring(raw)
    assert not svg.findall(".//s:image", NS), name
    assert not any(key.split("}")[-1] == "href" for n in svg.iter() for key in n.attrib), name
    return svg, {"bytes": len(raw), "sha256": sha256(raw).hexdigest(), "root": svg.attrib}


def rect(attrs):
    return [float(attrs[key]) for key in ("x", "y", "width", "height")]


def inspector(root, name, radius, angle):
    tree = json.loads((root / f"{name}.json").read_text())["result"]["snapshot"]
    blur = re.search(r'textbox \[ref=e\d+\]: ([0-9.]+)', tree.split('StaticText "Blur"')[-1])
    assert float(blur.group(1)) == radius
    angles = re.findall(r'textbox \[ref=e\d+\]: (-?[0-9.]+)°', tree)
    assert float(angles[0]) == angle
    return {"radius": radius, "rotationDegrees": angle}


def filter_record(node):
    assert node.get("filterUnits") == node.get("primitiveUnits", "userSpaceOnUse") == "userSpaceOnUse"
    assert node.get("color-interpolation-filters") == "sRGB"
    blur, = list(node)
    assert blur.tag == f"{{{NS['s']}}}feGaussianBlur"
    return {"attributes": node.attrib, "sigma": float(blur.get("stdDeviation")), "region": rect(node.attrib)}


def check_pen(root):
    report = {}
    for name, shape, r, angle, expected in [
        ("pen-path", "path", 12, 17, [-18, -18, 228, 181]),
        ("pen-ellipse", "ellipse", 10, 0, [-15, -15, 174, 148]),
        ("pen-zero", "ellipse", 0, 0, None),
    ]:
        svg, record = read(root, name)
        obj, = svg.findall(f".//s:{shape}", NS)
        record.update(shape=shape, source=obj.attrib, inspector=inspector(root, f"{name}-verified", r, angle))
        filters = svg.findall(".//s:filter", NS)
        if r:
            definition, = filters
            result = filter_record(definition)
            assert result["sigma"] == r / 2 and result["region"] == expected
            group, = (g for g in svg.findall(".//s:g", NS) if obj in list(g))
            assert group.get("filter") == f"url(#{definition.get('id')})"
            record.update(filter=result, transform=group.get("transform"))
        else:
            assert not filters and "filter" not in obj.attrib
            assert svg.get("viewBox") == "0 0 144 118"
        if shape == "path":
            assert obj.get("d") == "M0 16l148-16 44 99-139 46z"
            c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
            a, b, cc, d, _, _ = map(float, record["transform"][7:-1].split())
            assert all(abs(u - v) < 0.00001 for u, v in zip((a, b, cc, d), (c, -s, s, c)))
            assert abs(float(svg.get("width")) - (228 * c + 181 * s)) < 0.001
            assert abs(float(svg.get("height")) - (228 * s + 181 * c)) < 0.001
        else:
            assert [obj.get(key) for key in ("cx", "cy", "rx", "ry")] == ["72", "59", "72", "59"]
            if r:
                assert svg.get("viewBox") == "0 0 174 148" and record["transform"] == "translate(15 15)"
        assert svg.find(".//s:clipPath", NS) is None, name
        report[name] = record
    board, record = read(root, "pen-board")
    scope, = (g for g in board.findall("s:g", NS) if "clip-path" in g.attrib)
    child_groups = scope.findall("s:g", NS)
    assert [child.tag.split("}")[-1] for g in child_groups for child in g] == ["path", "ellipse"]
    assert len(board.findall(".//s:filter", NS)) == 2
    record.update(clip=board.find(".//s:clipPath/s:rect", NS).attrib,
                  childTransforms=[g.attrib for g in child_groups])
    assert record["clip"] == {"width": "532", "height": "376"}
    report["pen-board"] = record
    return report


def check_openpencil(root, name, legacy_contextual_ellipse=False):
    svg, record = read(root, name)
    parents = {child: parent for parent in svg.iter() for child in parent}
    ids = {node.get("id"): node for node in svg.iter() if "id" in node.attrib}

    def ancestors(node):
        while node in parents:
            node = parents[node]
            yield node

    ellipse_only = name.endswith("-ellipse")
    cases = [("ellipse-blur", "ellipse", 5, [325, 123, 156, 126])]
    if not ellipse_only:
        cases.append(("path-blur", "path", 6, [52, 82, 188, 150]))
    assert len(svg.findall(".//s:filter", NS)) == len(cases)
    effects = {}
    for id_, shape, sigma, expected in cases:
        obj = ids[id_]
        assert obj.tag == f"{{{NS['s']}}}{shape}"
        group, = (p for p in ancestors(obj) if "filter" in p.attrib)
        definition = ids[group.get("filter")[5:-1]]
        f = filter_record(definition)
        assert f["sigma"] == sigma and f["region"] == expected
        clip = next((p.get("clip-path") for p in ancestors(group) if "clip-path" in p.attrib), None)
        transform = next((p.get("transform") for p in ancestors(group) if "transform" in p.attrib), None)
        if shape == "path":
            assert transform.startswith("matrix(") and obj.get("transform").startswith("matrix(")
            assert obj.get("d") == "M0 16l148-16 44 99-139 46z"
            sx, b, c, sy, _, _ = map(float, obj.get("transform")[7:-1].split())
            assert b == c == 0 and abs(sx - 152 / 192) < 1e-6 and abs(sy - 114 / 145) < 1e-6
        effects[id_] = {"filter": f, "source": obj.attrib, "outerTransform": transform, "clip": clip}
    if ellipse_only:
        clip = effects["ellipse-blur"]["clip"]
        assert "path-blur" not in ids
        if legacy_contextual_ellipse:
            assert svg.get("viewBox") == "325 123 145 126"
            assert clip is not None and "ancestor-clip" in clip
        else:
            assert svg.get("viewBox") == "325 123 156 126" and clip is None
    else:
        assert all(effect["clip"] is not None for effect in effects.values())
        for id_ in ("zero-ellipse", "plain-path", "overlay"):
            assert not any("filter" in p.attrib for p in ancestors(ids[id_])), id_
        assert list(svg.iter()).index(ids["ellipse-blur"]) < list(svg.iter()).index(ids["overlay"])
    assert ("page-only" in ids) == name.endswith("-page")
    record["effects"] = effects
    return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipts", type=Path)
    parser.add_argument(
        "--legacy-contextual-ellipse", action="store_true",
        help="Check the pre-R42 recorded R39 leaf",
    )
    args = parser.parse_args()
    root = args.receipts
    pen = check_pen(root)
    names = ["web-page", "web-board", "desktop-page", "desktop-board", "desktop-ellipse"]
    op = {name: check_openpencil(root, name, args.legacy_contextual_ellipse) for name in names}
    equal = {s: op[f"web-{s}"]["sha256"] == op[f"desktop-{s}"]["sha256"] for s in ("page", "board")}
    (root / "svg-blur-shapes-xml.json").write_text(json.dumps({"pen": pen, "openpencil": op, "equal": equal}, indent=2) + "\n")
    print(json.dumps(equal))


if __name__ == "__main__":
    main()
