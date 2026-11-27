"""Reproduce the local daemon snapshot control without touching user files."""

import argparse
import base64
import hashlib
import json
from pathlib import Path
from shutil import copyfile
from time import perf_counter
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, ProxyHandler, Request, build_opener

FIXTURE = (Path(__file__).resolve().parents[2] / "crates/op-render-export/tests/fixtures"
           / "pen-dev-mask-export.op")
MOTION = {
    "rootId": "effect-board", "format": "mp4", "trigger": {"kind": "mount"},
    "fps": 12, "scale": 1.0, "durationMs": None, "repeat": True,
    "background": "white", "reducedMotion": False,
}


def put(file, value):
    file.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def prepare(root):
    root.mkdir(parents=True, exist_ok=True)
    doc = json.loads(FIXTURE.read_bytes())
    board = next(n for n in doc["pages"][0]["children"] if n["id"] == "effect-board")
    # The existing MP4 white matte becomes visible at the board corners.
    board["cornerRadius"] = 20
    doc["pages"].insert(0, {"id": "decoy", "name": "Wrong export page", "children": []})
    doc["editorMeta"] = {"activePageIndex": 1}
    put(root / "unified-source.op", doc)
    put(root / "daemon-stale.op", {
        "version": doc["version"],
        "children": [{"type": "rectangle", "id": "stale-sentinel", "width": 12, "height": 12}],
    })


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *_args, **_kwargs):
        return None


def request(daemon, path, body=None):
    raw = None if body is None else json.dumps(body, separators=(",", ":")).encode()
    started = perf_counter()
    try:
        response = build_opener(ProxyHandler({}), NoRedirect()).open(
            Request(daemon + path, raw, {"Content-Type": "application/json"}), timeout=60)
    except HTTPError as err:
        response = err
    with response:
        data = response.read()
        return response.status, json.loads(data), {
            "status": response.status, "requestBytes": len(raw or b""),
            "responseBytes": len(data), "milliseconds": round((perf_counter() - started) * 1000, 2),
        }


def read_browser_receipt(root, name):
    reply = json.loads((root / f"browser-{name}.json").read_text())
    assert reply["ok"], reply
    data = reply["result"]["result"]
    return json.loads(data) if isinstance(data, str) else data


def probe(root, daemon, replay_browser):
    url = urlsplit(daemon)
    assert url.scheme == "http" and url.netloc == f"127.0.0.1:{url.port}"
    assert url.path == "" and not url.query and not url.fragment
    status, health, _ = request(daemon, "/api/mcp/server")
    assert status == 200 and health["serveMode"] == "local" and health["motionMp4"] is True
    assert health["port"] == url.port
    prefix = "daemon-request-control"
    snapshot = {
        "document": json.loads((root / "unified-source.op").read_bytes()),
        "activePageIndex": 1, "motion": MOTION,
    }
    if replay_browser:
        receipt = read_browser_receipt(root, "unified")
        assert receipt["origin"] == daemon
        snapshot = receipt["requests"][1]["body"]
        prefix = "daemon-captured-snapshot-control"
    before = request(daemon, "/api/mcp/document")[:2]
    assert before[0] == 200 and "stale-sentinel" in json.dumps(before[1])
    stale_status, stale, _ = request(daemon, "/api/export/motion", {
        key: value for key, value in snapshot.items() if key != "document"
    })
    assert stale_status >= 400 and "effect-board" in stale["error"], stale
    wrong_status, wrong, _ = request(daemon, "/api/export/motion", {
        **snapshot, "activePageIndex": 0,
    })
    assert wrong_status >= 400 and "effect-board" in wrong["error"], wrong
    status, data, io = request(daemon, "/api/export/motion", snapshot)
    assert status == 200 and data["ok"] and data["mime"] == "video/mp4", data.get("error")
    result = base64.b64decode(data["dataBase64"], validate=True)
    if replay_browser:
        assert result == base64.b64decode(receipt["downloads"][0]["base64"], validate=True)
    (root / f"{prefix}.mp4").write_bytes(result)
    after = request(daemon, "/api/mcp/document")[:2]
    assert before == after, "export mutated daemon document/state"
    put(root / f"{prefix}.json", {
        "health": health, "withoutSnapshot": {"status": stale_status, **stale},
        "wrongActivePage": {"status": wrong_status, **wrong}, "actual": {
            **io, "mp4Bytes": len(result), "motion": snapshot["motion"],
            "activePageIndex": snapshot["activePageIndex"],
        }, "daemonStateUnchanged": True,
    })


def stage(root):
    """Add observation only to the generated test bundle, never source JS or WASM."""
    pkg = root / "site" / "pkg"
    tap = Path(__file__).with_name("unified-mp4-tap.js")
    copyfile(tap, pkg / tap.name)
    copyfile(root / "unified-source.op", pkg / "unified-source.op")
    entry = pkg / "op_host_web.js"
    source = entry.read_text()
    init = f"import './{tap.name}';"
    assert init not in source, "stage into a newly built bundle"
    entry.write_text(init + "\n" + source)
    [bridge] = pkg.glob("snippets/*/src/op_ck_bridge.js")
    source = bridge.read_text()
    marker = "    createExportSurface(width, height) {\n"
    assert source.count(marker) == 1
    bridge.write_text(source.replace(marker, marker + "        globalThis.__r23?.markSurface(width, height);\n"))


def verify(root):
    unified = read_browser_receipt(root, "unified")
    assert unified["localSurfaces"] == []
    health, posted = unified["requests"]
    assert health["method"] == "GET" and health["status"] == 200
    assert posted["method"] == "POST" and posted["status"] == 200
    assert posted["url"] == unified["origin"] + "/api/export/motion"
    assert posted["mode"] == "same-origin" and posted["redirect"] == "error"
    assert posted["credentials"] == "omit"
    body = posted["body"]
    assert body["motion"] == MOTION, body["motion"]
    assert body["activePageIndex"] == body["document"]["editorMeta"]["activePageIndex"] == 1
    pages = body["document"]["pages"]
    assert pages[0]["id"] == "decoy" and not pages[0]["children"]
    board = next(n for n in pages[1]["children"] if n["id"] == MOTION["rootId"])
    assert board["cornerRadius"] == 20 and len(board["children"]) == 5
    [download] = unified["downloads"]
    assert download["mime"] == posted["reply"]["mime"] == "video/mp4"
    data = base64.b64decode(download["base64"], validate=True)
    assert len(data) == download["bytes"]
    assert data == base64.b64decode(posted["reply"]["dataBase64"], validate=True)
    assert data == (root / "desktop-direct.mp4").read_bytes()
    assert data == (root / "daemon-request-control.mp4").read_bytes()
    (root / "web-local-daemon.mp4").write_bytes(data)

    unavailable = read_browser_receipt(root, "unavailable")
    assert not unavailable["downloads"] and not unavailable["localSurfaces"]
    [health_fail] = unavailable["requests"]
    assert health_fail["method"] == "GET" and (
        health_fail.get("networkError") or health_fail["status"] >= 400
    )

    default = read_browser_receipt(root, "default-offline")
    assert default["requests"] == [] and default["localSurfaces"] == [[384, 240]]
    [offline] = default["downloads"]
    assert offline["mime"] == "video/mp4"
    offline_data = base64.b64decode(offline["base64"], validate=True)
    assert len(offline_data) == offline["bytes"]
    (root / "web-default-offline.mp4").write_bytes(offline_data)
    encoder_events = [
        "[r23-mp4] encoder opened, 384x240, frames=13", "[r23-mp4] encoder finished"
    ]
    for log in ("desktop-traced.log", "daemon-live.log"):
        lines = (root / log).read_text().splitlines()
        assert [line for line in lines if line.startswith("[r23-mp4]")] == encoder_events, log
    put(root / "verified.json", {
        "unifiedVsDesktop": {"sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)},
        "request": {key: posted[key] for key in ("url", "requestBytes", "responseBytes", "bodyReceiptMs")},
        "activePageIndex": 1, "motion": body["motion"],
        "unifiedBrowserRasterSurfaces": len(unified["localSurfaces"]), "unifiedPosts": 1,
        "unifiedDaemonEncodes": 1, "desktopDirectEncodes": 1,
        "unavailable": {"posted": False, "downloaded": False, "fallback": False},
        "defaultOffline": {"bytes": len(offline_data), "sha256": hashlib.sha256(offline_data).hexdigest(),
                           "matchesUnified": offline_data == data, "daemonRequests": 0,
                           "rasterSurfaces": default["localSurfaces"]},
    })


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument("--daemon", help="already running local daemon containing daemon-stale.op")
    mode.add_argument("--stage", action="store_true", help="tap a staged test bundle")
    mode.add_argument("--verify", action="store_true", help="verify saved browser and native receipts")
    cli.add_argument("--replay-browser", action="store_true", help="probe using the captured browser body")
    args = cli.parse_args()
    if args.daemon:
        probe(args.root, args.daemon, args.replay_browser)
    elif args.stage:
        stage(args.root)
    elif args.verify:
        verify(args.root)
    else:
        prepare(args.root)
