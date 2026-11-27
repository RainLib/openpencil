"""Prepare the R20 subset of R16's exact inputs and report causal controls."""

import argparse
import json
from pathlib import Path
import shutil

CASES = {
    "single-pixel": ("none",),
    "alpha-mask-run": ("aa", "coverage"),
    "vector-mask-native-input": ("aa", "coverage"),
    "vector-mask-web-input": ("aa", "coverage"),
}
NATIVE = ("default", "force-pipeline", "force-highp")


def read(path):
    return json.loads(path.read_text())


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def prepare(r16, root):
    root.mkdir(parents=True, exist_ok=True)
    original = read(r16 / "raster-tail.json")
    points = original["originalPoints"]
    assert len(points) == 64
    alpha = [p["point"] for p in points if p["firstObservedStage"] == ["composite-after", 4, 5]]
    vector = [p["point"] for p in points if p["firstObservedStage"] == ["composite-after", 8, 10]]
    assert len(alpha) == 14 and [327, 26] in alpha
    assert vector == [[352, 137]]
    cases = [item for item in read(r16 / "restore-inputs.json") if item["name"] in CASES]
    assert len(cases) == len(CASES)
    for case in cases:
        name = case["name"]
        case["modes"] = CASES[name]
        case["tracked"] = alpha if name == "alpha-mask-run" else (
            vector if name.startswith("vector-mask") else []
        )
        for key in ("parentFile", "childFile"):
            rel = Path(case[key])
            target = root / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(r16 / rel, target)
        for host in ("native", "web"):
            target = root / "r16-reference" / host
            target.mkdir(parents=True, exist_ok=True)
            for mode in case["modes"]:
                name_raw = f"{name}-{mode}.rgba"
                shutil.copyfile(r16 / f"restore-{host}" / name_raw, target / name_raw)
    write(root / "restore-inputs.json", cases)


def differences(left, right, size, origin):
    width, height = size
    assert len(left) == len(right) == 4 * width * height
    return {
        (origin[0] + i // 4 % width, origin[1] + i // 4 // width)
        for i in range(0, len(left), 4) if left[i:i + 4] != right[i:i + 4]
    }


def at_probe(raw, case):
    x, y = case["probePoint"]
    left, top = case["parentOrigin"]
    width, height = case["parentSize"]
    assert left <= x < left + width and top <= y < top + height
    index = 4 * ((y - top) * width + x - left)
    return list(raw[index:index + 4])


def compare(root):
    cases = read(root / "restore-inputs.json")
    web_variants = sorted(p for p in root.glob("restore-web-*") if p.is_dir())
    output = []
    for case in cases:
        name = case["name"]
        for mode in case["modes"]:
            suffix = f"{name}-{mode}.rgba"
            n, w = ((root / "r16-reference" / host / suffix).read_bytes() for host in ("native", "web"))
            assert n == (root / "restore-native-default" / suffix).read_bytes(), suffix
            assert w == (root / "restore-web" / suffix).read_bytes(), suffix
            location = (case["parentSize"], case["parentOrigin"])
            tracked = {tuple(pt) for pt in case["tracked"]} if mode == "aa" else set()
            before = differences(n, w, *location)
            assert tracked <= before, suffix
            record = dict(case=name, passMode=mode, point=case["probePoint"],
                          r16Native=at_probe(n, case), r16Web=at_probe(w, case),
                          r16ChangedPixels=len(before), native=[], web=[])
            for arm in NATIVE:
                measured = (root / f"restore-native-{arm}" / suffix).read_bytes()
                current = differences(measured, w, *location)
                record["native"].append(dict(
                    arm=arm, rgba=at_probe(measured, case), changedAgainstDefault=len(
                        differences(measured, n, *location)
                    ), residualAgainstWeb=len(current), matchesWebAtProbe=at_probe(measured, case) == at_probe(w, case),
                    resolvedR16StagePixels=sorted(before - current),
                    newStageDifferences=len(current - before), trackedTotal=len(tracked),
                    trackedResolved=sorted((before - current) & tracked),
                    trackedResidual=sorted(current & tracked),
                ))
            for variant in web_variants:
                measured = (variant / suffix).read_bytes()
                record["web"].append(dict(
                    arm=variant.name.removeprefix("restore-web-"), rgba=at_probe(measured, case),
                    changedAgainstVendored=len(differences(measured, w, *location)),
                    residualAgainstNative=len(differences(measured, n, *location)),
                ))
            output.append(record)
    write(root / "build-control.json", output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    cmd = parser.add_subparsers(dest="action", required=True)
    p = cmd.add_parser("prepare")
    p.add_argument("r16", type=Path)
    p.add_argument("root", type=Path)
    p = cmd.add_parser("compare")
    p.add_argument("root", type=Path)
    args = parser.parse_args()
    if args.action == "prepare":
        prepare(args.r16, args.root)
    else:
        compare(args.root)
