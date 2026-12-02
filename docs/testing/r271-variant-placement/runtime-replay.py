#!/usr/bin/env python3
"""Generate real HTML in the Web inspector, then exercise the file offline."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "r270-component-variants"))
from replay import ROOT, Replay, WIDE, until


def offline(file):
    child = subprocess.Popen(
        ["node", ROOT/"tools/replay-editor-menu-browser.mjs", file.as_uri(), "--local-html"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1,
    )

    def call(cmd, value=None):
        child.stdin.write(json.dumps(dict(cmd=cmd,value=value))+"\n")
        child.stdin.flush()
        reply = json.loads(child.stdout.readline())
        assert "error" not in reply, reply
        return reply["result"]

    try:
        assert json.loads(child.stdout.readline()) == {"result":True}
        read = lambda: call("eval", "document.querySelector('[data-op-target=tap-status]')?.textContent.trim()")
        # Selected-frame codegen does not copy the document's app defaults.
        # Its binding starts uninitialised and the compiled tap writes 1.
        assert until(read, lambda value: value == "Clicks", "loaded the authored counter") == "Clicks"
        assert call("eval", "!navigator.onLine")
        point = call("eval", """(() => {
          const {x,y,width,height}=document.querySelector('[data-op-target=count-control]').getBoundingClientRect();
          return [x+width/2,y+height/2];
        })()""")
        call("move", point)
        call("down")
        call("up")
        changed = until(read, lambda value: value == "Clicks 1", "inline runtime ran an authored tap without network")
        requests = call("requests")
        assert requests and set(requests) == {file.as_uri()}
        return changed
    finally:
        child.stdin.close()
        assert child.wait(timeout=10) == 0


def run(replay):
    out = replay.output
    file = out/"prototype.op"
    shutil.copyfile(ROOT/"docs/testing/fixtures/web-browser-parity/authored-prototype.op", file)
    source = ROOT/"crates/op-codegen/src"
    runtime = (source/"html_prototype/expression.js").read_bytes() + (source/"codegen_html_prototype.js").read_bytes()
    package = replay.args.bundle
    engine = hashlib.sha256((package/"op_host_web_bg.wasm").read_bytes()).hexdigest()
    replay.launch("prototype", file)
    replay.switch_locale()
    replay.pick("Interaction desk")
    replay.inspector(107,765)  # Open Code in the frame inspector.
    for _ in range(2):
        replay.inspector(196,71)  # Scroll the framework strip.
    replay.inspector(62,71)  # HTML, no AI provider required.
    replay.inspector(110,243)  # Generate after choosing HTML.
    replay.shot("generated-html", WIDE)
    downloads = out/"downloads"
    downloads.mkdir(exist_ok=True)
    old = {p:p.stat().st_mtime_ns for p in downloads.glob("component*.html")}
    replay.browser("downloads", str(downloads))
    replay.inspector(84,942)  # Save the generated HTML, not the AI bundle.
    html = until(lambda: next((p for p in downloads.glob("component*.html")
                               if p.stat().st_mtime_ns != old.get(p)),None),
                 bool, "browser downloaded HTML")
    text = html.read_bytes()
    assert text.count(runtime) == 1 and b'id="op-prototype"' in text
    served = replay.js("""(async() => {
      const url = '/pkg/assets/editor-text-assets.js';
      return performance.getEntriesByType('resource').some(e=>new URL(e.name).pathname===url);
    })()""")
    assert served
    result = offline(html)
    (out/"runtime.json").write_text(json.dumps(dict(editorSha256=engine, servedSamePackageTextModule=served,
        exactRuntimeSha256=hashlib.sha256(runtime).hexdigest(), offlineResult=result),indent=2)+"\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("daemon", "bundle", "out"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    parser.set_defaults(headless=True)
    replay = Replay(parser.parse_args())
    try:
        run(replay)
    finally:
        replay.close()
    print("The real inspector exported the exact runtime and the file worked offline")
