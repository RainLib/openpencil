#!/usr/bin/env python3
"""Fingerprint the installed Pen renderer and locate its canvas control evidence."""

import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import struct


def inspect(app: Path) -> dict:
    contents = app / "Contents"
    with (contents / "Info.plist").open("rb") as stream:
        version = plistlib.load(stream)["CFBundleShortVersionString"]
    with (contents / "Resources/app.asar").open("rb") as stream:
        carrier = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            carrier.update(chunk)
        stream.seek(0)
        _, header_bytes, _, json_bytes = struct.unpack("<4I", stream.read(16))
        header = json.loads(stream.read(json_bytes))
        parts = "out/editor/assets/index.js".split("/")
        entry = header
        for name in parts:
            entry = entry["files"][name]
        stream.seek(8 + header_bytes + int(entry["offset"]))
        renderer = stream.read(entry["size"])
    renderer_hash = hashlib.sha256(renderer).hexdigest()
    if renderer_hash != entry["integrity"]["hash"]:
        raise ValueError("Renderer does not match its ASAR member digest")
    # The names are locators in this minified release, not callable contracts.
    anchors = {
        "resize_math": b"function _P(",
        "resize_pointer": b"class Soe{",
        "rotate_pointer": b"class Hkn{",
        "scale_properties": b"function m8e(",
        "scale_session": b"class bSn ",
        "marquee": b"class mL{",
        "selection_controls": b"class w6n{",
        "move_and_scale_press": b"class Po{",
    }
    return {
        "version": version,
        "asar_sha256": carrier.hexdigest(),
        "renderer_member": "/".join(parts),
        "renderer_sha256": renderer_hash,
        "renderer_bytes": len(renderer),
        "byte_offsets": {label: renderer.index(token) for label, token in anchors.items()},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("application", nargs="?", type=Path, default=Path("/Applications/Pen.app"))
    print(json.dumps(inspect(parser.parse_args().application), indent=2, sort_keys=True))
