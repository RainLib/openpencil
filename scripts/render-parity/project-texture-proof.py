"""Create a synthetic image project, collect its authorized PNGs and compare probes."""

import argparse
import base64
import hashlib
import json
import struct
import subprocess
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

FIXTURE = (Path(__file__).resolve().parents[2] /
           "crates/op-host-services/tests/fixtures/project-shader-texture.op")
LOCAL = ((245, 40, 20, 255), (30, 180, 246, 255))
PARENT = ((32, 205, 96, 255), (247, 180, 28, 255))
FALLBACK = ((84, 41, 104, 255),) * 2 + ((54, 88, 117, 255),) * 2
ORIGINS = {"http://127.0.0.1:18840", "http://127.0.0.1:18841"}
CAPTURES = {
    f"web-{mode}.{ext}" for mode in (
        "file-bound", "project-root", "unbound", "folder",
        "reopened", "folder-reopened", "folder-regranted",
    )
    for ext in ("png", "json")
} | {"web-saved.op", "web-folder-saved.op", "cors-control.json", "folder-files.json"}


def split_png(colors):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    row = b"\x00" + bytes(colors[0]) * 10 + bytes(colors[1]) * 10
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 20, 12, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(row * 12)) + chunk(b"IEND", b""))


def write(output, name, data):
    path = output / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def stage(args):
    proof = args.output
    authored = FIXTURE.read_bytes()
    write(proof, "authored.op", authored)
    write(proof, "fixture/project/board/shader-project.op", authored)
    write(proof, "fixture/project/board/素材/纹理.png", split_png(LOCAL))
    write(proof, "fixture/project/共用/纹理.png", split_png(PARENT))
    write(proof, "fixture/外部/诱饵.png", split_png(((255, 0, 255, 255),) * 2))
    write(proof, "site/pkg/shader-project.op", authored)
    write(proof, "site/pkg/project-texture-proof.html", Path(__file__).with_suffix(".html").read_bytes())


def serve(args):
    class Handler(BaseHTTPRequestHandler):
        def cors(self, status, mime, size):
            self.send_response(status)
            self.send_header("Content-Type", mime)
            self.send_header("Content-Length", size)
            if self.headers.get("Origin") in ORIGINS:
                self.send_header("Access-Control-Allow-Origin", self.headers["Origin"])
                self.send_header("Vary", "Origin")
            self.end_headers()

        def do_GET(self):
            if urlsplit(self.path).path != "/cors-image.png":
                return self.send_error(404)
            data = split_png(LOCAL)
            self.cors(200, "image/png", len(data))
            self.wfile.write(data)

        def do_POST(self):
            name = urlsplit(self.path).path.removeprefix("/receipts/")
            if self.headers.get("Origin") not in ORIGINS or name not in CAPTURES:
                return self.send_error(404)
            size = int(self.headers.get("Content-Length", 0))
            if not 0 < size < 4 * 1024 * 1024:
                return self.send_error(400)
            write(args.output, name, self.rfile.read(size))
            self.cors(204, "text/plain", 0)

    ThreadingHTTPServer(("127.0.0.1", 18842), Handler).serve_forever()


def texture_urls(value):
    if isinstance(value, dict):
        if value.get("source") == "image" and isinstance(value.get("url"), str):
            yield value["url"]
        for child in value.values():
            yield from texture_urls(child)
    elif isinstance(value, list):
        for child in value:
            yield from texture_urls(child)


def exact(args):
    # Round-trip the existing same-origin renderer snapshot. Its map is
    # already authorized bytes, not paths to resolve on the server.
    with urlopen(f"{args.origin}/api/mcp/document", timeout=10) as r:
        snapshot = json.load(r)
    urls = list(texture_urls(snapshot["document"]))
    assert urls == list(texture_urls(json.loads(FIXTURE.read_bytes())))
    bindings = snapshot.get("projectImages", {})
    assert sorted(bindings) == sorted(args.bound)
    meta = {"version": snapshot["version"], "fileName": snapshot.get("projectFileName"), "urls": urls,
            "bindings": {key: hashlib.sha256(val.encode()).hexdigest() for key, val in bindings.items()}}
    write(args.output, f"{args.label}-wire.json", json.dumps(meta, ensure_ascii=False, indent=2).encode())
    for scale in (1, 2):
        body = {"document": snapshot["document"], "projectImages": bindings,
                "activePageIndex": snapshot.get("activePageIndex", 0), "scale": scale, "format": "png"}
        request = Request(f"{args.origin}/api/export/raster", json.dumps(body).encode(),
                          {"Content-Type": "application/json"})
        with urlopen(request, timeout=20) as r:
            result = json.load(r)
        png = base64.b64decode(result["dataBase64"], validate=True)
        assert struct.unpack_from(">II", png, 16) == (224 * scale, 224 * scale)
        write(args.output, f"{args.label}-{scale}x.png", png)


def verify(args):
    tests = {
        "web-file-bound.png": "document", "web-reopened.png": "document",
        "web-project-root.png": "project", "web-unbound.png": "unbound",
        "daemon-file-bound-1x.png": "document", "daemon-file-bound-2x.png": "document",
        "daemon-project-root-1x.png": "project", "daemon-project-root-2x.png": "project",
        "native-1x/texture-board.png": "document", "native-2x/texture-board.png": "document",
        "native-unbound/texture-board.png": "unbound",
    }
    optional = {"web-folder.png": "project", "web-folder-reopened.png": "unbound",
                "web-folder-regranted.png": "project", "native-reopened/texture-board.png": "document"}
    tests.update({name: scope for name, scope in optional.items() if (args.output / name).is_file()})
    result = {"png": {}, "savedUrlUtf8": {}}
    with TemporaryDirectory(dir=args.output) as tmp:
        raw = Path(tmp) / "image.rgba"
        for name, scope in tests.items():
            file = args.output / name
            width, height = struct.unpack_from(">II", file.read_bytes(), 16)
            assert width == height and width in (224, 448), (name, width, height)
            subprocess.run([args.ffmpeg, "-nostdin", "-y", "-v", "error", "-i", str(file),
                            "-pix_fmt", "rgba", "-f", "rawvideo", str(raw)], check=True)
            pixels = raw.read_bytes()
            assert len(pixels) == width * height * 4
            scale = width // 224
            rows = {}
            for row, y in zip(("local", "parent", "denied", "http"), (38, 86, 134, 182)):
                expected = (LOCAL * 2 if row == "local" and scope != "unbound" else
                            PARENT * 2 if row == "parent" and scope == "project" else FALLBACK)
                indices = [(y * width + x) * scale * 4 for x in (38, 88, 134, 184)]
                got = tuple(tuple(pixels[i:i + 4]) for i in indices)
                assert got == expected, (name, row, got, expected)
                rows[row] = got
            result["png"][name] = {"dimensions": [width, height], "rows": rows}
    expected = [url.encode("utf-8") for url in texture_urls(json.loads(FIXTURE.read_bytes()))]
    for name in ("web-saved.op", "web-folder-saved.op"):
        file = args.output / name
        if name == "web-folder-saved.op" and not file.is_file():
            continue
        raw = file.read_bytes()
        document = json.loads(raw)
        assert "projectImages" not in document and b"data:image/" not in raw
        got = [url.encode("utf-8") for url in texture_urls(document)]
        assert expected == got and len(got) == 8
        result["savedUrlUtf8"][name] = [hashlib.sha256(url).hexdigest() for url in got]
    write(args.output, "comparisons.json", json.dumps(result, indent=2).encode())
    print(f"Verified 16 RGBA probes in {len(tests)} PNGs and unchanged texture URLs in "
          f"{len(result['savedUrlUtf8'])} saved documents")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    actions = parser.add_subparsers(required=True)
    actions.add_parser("stage").set_defaults(run=stage)
    actions.add_parser("serve").set_defaults(run=serve)
    exporter = actions.add_parser("exact")
    exporter.add_argument("--origin", required=True, choices=sorted(ORIGINS))
    exporter.add_argument("--label", required=True, choices=("daemon-file-bound", "daemon-project-root"))
    exporter.add_argument("--bound", action="append", default=[])
    exporter.set_defaults(run=exact)
    verifier = actions.add_parser("verify")
    verifier.add_argument("--ffmpeg", default="ffmpeg")
    verifier.set_defaults(run=verify)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
