#!/usr/bin/env python3
"""Find a coarse visible bubble envelope in a separate Chrome pixel capture."""
import json
import struct
import statistics
import sys
import zlib
from functools import cache
from pathlib import Path

root = Path(sys.argv[1])
mode = sys.argv[2] if len(sys.argv) > 2 else "normal"
tag = f"{mode}-film"
capture = json.loads((root / tag / "trace.json").read_text())
motion = json.loads((root / f"{tag}.json").read_text())
width, height, _ = capture["before"]["viewport"]
events = motion.get("input", motion.get("events"))
arrive = next(e for e in events if
              e["trusted"] and e["type"] == "mousemove" and e["x"] == width - 34 and e["y"] == 26)
leave = next(e for e in events if e["trusted"] and e["type"] == "mousemove"
             and e["entry"] > arrive["entry"])
rows = capture["screencast"]
assert rows


@cache
def decode(path):
    png = (root / tag / path).read_bytes()
    assert png[:8] == b"\x89PNG\r\n\x1a\n"
    w, h, bits, kind, compression, filt, interlace = struct.unpack_from(">IIBBBBB", png, 16)
    assert bits == 8 and kind in (2, 6) and (compression, filt, interlace) == (0, 0, 0)
    components = 3 if kind == 2 else 4
    pos, idat = 8, []
    while pos < len(png):
        length, typ = struct.unpack_from(">I4s", png, pos)
        if typ == b"IDAT":
            idat.append(png[pos+8:pos+8+length])
        pos += 12 + length
    scanned = zlib.decompress(b"".join(idat))
    x = lambda v: round(v * w / width)
    y = lambda v: round(v * h / height)
    high = y(72)
    stride = w * components
    assert len(scanned) == (stride+1)*h
    last, pixels = bytearray(stride), []
    for j in range(high):
        offset = j * (stride + 1)
        kind = scanned[offset]
        row = bytearray(scanned[offset+1:offset+1+stride])
        if kind:
            for k in range(stride):
                left = row[k-components] if k >= components else 0
                above = last[k]
                cross = last[k-components] if k >= components else 0
                if kind == 1:
                    predictor = left
                elif kind == 2:
                    predictor = above
                elif kind == 3:
                    predictor = (left+above)//2
                else:
                    assert kind == 4
                    p = left+above-cross
                    a, b, c = abs(p-left), abs(p-above), abs(p-cross)
                    predictor = left if a <= min(b, c) else (above if b <= c else cross)
                row[k] = (row[k]+predictor) & 255
        if j >= y(47):
            pixels.extend(row[i*components:i*components+3] for i in range(x(width-170), x(width-10)))
        last = row
    return pixels


def load(row):
    return decode(row["path"])


base = load(rows[0])
on = lambda row: row["timestamp"] * 1000 - capture["origin"]
fill = (24, 24, 27) if "light" in root.name else (250, 250, 250)


def mask(row):
    return [i for i, (a, b) in enumerate(zip(base, load(row)))
            if max(abs(x - y) for x, y in zip(b, fill)) < 4 and
            max(abs(x - y) for x, y in zip(a, b)) > 25]


peaks = [row for row in rows if arrive["entry"] + 700 < on(row) < leave["entry"]]
peak = max(peaks, key=lambda row: len(mask(row)))
indices = mask(peak)
assert len(indices) > 40, "no solid tooltip body in capture"
report = []
for row in rows:
    pixels = load(row)
    change = statistics.median(max(abs(x - y) for x, y in zip(base[i], pixels[i])) for i in indices)
    report.append({
        "frame": row["path"],
        "ms": round(on(row) - arrive["entry"], 2),
        "deltaRgb": change,
    })
settled = next(x for x in report if x["ms"] >= 0 and x["deltaRgb"] >= 0.995 * max(
    q["deltaRgb"] for q in report if q["ms"] < leave["entry"] - arrive["entry"]
))
enter = next(x for x in report if x["ms"] >= 0 and x["deltaRgb"] >= 3)
away = next(x for x in report if x["ms"] >= leave["entry"] - arrive["entry"] and x["deltaRgb"] < 3)
print(json.dumps({
    "maskPixels": len(indices), "enter": enter, "settled": settled, "away": away,
    "leaveInputMs": round(leave["entry"] - arrive["entry"], 2),
    "frames": report,
}, indent=2))
