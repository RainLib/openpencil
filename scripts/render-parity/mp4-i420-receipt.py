"""Compare converted input planes with actual product decodes, without gating them."""

import argparse
import hashlib
import json
from pathlib import Path


def buffers(root, width, height, frames):
    layout = [("Y", width, height), ("Cb", width // 2, height // 2), ("Cr", width // 2, height // 2)]
    size = sum(w * h for _, w, h in layout)
    packs = {}
    hashes = {}
    for host in ("web", "native"):
        for stage in ("encoder-input", "decoded"):
            name = f"{host}-{stage}.i420"
            data = (root / name).read_bytes()
            assert len(data) == frames * size, name
            hashes[name] = hashlib.sha256(data).hexdigest()
            packs[host, stage] = memoryview(data)
    return layout, packs, hashes


def compare(layout, packs, frames):
    row_results = []
    first = {"encoderInput": None, "decoded": None}
    maxima = {"encoderInput": 0, "decoded": 0}
    peak_decoded = None
    offset = 0
    for index in range(frames):
        for plane, w, h in layout:
            size = w * h
            order = [(host, stage) for stage in ("encoder-input", "decoded") for host in ("web", "native")]
            parts = [packs[key][offset:offset + size] for key in order]
            counts = {"encoderInput": 0, "decoded": 0, "decodedAtEqualInput": 0}
            max_input = max_output = sum_output = 0
            for i, (wi, ni, wd, nd) in enumerate(zip(*parts)):
                before, after = abs(wi - ni), abs(wd - nd)
                if before or after:
                    point = {"frame": index, "plane": plane, "x": i % w, "y": i // w,
                             "inputWebNative": [wi, ni], "decodedWebNative": [wd, nd]}
                    if before:
                        counts["encoderInput"] += 1
                        first["encoderInput"] = first["encoderInput"] or point
                        max_input = max(max_input, before)
                    if after:
                        counts["decoded"] += 1
                        counts["decodedAtEqualInput"] += int(before == 0)
                        first["decoded"] = first["decoded"] or point
                        max_output = max(max_output, after)
                        sum_output += after
                        if after > maxima["decoded"]:
                            maxima["decoded"] = after
                            peak_decoded = point
            maxima["encoderInput"] = max(maxima["encoderInput"], max_input)
            row_results.append({"frame": index, "plane": plane, "changed": counts,
                                "maxInput": max_input, "maxDecoded": max_output, "decodedMae": sum_output / size})
            offset += size
    summary = {
        key: sum(row["changed"][key] for row in row_results)
        for key in ("encoderInput", "decoded", "decodedAtEqualInput")
    }
    return {"first": first, "peakDecoded": peak_decoded, "max": maxima,
            "totalChanged": summary, "perFramePlane": row_results}


def read_rgba_at(root, width, height, point):
    if point["plane"] != "Y":
        return None  # A chroma input sample has a 2×2 footprint.
    i = (point["frame"] * width * height + point["y"] * width + point["x"]) * 4
    colors = {}
    for host in ("web", "native"):
        with (root / f"{host}-readback.rgba").open("rb") as stream:
            stream.seek(i)
            colors[host] = list(stream.read(4))
    return colors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipts", type=Path)
    root = parser.parse_args().receipts
    decodes = json.loads((root / "i420-decode.json").read_text())["products"]
    web, native = (decodes[k] for k in ("web", "native"))
    timing = ("timescale", "durationMsTruncated", "samples", "width", "height")
    assert all(web[k] == native[k] for k in timing), "decode footprints or clocks differ"
    width, height, frames = web["width"], web["height"], len(web["samples"])
    assert (width, height, frames) == (384, 240, 13)
    assert web["timescale"] == 12
    assert all(
        (sample["pts"], sample["durationTicks"], sample["compositionOffset"], sample["sync"]) ==
        (i, 1, 0, i == 0)
        for i, sample in enumerate(web["samples"])
    ), "expected the 12 fps Mount samples"
    layout, packs, hashes = buffers(root, width, height, frames)
    report = compare(layout, packs, frames)
    first_y = report["first"]["decoded"]
    if first_y and first_y["plane"] == "Y":
        first_y["originalRgba"] = read_rgba_at(root, width, height, first_y)
    report["i420Sha256"] = hashes
    report["notes"] = {
        "encoderInput": "Both saved RGBA streams reprojected with the actual native Rust integer converter in a test.",
        "decoded": "The two original independently exported files decoded by the unchanged strict test decoder.",
        "decodedAtEqualInput": "A decoded difference where both converted values at that plane coordinate were equal.",
    }
    (root / "i420-comparison.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({key: report[key] for key in ("max", "totalChanged", "first", "peakDecoded")}, indent=2))


if __name__ == "__main__":
    main()
