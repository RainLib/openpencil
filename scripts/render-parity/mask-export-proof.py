"""Local evidence server and pixel comparisons for the mask-export fixture."""

import argparse
import base64
import hashlib
import json
import math
import re
import struct
import subprocess
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

REPO = Path(__file__).resolve().parents[2]
FIXTURE = REPO / "crates/op-render-export/tests/fixtures/pen-dev-mask-export.op"
HARNESS = Path(__file__).with_name("mask-export.html")
CAPTURES = {
    "web-gpu-probes.json", "web-gpu-design-t0.png", "web-downloads.json",
    "web-page-t0.png", "web-board-t0.png", "web-glass-t0.png", "web-mount.mp4",
    "web-vector.svg", "web-mp4-t0.rgba", "web-gpu-zoom-probes.json", "web-gpu-device-t0.png",
}
MP4_CAPTURES = {
    "web-encoder-on-native.mp4", "web-raster.rgba", "web-readback.rgba",
    "web-readback.json", "web-fed-native.rgba", "web-fed-native.json",
    "web-effects-diagnostic.json",
}


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def serve(args):
    class Handler(SimpleHTTPRequestHandler):
        def __init__(self, *request_args):
            super().__init__(*request_args, directory=args.site)

        def do_GET(self):
            path = urlsplit(self.path).path
            sources = {"/": (HARNESS, "text/html"), "/fixture.op": (FIXTURE, "application/json")}
            if args.mp4_attribution:
                sources.update({
                    "/mp4-attribution.js": (HARNESS.with_name("mp4-attribution.js"), "text/javascript"),
                    "/mp4-control.rgba": (args.output / "native-readback.rgba", "application/octet-stream"),
                })
            if args.raster_tail:
                sources["/raster-tail-probe.js"] = (HARNESS.with_name("raster-tail-probe.js"), "text/javascript")
            if path in sources:
                resource, content_type = sources[path]
                if not resource.is_file():
                    return self.send_error(404)
                data = resource.read_bytes()
                self.send_response(200)
                self.send_header("Content-Type", content_type)
                if path == "/" and args.mp4_attribution:
                    self.send_header("Content-Security-Policy", "connect-src 'self' data: blob:")
                self.send_header("Content-Length", len(data))
                self.end_headers()
                self.wfile.write(data)
                return
            super().do_GET()

        def do_POST(self):
            path = urlsplit(self.path).path
            length = int(self.headers.get("Content-Length", 0))
            if not 0 < length <= 32 * 1024 ** 2:
                return self.send_error(400, "Unexpected capture size")
            body = self.rfile.read(length)
            if path == "/api/export/raster" and not args.mp4_attribution:
                # Give File > Export > PNG its real daemon, not a second
                # CanvasKit export implementation. Do not forward MP4 here.
                request = Request(f"{args.daemon}{path}", body, {"Content-Type": "application/json"})
                try:
                    response = urlopen(request, timeout=90)
                except HTTPError as error:
                    response = error
                with response:
                    data = response.read()
                    self.send_response(response.status)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", len(data))
                    self.end_headers()
                    self.wfile.write(data)
            elif path.startswith("/receipts/") and (
                path.removeprefix("/receipts/") in CAPTURES
                or args.mp4_attribution and path.removeprefix("/receipts/") in MP4_CAPTURES
            ):
                (args.output / path.removeprefix("/receipts/")).write_bytes(body)
                self.send_response(204)
                self.end_headers()
            elif args.raster_tail and re.fullmatch(
                r"/receipts/web-stages/(?:trace\.json|frame0\.rgba|[0-9]{3}-[a-z-]+\.rgba)", path,
            ):
                trace = args.output / "web-stages"
                trace.mkdir(exist_ok=True)
                (trace / Path(path).name).write_bytes(body)
                self.send_response(204)
                self.end_headers()
            else:
                self.send_error(404)

    ThreadingHTTPServer(("127.0.0.1", args.port), Handler).serve_forever()


def export(args):
    doc = json.loads(FIXTURE.read_bytes())
    cases = [
        ("page-t0.png", "raster", {"format": "png", "scale": 1.0}),
        ("page-2x-t0.png", "raster", {"format": "png", "scale": 2.0}),
        ("board-t0.png", "raster", {"format": "png", "scale": 1.0, "selectedNodeId": "effect-board"}),
        ("glass-t0.png", "raster", {"format": "png", "scale": 1.0, "selectedNodeId": "backdrop-sample"}),
        ("mount.mp4", "motion", {"motion": {
            "rootId": "effect-board", "format": "mp4", "trigger": {"kind": "mount"},
            "fps": args.fps, "scale": 1.0, "durationMs": None, "repeat": True,
            "background": "white",
        }}),
    ]
    report = {}
    for file_name, kind, options in cases:
        request = Request(f"{args.daemon}/api/export/{kind}", json.dumps({"document": doc, **options}).encode(),
                          {"Content-Type": "application/json"})
        with urlopen(request, timeout=90) as response:
            project = json.load(response)
        content = base64.b64decode(project.pop("dataBase64"), validate=True)
        (args.output / f"daemon-{file_name}").write_bytes(content)
        report[file_name] = {"options": options, **project, "bytes": len(content)}
    write_json(args.output / "daemon-downloads.json", report)


def decode(args, clip, pixel_format="rgb24"):
    with TemporaryDirectory(dir=args.output) as tmp:
        raw = Path(tmp) / "decoded.rgb"
        subprocess.run([
            args.ffmpeg, "-nostdin", "-v", "error", "-i", str(clip), "-map", "0:v:0",
            "-pix_fmt", pixel_format, "-f", "rawvideo", str(raw),
        ], check=True)
        return raw.read_bytes()


def diff(left, right, pixel_channels=3):
    if not left or len(left) != len(right) or len(left) % pixel_channels:
        raise ValueError("Cannot compare unequal, incomplete, or empty frames")
    delta = [abs(a - b) for a, b in zip(left, right)]
    mse = sum(d * d for d in delta) / len(delta)
    return {
        "meanAbsoluteChannelError": sum(delta) / len(delta),
        "maxChannelError": max(delta),
        "changedPixels": sum(any(delta[i:i + pixel_channels]) for i in range(0, len(delta), pixel_channels)),
        "pixelsWithChannelErrorOver8": sum(
            max(delta[i:i + pixel_channels]) > 8 for i in range(0, len(delta), pixel_channels)
        ),
        "psnrDb": 10 * math.log10(255 ** 2 / mse) if mse else None,
    }


def compare(args):
    videos = [args.output / f"{host}-mount.mp4" for host in ("web", "daemon")]
    inputs = []
    frames = []
    for video in videos:
        probe = subprocess.check_output([
            args.ffprobe, "-v", "error", "-show_format", "-show_streams", "-show_frames", "-of", "json", str(video),
        ])
        video.with_suffix(".ffprobe.json").write_bytes(probe)
        metadata = json.loads(probe)
        stream = next(s for s in metadata["streams"] if s["codec_type"] == "video")
        pts = [f["best_effort_timestamp_time"] for f in metadata["frames"] if f["media_type"] == "video"]
        width, height = stream["width"], stream["height"]
        inputs.append({
            "file": video.name, "sha256": hashlib.sha256(video.read_bytes()).hexdigest(), "codec": stream["codec_name"],
            "width": width, "height": height, "fps": stream["avg_frame_rate"], "ptsSeconds": pts,
        })
        raw = decode(args, video)
        stride = width * height * 3
        if len(raw) != len(pts) * stride:
            raise ValueError(f"Decoded byte count disagrees with ffprobe for {video.name}")
        frames.append([raw[i:i + stride] for i in range(0, len(raw), stride)])
    for key in ["codec", "width", "height", "fps", "ptsSeconds"]:
        if inputs[0][key] != inputs[1][key]:
            raise ValueError(f"MP4 inputs disagree on {key}")
    width, height = inputs[0]["width"], inputs[0]["height"]
    diffs = [
        {"timeSeconds": pts, **diff(web, daemon)}
        for pts, web, daemon in zip(inputs[0]["ptsSeconds"], *frames)
    ]
    for index in sorted({0, len(diffs) // 2, len(diffs) - 1}):
        for host, images in zip(("web", "daemon"), frames):
            # PPM is the lossless decoded RGB frame, not a second encoding.
            (args.output / f"{host}-frame-{index:02d}.ppm").write_bytes(
                f"P6\n{width} {height}\n255\n".encode() + images[index]
            )
    result = {"inputs": inputs, "perFrame": diffs,
              "webFirstVsLast": diff(frames[0][0], frames[0][-1]),
              "daemonFirstVsLast": diff(frames[1][0], frames[1][-1])}
    write_json(args.output / "motion-frame-comparison.json", result)
    print(json.dumps({"inputs": inputs, "first": diffs[0], "middle": diffs[len(diffs) // 2],
                      "last": diffs[-1], "webFirstVsLast": result["webFirstVsLast"],
                      "daemonFirstVsLast": result["daemonFirstVsLast"]}, indent=2))


def stills(args):
    scopes = [
        ("page", (384, 240), (50, 219)),
        ("board", (384, 240), (50, 219)),
        ("glass", (96, 22), (34, 9)),
    ]
    images = {}
    result = {}
    for scope, dims, (x, y) in scopes:
        file = args.output / f"daemon-{scope}-t0.png"
        data = file.read_bytes()
        assert struct.unpack_from(">II", data, 16) == dims
        images[scope] = decode(args, file, "rgba")
        offset = 4 * (y * dims[0] + x)
        result[scope] = {
            "size": dims, "sha256": hashlib.sha256(data).hexdigest(),
            "productWebPngEqualsDaemonPng": (args.output / f"web-{scope}-t0.png").read_bytes() == data,
            "point": [x, y], "rgba": list(images[scope][offset:offset + 4]),
        }
    result["gpuDisplayToRasterPng"] = diff(
        decode(args, args.output / "web-gpu-design-t0.png", "rgba"), images["page"], 4)
    web_device = args.output / "web-gpu-device-t0.png"
    if web_device.exists():
        result["gpuDisplayToRasterPngAtMatched2xDeviceResolution"] = diff(
            decode(args, web_device, "rgba"), decode(args, args.output / "daemon-page-2x-t0.png", "rgba"), 4)
    web_video = (args.output / "web-mp4-t0.rgba").read_bytes()
    result["canvasKitVideoFrame0ToSkiaPngBeforeEncoding"] = diff(web_video, images["board"], 4)
    edge_offset = 4 * (106 * 384 + 335)
    result["rotatedRectLumaEdgeProbe"] = {
        "point": [335, 106],
        "skia": list(images["board"][edge_offset:edge_offset + 4]),
        "canvasKit": list(web_video[edge_offset:edge_offset + 4]),
    }
    write_json(args.output / "still-comparison.json", result)
    print(json.dumps(result, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    command = parser.add_subparsers(dest="command", required=True)
    server = command.add_parser("serve")
    server.add_argument("--site", required=True)
    server.add_argument("--port", type=int, default=18762)
    server.add_argument("--daemon", default="http://127.0.0.1:18763")
    server.add_argument("--mp4-attribution", action="store_true", help="serve the isolated MP4 pixel tap")
    server.add_argument("--raster-tail", action="store_true", help="serve frame-zero texture stage evidence")
    server.set_defaults(run=serve)
    exporter = command.add_parser("export")
    exporter.add_argument("--daemon", default="http://127.0.0.1:18763")
    exporter.add_argument("--fps", type=int, default=12)
    exporter.set_defaults(run=export)
    comparer = command.add_parser("compare")
    comparer.add_argument("--ffmpeg", default="ffmpeg")
    comparer.add_argument("--ffprobe", default="ffprobe")
    comparer.set_defaults(run=compare)
    png_comparer = command.add_parser("stills")
    png_comparer.add_argument("--ffmpeg", default="ffmpeg")
    png_comparer.set_defaults(run=stills)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    args.run(args)


if __name__ == "__main__":
    main()
