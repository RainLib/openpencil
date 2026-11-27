"""Build and validate a local relative-image MP4 evidence fixture."""

import argparse
import base64
import hashlib
import json
from pathlib import Path
from shutil import copyfile
import struct
import subprocess
from tempfile import TemporaryDirectory
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, ProxyHandler, Request, build_opener
import zlib

BASE = Path(__file__).resolve().parents[2] / "crates/op-render-export/tests/fixtures/pen-dev-mask-export.op"
SOURCE = "../素材/%E5%AE%9A%E4%BD%8D.png"
OUTSIDE = "../../外部/诱饵.png"
LINK = "../素材/越界.png"
PALETTE = ((232, 42, 36), (20, 198, 246))
PROBES = ((444, 60), (564, 60), (444, 176), (564, 176))
WIDTH, HEIGHT = 640, 240
DOCUMENT = "fixture/project/板/r26-relative-motion.op"
IMAGE = "fixture/project/素材/定位.png"


def image_png(width, height, pixels, alpha=False):
    def chunk(tag, payload):
        return (struct.pack(">I", len(payload)) + tag + payload
                + struct.pack(">I", zlib.crc32(tag + payload)))

    stride = width * (4 if alpha else 3)
    assert len(pixels) == stride * height
    rows = b"".join(b"\0" + pixels[i:i + stride] for i in range(0, len(pixels), stride))
    header = struct.pack(">IIBBBBB", width, height, 8, 6 if alpha else 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def palette_png(colors):
    row = b"".join(bytes((*rgb, 255)) * 32 for rgb in colors)
    return image_png(64, 24, row * 24, alpha=True)


def write(root, name, value):
    target = root / name
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(value)


def put(root, name, value):
    write(root, name, (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode())


def prepare(root):
    doc = json.loads(BASE.read_bytes())
    board = next(n for n in doc["pages"][0]["children"] if n["id"] == "effect-board")
    board.update(width=WIDTH, height=HEIGHT, cornerRadius=20, name="Relative Texture Motion Board")

    def tile(id_, name, y, fills, **fields):
        return dict(type="rectangle", id=id_, name=name, x=400, y=y, width=192,
                    height=72, fill=fills, **fields)

    def solid(color):
        return {"type": "solid", "color": color}

    def texture(url):
        return {"source": "image", "url": url}

    sksl = "uniform shader tex; half4 main(float2 p) { return tex.eval(p); }"
    board["children"].append(tile("mp4-relative-fill", "Relative PNG · fill", 25, [
        # Fill arrays are front-to-back. The solid is visible only if the
        # image is missing, never an opaque cover over a valid image.
        {"type": "image", "url": SOURCE, "mode": "fill"}, solid("#542968"),
    ]))
    board["children"].append(tile("mp4-relative-shader", "Same PNG · shader effect", 142, [
        solid("#365875"),
    ], effects=[{"type": "shader", "sksl": sksl, "uniforms": {"tex": texture(SOURCE)}}]))
    # Neither decoy is inside the selected export root, but both are scanned
    # by the loader. Only the authored sibling PNG may enter the binding map.
    decoys = [tile(f"denied-{i}", "Outside grant", i * 88, [
        {"type": "shader", "sksl": sksl, "uniforms": {"fallback": "#542968", "tex": texture(url)}},
    ]) for i, url in enumerate((OUTSIDE, LINK))]
    doc["pages"].insert(0, {"id": "decoys", "name": "Denied paths (not exported)", "children": decoys})
    doc["editorMeta"] = {"activePageIndex": 1}
    put(root, DOCUMENT, doc)
    put(root, "authored.op", doc)
    write(root, IMAGE, palette_png(PALETTE))
    write(root, "fixture/外部/诱饵.png", palette_png(((255, 0, 255),) * 2))
    link = root / "fixture/project/素材/越界.png"
    target = Path("../../外部/诱饵.png")
    if link.is_symlink():
        assert link.readlink() == target
    else:
        link.symlink_to(target)


def stage(root):
    pkg = root / "site/pkg"
    scripts = Path(__file__).parent
    for name in ("project-motion-tap.js", "unified-mp4-tap.js"):
        copyfile(scripts / name, pkg / name)
    entry = pkg / "op_host_web.js"
    source = entry.read_text()
    patch = "import './project-motion-tap.js';\n"
    assert patch not in source, "use a fresh staged Web bundle"
    entry.write_text(patch + source)
    [bridge] = pkg.glob("snippets/*/src/op_ck_bridge.js")
    source = bridge.read_text()
    key = "    createExportSurface(width, height) {\n"
    assert source.count(key) == 1
    bridge.write_text(source.replace(key, key + "        globalThis.__r23?.markSurface(width, height);\n"))


def captured(root, name):
    receipt = json.loads((root / name).read_text())
    assert receipt["ok"], receipt
    result = receipt["result"]["result"]
    return json.loads(result) if isinstance(result, str) else result


def hash_bytes(value):
    return hashlib.sha256(value).hexdigest()


def check_map(root, payload, granted):
    images = payload.get("projectImages", {})
    assert sorted(images) == ([SOURCE] if granted else []), sorted(images)
    if granted:
        prefix = "data:image/png;base64,"
        value = images[SOURCE]
        assert value.startswith(prefix)
        actual = base64.b64decode(value[len(prefix):], validate=True)
        assert actual == (root / IMAGE).read_bytes()
        return {SOURCE: hash_bytes(actual)}
    return {}


def clean_document(value):
    frozen = json.dumps(value, ensure_ascii=False)
    assert "projectImages" not in frozen and "data:image/" not in frozen
    urls = []

    def visit(v):
        if isinstance(v, dict):
            if isinstance(v.get("url"), str):
                urls.append(v["url"])
            for child in v.values():
                visit(child)
        elif isinstance(v, list):
            for child in v:
                visit(child)

    visit(value)
    assert sorted(urls) == sorted([SOURCE, SOURCE, OUTSIDE, LINK]), urls
    return [url.encode("utf-8").hex() for url in sorted(urls)]


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *_args, **_kwargs):
        return None


def control(root, origin, foreign):
    for url in (origin, foreign):
        parts = urlsplit(url)
        assert url == f"http://127.0.0.1:{parts.port}", url
    assert origin != foreign
    armed = captured(root, "browser-granted.json")
    health, sent = armed["requests"]
    assert armed["origin"] == origin and health["status"] == sent["status"] == 200
    assert sent["url"] == origin + "/api/export/motion"
    check_map(root, sent["body"], True)
    # Retain the actual clip and document. Only remove the request binding.
    without = {k: v for k, v in sent["body"].items() if k != "projectImages"}
    browser = build_opener(ProxyHandler({}), NoRedirect())

    def request(path, body=None, **headers):
        payload = json.dumps(body).encode() if body is not None else None
        headers = {"Content-Type": "application/json", **headers}
        try:
            response = browser.open(Request(origin + path, payload, headers), timeout=30)
        except HTTPError as err:
            response = err
        with response:
            return response.status, json.load(response)

    ok, own = request("/api/mcp/document")
    assert ok == 200
    own_bindings = check_map(root, own, True)
    wrong_status, wrong = request("/api/mcp/document", Origin=foreign)
    assert wrong_status == 200
    assert wrong["document"] == own["document"]
    assert check_map(root, wrong, False) == {}
    status, reply = request("/api/export/motion", without)
    assert status == 200 and reply["ok"] and reply["mime"] == "video/mp4"
    write(root, "daemon-removed-map.mp4", base64.b64decode(reply["dataBase64"], validate=True))
    assert request("/api/mcp/document") == (ok, own), "export must not mutate runtime grant"
    put(root, "removed-map-control.json", {
        "authorizedInDaemonState": own_bindings, "withoutRequestMapStatus": status,
        "editorSnapshotUnchanged": True, "otherOriginStatus": wrong_status,
        "otherOriginMap": [],
    })


def decode(root, name, ffmpeg, ffprobe, granted):
    path = root / name
    probe = json.loads(subprocess.check_output([
        ffprobe, "-v", "error", "-show_streams", "-show_frames", "-select_streams", "v:0",
        "-show_entries", "stream=codec_name,width,height,time_base:frame=pts,pts_time,key_frame,duration",
        "-of", "json", str(path),
    ]))
    stream, = probe["streams"]
    assert (stream["codec_name"], stream["width"], stream["height"], stream["time_base"]) == (
        "h264", WIDTH, HEIGHT, "1/12",
    ), stream
    assert [frame["pts"] for frame in probe["frames"]] == list(range(13))
    assert [frame["duration"] for frame in probe["frames"]] == [1] * 13
    assert [frame["key_frame"] for frame in probe["frames"]] == [1] + [0] * 12
    put(root, path.stem + "-ffprobe.json", probe)
    # The local minimal FFmpeg may have the file protocol only.
    with TemporaryDirectory(dir=root) as temporary:
        raw_path = Path(temporary) / "frames.rgb"
        subprocess.run([
            ffmpeg, "-v", "error", "-nostdin", "-i", str(path), "-pix_fmt", "rgb24",
            "-f", "rawvideo", str(raw_path),
        ], check=True)
        raw = raw_path.read_bytes()
    size = WIDTH * HEIGHT * 3
    assert len(raw) == size * 13
    frames = [raw[i:i + size] for i in range(0, len(raw), size)]
    assert frames[0] != frames[-1], "the selected board is animated"
    expected = PALETTE * 2 if granted else ((84, 41, 104),) * 2 + ((54, 88, 117),) * 2

    def sample(frame):
        return [tuple(frame[3 * (y * WIDTH + x):3 * (y * WIDTH + x + 1)]) for x, y in PROBES]

    def near(got, want):
        # The codec is lossy. This only identifies the internal palette,
        # never substitutes for the byte equality of the two unified files.
        return max(abs(a - b) for a, b in zip(got, want)) <= 12

    found = [sample(frame) for frame in frames]
    for i, colors in enumerate(found):
        assert all(near(got, want) for got, want in zip(colors, expected)), (name, i, colors, expected)
    for i in (0, 6, 12):
        write(root, f"{path.stem}-frame-{i:02}.png", image_png(WIDTH, HEIGHT, frames[i]))
    return {"sha256": hash_bytes(path.read_bytes()), "bytes": path.stat().st_size,
            "classification": "authorized PNG" if granted else "fallback, not asset success",
            "probeRgb": found}


def verify(root, ffmpeg, ffprobe):
    maps = {}
    films = {}
    for case, granted in (("granted", True), ("document-only", False)):
        receipt = captured(root, f"browser-{case}.json")
        assert receipt["localSurfaces"] == []
        check, sent = receipt["requests"]
        assert check["method"] == "GET" and check["status"] == 200
        assert sent["method"] == "POST" and sent["status"] == 200
        assert sent["mode"] == "same-origin" and sent["redirect"] == "error" and sent["credentials"] == "omit"
        request = sent["body"]
        maps[case] = check_map(root, request, granted)
        assert request["activePageIndex"] == 1
        assert request["motion"] == {
            "rootId": "effect-board", "format": "mp4", "trigger": {"kind": "mount"},
            "fps": 12, "scale": 1.0, "durationMs": None, "repeat": True,
            "background": "white", "reducedMotion": False,
        }, request["motion"]
        clean_document(request["document"])
        get, = receipt["downloads"]
        remote = base64.b64decode(sent["reply"]["dataBase64"], validate=True)
        name = f"web-{case}.mp4"
        on_disk = (root / name).read_bytes()
        assert on_disk == remote == base64.b64decode(get["base64"], validate=True)
        assert on_disk == (root / f"desktop-{case}.mp4").read_bytes(), case
        films[name] = decode(root, name, ffmpeg, ffprobe, granted)
    removed = root / "daemon-removed-map.mp4"
    assert removed.read_bytes() == (root / "web-document-only.mp4").read_bytes()
    assert removed.read_bytes() != (root / "web-granted.mp4").read_bytes()
    films[removed.name] = decode(root, removed.name, ffmpeg, ffprobe, False)

    wire = captured(root, "browser-save-sync.json")
    pulled = [entry["reply"] for entry in wire if entry["path"] == "/api/mcp/document"
              and entry["method"] == "GET" and entry.get("reply", {}).get("projectImages")]
    assert pulled, "file-bound pull should contain the authorized map"
    assert all(check_map(root, payload, True) == maps["granted"] for payload in pulled)
    pushes = [entry for entry in wire if entry["path"] == "/api/mcp/document" and entry["method"] == "POST"]
    saves = [entry for entry in wire if entry["path"] == "/api/file/save" and entry["method"] == "POST"]
    assert {0, 1} <= {entry["body"]["activePageIndex"] for entry in pushes if entry.get("status") == 200}
    assert any(entry.get("status") == 200 and entry.get("reply", {}).get("ok") for entry in saves)
    for outgoing in pushes + saves:
        clean_document(outgoing["body"])
    saved_urls = clean_document(json.loads((root / "browser-saved.op").read_bytes()))
    offline = captured(root, "browser-daemon-offline.json")
    assert not offline["downloads"] and not offline["localSurfaces"]
    health, = offline["requests"]
    assert health["url"].endswith("/api/mcp/server")
    assert health["method"] == "GET" and health["networkError"]
    put(root, "verified.json", {
        "probeXY": PROBES, "submittedMaps": maps, "files": films, "savedUrlUtf8Hex": saved_urls,
        "syncPushes": len(pushes), "saveAttempts": len(saves), "daemonOfflineNoFallback": True,
    })


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("action", choices=("prepare", "stage", "control", "verify"))
    parser.add_argument("--origin", default="http://127.0.0.1:18960")
    parser.add_argument("--foreign", default="http://127.0.0.1:18962")
    parser.add_argument("--ffmpeg", default="ffmpeg")
    parser.add_argument("--ffprobe", default="ffprobe")
    args = parser.parse_args()
    if args.action == "control":
        control(args.root, args.origin, args.foreign)
    elif args.action == "verify":
        verify(args.root, args.ffmpeg, args.ffprobe)
    else:
        (prepare if args.action == "prepare" else stage)(args.root)


if __name__ == "__main__":
    main()
