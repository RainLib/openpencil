#!/usr/bin/env python3
"""Compare the common Inspector band and sample the editable artboard.

The inputs are lossless browser screenshots (CSS pixels) and the native
Skia replay's 2x captures. Compare CSS centers and report the actual
difference. This is a diagnostic, not an image equality threshold.
"""

import argparse
import json
import struct
from pathlib import Path
import zlib


def png(path):
    source = path.read_bytes()
    if source[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"Not a PNG: {path}")
    cursor = 8
    compressed = bytearray()
    while cursor < len(source):
        length, kind = struct.unpack_from(">I4s", source, cursor)
        chunk = source[cursor + 8:cursor + 8 + length]
        cursor += 12 + length
        if kind == b"IHDR":
            w, h, depth, mode, compression, filters, interlace = struct.unpack(">IIBBBBB", chunk)
            if (depth, compression, filters, interlace) != (8, 0, 0, 0) or mode not in (2, 6):
                raise ValueError(f"Unsupported PNG format: {path}")
        elif kind == b"IDAT":
            compressed.extend(chunk)
        elif kind == b"IEND":
            break
    bpp = 3 if mode == 2 else 4
    stride = w * bpp
    data = zlib.decompress(compressed)
    pixels = []
    prior = bytes(stride)
    for off in range(0, len(data), stride + 1):
        mode = data[off]
        row = bytearray(data[off + 1:off + 1 + stride])
        if mode == 1:
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 255
        elif mode == 2:
            for i in range(stride):
                row[i] = (row[i] + prior[i]) & 255
        elif mode == 3:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + (left + prior[i]) // 2) & 255
        elif mode == 4:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                corner = prior[i - bpp] if i >= bpp else 0
                above = prior[i]
                guess = left + above - corner
                x, y, z = abs(guess - left), abs(guess - above), abs(guess - corner)
                predictor = left if x <= y and x <= z else above if y <= z else corner
                row[i] = (row[i] + predictor) & 255
        elif mode != 0:
            raise ValueError(f"Unexpected PNG filter {mode}: {path}")
        pixels.append(row)
        prior = row

    def sample(x, y, scale=1):
        column = (x * scale + scale // 2) * bpp
        row = pixels[y * scale + scale // 2]
        return tuple(row[column:column + 3])

    return (w, h), sample


def compare(left, right, crop, scale=1):
    x1, y1, x2, y2 = crop
    count = (x2 - x1) * (y2 - y1)
    sums, same, peak = 0, 0, 0
    for y in range(y1, y2):
        for x in range(x1, x2):
            a, b = left(x, y), right(x, y, scale)
            delta = [abs(u - v) for u, v in zip(a, b)]
            sums += sum(delta)
            peak = max(peak, *delta)
            same += a == b
    return {"crop": crop, "pixels": count, "exactRgb": same, "maxDelta": peak,
            "meanAbsChannel": round(sums / (3 * count), 4)}


def main():
    args = argparse.ArgumentParser()
    args.add_argument("receipts", type=Path)
    base = args.parse_args().receipts
    result = {}
    for viewport, x0 in [(1298, 1069), (820, 591)]:
        pen_size, pen = png(base / f"pen-rectangle-{viewport}.png")
        web_size, web = png(base / f"web-rectangle-{viewport}.png")
        native_size, native = png(base / f"native-r5-rectangle-{viewport}.png")
        assert web_size == pen_size
        assert native_size == (2 * web_size[0], 2 * web_size[1])
        # Compare the common body through Effects, stopping before runtime-
        # specific Code/Export. Skip the 1 px rounded outer border.
        crop = (x0 + 2, 54, x0 + 219, 689)
        result[str(viewport)] = {
            "cssSize": web_size,
            "nativePixels": native_size,
            "penVsWeb": compare(pen, web, crop),
            "webVsNative": compare(web, native, crop, 2),
        }
        if viewport == 1298:
            bounds = [(560, 370), (716, 429), (777, 445)]
            result[str(viewport)]["artboardRgb"] = {
                "points": bounds,
                "pen": [pen(*p) for p in bounds],
                "web": [web(*p) for p in bounds],
                "native": [native(*p, 2) for p in bounds],
            }
    for name in ["web-shader-image-before-save.png", "web-shader-reopened.png"]:
        if (base / name).is_file():
            _, point = png(base / name)
            result[name] = {"left": point(570, 408), "right": point(720, 408)}
    for name, scale, x0, y0 in [
        ("web-export-2x.png", 2, 0, 0),
        ("native-exact-1x/frame.png", 1, 58, 80),
        ("native-exact-2x/frame.png", 2, 58, 80),
    ]:
        if (base / name).is_file():
            dimensions, point = png(base / name)
            result[name] = {"size": dimensions,
                            "left": point(x0 + 42, y0 + 60, scale),
                            "right": point(x0 + 192, y0 + 60, scale)}
    print(json.dumps(result, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
