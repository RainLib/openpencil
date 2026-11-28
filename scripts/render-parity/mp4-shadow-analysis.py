"""Compare captured FX-06 restore sites and the two independent native export runs."""

import argparse
import json
from pathlib import Path
import runpy
import statistics


HERE = Path(__file__).resolve().parent
TAIL = runpy.run_path(str(HERE / "raster-tail-compare.py"))
WIDTH, HEIGHT = TAIL["FRAME"]
STRIDE = 4 * WIDTH * HEIGHT
FRAMES = 13


def read(path):
    return json.loads(path.read_text())


def emit(path, report):
    path.write_text(json.dumps(report, indent=2) + "\n")


def sample_events(left, right, size, origin):
    changed = TAIL["differences"](left, right, size, origin)
    first = min(changed, key=lambda p: p[::-1]) if changed else None
    return changed, ({"point": first, "native": TAIL["pixels"](left, size, origin, first),
                      "web": TAIL["pixels"](right, size, origin, first)} if first else None)


def restores(r46, root):
    matrix = root / "restore-matrix"
    captured = read(r46 / "raster-tail.json")["originalPoints"]
    assert len(captured) == 64
    all_points = {tuple(row["point"]) for row in captured}
    historical = TAIL["events"](r46, "native")
    rows = {row["name"]: row for row in read(matrix / "cases.json")}
    metadata = read(matrix / "matched-comparison.json")
    tracked, remaining = set(), set()
    report = []
    for name, (_, _, post), _, _, scope in TAIL["CASES"]:
        event = historical[post]
        key = ["composite-after", event["layer"], event["details"]["child"]]
        target = {tuple(row["point"]) for row in captured if row["firstObservedStage"] == key}
        tracked.update(target)
        mode = f"{name}-aa"
        row = rows[mode]
        file = f"{mode}.rgba"
        left = (matrix / "native-both" / file).read_bytes()
        right = (r46 / "restore-web" / file).read_bytes()
        changed, first = sample_events(left, right, row["size"], row["parentOrigin"])
        remaining.update(changed & target)
        report.append({"restore": name, "sameInputFrom": scope, "stage": key, "tracked": len(target),
                       "defaultChangedPixels": metadata[mode]["pinnedPairChangedPixels"],
                       "shadowChangedPixelsVsPinnedWeb": len(changed),
                       "trackedRemaining": sorted(changed & target), "first": first})
    assert tracked == all_points
    emit(root / "restore-coverage.json", {"originalPoints": len(tracked),
         "remainingAtFirstRestore": sorted(remaining), "restores": report})


def trace(r46, lane):
    native = TAIL["events"](lane, "native")
    web = TAIL["events"](r46, "web")
    assert len(native) == len(web)
    stages = []
    first = None
    for index, (n, w) in enumerate(zip(native, web)):
        keys = ("stage", "layer", "size", "origin")
        assert all(n[k] == w[k] for k in keys), index
        assert ("file" in n) == ("file" in w), index
        assert (n.get("details") or {}).get("child") == (w.get("details") or {}).get("child"), index
        if n["stage"] == "begin":
            assert n["parent"] == w["parent"] and n["offset"] == w["offset"], index
        if "file" not in n:
            continue
        a = TAIL["load_stage"](lane, "native", n)
        b = TAIL["load_stage"](r46, "web", w)
        changed, point = sample_events(a, b, n["size"], n["origin"])
        row = {"index": index, "stage": n["stage"], "layer": n["layer"],
               "child": (n.get("details") or {}).get("child"), "changedPixels": len(changed), "first": point,
               "nativeFile": n["file"], "webFile": w["file"]}
        stages.append(row)
        if changed and first is None:
            first = row
    return {"eventCount": len(native), "bufferCount": len(stages),
            "differentBuffers": sum(r["changedPixels"] != 0 for r in stages),
            "firstDifference": first, "stages": stages}


def rgba_frames(web, native):
    assert len(web) == len(native) == FRAMES * STRIDE
    results = []
    for i in range(FRAMES):
        at = i * STRIDE
        a, b = web[at:at + STRIDE], native[at:at + STRIDE]
        changed, point = sample_events(b, a, (WIDTH, HEIGHT), [0, 0])
        results.append({"frame": i, "changedPixels": len(changed), "first": point,
                        "max": max(abs(x - y) for x, y in zip(a, b)) if changed else 0})
    return results


def i420_frames(web, native):
    assert len(web) == len(native) == FRAMES * WIDTH * HEIGHT * 3 // 2
    results = []
    offset = 0
    for i in range(FRAMES):
        for plane, w, h in (("Y", WIDTH, HEIGHT), ("Cb", WIDTH // 2, HEIGHT // 2),
                            ("Cr", WIDTH // 2, HEIGHT // 2)):
            a, b = web[offset:offset + w * h], native[offset:offset + w * h]
            offset += w * h
            changed = [j for j, (x, y) in enumerate(zip(a, b)) if x != y] if a != b else []
            first = changed[0] if changed else None
            results.append({"frame": i, "plane": plane, "changedSamples": len(changed),
                            "max": max((abs(a[j] - b[j]) for j in changed), default=0),
                            "first": None if first is None else
                            {"point": [first % w, first // w], "web": a[first], "native": b[first]}})
    return results


def timings(lane):
    bench = sorted(lane.glob("bench-*/timings.json"))
    runs = [read(path) for path in bench or [lane / "timings.json"]]
    assert all(raw["reencodedBytesEqual"] and len(raw["frames"]) == FRAMES for raw in runs)
    ns = [n for raw in runs for n in raw["warmExportNs"]]
    frames = [row for raw in runs for row in raw["frames"]]
    per_frame = []
    for i in range(FRAMES):
        samples = frames[i::FRAMES]
        assert {r["frame"] for r in samples} == {i}
        ms, = {r["timeMs"] for r in samples}
        per_frame.append({"frame": i, "timeMs": ms,
                          "paintReadMedianMs": statistics.median(r["paintReadNs"] for r in samples) / 1e6,
                          "encodePushMedianMs": statistics.median(r["encodePushNs"] for r in samples) / 1e6})
    return {"processes": len(runs), "warmExports": len(ns),
            "warmTotalMedianMs": statistics.median(ns) / 1e6,
            "warmTotalRangeMs": [min(ns) / 1e6, max(ns) / 1e6],
            "warmTotalMedianAmortizedMsPerFrame": statistics.median(ns) / (1e6 * FRAMES),
            "paintReadMedianMs": statistics.median(row["paintReadNs"] for row in frames) / 1e6,
            "encodePushMedianMs": statistics.median(row["encodePushNs"] for row in frames) / 1e6,
            "perFrame": per_frame}


def clip(r46, root):
    web = (root / "web" / "web-readback.rgba").read_bytes()
    # Reuse the historical Web *stage* trace only after proving all freshly
    # captured Web product frames match the independently traced baseline.
    assert web == (r46 / "traced/web-readback.rgba").read_bytes()
    web_mp4 = (root / "web/product/web-mount.mp4").read_bytes()
    assert web_mp4 == (root / "web/web-mount.mp4").read_bytes()
    output = {}
    for label in ("normal", "shadow"):
        lane = root / label
        native = (lane / "native-readback.rgba").read_bytes()
        assert (lane / "native-stages/frame0.rgba").read_bytes() == native[:STRIDE]
        decoded = read(lane / "i420-decode.json")["products"]
        keys = ("timescale", "durationMsTruncated", "samples", "width", "height")
        equal_timing = all(decoded["web"][k] == decoded["native"][k] for k in keys)
        output[label] = {
            "mp4BytesEqual": (lane / "native.mp4").read_bytes() == web_mp4,
            "rgbaFrames": rgba_frames(web, native),
            "i420Decoded": i420_frames((lane / "web-decoded.i420").read_bytes(),
                                       (lane / "native-decoded.i420").read_bytes()),
            "i420ConvertedInput": i420_frames((lane / "web-encoder-input.i420").read_bytes(),
                                              (lane / "native-encoder-input.i420").read_bytes()),
            "samePtsAndKeyframes": equal_timing, "trace": trace(r46, lane),
            "timings": timings(lane), "strictExit": int((lane / "strict.exit").read_text()),
        }
    emit(root / "shadow-comparison.json", output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("restores", "clip"))
    parser.add_argument("r46", type=Path)
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    {"restores": restores, "clip": clip}[args.command](args.r46, args.root)
