"""Stage and compare the exact R46 buffers with two same-source Skia archives."""

import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess


CASES = {
    "single-pixel": ("none",),
    "mask-pixel": ("none",),
    "alpha-mask-run": ("aa", "hard", "none", "coverage"),
    "vector-mask-native-input": ("aa", "hard", "none", "coverage"),
    "vector-mask-web-input": ("aa", "hard", "none", "coverage"),
}
FULL_TRACE_CASES = {
    **CASES,
    **{name: ("aa", "hard", "none", "coverage") for name in (
        "motion-glass", "backdrop-sample", "vector-native-input", "vector-web-input",
    )},
}
IDENTITY = [1, 0, 0, 0, 1, 0, 0, 0, 1]
NATIVE_ARMS = ("native-rebuilt", "native-portable-row", "native-scalar-pipeline", "native-both")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def prepare(r46, root, full_trace=False):
    cases = json.loads((r46 / "restore-inputs.json").read_text())
    cases = {c["name"]: c for c in cases}
    inputs = root / "inputs"
    inputs.mkdir(parents=True, exist_ok=True)
    rows = []
    for name, modes in (FULL_TRACE_CASES if full_trace else CASES).items():
        c = cases[name]
        parent = (r46 / c["parentFile"]).read_bytes()
        source = (r46 / c["childFile"]).read_bytes()
        w, h = c["parentSize"]
        sw, sh = c["childSize"]
        assert (len(parent), len(source)) == (w * h * 4, sw * sh * 4), name
        x, y = (a - b for a, b in zip(c["probePoint"], c["parentOrigin"]))
        assert 0 <= x < w and 0 <= y < h, name
        for mode in modes:
            coverage = mode == "coverage"
            dst = bytes(len(parent)) if coverage else parent
            src = b"\xff" * len(source) if coverage else source
            aa = {"none": 0, "aa": 1, "hard": 2, "coverage": 1}[mode]
            blend = int(not coverage and c["blend"] == "destination-in")
            stem = f"{name}-{mode}"
            header = struct.pack("<4s8i23f", b"R471", w, h, sw, sh, *c["offset"], aa, blend,
                                 *c["parentCtm"], *IDENTITY, *c["clip"], c["radius"])
            data = header + dst + src
            (inputs / f"{stem}.bin").write_bytes(data)
            rows.append({"name": stem, "size": [w, h], "probeByteOffset": 4 * (y * w + x),
                         "boardPoint": c["probePoint"], "parentOrigin": c["parentOrigin"],
                         "specSha256": sha(data),
                         "parentSha256": sha(dst), "sourceSha256": sha(src)})
    (root / "cases.json").write_text(json.dumps(rows, indent=2) + "\n")


def records(root):
    return json.loads((root / "cases.json").read_text())


def run(root, label, runner):
    out = root / label
    out.mkdir(exist_ok=True)
    args = []
    for row in records(root):
        stem = row["name"]
        path = root / "inputs" / f"{stem}.bin"
        assert sha(path.read_bytes()) == row["specSha256"]
        args += [str(path.resolve()), str((out / f"{stem}.rgba").resolve())]
    subprocess.run([*runner, *args], check=True, timeout=45)


def diff(a, b):
    assert len(a) == len(b) and len(a) % 4 == 0
    return sum(a[i:i + 4] != b[i:i + 4] for i in range(0, len(a), 4))


def compare(r46, root, native_controls=False):
    report = {}
    for row in records(root):
        name = row["name"]
        pos = row["probeByteOffset"]
        rgba = {}
        for tag, folder in [
            ("pinnedCanvasKit", r46 / "restore-web"),
            ("pinnedNative", r46 / "restore-native"),
            ("matchedNative", root / "native"),
            ("matchedWasm", root / "wasm"),
        ]:
            raw = (folder / f"{name}.rgba").read_bytes()
            assert len(raw) == 4 * row["size"][0] * row["size"][1], name
            rgba[tag] = raw
        assert rgba["pinnedNative"] == rgba["matchedNative"], f"control changed native path: {name}"
        cur_native, wasm, pinned_web = (rgba[k] for k in ("matchedNative", "matchedWasm", "pinnedCanvasKit"))
        report[name] = {
            "point": row["boardPoint"], "rgba": {tag: list(b[pos:pos + 4]) for tag, b in rgba.items()},
            "sha256": {tag: sha(b) for tag, b in rgba.items()},
            "pinnedPairChangedPixels": diff(cur_native, pinned_web),
            "matchedPairChangedPixels": diff(cur_native, wasm),
            "matchedWasmVsPinnedCanvasKitChangedPixels": diff(wasm, pinned_web),
        }
        if native_controls:
            native_arms = {}
            for arm in NATIVE_ARMS:
                raw = (root / arm / f"{name}.rgba").read_bytes()
                if arm == "native-rebuilt":
                    assert raw == cur_native, f"default object rebuild changed the control: {name}"
                native_arms[arm] = {
                    "rgba": list(raw[pos:pos + 4]), "sha256": sha(raw),
                    "changedPixelsVsDefault": diff(raw, cur_native),
                    "changedPixelsVsWasm": diff(raw, wasm),
                }
            report[name]["nativeControls"] = native_arms
    (root / "matched-comparison.json").write_text(json.dumps(report, indent=2) + "\n")
    for name, row in report.items():
        print(name, row["rgba"], row["pinnedPairChangedPixels"], "→", row["matchedPairChangedPixels"])
        if native_controls:
            for arm, result in row["nativeControls"].items():
                print(" ", arm, result["rgba"], "vs WASM:", result["changedPixelsVsWasm"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("prepare", "compare"):
        cmd = sub.add_parser(name)
        cmd.add_argument("r46", type=Path)
        cmd.add_argument("root", type=Path)
        if name == "compare":
            cmd.add_argument("--native-controls", action="store_true")
        else:
            cmd.add_argument("--full-trace", action="store_true", help="include all R46 restore sites and modes")
    runner = sub.add_parser("run")
    runner.add_argument("root", type=Path)
    runner.add_argument("label", choices=("native", "wasm", *NATIVE_ARMS))
    runner.add_argument("runner", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if args.command == "run":
        if not args.runner:
            parser.error("run requires an executable after the label")
        run(args.root, args.label, args.runner)
    elif args.command == "compare":
        compare(args.r46, args.root, args.native_controls)
    else:
        prepare(args.r46, args.root, args.full_trace)
