#!/usr/bin/env python3
"""Exercise the production JS in private system WebKit and optionally reopen in native Skia."""

import argparse
import base64
from collections import Counter
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import mmap
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading


HERE = Path(__file__).resolve().parent


def face(alias, url, weight=400, format="truetype", first=""):
    return (f'@font-face {{ font-family: "{alias}"; font-weight: {weight}; '
            f'src: {first}url("{url}") format("{format}"); }}')


def url(server):
    return f"http://127.0.0.1:{server.server_port}"


def serve(output):
    requests = []

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            destination = self.headers.get("Sec-Fetch-Dest")
            requests.append((self.path, destination, self.headers.get("Cookie")))
            primary, secondary = self.server is servers[0], self.server is servers[1]
            mime = "text/css"
            headers = {"Cache-Control": "no-store"}
            if self.path in ("/fixture.html", "/fixture.html?csp") and primary:
                data = (HERE / "fixture.html").read_text().replace("__SIBLING__", url(servers[1]))
                headers["Set-Cookie"] = "r279=synthetic; Path=/; SameSite=Lax"
                mime = "text/html"
                if self.path.endswith("?csp"):
                    headers["Content-Security-Policy"] = (
                        f"default-src 'none'; style-src 'self' 'unsafe-inline' {url(servers[1])}; "
                        f"font-src 'self' {url(servers[1])}; connect-src 'none'"
                    )
            elif self.path == "/css/outer.css" and primary:
                data = '@import url("nested/faces.css");'
            elif self.path == "/css/nested/faces.css" and primary:
                data = "\n".join([
                    face("R279 Display Alias", "../../regular.ttf"),
                    face("R279 Display Alias", "../../bold.ttf", 700),
                    face("R279 Alternate Alias", "../../regular.ttf"),
                    face("R279 Outside Alias", "../../outside.ttf"),
                    face("R279 WOFF", "../../encoded.woff", format="woff"),
                    face("R279 WOFF2", "../../packed.woff2", format="woff2"),
                    face("R279 No Capture CORS", url(servers[1]) + "/cors.ttf"),
                    face("R279 Unused", "../../unused.ttf"),
                    "@media not all {" + face("R279 Display Alias", "../../unused.ttf") + "}",
                ])
            elif self.path == "/opaque.css" and secondary:
                # It can style the page and load a CORS-enabled font, but its
                # stylesheet rules themselves are cross-origin and opaque.
                data = face("R279 Opaque", "/opaque.ttf")
            elif self.path in ("/cors.ttf", "/opaque.ttf") and secondary:
                data = (output / "outside.ttf").read_bytes()
                mime = "font/ttf"
                if self.path == "/opaque.ttf" or destination == "font":
                    headers["Access-Control-Allow-Origin"] = url(servers[0])
            elif self.path in ("/regular.ttf", "/bold.ttf", "/outside.ttf", "/encoded.woff",
                               "/packed.woff2", "/unused.ttf") and primary:
                file = output / self.path[1:]
                if self.path == "/unused.ttf":
                    file = output / "outside.ttf"
                data = file.read_bytes()
                mime = "font/" + file.suffix[1:]
            else:
                self.send_error(404)
                return
            if isinstance(data, str):
                data = data.encode()
            self.send_response(200)
            self.send_header("Content-Type", mime)
            self.send_header("Content-Length", str(len(data)))
            for field, value in headers.items():
                self.send_header(field, value)
            self.end_headers()
            self.wfile.write(data)

        def log_message(self, *args):
            pass

    servers = [ThreadingHTTPServer(("127.0.0.1", 0), Handler) for _ in range(2)]
    for server in servers:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        subprocess.run(["swift", HERE / "verify.swift", url(servers[0]) + "/fixture.html", output],
                       timeout=30, check=True)
    finally:
        for server in servers:
            server.shutdown()
            server.server_close()
        (output / "requests.json").write_text(json.dumps(requests, indent=2))
    return requests


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def read_wire(path):
    manifest, snapshot = path.read_text().split("\n", 1)
    manifest = json.loads(manifest)
    return manifest, json.loads(snapshot), [base64.b64decode(asset) for asset in manifest["assets"]]


def verify_webkit(output, requests):
    metrics = json.loads((output / "webkit.json").read_text())
    assert abs(metrics["regularWidth"] - 36.97) < .1, metrics
    assert abs(metrics["boldWidth"] - 66.36) < .1, metrics
    assert metrics["woff2"] and metrics["opaque"], metrics
    picked, selected, picked_faces = read_wire(output / "picked.wire")
    full, page, full_faces = read_wire(output / "full.wire")
    read = lambda name: (output / name).read_bytes()
    assert set(picked_faces) == {read("regular.ttf"), read("bold.ttf")}, (picked, metrics)
    assert set(full_faces) == {read(name) for name in (
        "regular.ttf", "bold.ttf", "outside.ttf", "encoded.woff", "packed.woff2"
    )}, (full, metrics)
    assert not picked["incomplete"] and full["incomplete"], (picked, full)
    assert selected["root"]["tag"] == "main" and page["root"]["tag"] == "body"
    assert len(picked_faces) == 2 and len(full_faces) == 5
    csp, _, blocked_faces = read_wire(output / "csp.wire")
    assert csp["incomplete"] and not blocked_faces, csp
    assert {item["weight"] for item in picked["bindings"].values()} == {400, 700}
    assert {item["family"] for item in picked["bindings"].values()} == {
        "r279 display alias", "r279 alternate alias"
    }
    assert "/unused.ttf" not in {path for path, _, _ in requests}, requests
    capture_reads = [(path, cookie) for path, dest, cookie in requests if dest == "empty"]
    assert Counter(path for path, _ in capture_reads) == {
        "/regular.ttf": 2, "/bold.ttf": 2, "/outside.ttf": 1,
        "/encoded.woff": 1, "/packed.woff2": 1, "/cors.ttf": 1,
    }, requests
    assert all(cookie is None for _, cookie in capture_reads), requests
    assert any(path == "/regular.ttf" and dest == "font" and cookie == "r279=synthetic"
               for path, dest, cookie in requests), requests
    print("WKWebView passed: picked 2 bytes-deduped faces, full page 5, no unrelated or credentialed reads.")
    print(f"Live text widths were {metrics['regularWidth']}px at 400 and {metrics['boldWidth']}px at 700.")
    return picked, selected, picked_faces


def native_smoke(output, binary, picked, selected, faces):
    # This optional split smoke runs the already-built editor's existing
    # importer, document save, profile rescan and Skia render. The Rust test
    # separately exercises the new automatic FontStore write and binding.
    with binary.open("rb") as handle, mmap.mmap(handle.fileno(), 0, access=mmap.ACCESS_READ) as executable:
        assert executable.find(b"invalid development profile") != -1, "debug profile override required"
    for node in walk(selected["root"]):
        if node["kind"] != "text":
            continue
        for run in [node, *node.get("segments", [])]:
            styles = run["styles"]
            binding = picked["bindings"].get(styles.get("font-family"))
            if binding:
                styles["font-family"] = "OP R279 Fixture, " + binding["stack"]
    out = output / "editable.op"
    out.write_text('{"version":"1.0","children":[]}')
    empty = output / "profile-empty"

    def run(profile, *args, data=None):
        result = subprocess.run(
            [binary, *args], input=data, text=True, capture_output=True, timeout=30,
            env={**os.environ, "OPENPENCIL_DEV_PROFILE_DIR": str(profile),
                 "OPENPENCIL_RENDER_NO_FETCH": "1"}
        )
        assert result.returncode == 0, result.stderr + result.stdout
        return result

    def request(number, name, arguments):
        return json.dumps({"jsonrpc": "2.0", "id": number, "method": "tools/call",
                           "params": {"name": name, "arguments": arguments}})

    data = "\n".join([
        request(1, "import_web_snapshot", {"snapshot": json.dumps(selected)}),
        request(2, "save_document", {"filePath": str(out)}), "",
    ])
    rpc = run(empty, "--mcp", out, data=data)
    replies = [json.loads(line) for line in rpc.stdout.splitlines()]
    assert len(replies) == 2 and all("result" in msg and not msg["result"].get("isError")
                                    for msg in replies), rpc.stdout
    saved = json.loads(out.read_text())
    texts = [node for root in saved["children"] for node in walk(root) if node["type"] == "text"]
    runs = [segment for text in texts for segment in (text["content"] if isinstance(text["content"], list) else [text])]
    assert any(run.get("fontFamily", "").startswith("OP R279 Fixture") for run in runs), texts
    assert any(run.get("fontWeight") == 700 for run in runs), texts
    assert any(run.get("fontWeight") == 400 for run in runs), texts

    evidence = {}
    for profile, weights in [("empty", []), ("regular", [400]), ("both", [400, 700])]:
        root = output / ("profile-" + profile)
        index = []
        if weights:
            (root / "fonts").mkdir(parents=True)
        for weight in weights:
            binding = next(binding for binding in picked["bindings"].values() if binding["weight"] == weight)
            filename = f"synthetic-{weight}.ttf"
            (root / "fonts" / filename).write_bytes(faces[binding["asset"]])
            index.append({"family": "OP R279 Fixture", "italic": False, "weight": weight,
                          "hash": weight, "file": filename})
        if index:
            (root / "fonts" / "index.json").write_text(json.dumps({"fonts": index}))
        pngs = output / ("render-" + profile)
        rendered = run(root, "--render-shots", out, pngs)
        rendered = rendered.stderr + rendered.stdout
        assert "dropping unparseable" not in rendered, rendered
        assert "1/1 node(s)" in rendered, rendered
        images = list(pngs.glob("*.png"))
        assert len(images) == 1
        evidence[profile] = hashlib.sha256(images[0].read_bytes()).hexdigest()
    assert len(set(evidence.values())) == 3, evidence
    print("Saved editable .op and reopened in Skia with three isolated profiles. PNG SHA-256:")
    print(json.dumps(evidence, indent=2))

    # Use the bytes actually read by WKWebView. Compare each compressed face
    # with the same outlines/metadata as TrueType, and with no installed font.
    _, _, captured = read_wire(output / "full.wire")
    for name, suffix, family in [("encoded", "woff", "OP R279 Encoded"),
                                 ("packed", "woff2", "OP R279 Packed")]:
        asset = (output / f"{name}.{suffix}").read_bytes()
        assert asset in captured
        format_doc = output / f"{name}.op"
        format_doc.write_text(json.dumps({"version": "1.0", "children": [
            {"type": "frame", "id": "board", "width": 320, "height": 110, "children": [
                {"type": "text", "id": "text", "x": 10, "y": 10, "fontSize": 72,
                 "fontFamily": family, "fontWeight": 400, "content": "ABBA"}
            ]}
        ]}))
        rasters = {}
        for ext in ("none", "ttf", suffix):
            profile = output / f"profile-{name}-{ext}"
            if ext != "none":
                fonts = profile / "fonts"
                fonts.mkdir(parents=True)
                filename = f"fixture.{ext}"
                (fonts / filename).write_bytes(asset if ext == suffix else (output / f"{name}.ttf").read_bytes())
                (fonts / "index.json").write_text(json.dumps({"fonts": [{
                    "family": family, "italic": False, "weight": 400, "hash": 1, "file": filename,
                }]}))
            pngs = output / f"render-{name}-{ext}"
            completed = run(profile, "--render-shots", format_doc, pngs)
            assert "dropping unparseable" not in completed.stderr, completed.stderr
            rasters[ext] = hashlib.sha256((pngs / "board.png").read_bytes()).hexdigest()
        assert rasters[suffix] == rasters["ttf"] != rasters["none"], rasters
        print(f"{suffix} identical to TrueType and different from fallback ({rasters[suffix][:12]}).")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", type=Path, help="Existing debug openpencil-desktop (no build)")
    parser.add_argument("--keep", action="store_true", help="Keep the synthetic scratch evidence")
    args = parser.parse_args()
    output = Path(tempfile.mkdtemp(prefix="r279-browser-fonts-")).resolve()
    try:
        subprocess.run([sys.executable, HERE / "make_fonts.py", output], check=True)
        shutil.copyfile(HERE / "packed.woff2", output / "packed.woff2")
        picked, selected, faces = verify_webkit(output, serve(output))
        if args.native:
            native_smoke(output, args.native.resolve(), picked, selected, faces)
    finally:
        if args.keep:
            print(f"Evidence kept in {output}")
        else:
            shutil.rmtree(output)


if __name__ == "__main__":
    main()
