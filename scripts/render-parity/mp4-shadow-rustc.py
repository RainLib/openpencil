#!/usr/bin/env python3
"""Record the ordinary native test invocation, then relink only that exe in scratch."""

import json
import os
from pathlib import Path
import subprocess
import sys


def record(argv):
    dest = os.environ.get("OP_R51_RUSTC_CAPTURE")
    args = argv[1:]
    if (dest and "--crate-name" in args and "--test" in args
            and args[args.index("--crate-name") + 1] == "op_render_export"):
        # Retain compile-time package inputs, never the full process environment.
        env = {k: v for k, v in os.environ.items() if k.startswith("CARGO_PKG_")
               or k in ("CARGO_CRATE_NAME", "CARGO_MANIFEST_DIR", "CARGO_MANIFEST_PATH",
                        "CARGO_PRIMARY_PACKAGE", "CARGO_TARGET_TMPDIR", "DYLD_FALLBACK_LIBRARY_PATH",
                        "OUT_DIR", "RUSTC_SNAPSHOT")}
        Path(dest).write_text(json.dumps({"argv": argv, "cwd": os.getcwd(), "env": env}, indent=2) + "\n")
    os.execv(argv[0], argv)


def relink(capture, out, objects):
    info = json.loads(capture.read_text())
    original = info["argv"]
    assert "--test" in original and "--out-dir" in original
    assert original[original.index("--crate-name") + 1] == "op_render_export"
    args = [original[0]]
    skip = False
    for i, arg in enumerate(original[1:], 1):
        if skip:
            skip = False
            continue
        if arg == "--out-dir":
            args.extend([arg, str(out)])
            skip = True
        elif arg == "-C" and original[i + 1].startswith("incremental="):
            skip = True
        elif arg.startswith("-Cincremental="):
            continue
        else:
            args.append(arg)
    out.mkdir(parents=True, exist_ok=True)
    args.extend(["-C", f"link-arg=-Wl,-map,{out / 'shadow.map'}"])
    for obj in objects:
        assert obj.is_file(), obj
        args.extend(["-C", f"link-arg={obj}"])
    env = os.environ.copy()
    env.update(info["env"])
    env.pop("OP_R51_RUSTC_CAPTURE", None)
    subprocess.run(args, env=env, cwd=info["cwd"], check=True, timeout=120)


if __name__ == "__main__":
    if sys.argv[1:2] == ["relink"]:
        capture, out, *objects = (Path(value).resolve() for value in sys.argv[2:])
        if not objects:
            raise SystemExit("supply the replacement Skia objects")
        relink(capture, out, objects)
    else:
        record(sys.argv[1:])
