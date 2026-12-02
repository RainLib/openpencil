"""Align FX-06 texture stages, track original pixels, and prepare restore controls."""

import argparse
from collections import Counter
import json
from pathlib import Path
import struct

FRAME = (384, 240)
FIRST = (327, 26)
PIXEL_PARENT = (15, 30, 17, 83)
PIXEL_CHILD = (0, 0, 82, 82)
MASK_POINT = (352, 137)
MASK_PARENT = (254, 6, 242, 254)
MASK_CHILD = (233, 233, 233, 233)
CASES = [
    # The indices below refer to stages in the normalized, unchanged fixture.
    # Geometry is the real parent clip before the isolated child is restored.
    # The shader silhouettes are already applied to their isolated pixels.
    # Both restores have only the board's rectangular parent clip.
    ("motion-glass", (6, 7, 8), (0, 0, 384, 240), 0, "equal"),
    ("backdrop-sample", (14, 15, 16), (0, 0, 384, 240), 0, "equal-region"),
    ("alpha-mask-run", (31, 32, 33), (200, 24, 344, 190), 14, "equal"),
    ("vector-mask-native-input", (44, 45, 46), (200, 24, 344, 190), 14, "native"),
    ("vector-mask-web-input", (44, 45, 46), (200, 24, 344, 190), 14, "web"),
    ("vector-native-input", (47, 48, 49), (200, 24, 344, 190), 14, "native"),
    ("vector-web-input", (47, 48, 49), (200, 24, 344, 190), 14, "web"),
]


def read_json(file):
    return json.loads(file.read_text())


def write_json(file, data):
    file.write_text(json.dumps(data, indent=2) + "\n")


def original_dir(root, host):
    return root / ("native-stages" if host == "native" else "traced/web-stages")


def events(root, host):
    trace = read_json(original_dir(root, host) / "trace.json")
    # The native painter's asset-discovery pass uses a 1×1 scratch surface.
    # Compare only the tree that starts with the 384×240 board capture.
    start = next(i for i, event in enumerate(trace)
                 if event["stage"] == "begin" and event["size"] == list(FRAME))
    skipped = trace[start]["layer"] - 1
    for event in trace[start:]:
        for record, key in ((event, "layer"), (event, "parent"), (event.get("details") or {}, "child")):
            if record.get(key):
                record[key] -= skipped
    return trace[start:]


def pixels(data, size, origin=(0, 0), point=FIRST):
    x, y = point[0] - origin[0], point[1] - origin[1]
    w, h = size
    if not (0 <= x < w and 0 <= y < h):
        return None
    i = 4 * (w * y + x)
    return list(data[i:i + 4])


def differences(left, right, size, origin=(0, 0)):
    assert len(left) == len(right) == 4 * size[0] * size[1]
    return {
        (i // 4 % size[0] + origin[0], i // 4 // size[0] + origin[1])
        for i in range(0, len(left), 4) if left[i:i + 4] != right[i:i + 4]
    }


def load_stage(root, host, stage):
    return (original_dir(root, host) / stage["file"]).read_bytes()


def pixel_case(root, name, origin, parent, child, blend):
    identity = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    parent_file, child_file = f"{name}-parent.rgba", f"{name}-child.rgba"
    (root / parent_file).write_bytes(bytes(parent))
    (root / child_file).write_bytes(bytes(child))
    return dict(
        name=name, scope="sample-extracted", parentFile=parent_file, childFile=child_file,
        parentSize=[1, 1], childSize=[1, 1], parentOrigin=origin, blend=blend, probePoint=origin,
        offset=[0, 0], parentCtm=identity, clip=[0, 0, 1, 1], radius=0, webDeviceCtm=identity,
    )


def tiny_cases(root):
    return [pixel_case(root, "single-pixel", FIRST, PIXEL_PARENT, PIXEL_CHILD, "source-over"),
            pixel_case(root, "mask-pixel", MASK_POINT, MASK_PARENT, MASK_CHILD, "destination-in")]


def prepare(root, native, web):
    cases = []
    for name, indices, clip, radius, mode in CASES:
        src, pre, post = indices
        assert [native[i]["stage"] for i in indices] == ["layer-end", "composite-before", "composite-after"]
        child, parent, result = (native[i] for i in indices)
        assert child["layer"] == result["details"]["child"]
        begin = next(e for e in native if e["stage"] == "begin" and e["layer"] == child["layer"])
        host = "web" if mode == "web" else "native"
        if mode.startswith("equal"):
            assert load_stage(root, "native", child) == load_stage(root, "web", web[src])
            a = load_stage(root, "native", parent)
            b = load_stage(root, "web", web[pre])
            delta = differences(a, b, parent["size"])
            x, y = begin["offset"]
            sw, sh = child["size"]
            # Any carried destination deltas for the second glass are well
            # outside the restored child, not inputs into these draw pixels.
            assert not any(x <= dx < x + sw and y <= dy < y + sh for dx, dy in delta)
            if mode == "equal":
                assert not delta
        prefix = original_dir(root, host).relative_to(root)
        inputs = web if host == "web" else native
        mask_restore = name.startswith("vector-mask-")
        cases.append(dict(
            name=name, scope=mode, parentFile=str(prefix / inputs[pre]["file"]),
            blend="destination-in" if mask_restore else "source-over",
            probePoint=MASK_POINT if mask_restore else FIRST,
            childFile=str(prefix / inputs[src]["file"]), parentSize=parent["size"], childSize=child["size"],
            parentOrigin=parent["origin"], offset=begin["offset"], parentCtm=begin["parentCtm"],
            clip=clip, radius=radius, webDeviceCtm=web[post]["details"]["ctm"],
            nativeActual=str(original_dir(root, "native").relative_to(root) / result["file"]),
            webActual=str(original_dir(root, "web").relative_to(root) / web[post]["file"]),
        ))
    # Exactly one pixel of the equal inputs preceding the first divergence.
    # No shader, matrix cancellation, spatial filtering or AA participates.
    for expected, index, point in ((PIXEL_CHILD, 31, FIRST), (PIXEL_PARENT, 32, FIRST),
                                   (MASK_CHILD, 44, MASK_POINT), (MASK_PARENT, 45, MASK_POINT)):
        for host, stages in (("native", native), ("web", web)):
            stage = stages[index]
            raw = load_stage(root, host, stage)
            assert tuple(pixels(raw, stage["size"], stage["origin"], point)) == expected
    cases.extend(tiny_cases(root))
    write_json(root / "restore-inputs.json", cases)


def matrix_delta(left, right):
    # Report comparisons at the f32 binding boundary, not JS's transient f64.
    return struct.pack("9f", *left) != struct.pack("9f", *right)


def report(root, native, web):
    frame = {host: (original_dir(root, host) / "frame0.rgba").read_bytes() for host in ("native", "web")}
    count = 13
    stride = 4 * FRAME[0] * FRAME[1]
    product = {host: (root / f"{host}-readback.rgba").read_bytes() for host in frame}
    trace_product = (root / "traced/web-readback.rgba").read_bytes()
    for host in frame:
        assert len(product[host]) == count * stride
        assert frame[host] == product[host][:stride]
    assert trace_product == product["web"]
    assert (root / "traced/web-mount.mp4").read_bytes() == (root / "web-mount.mp4").read_bytes()
    frame_sets = [differences(product["native"][i:i + stride], product["web"][i:i + stride], FRAME)
                  for i in range(0, count * stride, stride)]
    target = frame_sets[0]
    assert len(target) == 64 and all(points == target for points in frame_sets)
    assert min(target, key=lambda point: point[::-1]) == FIRST
    ordered = sorted(target, key=lambda point: point[::-1])
    def compare_at(xy):
        return {"point": xy, **{host: pixels(data, FRAME, point=xy) for host, data in frame.items()}}

    def neighborhood(point, radius):
        return [compare_at((x, y))
                for y in range(point[1] - radius, point[1] + radius + 1)
                for x in range(point[0] - radius, point[0] + radius + 1)]

    points = [dict(compare_at(xy), neighborhood=neighborhood(xy, 1)) for xy in ordered]

    stages = []
    first_at = {}
    assert len(native) == len(web)
    for n, w in zip(native, web):
        assert (n["stage"], n["layer"], n["size"], n["origin"]) == (w["stage"], w["layer"], w["size"], w["origin"])
        item = {"stage": n["stage"], "layer": n["layer"]}
        if n["stage"] == "begin":
            assert n["parent"] == w["parent"] and n["offset"] == w["offset"]
            item.update(ctmF32Equal=not matrix_delta(n["ctm"], w["ctm"]))
        else:
            left, right = load_stage(root, "native", n), load_stage(root, "web", w)
            changed = differences(left, right, n["size"], n["origin"])
            current = sorted(changed & target, key=lambda point: point[::-1])
            for point in current:
                first_at.setdefault(point, (n["stage"], n["layer"], (n.get("details") or {}).get("child")))
            keys = ("ctm", "toDevice", "childMatrix")
            item.update(
                child=(n.get("details") or {}).get("child"),
                changedPixels=len(changed), originalPointsChanged=current,
                firstPointRGBA={host: pixels(data, n["size"], n["origin"])
                                for host, data in (("native", left), ("web", right))},
                matrixF32Diff=[key for key in keys if key in (n.get("details") or {})
                               and matrix_delta(n["details"][key], w["details"][key])],
                nativeFile=n["file"], webFile=w["file"],
            )
        stages.append(item)
    assert set(first_at) == target
    for point in points:
        point["firstObservedStage"] = first_at[point["point"]]
    first_stage_counts = [dict(stage=k[0], layer=k[1], child=k[2], count=v)
                          for k, v in Counter(first_at.values()).items()]
    neighbors = neighborhood(FIRST, 2)
    probes = []
    for case in read_json(root / "restore-inputs.json"):
        name, size, origin = (case[key] for key in ("name", "parentSize", "parentOrigin"))
        probe = case.get("probePoint", FIRST)
        image = lambda host, mode: (root / f"restore-{host}/{name}-{mode}.rgba").read_bytes()
        rows = {}
        for mode in ("aa", "hard", "none", "coverage"):
            a, b = image("native", mode), image("web", mode)
            delta = differences(a, b, size, origin)
            rows[mode] = dict(changedPixels=len(delta), originalPointsChanged=len(delta & target),
                              nativeAtProbe=pixels(a, size, origin, probe), webAtProbe=pixels(b, size, origin, probe),
                              maxDelta=max(abs(x - y) for x, y in zip(a, b)))
        # Use the measured CanvasKit device matrix on native too. This is an
        # intervention, not a substitute for either path's actual restore.
        tweak = len(differences(image("native", "aa"), image("native", "aa-web-ctm"), size))
        self_delta = {
            host: len(differences(image(host, "aa"), (root / case[host + "Actual"]).read_bytes(), size))
            for host in ("native", "web") if host + "Actual" in case
        }
        probes.append(dict(name=name, scope=case["scope"], probePoint=probe, rows=rows,
                           nativeUsingWebRestoreCtmChanged=tweak, actualSelfDiff=self_delta))
    write_json(root / "raster-tail.json", dict(
        firstPoint=FIRST, allFrameDiffCounts=list(map(len, frame_sets)), originalPoints=points,
        firstPointNeighborhood=neighbors, stages=stages, isolatedRestores=probes,
        originalPointsFirstStageCounts=first_stage_counts,
    ))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("action", choices=["inputs", "report", "pixel"])
    args = parser.parse_args()
    if args.action == "pixel":
        args.root.mkdir(parents=True, exist_ok=True)
        write_json(args.root / "restore-inputs.json", tiny_cases(args.root))
    else:
        native, web = (events(args.root, host) for host in ("native", "web"))
        (prepare if args.action == "inputs" else report)(args.root, native, web)
