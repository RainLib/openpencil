"""Archive measurement inputs, omitting Chrome profiles and duplicate pixels."""

import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import tarfile


def paths(root, names):
    for name in sorted(names):
        folder = root / name
        receipt = folder / "r113.json"
        yield receipt
        data = json.loads(receipt.read_text())
        yield folder / "complete.json"
        if not data["offline"]:
            yield folder / "asset-pin.json"
        for trial in data["trials"]:
            for phase in ["before", "after"]:
                yield folder / f"{trial['tag']}-{phase}.png"
            for frame in trial["frames"] or []:
                yield folder / trial["tag"] / frame["file"]


def archive(root, names, output):
    seen = {}
    with output.open("wb") as raw, gzip.GzipFile(filename="", fileobj=raw, mode="wb", mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode="w") as tar:
            for path in paths(root, names):
                member = tarfile.TarInfo(path.relative_to(root).as_posix())
                data = path.read_bytes()
                digest = hashlib.sha256(data).digest()
                if path.suffix == ".png" and digest in seen:
                    member.type = tarfile.LNKTYPE
                    member.linkname = seen[digest]
                    tar.addfile(member)
                else:
                    if path.suffix == ".png":
                        seen[digest] = member.name
                    member.size = len(data)
                    tar.addfile(member, io.BytesIO(data))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("lanes", nargs="+")
    args = parser.parse_args()
    archive(args.root, args.lanes, args.output)
