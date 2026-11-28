"""Run the real isolated desktop command and synthetic project grant controls."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
from statistics import median
import subprocess
import time


FIXTURE = runpy.run_path(str(Path(__file__).with_name("project-motion-proof.py")))
PLAN = dict(rootId="effect-board", format="mp4", trigger={"kind": "mount"}, fps=12,
            scale=1, durationMs=None, repeat=True, background="white", reducedMotion=False)
METRICS = re.compile(r"(\d+) bytes from (\d+) snapshot bytes, startup ([\d.]+) ms, "
                     r"worker ([\d.]+) ms, total ([\d.]+) ms")


def checksum(path):
    return sha256(path.read_bytes()).hexdigest()


def export(root, desktop, worker, document, plan, name, extra=(), reject=None):
    target = root / f"{name}.mp4"
    if reject is not None:
        # An explicit failure may not replace an existing destination.
        target.write_bytes(b"keep this existing output")
    start = time.perf_counter()
    process = subprocess.run([desktop, "--export-isolated-mp4", worker, document, plan, target, *extra],
                             capture_output=True, text=True, timeout=40)
    elapsed = 1000 * (time.perf_counter() - start)
    (root / f"{name}.log").write_text(process.stderr)
    if reject is not None:
        assert process.returncode != 0 and reject in process.stderr, (name, process.stderr)
        assert target.read_bytes() == b"keep this existing output", name
        target.unlink()
        return {"exit": process.returncode, "outputUnchanged": True, "error": process.stderr.strip()}
    assert process.returncode == 0 and target.is_file(), (name, process.stderr)
    match = METRICS.search(process.stderr)
    assert match, process.stderr
    size, snapshot, startup, worker_ms, total = map(float, match.groups())
    assert target.stat().st_size == size and target.read_bytes()[4:8] == b"ftyp", name
    return {"sha256": checksum(target), "encodedBytes": int(size), "snapshotBytes": int(snapshot),
            "startupMs": startup, "helperMs": worker_ms, "parentMs": total, "wallMs": elapsed}


def main(root, desktop, worker):
    root.mkdir(parents=True, exist_ok=True)
    FIXTURE["prepare"](root)
    plan = root / "plan.json"
    plan.write_text(json.dumps(PLAN, indent=2) + "\n")
    source = FIXTURE["BASE"]
    baseline = checksum(source)
    original = [export(root, desktop, worker, source, plan, f"original-{index}") for index in range(7)]
    assert len({row["sha256"] for row in original}) == 1

    doc = root / FIXTURE["DOCUMENT"]
    doc_before = checksum(doc)
    image = root / FIXTURE["IMAGE"]
    image_before = image.read_bytes()
    grant = root / "fixture/project"
    granted = ["--project-root", grant]
    ok = export(root, desktop, worker, doc, plan, "relative", granted)
    checks = {}

    def fails(name, message, **kwargs):
        checks[name] = export(root, desktop, kwargs.get("worker", worker), kwargs.get("doc", doc),
                              kwargs.get("plan", plan), name, kwargs.get("extra", granted), message)

    missing = "image missing from the authorized snapshot or not local"
    fails("no-grant", missing, extra=[])
    fails("unrelated-grant", "the project folder must contain the document",
          extra=["--project-root", root / "fixture/外部"])
    fails("wrong-page", "MP4 selection is not on the active page", extra=[*granted, "--page", "0"])
    fails("missing-worker", "could not start the isolated MP4 worker",
          worker=root / "missing" / worker.name)
    wrong_helper = root / "not-linked" / worker.name
    wrong_helper.parent.mkdir(exist_ok=True)
    if not wrong_helper.is_symlink():
        wrong_helper.symlink_to("/usr/bin/true")
    assert wrong_helper.readlink() == Path("/usr/bin/true")
    fails("incompatible-worker", "could not verify the pinned MP4 worker protocol", worker=wrong_helper)
    non_mp4 = root / "non-mp4.json"
    non_mp4.write_text(json.dumps({**PLAN, "format": "gif"}))
    fails("not-mp4", "accepts only an MP4 export plan", plan=non_mp4)

    for stem, url in [("escape", FIXTURE["OUTSIDE"]), ("symlink", FIXTURE["LINK"]),
                      ("remote", "https://invalid.invalid/no-fetch.png")]:
        denied = doc.with_name(f"{stem}.op")
        denied.write_text(doc.read_text().replace(FIXTURE["SOURCE"], url))
        fails(stem, missing, doc=denied)

    try:
        image.unlink()
        fails("removed-image", missing)
        image.write_bytes(image_before[:40])
        fails("damaged-image", "invalid or unsupported bitmap")
        image.write_bytes(FIXTURE["palette_png"](FIXTURE["PALETTE"][::-1]))
        changed = export(root, desktop, worker, doc, plan, "relative-changed", granted)
        assert changed["sha256"] != ok["sha256"]
    finally:
        image.write_bytes(image_before)
    reopened = export(root, desktop, worker, doc, plan, "relative-reopened", granted)
    assert reopened["sha256"] == ok["sha256"] and checksum(doc) == doc_before
    assert checksum(source) == baseline
    assert "projectImages" not in doc.read_text() and "data:image/" not in doc.read_text()
    metrics = {key: median(row[key] for row in original) for key in
               ("startupMs", "helperMs", "parentMs", "wallMs")}
    receipt = {"original": original, "fixtureSha256": baseline, "medianMs": metrics,
               "relative": ok, "changed": changed, "reopened": reopened, "failures": checks}
    (root / "native-worker-receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("desktop", type=Path)
    parser.add_argument("worker", type=Path)
    args = parser.parse_args()
    main(args.output.resolve(), args.desktop.resolve(), args.worker.resolve())
