"""R275 production-window fixture. Serves generated content on loopback only."""

import argparse
import html
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen


HOST = "127.0.0.1"

DESK = """<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>R275 interaction desk</title>
<style>
body { margin: 0; padding: 20px; font: 16px/1.5 system-ui; color: #17172b; background: #fbf9f4; }
h1 { margin: 0 0 6px; font-size: 28px; }
p { margin: 8px 0; }
button, input { font: inherit; }
form, article { padding: 16px; border: 1px solid #b7bbc8; border-radius: 12px; margin: 16px 0; }
#editable-card { background: linear-gradient(to right, #cef0ec, #e8efff); }
.long { margin-top: 1600px; height: 160px; padding: 16px; background: #922b73; color: white; }
.desktop { display: none; }
@media (min-width: 720px) { .desktop { display: inline; } .compact { display: none; } }
</style>
<main>
  <h1>R275 interaction desk</h1>
  <p>Layout: <span class="compact">compact</span><span class="desktop">wide</span></p>
  <p id="viewport"></p>
  <p>Mount: <output id="mount"></output></p>
  <form action="/receipt">
    <label>Test label <input name="label" maxlength="60" autocomplete="off"></label>
    <input name="count" type="hidden" value="0">
    <button id="increment" type="button">Count 0</button>
    <button>Open receipt</button>
  </form>
  <article id="editable-card" aria-label="Editable witness">
    <strong id="editable-text">LIVE DOM / not the server response</strong>
    <span id="live-count">Count 0</span>
  </article>
  <p><a href="/second">Second page</a> · <a href="#below-fold">Below fold</a></p>
  <p><a href="/second?popup=true" target="_blank">Popup</a> · <a href="/attachment">Attachment</a></p>
  <p><a href="file:///tmp/r275-no-user-file.html">Local file</a> · <label>File chooser <input type="file"></label></p>
  <p><a href="/test-protected-redirect">Protected redirect</a> · <a href="/test-protected-image">Protected image</a></p>
  <div class="long" id="below-fold">R275 FULL PAGE FOOTER ◇</div>
</main>
<script>
  const form = document.querySelector("form");
  const show = () => document.querySelector("#viewport").textContent =
    "Viewport " + innerWidth + " × " + innerHeight;
  window.addEventListener("resize", show);
  show();
  document.querySelector("#mount").value = Math.random().toString(36).slice(2, 8);
  function update() {
    const count = "Count " + form.elements.count.value;
    document.querySelector("#increment").textContent = count;
    document.querySelector("#live-count").textContent = count;
    const draft = form.elements.label.value;
    document.querySelector("#editable-text").textContent = draft
      ? "LIVE DOM / " + draft : "LIVE DOM / not the server response";
  }
  document.querySelector("#increment").onclick = () => { ++form.elements.count.value; update(); };
  form.elements.label.addEventListener("input", update);
</script>
</html>"""


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        route = urlsplit(self.path)
        if getattr(self.server, "sentinel", False):
            print(f"UNEXPECTED PROTECTED HIT {self.path}", flush=True)
            self.send_error(418)
            return
        if route.path in ("/", "/index.html"):
            self.page(DESK)
        elif route.path == "/second":
            self.page('<title>R275 second page</title><h1>R275 second page</h1><a href="/">Desk</a>')
        elif route.path == "/receipt":
            params = parse_qs(route.query)
            label = html.escape(params.get("label", [""])[0])
            count = html.escape(params.get("count", [""])[0])
            self.page(f'<title>R275 receipt</title><h1>R275 receipt</h1><p>{label} · Count {count}</p>')
        elif route.path == "/attachment":
            self.page("R275 attachment", ("Content-Disposition", 'attachment; filename="r275-test.txt"'))
        elif route.path == "/test-protected-redirect":
            self.send_response(302)
            self.send_header("Location", f"http://{HOST}:{self.server.protected}/r275-redirect")
            self.send_header("Content-Length", "0")
            self.end_headers()
        elif route.path == "/test-protected-image":
            self.page(f'<h1>R275 protected image</h1><img src="http://{HOST}:{self.server.protected}/r275-pixel" alt="Protected">')
        elif route.path == "/favicon.ico":
            self.send_response(204)
            self.end_headers()
        else:
            self.send_error(404)

    def page(self, body, header=None):
        data = body.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        if header:
            self.send_header(*header)
        self.end_headers()
        self.wfile.write(data)


def self_test():
    with ThreadingHTTPServer((HOST, 0), Fixture) as server:
        server.protected = 1
        server_thread = threading.Thread(target=server.serve_forever)
        server_thread.start()
        try:
            address = f"http://{HOST}:{server.server_port}"
            with urlopen(address, timeout=2) as response:
                assert "R275 FULL PAGE FOOTER" in response.read().decode()
            with urlopen(f"{address}/receipt?label=%3Ctest%3E&count=4", timeout=2) as response:
                assert "&lt;test&gt; · Count 4" in response.read().decode()
            with urlopen(f"{address}/second", timeout=2) as response:
                assert "R275 second page" in response.read().decode()
            with urlopen(f"{address}/attachment", timeout=2) as response:
                assert response.headers["Content-Disposition"].startswith("attachment;")
        finally:
            server.shutdown()
            server_thread.join()
    print("R275 fixture routes passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=18745)
    parser.add_argument("--protected-port", type=int, default=18746)
    parser.add_argument("--self-test", action="store_true")
    options = parser.parse_args()
    if options.self_test:
        self_test()
        return
    with ThreadingHTTPServer((HOST, options.port), Fixture) as desk:
        with ThreadingHTTPServer((HOST, options.protected_port), Fixture) as sentinel:
            desk.protected = sentinel.server_port
            sentinel.sentinel = True
            threading.Thread(target=sentinel.serve_forever, daemon=True).start()
            print(f"http://{HOST}:{desk.server_port}/index.html (test service port: {desk.protected})", flush=True)
            try:
                desk.serve_forever()
            except KeyboardInterrupt:
                pass
            finally:
                sentinel.shutdown()


if __name__ == "__main__":
    main()
