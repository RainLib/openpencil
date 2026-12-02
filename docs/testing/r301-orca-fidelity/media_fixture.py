#!/usr/bin/env python3
"""Serve a self-contained WebKit import fixture on an ephemeral local port."""

import struct
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit


def png():
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data +
                struct.pack(">I", zlib.crc32(kind + data)))

    row = b"\0" + bytes((16, 195, 255, 255)) * 12 + bytes((224, 20, 144, 255)) * 12
    return (b"\x89PNG\x0d\x0a\x1a\x0a" +
            chunk(b"IHDR", struct.pack(">IIBBBBB", 24, 12, 8, 6, 0, 0, 0)) +
            chunk(b"IDAT", zlib.compress(row * 12)) + chunk(b"IEND", b""))


PAGE = """<!doctype html><html><meta charset="utf-8"><title>Media fixture</title>
CSP
<style>
body { margin:0; background:#172134; color:white; font:16px sans-serif }
.band { margin-top: 1250px; display:grid; grid-template-columns:repeat(2, 1fr); gap:12px }
.card { min-height:120px; background:#405265; }
.sprite { display:inline-block; width:18px; height:18px; background:url('/sprite.png') no-repeat; background-size:200% 100% }
#right { background-position:100% 0; filter:grayscale(1) brightness(1.2) }
.beam { stroke-dasharray:20px 80px; animation:flow 2s linear infinite }
@keyframes flow { from { stroke-dashoffset:0 } to { stroke-dashoffset:100px } }
.avatar { width:40px; height:40px; object-fit:cover; border-radius:50%; }
footer { margin-top:700px; padding-bottom:650px; }
</style>
<h1>Website media fixture</h1>
<button><span class="sprite"></span>Left tile</button>
<button><span id="right" class="sprite"></span>Right tile</button>
<svg viewBox="0 0 100 100" preserveAspectRatio="none" width="360" height="66" style="display:block;opacity:.65">
  <defs><linearGradient id="beam"><stop stop-color="#3cf"/><stop offset="100%" stop-color="#dff"/></linearGradient></defs>
  <path d="M0 18 Q70 18 100 95" stroke="#789" stroke-width="1" vector-effect="non-scaling-stroke" fill="none"/>
  <path class="beam" d="M0 18 Q70 18 100 95" stroke="url(#beam)" pathLength="100" stroke-width="1.5" vector-effect="non-scaling-stroke" fill="none"/>
</svg>
<section class="band">
  <article class="card" style="opacity:0;transform:translateY(16px)"><h3>Visible card one</h3><p>Editable paragraph one</p></article>
  <article class="card" style="opacity:0;transform:translateY(16px)"><h3>Visible card two</h3><p>Editable paragraph two</p></article>
  <article class="card" data-state="closed" style="opacity:0;transform:translateY(16px)"><h3>Closed control marker</h3></article>
</section>
<footer>
  <img alt="Allowed avatar" class="avatar" loading="lazy" src="http://localhost:PORT/allowed.png">
  <img alt="Unshared avatar" class="avatar" loading="lazy" src="http://localhost:PORT/unshared.png">
</footer></html>"""


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        address = urlsplit(self.path)
        if address.path in ("/sprite.png", "/allowed.png", "/unshared.png"):
            self.send_response(200)
            self.send_header("Content-Type", "image/png")
            self.send_header("Cache-Control", "max-age=60")
            if address.path == "/allowed.png":
                self.send_header("Access-Control-Allow-Origin", "*")
            self.end_headers()
            self.wfile.write(png())
            return
        if address.path != "/fixture":
            self.send_error(404)
            return
        csp = ('<meta http-equiv="Content-Security-Policy" content="connect-src \'none\'">'
               if address.query == "block" else "")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(PAGE.replace("PORT", str(self.server.server_port)).replace("CSP", csp).encode())


with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
    print(server.server_port, flush=True)
    server.serve_forever()
