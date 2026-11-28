#!/usr/bin/env python3
"""Check R96 PNG receipts. Requires Pillow."""

import argparse
import json
from pathlib import Path

from PIL import Image, ImageChops


DARK = (24, 24, 27)
DARK_LINES = (41, 41, 44)
LIGHT = (246, 246, 246)
MATTE = (96, 112, 352, 240)


def picture(root, name):
    with Image.open(root / (name + ".png")) as png:
        return png.convert("RGB")


def flat(image, color):
    return image.getextrema() == tuple((value, value) for value in color)


def residues(line, mod, baseline):
    return {i % mod for i, pixel in line if pixel != baseline}


def check_pen(root):
    below = picture(root, "threshold-0-400").crop(MATTE)
    assert flat(below, DARK)
    assert flat(picture(root, "threshold-4-401").crop(MATTE), DARK)
    subtle = picture(root, "threshold-5-402").crop(MATTE)
    assert subtle.getextrema() == ((24, 25), (24, 25), (27, 28))

    before = picture(root, "dark-before-pan-1600")
    after = picture(root, "dark-after-pan-1600")
    off = picture(root, "dark-off-after-pan-1600")
    light = picture(root, "light-after-pan-1600")
    light_off = picture(root, "light-off-after-pan-1600")
    original = (580, 250, 680, 350)
    shifted = (599, 261, 699, 361)
    assert ImageChops.difference(before.crop(original), after.crop(shifted)).getbbox() is None
    for im, xs, ys in [(before, {9, 10}, {0, 15}), (after, {12, 13}, {10, 11})]:
        assert residues(((x, im.getpixel((x, 646))) for x in range(96, 352)), 16, DARK) == xs
        assert residues(((y, im.getpixel((901, y))) for y in range(610, 681)), 16, DARK) == ys
    accent, inside = (204, 51, 0), (624, 270, 684, 350)
    assert flat(off.crop(inside), accent) and flat(light_off.crop(inside), accent)
    assert after.crop(inside).getextrema() == ((204, 208), (51, 66), (0, 19))
    assert light.crop(inside).getextrema() == after.crop(inside).getextrema()

    for state in ("before", "after"):
        hidpi = picture(root, f"dpr2-{state}-pan-800")
        assert hidpi.size == (2048, 1536)
        assert hidpi.crop((100, 200, 676, 500)).getextrema() == tuple(zip(DARK, DARK_LINES))
        rows = [residues(((x, hidpi.getpixel((x, y))) for x in range(100, 676)), 16, DARK) for y in range(200, 216)]
        assert sum(len(row) == 16 for row in rows) == 2
        assert all(len(row) in (2, 16) for row in rows)
    return {"flat_percent": [400, 401], "first_visible_sample_percent": 402, "pan_css_px": [19, 11], "device_pixels_at_800_percent_dpr2": [16, 2]}


def check_candidate(root):
    for name in ("candidate-100-empty", "candidate-800-empty-off", "candidate-800-reloaded-off"):
        assert flat(picture(root, name).crop(MATTE), DARK), name
    before = picture(root, "candidate-800-empty-on")
    after = picture(root, "candidate-800-empty-panned")
    aligned = ImageChops.difference(before.crop(MATTE), after.crop((115, 123, 371, 251)))
    assert aligned.getbbox() is None, "the same pixels must follow a +19,+11 pan"
    for im, base in ((before, DARK), (picture(root, "candidate-800-light-on"), LIGHT)):
        rows = [residues(((x, im.getpixel((x, y))) for x in range(96, 352)), 8, base) for y in range(112, 120)]
        assert sum(len(row) == 8 for row in rows) == 2
        assert all(len(row) in (2, 8) for row in rows)
    return {"flat_standard_and_disabled_reload": True, "pan_css_px": [19, 11], "period_css_px_at_800_percent": 8}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", choices=("pen", "candidate"))
    parser.add_argument("captures", type=Path)
    args = parser.parse_args()
    print(json.dumps((check_pen if args.source == "pen" else check_candidate)(args.captures), indent=2))
