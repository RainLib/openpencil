"""Serve the unchanged WEB-01 sample with the R13 lab's restrictive response policy."""

import argparse
from http.server import ThreadingHTTPServer
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

fixture = Path(__file__).resolve().parents[2] / "docs/testing/fixtures/web-browser-parity/serve.py"
spec = spec_from_file_location("web01_fixture", fixture)
web01 = module_from_spec(spec)
spec.loader.exec_module(web01)


class Handler(web01.Handler):
    def end_headers(self):
        self.send_header("X-OpenPencil-R13-Fixture", "web-01-local")
        self.send_header(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'unsafe-inline'; style-src 'self'; "
            "form-action 'self'; base-uri 'none'; frame-src 'none'; object-src 'none'; connect-src 'none'",
        )
        self.send_header("Referrer-Policy", "no-referrer")
        super().end_headers()


if __name__ == "__main__":
    argparse.ArgumentParser(description=__doc__).parse_args()
    with ThreadingHTTPServer(("127.0.0.1", 8741), Handler) as server:
        server.serve_forever()
