"""Serve the WEB-01 fixture and one controlled XFO/CSP test on loopback only."""

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
from urllib.parse import urlsplit


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        path = urlsplit(self.path).path
        print(json.dumps({
            "method": "GET",
            "path": self.path,
            "dest": self.headers.get("Sec-Fetch-Dest"),
            "cookie_present": bool(self.headers.get("Cookie")),
            "referrer_present": bool(self.headers.get("Referer")),
        }), flush=True)
        if path in {"/", "/index.html", "/receipt.html", "/style.css"}:
            name = path.removeprefix("/") or "index.html"
            body = Path(__file__).with_name(name).read_bytes()
            content_type = "text/css" if name.endswith(".css") else "text/html"
        elif path == "/blocked.html":
            content_type = "text/html"
            body = b"<!doctype html><title>WEB-01 deny test</title><p>This must never appear inside an iframe.</p>"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", f"{content_type}; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        if path == "/blocked.html":
            self.send_header("Content-Security-Policy", "frame-ancestors 'none'")
            self.send_header("X-Frame-Options", "DENY")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--port", type=int, default=8741)
    with ThreadingHTTPServer(("127.0.0.1", args.parse_args().port), Handler) as server:
        server.serve_forever()
