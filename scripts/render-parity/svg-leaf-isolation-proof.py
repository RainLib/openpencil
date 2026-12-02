"""Inspect the original R42 File and Inspector SVGs without modifying their markup."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import re
import xml.etree.ElementTree as ET

NS = {"s": "http://www.w3.org/2000/svg"}


def read(root, name):
    data = (root / f"{name}.svg").read_bytes()
    svg = ET.fromstring(data)
    assert not svg.findall(".//s:image", NS), name
    clips = [n.attrib for n in svg.findall(".//s:clipPath/s:rect", NS)]
    transforms = [n.get("transform") for n in svg.iter() if "transform" in n.attrib]
    filters = [dict(n.attrib, sigma=float(n.find("s:feGaussianBlur", NS).get("stdDeviation")))
               for n in svg.findall(".//s:filter", NS)]
    return svg, {"sha256": sha256(data).hexdigest(), "view": svg.attrib, "clips": clips,
                 "transforms": transforms, "filters": filters}


def position(root, name):
    snapshot = json.loads((root / f"{name}-export-ready.json").read_text())["result"]["snapshot"]
    body = snapshot.split('StaticText "Position"')[1]
    x, y, angle = re.findall(r'textbox \[ref=e\d+\]: (-?[0-9.]+)°?', body)[:3]
    return list(map(float, (x, y, angle)))


def rotate(svg, matrix, box, ccw=25):
    assert matrix.startswith("matrix(")
    a, b, c, d, e, f = map(float, matrix[7:-1].split())
    cos, sin = math.cos(math.radians(ccw)), math.sin(math.radians(ccw))
    assert max(abs(u - v) for u, v in zip((a, b, c, d), (cos, -sin, sin, cos))) < 0.00001
    x, y, w, h = box
    corners = [(a * u + c * v + e, b * u + d * v + f) for u in (x, x + w) for v in (y, y + h)]
    xs, ys = zip(*corners)
    measured = list(map(float, svg.get("viewBox").split()))
    expected = [min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys)]
    assert max(abs(u - v) for u, v in zip(measured, expected)) < 0.001, (measured, expected)
    assert measured[2:] == [float(svg.get(key)) for key in ("width", "height")]


def pen(root):
    report = {}
    for label, shape, body, halo, positions in [
        ("plain", "rect", (100, 70), (100, 70), {"inside": [53, 60, 0], "cross": [454, 60, 0], "rot": [436.82, 31.56, 25]}),
        ("ellipse", "ellipse", (104, 84), (134, 114), {"inside": [230, 169, 0], "cross": [440, 169, 0], "rot": [470.2, 134.57, 25]}),
    ]:
        for lane in ("inside", "cross", "rot"):
            name = f"pen-{label}-{lane}"
            svg, data = read(root, name)
            assert not data["clips"], name
            source, = svg.findall(f".//s:{shape}", NS)
            data["source"] = source.attrib
            data["objectPosition"] = position(root, name)
            assert data["objectPosition"] == positions[lane], (name, data["objectPosition"])
            if label == "plain":
                assert source.get("rx") == "12" and not data["filters"]
                assert tuple(float(source.get(key)) for key in ("width", "height")) == body
            else:
                assert [source.get(k) for k in ("cx", "cy", "rx", "ry")] == ["52", "42", "52", "42"]
                filter_, = data["filters"]
                assert [filter_.get(i) for i in ("x", "y", "width", "height", "sigma")] == ["-15", "-15", "134", "114", 5]
            if lane == "rot":
                offset = (0, 0) if label == "plain" else (-15, -15)
                rotate(svg, data["transforms"][0], (*offset, *halo))
            else:
                assert svg.get("viewBox") == f"0 0 {halo[0]} {halo[1]}"
            report[name] = data
        assert report[f"pen-{label}-inside"]["sha256"] == report[f"pen-{label}-cross"]["sha256"]

    for lane, width, clip in [("clipped", "500", True), ("open", "559", False), ("rot", "601.0703", True)]:
        name = f"pen-frame-{lane}"
        svg, data = read(root, name)
        assert svg.get("width") == width and bool(data["clips"]) == clip
        assert len(data["filters"]) == 1
        data["objectPosition"] = position(root, name)
        if lane == "rot":
            assert data["objectPosition"][2] == 25
            rotate(svg, data["transforms"][0], (0, 0, 500, 350))
        report[name] = data
    return report


def openpencil(root, name):
    svg, data = read(root, name)
    scope = name.split("-", 1)[1]
    by_id = {e.get("id"): e for e in svg.iter() if "id" in e.attrib}
    if scope in ("frame", "page"):
        assert len(data["clips"]) == 1 and len(data["filters"]) == 2
        assert ("page-only" in by_id) == (scope == "page")
        assert data["clips"][0] == {"x": "100", "y": "80", "width": "240", "height": "190", "rx": "0"}
        clipped = svg.find(".//s:g[@clip-path]", NS)
        assert clipped is not None
        assert {"plain-inside", "plain-cross", "glow-inside", "glow-cross"} <= {
            e.get("id") for e in clipped.iter()
        }
        return data
    assert not data["clips"], name
    views = {"plain-inside": "120 100 72 40", "plain-cross": "315 101 80 52",
             "glow-inside": "175 155 105 86", "glow-cross": "287 175 96 85"}
    if scope.endswith("-rot"):
        leaf = scope[:-4] + "-cross"
        rotate(svg, data["transforms"][0], list(map(float, views[leaf].split())))
    else:
        leaf = scope
        assert svg.get("viewBox") == views[scope], name
    data["source"] = by_id[leaf].attrib
    if scope.startswith("glow-"):
        assert by_id[leaf].tag.endswith("}ellipse")
        assert [f["sigma"] for f in data["filters"]] == [5]
    else:
        assert by_id[leaf].tag.endswith("}rect") and data["source"]["rx"] in ("10", "12")
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipts", type=Path)
    root = parser.parse_args().receipts
    references = pen(root)
    scopes = ("page", "frame", "plain-cross", "glow-cross", "plain-inside", "glow-inside")
    names = [f"{end}-{scope}" for end in ("desktop", "web") for scope in scopes]
    names += ["desktop-plain-rot", "desktop-glow-rot"]
    exports = {name: openpencil(root, name) for name in names}
    equal = {s: exports[f"web-{s}"]["sha256"] == exports[f"desktop-{s}"]["sha256"] for s in scopes}
    (root / "svg-leaf-isolation-xml.json").write_text(json.dumps({"pen": references, "openpencil": exports, "equal": equal}, indent=2) + "\n")
    assert all(equal.values()), equal
    print(json.dumps(equal))


if __name__ == "__main__":
    main()
