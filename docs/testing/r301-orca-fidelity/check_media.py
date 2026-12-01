#!/usr/bin/env python3
# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow==12.0.0"]
# ///
"""Check the saved editable wire and the actual bitmap pixels."""

import argparse
import base64
import io
import json
from pathlib import Path

from PIL import Image


FEATURES = {
    "Orca CLI", "Split Anything", "Jump Anywhere", "Drag Files to Agents",
    "Design Mode", "Rich Previews", "Mobile Emulator", "Dictation", "Usage & Accounts",
    "Automations", "Computer Use", "Plugins",
}


def flatten(node):
    yield node
    for child in node.get("children", ()):
        yield from flatten(child)


def load(wire):
    _, body = wire.read_text().split("\n", 1)
    snapshot = json.loads(body)
    return list(flatten(snapshot["root"])), snapshot.get("truncated", False)


def raster(node):
    uri = node["src"]
    assert uri.startswith("data:image/png;base64,"), uri[:64]
    return Image.open(io.BytesIO(base64.b64decode(uri.split(",", 1)[1]))).convert("RGBA")


def center(node):
    png = raster(node)
    return png.getpixel((png.width // 2, png.height // 2))


def check_beam(beam):
    assert beam["svgCapture"] == "isolated-raster", beam["svgCapture"]
    image = raster(beam)
    histogram = image.getchannel("A").histogram()
    assert histogram[0] > 0.8 * image.width * image.height, "unexpected filled SVG background"
    assert sum(histogram[1:]) > 100, "the beam should contain actual ink"


def check_fixture(path, blocked=False):
    nodes, truncated = load(path)
    assert not truncated
    text = {n.get("text") for n in nodes}
    assert {"Visible card one", "Visible card two", "Editable paragraph two"} <= text
    assert "Closed control marker" not in text
    check_beam(next(n for n in nodes if n.get("svgCapture") == "isolated-raster"))
    sprites = [n for n in nodes if n.get("tag") == "img" and n["rect"]["w"] == 18]
    avatars = [n for n in nodes if n.get("tag") == "img" and n["rect"]["w"] == 40]
    assert len(avatars) == 2
    assert sum(not n.get("tainted") for n in avatars) == (0 if blocked else 1)
    if blocked:
        assert not sprites
    else:
        assert len(sprites) == 2
        assert center(sprites[0]) == (16, 195, 255, 255)
        r, g, b, a = center(sprites[1])
        assert abs(r - 86) <= 1 and r == g == b and a == 255
        assert center(avatars[0]) != center(avatars[1])
    print(f"Verified fixture with policy blocked={blocked}")


def check_site(path, desktop):
    nodes, truncated = load(path)
    def section_with(title):
        return next(n for n in nodes if n.get("tag") == "section" and
                    any(t.get("text", "").startswith(title) for t in flatten(n)))
    features = set(t.get("text") for t in flatten(section_with("Agent-first, end to end.")))
    assert FEATURES <= features, FEATURES - features
    badges = [n for n in flatten(section_with("Bring your own")) if n.get("tag") == "img" and
              n["rect"]["w"] == 14 and n["rect"]["h"] == 14 and not n.get("tainted")]
    avatars = [n for n in flatten(section_with("Built by engineers")) if n.get("tag") == "img" and
               n["rect"]["w"] == 40 and n["rect"]["h"] == 40 and not n.get("tainted")]
    assert len(badges) >= 27 and len({n["src"] for n in badges}) >= 25
    assert len(avatars) == len({n["src"] for n in avatars}) == 8
    assert all(sum(raster(n).getchannel("A").histogram()[1:]) > 0 for n in badges + avatars)
    if desktop:
        check_beam(next(n for n in flatten(section_with("Bots inside")) if
                        n.get("tag") == "svg" and n["rect"]["w"] > 800))
    print(f"{len(FEATURES)} feature cards, {len(badges)} badges, {len(avatars)} avatars, bounded sweep incomplete={truncated}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("fixture", "csp", "desktop", "mobile"))
    parser.add_argument("wire", type=Path)
    args = parser.parse_args()
    if args.mode in ("fixture", "csp"):
        check_fixture(args.wire, args.mode == "csp")
    else:
        check_site(args.wire, args.mode == "desktop")


if __name__ == "__main__":
    main()
