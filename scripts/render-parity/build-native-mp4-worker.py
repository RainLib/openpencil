#!/usr/bin/env python3
"""Build the Apple Silicon CPU companion, never the desktop linker or vendor archive."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import sys


REPO = Path(__file__).resolve().parents[2]
SKIA_REVISION = "3f465e408337f13a543849ec70c767b2c5e6eeb3"
SKIA_INPUTS = "6b6dad98ce31f9a09b8d2c4636cf2e12928af0206edebd3e48211c3b361832b8"
SKIA_LIBRARY = "d8754bf3d13c9bd170a41e660bfda8c696fb82e7618b56bda0b4326a120cbf0d"
WORKER = "openpencil-mp4-worker"
SOURCES = {
    "row-portable": '#include "src/base/SkVx.h"\n#undef SK_ARM_HAS_NEON\n'
                    '#include "src/core/SkBlitRow_opts.cpp"\n'
                    'extern "C" unsigned op_mp4_portable_row_m148() { return 148; }\n',
    "pipeline-scalar": '#define SKRP_CPU_SCALAR\n#include "src/core/SkOpts.cpp"\n'
                       'extern "C" unsigned op_mp4_scalar_pipeline_m148() { return 148; }\n',
}


def run(args, **kwargs):
    return subprocess.run(args, check=True, text=True, **kwargs)


def hash_file(path):
    with path.open("rb") as file:
        h = sha256()
        for chunk in iter(lambda: file.read(1024 * 1024), b""):
            h.update(chunk)
        return h


def build_objects(source_root, dest):
    dependencies = set()
    objects = []
    for stem, source in SOURCES.items():
        cpp, obj, dep = [dest / f"{stem}.{ext}" for ext in ("cpp", "o", "d")]
        cpp.write_text(source)
        run(["xcrun", "clang++", "-std=c++20", "-O2", "-DNDEBUG", "-I", ".",
             "-MMD", "-MF", dep, "-MT", "object", "-c", cpp, "-o", obj], cwd=source_root)
        names = shlex.split(dep.read_text().replace("\\\n", " "))
        if names[:2] != ["object:", str(cpp)]:
            raise ValueError(f"unexpected compiler dependency manifest {dep}")
        dependencies.update(Path(item).as_posix() for item in names[2:])
        objects.append(obj)

    digest = sha256()
    for name in sorted(dependencies):
        path = source_root / name
        if not path.resolve().is_relative_to(source_root):
            raise ValueError(f"compiler dependency outside pinned Skia: {name}")
        digest.update(name.encode() + b"\0" + hash_file(path).digest())
    if digest.hexdigest() != SKIA_INPUTS:
        raise ValueError(f"Skia inputs do not match {SKIA_REVISION}: {digest.hexdigest()}")
    (dest / "pinned-skia-input-files.txt").write_text("\n".join(sorted(dependencies)) + "\n")
    return objects


def build(source, dest, release):
    dest.mkdir(parents=True, exist_ok=True)
    # Replace the vetted companion only once this build has passed its checks.
    final = dest / WORKER
    objects = build_objects(source, dest)
    link_map = dest / "worker.map"
    command = ["cargo", "rustc", "--locked", "--offline", "-p", "op-render-export", "--bin", WORKER,
               "--features", "native-mp4-worker,pinned-skia-binaries,op-host-native/gl-host",
               "--message-format=json"]
    if release:
        command.append("--release")
    # These flags reach only the worker bin target, not any linked library,
    # app, preview binary, test, or user's normal cargo builds.
    command += ["--", "--cfg=op_mp4_pinned_objects", f"-Clink-arg=-Wl,-map,{link_map}"]
    command += [f"-Clink-arg={obj}" for obj in objects]
    cargo_log = dest / "cargo.jsonl"
    with cargo_log.open("w") as stdout:
        run(command, cwd=REPO, stdout=stdout)
    events = [json.loads(line) for line in cargo_log.read_text().splitlines()]
    archives = [Path(p) / "libskia.a" for event in events
                if event["reason"] == "build-script-executed" and "skia-bindings" in event["package_id"]
                for p in event["linked_paths"]]
    if len(archives) != 1 or hash_file(archives[0]).hexdigest() != SKIA_LIBRARY:
        raise ValueError("linked archive is not the pinned m148 arm64 desktop Skia release")
    linked = set()
    with link_map.open(errors="replace") as lines:
        for line in lines:
            if line.startswith("# Sections:"):
                break
            if re.match(r"^\[\s*\d+\] ", line):
                linked.add(line.rstrip().split("] ", 1)[1])
    if any(str(obj) not in linked for obj in objects) or any(
        name.endswith(("(core.SkOpts.o)", "(core.SkBlitRow_opts.o)")) for name in linked
    ):
        raise ValueError("link map did not isolate both requested Skia replacements")
    [exe] = [Path(event["executable"]) for event in events
             if event["reason"] == "compiler-artifact" and event["target"]["name"] == WORKER
             and event["executable"]]
    if exe == final:
        raise ValueError("choose an output directory outside the Cargo profile directory")
    staging = final.with_suffix(".new")
    shutil.copy2(exe, staging)
    staging.replace(final)
    (dest / "build-receipt.json").write_text(json.dumps({
        "skiaRevision": SKIA_REVISION, "skiaInputsSha256": SKIA_INPUTS, "skiaArchive": str(archives[0]),
        "skiaArchiveSha256": SKIA_LIBRARY, "workerSha256": hash_file(final).hexdigest(),
        "rustc": run(["rustc", "-Vv"], stdout=subprocess.PIPE).stdout,
        "clang": run(["xcrun", "clang++", "--version"], stdout=subprocess.PIPE).stdout,
        "objects": {p.name: hash_file(p).hexdigest() for p in objects},
        "profile": "release" if release else "dev",
    }, indent=2) + "\n")
    print(final)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("skia_source", type=Path, help=f"public Skia source at {SKIA_REVISION}")
    parser.add_argument("output", type=Path, help="scratch output directory, separate from Cargo's profile")
    parser.add_argument("--release", action="store_true")
    cmd = parser.parse_args()
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        parser.error("the companion is verified only on arm64 macOS")
    try:
        build(cmd.skia_source.resolve(strict=True), cmd.output.resolve(), cmd.release)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"native MP4 worker build failed: {error}")
