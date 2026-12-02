#!/usr/bin/env python3
"""Stage the browser shell's v1 style archive from the embedded corpus source.

Archive format: [version, count, [[filename, exact_utf8_markdown], ...]].
The case-sensitive filename order is the one include_dir uses. No markdown
formatting, newline conversion, metadata or palette extraction happens here.
"""

import argparse
import hashlib
import json
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "crates/op-ai-skills/skills/style-guides"
SLUG = re.compile(r"[a-z0-9-]+\Z")


def archive() -> bytes:
    entries = []
    for path in sorted(SOURCE.glob("*.md")):
        markdown = path.read_bytes().decode("utf-8")
        lines = markdown.splitlines()
        try:
            end = lines.index("---", 1)
        except ValueError:
            end = 0
        name = [line.split(":", 1)[1].strip().strip("'\"") for line in lines[1:end]
                if line.strip().startswith("name:")]
        if not lines or lines[0] != "---" or name != [path.stem] or not SLUG.fullmatch(path.stem):
            raise ValueError(f"style guide needs a stable matching id: {path.name}")
        entries.append((path.name, markdown))
    if not entries:
        raise ValueError("no source style guides found")
    return (json.dumps((1, len(entries), entries), ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="reject a stale or altered archive")
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    expected = archive()
    if args.check:
        if args.archive.read_bytes() != expected:
            raise SystemExit(f"Style archive differs from the source corpus: {args.archive}")
    else:
        args.archive.parent.mkdir(parents=True, exist_ok=True)
        args.archive.write_bytes(expected)
    print(f"style archive {len(expected)} bytes sha256={hashlib.sha256(expected).hexdigest()}")


if __name__ == "__main__":
    main()
