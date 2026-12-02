#!/usr/bin/env python3
"""Generate original, tiny TrueType fixtures. No font SDK or installed font is used."""

import argparse
from pathlib import Path
from struct import iter_unpack, pack, unpack
import subprocess
import zlib


def padded(data):
    return data + bytes(-len(data) % 4)


def checksum(data):
    return sum(x[0] for x in iter_unpack(">I", padded(data))) & 0xFFFFFFFF


def glyph(points):
    xs, ys = zip(*points)
    deltas = lambda seq: [b - a for a, b in zip((0, *seq), seq)]
    return padded(
        pack(">hhhhhHH", 1, min(xs), min(ys), max(xs), max(ys), len(xs) - 1, 0)
        + bytes([1] * len(xs))
        + pack(">" + "h" * len(xs) * 2, *deltas(xs), *deltas(ys))
    )


def tables(family, weight):
    bold = weight == 700
    advance = 790 if bold else 330
    width = advance - 40
    outlines = [
        b"",
        b"",
        glyph([(20, 0), (width, 0), (width, 700), (20, 700)]),
        glyph([(20, 0), (width, 0), (width, 280), (115, 280), (115, 700), (20, 700)]),
    ]
    locations = [sum(map(len, outlines[:i])) for i in range(5)]
    subfamily = "Bold" if bold else "Regular"
    names = [family, subfamily, f"{family} {subfamily}", f"{family} {subfamily}",
             family.replace(" ", "") + f"-{subfamily}"]
    name_data = b""
    names_dir = b""
    for name_id, string in zip([1, 2, 3, 4, 6], names):
        utf16 = string.encode("utf-16-be")
        names_dir += pack(">HHHHHH", 3, 1, 0x409, name_id, len(utf16), len(name_data))
        name_data += utf16
    # Format 4 ranges map space and A–B to glyphs 1, 2 and 3.
    cmap = pack(">HHHHI", 0, 1, 3, 1, 12) + pack(
        ">19H", 4, 40, 0, 6, 4, 1, 2, 32, 66, 65535, 0, 32, 65, 65535,
        -31 & 0xFFFF, -63 & 0xFFFF, 1, 0, 0
    ) + pack(">H", 0)
    return {
        b"head": pack(">IIIIHHQQhhhhHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5,
                      3, 1000, 0, 0, 0, 0, width, 700, int(bold), 8, 2, 1, 0),
        b"hhea": pack(">IhhhHhhhhhhhhhhhH", 0x10000, 800, -200, 0, advance,
                      0, 20, width, 1, 0, 0, 0, 0, 0, 0, 0, 4),
        b"maxp": pack(">I14H", 0x10000, 4, 6, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
        b"hmtx": b"".join(pack(">Hh", advance, left) for left in (0, 0, 20, 20)),
        b"loca": pack(">5I", *locations),
        b"glyf": b"".join(outlines),
        b"cmap": cmap,
        b"name": pack(">HHH", 0, len(names), 6 + len(names_dir)) + names_dir + name_data,
        b"post": pack(">IIhh5I", 0x30000, 0, -75, 50, 0, 0, 0, 0, 0),
        b"OS/2": pack(">HhHHH11h10s4I4s3H3h2H", 0, advance, weight, 5, 0,
                      *([0] * 11), bytes(10), 1, 0, 0, 0, b"OPFX",
                      32 if bold else 64, 32, 66, 800, -200, 0, 800, 200),
    }


def sfnt(tables):
    count = len(tables)
    power = 1 << (count.bit_length() - 1)
    out = pack(">IHHHH", 0x10000, count, 16 * power, power.bit_length() - 1, 16 * (count - power))
    offset = 12 + 16 * count
    directory = b""
    body = b""
    for tag, data in sorted(tables.items()):
        if tag == b"head":
            adjust = offset + 8
        directory += pack(">4sIII", tag, checksum(data), offset, len(data))
        body += padded(data)
        offset += len(padded(data))
    out += directory + body
    return out[:adjust] + pack(">I", (0xB1B0AFBA - checksum(out)) & 0xFFFFFFFF) + out[adjust + 4:]


def woff(ttf):
    count = unpack(">H", ttf[4:6])[0]
    offset = 44 + 20 * count
    directory = b""
    body = b""
    for i in range(count):
        tag, check, start, length = unpack(">4sIII", ttf[12 + 16 * i:28 + 16 * i])
        raw = ttf[start:start + length]
        compress = zlib.compress(raw, 9)
        data = compress if len(compress) < len(raw) else raw
        directory += pack(">4sIIII", tag, offset, len(data), length, check)
        body += padded(data)
        offset += len(padded(data))
    return pack(">4sIIHHIHHIIIII", b"wOFF", 0x10000, offset, count, 0, len(ttf),
                1, 0, 0, 0, 0, 0, 0) + directory + body


def base128(num):
    numbers = [num & 127]
    while num > 127:
        num >>= 7
        numbers.insert(0, 128 | (num & 127))
    return bytes(numbers)


def woff2(ttf):
    """A valid null-transformed WOFF2 for the format probe (optional brotli CLI)."""
    count = unpack(">H", ttf[4:6])[0]
    directory = b""
    body = b""
    tags = [b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post",
            b"cvt ", b"fpgm", b"glyf", b"loca"]
    known = {tag: index for index, tag in enumerate(tags)}
    for i in range(count):
        tag, _, start, length = unpack(">4sIII", ttf[12 + 16 * i:28 + 16 * i])
        # Transform version 3 for raw glyf/loca; default 0 for other tables.
        directory += bytes([known[tag] | (192 if tag in (b"glyf", b"loca") else 0)]) + base128(length)
        data = bytearray(ttf[start:start + length])
        if tag == b"head":
            data[8:12] = bytes(4)
            data[16] |= 8
        body += data
    compressed = subprocess.run(["brotli", "-c"], input=body, stdout=subprocess.PIPE,
                                check=True).stdout
    packed = padded(directory + compressed)
    total = 48 + len(packed)
    return pack(">4sIIHHIIHHIIIII", b"wOF2", 0x10000, total, count, 0, len(ttf),
                len(compressed), 1, 0, 0, 0, 0, 0, 0) + packed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--woff2", action="store_true")
    args = parser.parse_args()
    args.destination.mkdir(parents=True, exist_ok=True)
    for filename, family, weight in [
        ("regular", "OP R279 Fixture", 400),
        ("bold", "OP R279 Fixture", 700),
        ("outside", "OP R279 Outside", 400),
        ("encoded", "OP R279 Encoded", 400),
        ("packed", "OP R279 Packed", 400),
    ]:
        data = sfnt(tables(family, weight))
        (args.destination / f"{filename}.ttf").write_bytes(data)
        if filename == "encoded":
            (args.destination / f"{filename}.woff").write_bytes(woff(data))
        if filename == "packed" and args.woff2:
            (args.destination / f"{filename}.woff2").write_bytes(woff2(data))


if __name__ == "__main__":
    main()
