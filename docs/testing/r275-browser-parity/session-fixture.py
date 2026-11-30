"""Serve generated Browser test pages and session receipts on loopback only."""

import argparse
import html
import json
import re
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Lock
from time import sleep
from urllib.parse import parse_qs, urlsplit

HOST = "127.0.0.1"
PAGES = {"/index.html", "/detail.html", "/receipt.html", "/slow.html", "/blocked.html"}
TOKEN = re.compile(r"mount-[0-9]{6,}")
VIEWPORT = re.compile(r"([0-9]{1,5})x([0-9]{1,5})@(compact|wide)")

STYLE = """
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
  :root { color: #162838; background: #edf2f3; font: 17px/1.4 system-ui, sans-serif; }
  body { margin: 0; }
  main { margin: auto; max-width: 720px; padding: 22px; }
  article { border: 2px solid #265b52; background: white; padding: 16px; }
  h1, h2, p { margin: 0 0 10px; }
  form { display: flex; align-items: end; gap: 12px; flex-wrap: wrap; }
  label { display: grid; gap: 4px; }
  input, button { font: inherit; min-height: 34px; }
  nav { margin: 18px 0; }
  nav a { display: inline-block; margin: 0 12px 8px 0; }
  .marker { padding: 16px; margin-top: 440px; font-weight: bold; }
  .mid { background: #d6bd92; } .end { background: #294e79; color: white; margin-bottom: 280px; }
  @media (max-width: 600px) { main { padding: 12px; } }
</style>
"""

SCRIPT = """
<script>
  const byId = id => document.getElementById(id);
  let count = 0;
  byId('increment').onclick = () => {
    byId('count').value = String(++count);
    byId('increment').textContent = 'Count: ' + count;
    byId('live').textContent = 'Editable live label: ' + count;
  };
  let timer;
  function measure() {
    const mode = matchMedia('(max-width: 600px)').matches ? 'compact' : 'wide';
    const viewport = innerWidth + 'x' + innerHeight + '@' + mode;
    byId('viewport').textContent = viewport + ' · DPR ' + devicePixelRatio;
    clearTimeout(timer);
    timer = setTimeout(() => {
      const query = new URLSearchParams({mount: byId('mount').textContent, viewport});
      fetch('/pulse?' + query, {mode: 'no-cors', credentials: 'omit'}).catch(() => {});
    }, 120);
  }
  window.addEventListener('resize', measure);
  measure();
</script>
"""


def desk(path, mount):
    heading = {
        "/detail.html": "Second address",
        "/slow.html": "Delayed page",
        "/blocked.html": "Top-level-only page",
    }.get(path, "Browser handoff desk")
    return f"""<!doctype html>
<html lang="en"><meta charset="utf-8"><title>{heading}</title>{STYLE}
<main>
  <h1>{heading}</h1>
  <p>Document mount <strong id="mount">{mount}</strong></p>
  <p id="viewport" aria-live="polite"></p>
  <article id="editable-source">
    <h2>Editable sample</h2>
    <p id="live">Editable live label: 0</p>
    <form action="/receipt.html">
      <label>Draft <input name="draft" autocomplete="off" maxlength="40" required></label>
      <input id="count" type="hidden" name="count" value="0">
      <input type="hidden" name="mount" value="{mount}">
      <button id="increment" type="button">Count: 0</button>
      <button>Open receipt</button>
    </form>
  </article>
  <nav aria-label="Fixture routes">
    <a href="/index.html">Start page</a>
    <a href="/detail.html">Second address</a>
    <a href="#last-marker">Jump to bottom marker</a>
  </nav>
  <section class="marker mid">Middle screenshot marker · {mount}</section>
  <section class="marker end" id="last-marker">Bottom screenshot marker · {mount}</section>
</main>{SCRIPT}
</html>"""


class SessionFixture(ThreadingHTTPServer):
    def __init__(self, port):
        super().__init__((HOST, port), Handler)
        self.events = deque(maxlen=400)
        self.sequence = 0
        self.lock = Lock()

    def start_page(self, path, receipt=None):
        with self.lock:
            self.sequence += 1
            mount = f"mount-{self.sequence:06d}"
            event = {"event": "load", "path": path, "mount": mount}
            if receipt:
                event["receipt"] = receipt
            self.events.append(event)
            return mount

    def pulse(self, mount, viewport):
        with self.lock:
            self.events.append({"event": "viewport", "mount": mount, "viewport": viewport})

    def snapshot(self):
        with self.lock:
            return {"loads": self.sequence, "events": list(self.events)}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        path = "/index.html" if url.path == "/" else url.path
        if path == "/events":
            self.send(200, json.dumps(self.server.snapshot()), "application/json")
            return
        if path == "/favicon.ico":
            self.send(204)
            return
        if path not in PAGES and path != "/pulse":
            self.send(404, "Fixture route not found")
            return

        try:
            query = parse_qs(url.query, keep_blank_values=True, max_num_fields=8)
        except ValueError:
            self.send(400, "Too many fixture fields")
            return

        def first(key):
            return query.get(key, [""])[0]

        if path == "/pulse":
            mount, viewport = first("mount"), first("viewport")
            if TOKEN.fullmatch(mount) and VIEWPORT.fullmatch(viewport):
                self.server.pulse(mount, viewport)
                self.send(204)
            else:
                self.send(400, "Invalid fixture pulse")
            return

        if path == "/receipt.html":
            draft = first("draft")[:40]
            count = first("count")
            source = first("mount")
            if not TOKEN.fullmatch(source) or not re.fullmatch(r"[0-9]{1,4}", count):
                self.send(400, "Invalid fixture receipt")
                return
            mount = self.server.start_page(path, {"source": source, "count": int(count)})
            self.send(
                200,
                f"<!doctype html><meta charset=utf-8><title>Draft receipt</title>{STYLE}"
                f"<main><h1>Draft received</h1><p>{html.escape(draft)} · Count: {count}</p>"
                f"<p>From {source} to {mount}</p><a href='/detail.html'>Second address</a></main>",
            )
            return

        mount = self.server.start_page(path)
        if path == "/slow.html":
            sleep(2)
        self.send(200, desk(path, mount), deny_embedding=path == "/blocked.html")

    def send(self, status, body="", mime="text/html", deny_embedding=False):
        data = body.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", mime + "; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        if deny_embedding:
            self.send_header("X-Frame-Options", "DENY")
            self.send_header("Content-Security-Policy", "frame-ancestors 'none'")
        try:
            self.end_headers()
            if data:
                self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            pass  # Closing the Browser during a load is an acceptance case.

    def log_message(self, *_args):
        pass  # Only sanitized fixture metadata is exposed through /events.


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=0, help="Use 0 for an available port.")
    args = parser.parse_args()
    with SessionFixture(args.port) as server:
        print(f"http://{HOST}:{server.server_port}/index.html", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
