"""Loopback-only Browser presentation fixtures. No user files are served."""

import html
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

HOST = "127.0.0.1"
MAIN = 8741
OTHER = 8742
DENIED = 18743
SENTINEL = f"http://{HOST}:{DENIED}"

START = f"""<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>R152 interaction desk</title>
<h1>R152 interaction desk</h1>
<p id="size"></p>
<script>
const showSize = () => document.getElementById('size').textContent =
    'WebKit viewport: ' + innerWidth + ' × ' + innerHeight;
window.addEventListener('resize', showSize);
showSize();
</script>
<form action="/receipt.html">
  <p><button type="button" onclick="this.textContent = 'Count: ' + ++this.form.taps.value">
    Count: 0
  </button></p>
  <label>Test label <input name="label" maxlength="32" required></label>
  <input type="hidden" name="taps" value="0">
  <button>Open receipt</button>
</form>
<ul>
  <li><a href="#fragment">Change URL fragment without a load</a></li>
  <li><a href="http://{HOST}:{OTHER}/other.html">Visit second origin</a></li>
  <li><a href="/storage.html">Check session storage</a></li>
  <li><a href="/redirect.html">Follow allowed HTTP redirect</a></li>
  <li><a href="{SENTINEL}/direct">Try protected service</a></li>
  <li><a href="/protected-redirect.html">Redirect to protected service</a></li>
  <li><a href="/protected-subresource.html">Test protected subresource</a></li>
  <li><a href="/other.html?popup=1" target="_blank">Try popup target</a></li>
  <li><button onclick="window.open('/other.html?popup=2')">Try scripted popup</button></li>
  <li><a href="file:///tmp/openpencil-r152-fixture-only.html">Try file link</a></li>
  <li><a href="mailto:fixture@example.invalid">Try external app link</a></li>
  <li><a href="/download.html">Try attachment response</a></li>
  <li><label>Try file chooser <input type="file"></label></li>
  <li><button onclick="window.close()">Try page close</button></li>
</ul>
<p id="fragment">Same document fragment target</p>
"""

STORAGE = """<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>R152 storage check</title>
<h1>R152 storage check</h1>
<p id="state"></p>
<button type="button" id="write">Write this session's test cookie and local storage</button>
<a href="/index.html">Back to interaction desk</a>
<script>
function show() {
    const cookie = document.cookie.includes("r152=yes");
    const local = localStorage.getItem("r152") === "yes";
    document.getElementById("state").textContent =
        "Test cookie: " + cookie + ", local storage: " + local;
}
document.getElementById("write").onclick = () => {
    document.cookie = "r152=yes; Path=/; Max-Age=3600; SameSite=Lax";
    localStorage.setItem("r152", "yes");
    show();
};
show();
</script>
"""


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        address = urlsplit(self.path)
        port = self.server.server_address[1]
        if port == DENIED:
            print(f"UNEXPECTED PROTECTED HIT {self.path}", flush=True)
            self.send_error(418)
        elif address.path == "/index.html":
            self.send_page(START)
        elif address.path == "/other.html" and port == OTHER:
            self.send_page(
                f'<h1>R152 second origin</h1><a href="http://{HOST}:{MAIN}/index.html">Return</a>'
            )
        elif address.path == "/receipt.html":
            query = parse_qs(address.query)
            label = html.escape(query.get("label", [""])[0])
            taps = html.escape(query.get("taps", [""])[0])
            self.send_page(f'<h1>R152 receipt</h1><p>{label} · Count: {taps}</p>')
        elif address.path == "/storage.html":
            self.send_page(STORAGE)
        elif address.path == "/redirect.html":
            self.redirect(f"http://{HOST}:{OTHER}/other.html?redirect=1")
        elif address.path == "/protected-redirect.html":
            self.redirect(f"{SENTINEL}/redirected")
        elif address.path == "/protected-subresource.html":
            self.send_page(f'<h1>Subresource test</h1><img src="{SENTINEL}/image" alt="Blocked">')
        elif address.path == "/download.html":
            self.send_page(
                "R152 attachment",
                ("Content-Disposition", 'attachment; filename="r152-download.html"'),
            )
        else:
            self.send_error(404)

    def redirect(self, url):
        self.send_response(302)
        self.send_header("Location", url)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", "0")
        self.end_headers()

    def send_page(self, content, extra_header=None):
        data = content.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        if extra_header:
            self.send_header(*extra_header)
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    servers = [ThreadingHTTPServer((HOST, port), Fixture) for port in (MAIN, OTHER, DENIED)]
    for server in servers[:-1]:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    print(f"R152 fixture servers on {HOST}:{MAIN}, :{OTHER} and protected :{DENIED}", flush=True)
    try:
        servers[-1].serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        for server in servers:
            server.server_close()
