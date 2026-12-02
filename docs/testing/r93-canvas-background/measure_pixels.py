#!/usr/bin/env python3
"""Measure R93's unobstructed screenshot crop. Requires Pillow."""

import argparse
import json
from collections import Counter
from pathlib import Path

from PIL import Image


def hex_color(rgb):
    return "#{:02X}{:02X}{:02X}".format(*rgb)


def period(samples):
    if not any(min(row) != max(row) for row in samples):
        return None
    for step in range(1, len(samples[0]) // 2 + 1):
        if all(row[:-step] == row[step:] for row in samples):
            return step
    return None


def measure(path, box):
    with Image.open(path) as screenshot:
        image = screenshot.convert("RGB")
        if not (0 <= box[0] < box[2] <= image.width and 0 <= box[1] < box[3] <= image.height):
            raise ValueError(f"{path}: crop {box} is outside the {image.size} screenshot")
        crop = image.crop(box)
        raw = crop.tobytes()
        pixels = list(zip(raw[::3], raw[1::3], raw[2::3]))
        colors = Counter(pixels).most_common()
        background, matching = colors[0]
        mask = bytes(pixel != background for pixel in pixels)
        rows = [mask[i : i + crop.width] for i in range(0, len(mask), crop.width)]
        cols = [mask[x::crop.width] for x in range(crop.width)]
        return {
            "file": path.name,
            "viewport": image.size,
            "crop": box,
            "mode": hex_color(background),
            "off_mode_pixels": len(pixels) - matching,
            "swatches": [[hex_color(rgb), count] for rgb, count in colors[:12]],
            "repeat_px_xy": [period(rows), period(cols)],
            "viewport_center": hex_color(image.getpixel((image.width // 2, image.height // 2))),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("png", type=Path, nargs="+")
    parser.add_argument("--crop", type=int, nargs=4, default=(96, 112, 352, 240))
    args = parser.parse_args()
    print(json.dumps([measure(path, args.crop) for path in args.png], indent=2))
