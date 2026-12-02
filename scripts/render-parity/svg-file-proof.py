"""Check real Pen and OpenPencil SVG downloads without regenerating them."""

import argparse
import base64
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory
import xml.etree.ElementTree as ET

NS = {"s": "http://www.w3.org/2000/svg"}
PREFIX = "data:image/png;base64,"


def rgba_from_png(ffmpeg, png):
    assert png.startswith(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
    width, height = struct.unpack(">II", png[16:24])
    with TemporaryDirectory() as work:
        source = Path(work) / "patch.png"
        pixels = Path(work) / "patch.rgba"
        source.write_bytes(png)
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "png_pipe", "-i",
                        str(source), "-f", "rawvideo", "-pix_fmt", "rgba", str(pixels)], check=True)
        rgba = pixels.read_bytes()
    assert len(rgba) == width * height * 4
    return (width, height), rgba


def pixel(rgba, width, x, y):
    return list(rgba[(y * width + x) * 4:(y * width + x) * 4 + 4])


def inspect(root, ffmpeg, name, probes):
    raw = (root / f"{name}.svg").read_bytes()
    svg = ET.fromstring(raw)
    assert svg.tag == f"{{{NS['s']}}}svg"
    images = svg.findall(".//s:image", NS)
    assert len(images) == 1, name
    image = images[0]
    for element in svg.iter():
        for key, value in element.attrib.items():
            if key.split("}")[-1] == "href":
                assert value.startswith(("#", PREFIX)), (name, key)
    href = image.attrib["href"]
    assert href.startswith(PREFIX), name
    png = base64.b64decode(href[len(PREFIX):], validate=True)
    (width, height), rgba = rgba_from_png(ffmpeg, png)
    occupied = [(i % width, i // width) for i, alpha in enumerate(rgba[3::4]) if alpha]
    assert occupied, name
    xs, ys = zip(*occupied)
    receipt = {
        "svgBytes": len(raw), "svgSha256": sha256(raw).hexdigest(), "svgRoot": svg.attrib,
        "paths": len(svg.findall(".//s:path", NS)), "texts": len(svg.findall(".//s:text", NS)),
        "placement": {k: v for k, v in image.attrib.items() if k != "href"},
        "patchBytes": len(png), "patchSha256": sha256(png).hexdigest(),
        "size": [width, height], "nonzeroAlphaBoundsInclusive": [min(xs), min(ys), max(xs), max(ys)],
        "alphaCounts": dict(sorted(Counter(rgba[3::4]).items())),
        "samplesRGBA": {f"{x},{y}": pixel(rgba, width, x, y) for x, y in probes},
    }
    (root / f"{name}-patch.png").write_bytes(png)
    (root / f"{name}-patch.rgba").write_bytes(rgba)
    return svg, receipt, rgba


def check_pen(root, ffmpeg):
    svg, receipt, _ = inspect(root, ffmpeg, "pen-hybrid", ((0, 0), (16, 20), (48, 20)))
    blur = ET.parse(root / "pen-layer-blur.svg").getroot()
    gaussian = blur.find(".//s:feGaussianBlur", NS)
    use = svg.find(".//s:use", NS)
    group = next(g for g in svg.findall(".//s:g", NS) if use in list(g))
    assert gaussian is not None and gaussian.attrib["stdDeviation"] == "2"
    assert blur.find(".//s:image", NS) is None and blur.find(".//s:path", NS) is not None
    assert receipt["paths"] == 1 and receipt["size"] == [64, 40]
    assert (root / "pen-hybrid-patch.png").read_bytes() == (root / "r30-proof-pixels.png").read_bytes()
    assert receipt["alphaCounts"] == {0: 1000, 160: 780, 255: 780}
    assert use.attrib == {"transform": "matrix(3 0 0 3 0 0)", "href": "#i3"}
    assert group.attrib["transform"] == "translate(226 234)"
    receipt["imageUse"] = {"use": use.attrib, "group": group.attrib}
    receipt["blurOnly"] = {"filter": blur.find(".//s:filter", NS).attrib, "gaussian": gaussian.attrib}
    return receipt


def check_openpencil(root, ffmpeg, name):
    svg, receipt, rgba = inspect(root, ffmpeg, name, ((0, 0), (12, 10), (32, 40), (96, 40)))
    nodes = list(svg.iter())
    ids = {element.attrib["id"]: i for i, element in enumerate(nodes) if "id" in element.attrib}
    if not name.endswith("-leaf"):
        assert receipt["paths"] == 1 and receipt["texts"] > 0, name
        assert ids["vector-path"] < ids["under-picture"] < ids["png-leaf"] < ids["vector-title"], name
    else:
        assert receipt["paths"] == receipt["texts"] == 0
    assert ("page-only" in ids) == name.endswith("-page"), name
    assert receipt["size"] == [128, 80], name
    assert receipt["placement"] == {"id": "png-leaf", "x": "232", "y": "82", "width": "128",
                                    "height": "80", "preserveAspectRatio": "none", "opacity": "1"}, name
    samples = receipt["samplesRGBA"]
    assert samples["0,0"] == [0, 0, 0, 0] and samples["12,10"][3] < 25, name
    assert samples["32,40"][0] > 210 and 118 <= samples["32,40"][3] <= 122, name
    assert samples["96,40"][2] > 210 and 190 <= samples["96,40"][3] <= 192, name
    return receipt, rgba


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipts", type=Path)
    parser.add_argument("--ffmpeg", default="ffmpeg")
    args = parser.parse_args()
    root = args.receipts
    report = {"pen": check_pen(root, args.ffmpeg), "openPencil": {}, "comparisons": {}}
    rasters = {}
    for name in ("web-page", "web-selection", "desktop-page", "desktop-selection", "desktop-leaf"):
        report["openPencil"][name], rasters[name] = check_openpencil(root, args.ffmpeg, name)
    for scope in ("page", "selection"):
        web, native = rasters[f"web-{scope}"], rasters[f"desktop-{scope}"]
        assert report["openPencil"][f"web-{scope}"]["svgRoot"] == report["openPencil"][f"desktop-{scope}"]["svgRoot"]
        report["comparisons"][scope] = {
            "unequalPixels": sum(web[i:i+4] != native[i:i+4] for i in range(0, len(web), 4)),
            "maxChannelDeltaRGBA": [max(abs(a - b) for a, b in zip(web[i::4], native[i::4])) for i in range(4)],
        }
    assert rasters["web-page"] == rasters["web-selection"]
    assert rasters["desktop-page"] == rasters["desktop-selection"] == rasters["desktop-leaf"]
    (root / "svg-xml-pixels.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report["comparisons"], indent=2))


if __name__ == "__main__":
    main()
