#!/usr/bin/env python3
"""Exercise O05/W03 with actual Orca inputs, CanvasKit and a loopback daemon."""

import argparse
import base64
import json
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

from dashboard_replay import PROBE as FILE_BRIDGE_PROBE
from editor_navigation_replay import NavigationReplay, all_nodes
from goodies_asset_center_replay import FILE_MENU, FILE_SAVE, FILE_TRIGGER, ROOT, WIDE, preview_pixels, until

ZOOM_TRIGGER, ZOOM_MENU, ZOOM_FIT, ZOOM_SELECTION, ZOOM_100 = 43510, 43511, 43522, 43523, 43525
FILE_NEW, FILE_OPEN, FILE_SAVE_AS = 43561, 43563, 43565
STATUS, INSPECTOR = 6000, 2000
NARROW = {**WIDE, "w": 820, "h": 760}


PROBE = r"""(() => {
  const audit = window.__editorMenusAudit = {trace:null, captures:{}};
  const node = id => document.querySelector(`[data-op-a11y-id="${id}"]`);
  const box = id => node(id)?.dataset.opBounds?.split(',').map(Number) || null;
  const focus = () => {
    const e = document.activeElement;
    return e?.dataset.opA11yId || e?.id || e?.tagName;
  };
  const copy = () => {
    const c = document.createElement('canvas');
    c.width = innerWidth;
    c.height = innerHeight;
    c.getContext('2d').drawImage(document.getElementById('op'), 0, 0, c.width, c.height);
    return c;
  };
  audit.png = name => audit.captures[name]?.toDataURL() || null;
  audit.arm = (id, type, mode, saveFrames) => {
    const read = () => ({menu:box(id), focus:focus(),
      zoom:node(43510)?.getAttribute('aria-label'),
      active:node(id)?.getAttribute('aria-activedescendant'),
      visibility:document.visibilityState,
      waapi:node(id)?.getAnimations().length || 0});
    const trace = audit.trace = {type, mode, id, before:read(), frames:[], done:false, focusEvents:[]};
    audit.captures = {};
    const onInput = event => {
      if (!event.isTrusted) return;
      window.removeEventListener(type, onInput, true);
      const stamp = performance.now();
      trace.trusted = true;
      let last = JSON.stringify(trace.before);
      const focusEvent = event => trace.focusEvents.push(
        {at:performance.now()-stamp, type:event.type, target:event.target?.id || event.target?.tagName});
      document.addEventListener('focusin',focusEvent,true);
      document.addEventListener('focusout',focusEvent,true);
      const sample = source => {
        const state = read(), at = Math.round((performance.now()-stamp)*10)/10;
        last = JSON.stringify(state);
        trace.frames.push({source,at,...state});
        const width = state.menu ? state.menu[2]-state.menu[0] : null;
        if (source === 'painted' && saveFrames && width !== null) {
          const frame = mode === 'zoom-open'
            ? (width < 179 ? 'start' : width < 187.7 ? 'mid' : null)
            : mode === 'zoom-close' && width < 187.7 && width > 178.65 ? 'mid' : null;
          if (frame && !audit.captures[frame]) audit.captures[frame] = copy();
        }
        return at;
      };
      const obs = new MutationObserver(() => {
        if (JSON.stringify(read()) !== last) sample('painted');
      });
      obs.observe(document.getElementById('op-a11y-mirror'),{subtree:true, childList:true,
        attributes:true,attributeFilter:['data-op-bounds','aria-label','aria-activedescendant']});
      const tick = () => {
        if (sample('rAF') < 460) requestAnimationFrame(tick);
        else {
          obs.disconnect();
          document.removeEventListener('focusin', focusEvent,true);
          document.removeEventListener('focusout',focusEvent,true);
          trace.done = true;
        }
      };
      requestAnimationFrame(tick);
    };
    window.addEventListener(type,onInput,true);
    return true;
  };
  return true;
})()"""


def near(a, b, tolerance=.04):
    assert abs(a-b) <= tolerance, (a, b, tolerance)


class MenusReplay(NavigationReplay):
    chrome = None

    def attach_page(self):
        if not self.args.headless:
            return super().attach_page()
        self.chrome = subprocess.Popen(
            ["node", ROOT / "tools/replay-editor-menu-browser.mjs", self.url],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1,
        )
        assert json.loads(self.chrome.stdout.readline()) == {"result":True}

    def browser(self, cmd, value=None):
        self.chrome.stdin.write(json.dumps({"cmd":cmd, "value":value}) + "\n")
        result = json.loads(self.chrome.stdout.readline())
        assert "error" not in result, result
        return result["result"]

    def js(self, source):
        return self.browser("eval", source) if self.chrome else super().js(source)

    def input(self, *args):
        if not self.chrome:
            return super().input(*args)
        if args[0] == "mouse":
            cmd = args[1]
            value = [int(args[3]),int(args[5])] if cmd == "move" else int(args[3]) if cmd == "wheel" else None
            return self.browser(cmd, value)
        cmd = {"keypress":"key", "goto":"goto", "type":"type"}[args[0]]
        return self.browser(cmd, args[2])

    def resize(self, expected):
        if not self.chrome:
            return super().resize(expected)
        self.browser("resize", expected)
        until(self.ui, lambda u: u["bounds"] == expected, "Chrome viewport / DPR / dark mismatch")
        target = [expected["w"] * expected["dpr"], expected["h"] * expected["dpr"]]
        until(lambda: self.js("Array.from(document.querySelectorAll('canvas#op'),c=>[c.width,c.height])"),
              lambda r: r == [target], "CanvasKit backing size does not match viewport DPR")

    def shot(self, name, env):
        if not self.chrome:
            return super().shot(name, env)
        path = self.output / f"{name}.png"
        self.browser("shot", str(path))
        assert struct.unpack_from(">II", path.read_bytes(), 16) == (env["w"],env["h"])
        return path

    def close(self):
        if self.chrome:
            self.chrome.stdin.close()
            try:
                self.chrome.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.chrome.terminate()
                self.chrome.wait(timeout=5)
        super().close()

    def box(self, target, current=None):
        return (current or self.ui())["ids"][str(target)]["box"]

    def zoom_percent(self):
        return int(self.ui()["ids"][str(ZOOM_TRIGGER)]["name"].rstrip("%"))

    def settled_zoom(self, label):
        current = self.update(label, lambda u:
                              u["ids"].get(str(ZOOM_MENU), {}).get("box", [0,0,0])[2] == 188)
        x,y,w,h = self.box(ZOOM_MENU, current)
        sx,sy,sw,_ = self.box(STATUS, current)
        assert current["focusId"] == str(ZOOM_MENU) and current["ids"][str(ZOOM_MENU)]["role"] == "menu"
        near(x+w, sx+sw)
        near(y+h, sy-4)
        assert 0 <= x < x+w <= current["bounds"]["w"]
        assert 0 <= y < y+h <= current["bounds"]["h"]
        return [x,y,w,h]

    def record(self, name, ident, event, mode, action, size, captures=False):
        assert self.js(f"window.__editorMenusAudit.arm({ident},'{event}','{mode}',{json.dumps(captures)})")
        action()
        data = until(lambda: self.js("window.__editorMenusAudit.trace"),
                     lambda f: f and f["done"], f"{name} did not observe trusted input")
        (self.output / f"{name}.json").write_text(json.dumps(data, indent=2) + "\n")
        assert data["trusted"] and data["frames"]
        rects = [f for f in data["frames"] if f["menu"]]
        before, after = data["before"], data["frames"][-1]
        if mode.startswith("zoom"):
            rest = (after if mode == "zoom-open" else before)["menu"]
            assert rest, (name, before, after, rects)
            x,y,right,bottom = rest
            assert rects and right-x == 188 and bottom-y == 236
            for f in rects:
                fx,fy,fr,fb = f["menu"]
                scale = (fr-fx)/(right-x)
                near((fr+fx)/2, (right+x)/2)
                near((fb-fy)/(bottom-y), scale, .001)
                near(fb-bottom, 8*(1-(scale-.95)/.05) if mode == "zoom-open" else 0, .07)
            mid = [f for f in rects if 178.7 < f["menu"][2]-f["menu"][0] < 187.9]
            assert mid, f"No real intermediate frame in {name}"
            first_fit = next(f for f in data["frames"] if (
                f["menu"] == after["menu"] if mode == "zoom-open" else f["menu"] is None))
            # Browser dispatch/RAF adds scheduling overhead. The native tests
            # check model duration exactly rather than timing a slow browser.
            assert 110 <= first_fit["at"] <= 360, first_fit
            data["elapsedToRest"] = first_fit["at"]
        else:
            expected = before["menu"] if mode == "file-close" else after["menu"]
            assert expected and all(f["menu"] == expected for f in rects)
            assert all(f["waapi"] == 0 for f in data["frames"])
            if mode == "file-close":
                assert after["menu"] is None and after["focus"] == str(FILE_TRIGGER)
            else:
                assert after["focus"] == str(FILE_MENU)
        assert before["zoom"] == after["zoom"], name
        if captures:
            saved_phases = []
            for phase in ("start", "mid"):
                png = self.js(f"({{png:window.__editorMenusAudit.png('{phase}')}})")["png"]
                if png:
                    value = base64.b64decode(png.split(",", 1)[1])
                    assert struct.unpack_from(">II", value, 16) == (size["w"], size["h"])
                    (self.output / f"{name}-{phase}.png").write_bytes(value)
                    saved_phases.append(phase)
            assert "mid" in saved_phases, name
            if mode == "zoom-open":
                assert "start" in saved_phases, name
            data["captured"] = saved_phases
        (self.output / f"{name}.json").write_text(json.dumps(data, indent=2) + "\n")
        self.receipts[name] = {k:v for k,v in data.items() if k != "frames"}
        print(name, flush=True)

    def open_zoom(self, label):
        self.click_id(ZOOM_TRIGGER)
        return self.settled_zoom(label)

    def close_zoom(self, label):
        self.update(label, lambda u: str(ZOOM_MENU) not in u["ids"] and u["focusId"] == "BODY")

    def selection(self):
        self.key("Meta+f")
        self.focused("find-square", "Find layers")
        self.type_query("square-card")
        self.click_id(self.result("Rectangle"))
        self.expect_selection(["square-card"], "real-selection")
        self.body("back-to-editor")

    def keyboard_active(self, menu):
        return self.js(f"""(() => {{
          const root = document.querySelector('[data-op-a11y-id="{menu}"]');
          const id = document.getElementById(root?.getAttribute('aria-activedescendant'))?.dataset.opA11yId;
          return {{id:id || null}};
        }})()""")["id"]

    def expect_keyboard_active(self, menu, selection):
        until(lambda: self.keyboard_active(menu), lambda target: target == str(selection),
              f"Keyboard did not publish active menu choice {selection}")

    def file_close(self, tag):
        self.update(tag, lambda u: str(FILE_MENU) not in u["ids"] and u["focusId"] == str(FILE_TRIGGER))

    def open_local(self, path):
        if self.chrome:
            assert self.browser("pick", str(path))
            self.receipts["file-picker"] = "Chrome intercepted real File chooser and loaded disposable disk copy"
            return
        picker = until(lambda: self.js("({accept:window.__dashAudit.picker?.accept || ''})"),
                       lambda p: ".op" in p["accept"], "File Open did not show the native browser picker path")
        self.receipts["file-picker-accept"] = picker["accept"]
        assert self.js("""(() => {
          const transfer = new DataTransfer();
          transfer.items.add(new File([CONTENT], NAME, {type:'application/json'}));
          const picker = window.__dashAudit.picker;
          picker.files = transfer.files;
          picker.dispatchEvent(new Event('change', {bubbles:true}));
          return true;
        })()""".replace("CONTENT", json.dumps(path.read_text())).replace("NAME", json.dumps(path.name)))

    def save_reopened_as(self):
        if self.chrome:
            downloads = Path(tempfile.mkdtemp(prefix="save-as-", dir=self.output))
            self.browser("downloads", str(downloads))
        else:
            # The embedded replay observes the real Save As Blob without
            # saving to a user's configured Downloads directory.
            assert self.js("""(() => {
              const create = URL.createObjectURL;
              const click = HTMLAnchorElement.prototype.click;
              URL.createObjectURL = function(blob) {
                const url = create.call(this,blob);
                if (blob.type === 'application/json') {
                  window.__menuSaveAsUrl = url;
                  blob.text().then(text => window.__menuSaveAs = JSON.parse(text));
                }
                return url;
              };
              HTMLAnchorElement.prototype.click = function() {
                if (this.href === window.__menuSaveAsUrl) return;
                return click.call(this);
              };
              return true;
            })()""")
        self.open_file_menu()
        self.click_id(FILE_SAVE_AS)
        if self.chrome:
            def finished_download():
                # Chrome may reserve the final filename before committing
                # the bytes. A filename alone is not a persistence receipt.
                for candidate in downloads.glob("*.op"):
                    try:
                        return candidate, json.loads(candidate.read_text())
                    except (OSError, ValueError):
                        continue
                return None

            path, doc = until(finished_download, bool, "Save As did not produce a real browser download")
            self.receipts["saved-as-download"] = path.name
            return doc
        return until(lambda: self.js("({doc:window.__menuSaveAs || null})")["doc"],
                     bool, "Save As did not emit a document Blob")

    def art(self, name, size, require=True):
        shot = self.shot(name, size)
        x, y, w, h = map(int, self.box(4000))
        left, top, right, bottom = x+45, y+12, x+w-8, y+h-65
        data = preview_pixels(shot, (left, top, right, bottom))
        stride = 4 if shot.read_bytes()[25] == 6 else 3
        width = right-left
        points = [(left+i%width, top+i//width) for i, start in enumerate(range(0,len(data),stride))
                  if data[start:start+3] == b"\xcc\xcc\xcc"]
        if not points and not require:
            return None
        assert points, (shot, (left,top,right,bottom))
        return {"rect":[min(x for x,_ in points), min(y for _,y in points),
                        max(x for x,_ in points), max(y for _,y in points), len(points)],
                "zoom":self.zoom_percent()}

    def run(self):
        disk = self.output / "editor-menu-loop.op"
        shutil.copyfile(ROOT / "docs/testing/fixtures/editor-ux-pair.op", disk)
        self.launch("menus", disk)
        assert self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                       "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto", "--url", self.url)
        self.update("editor-ready", lambda u: u["ids"].get(str(FILE_TRIGGER), {}).get("name") == "File menu")
        self.resize(WIDE)
        probe = FILE_BRIDGE_PROBE
        if self.chrome:
            self.browser("intercept")
            start = probe.index("  const inputClick")
            probe = probe[:start] + "  return true;\n})()"
        assert self.js(PROBE) and self.js(probe)
        assert self.js("""(() => {
          window.__menuFileChanges = [];
          document.addEventListener('change', event => {
            if (event.target?.type === 'file') window.__menuFileChanges.push({
              trusted:event.isTrusted, accept:event.target.accept,
              files:[...event.target.files].map(file => ({name:file.name, size:file.size}))
            });
          },true);
          return true;
        })()""")

        until(lambda: self.art("00-fixture-ready", WIDE, require=False),
              lambda pixels: pixels and pixels["rect"][4] > 500,
              "The actual fixture was not painted before sending input")
        # Use an actual wheel movement to establish a non-100% camera.
        self.move(570, 370)
        self.input("mouse", "wheel", "--dy", "96")
        until(self.zoom_percent, lambda z: z != 100, "Wheel did not establish a different camera")
        # Removing hover leaves the fixture pixels free of selection wash.
        self.move(670, 730)
        original = self.art("01-wide-before", WIDE)
        assert original["rect"][4] > 500, original
        self.record("02-wide-zoom-open", ZOOM_MENU, "mousedown", "zoom-open",
                    lambda: self.click_id(ZOOM_TRIGGER), WIDE, True)
        assert self.settled_zoom("wide-steady-zoom") == [1102,749,188,236]
        item = self.js("({disabled:document.getElementById('op-editor-nav-43523').getAttribute('aria-disabled')})")
        assert item["disabled"] == "true"
        self.shot("03-wide-zoom-stable", WIDE)
        self.record("04-wide-zoom-escape", ZOOM_MENU, "keydown", "zoom-close",
                    lambda: self.key("Escape"), WIDE, True)
        self.close_zoom("zoom-focus-editor")
        closed = self.art("05-wide-zoom-closed", WIDE)
        assert closed == original, (original, closed)
        self.receipts["opening-closing-camera"] = original
        self.open_zoom("zoom-choose-100")
        self.click_id(ZOOM_100)
        self.close_zoom("zoom-after-100")
        camera_100 = self.art("05b-wide-100", WIDE)
        assert camera_100["zoom"] == 100 and camera_100["rect"] != original["rect"]
        self.receipts["camera-100-percent"] = camera_100
        self.open_zoom("zoom-choose-fit")
        for _ in range(3):
            self.key("ArrowDown")
        self.expect_keyboard_active(ZOOM_MENU, ZOOM_FIT)
        self.key("Enter")
        self.close_zoom("zoom-after-fit")
        fit = self.art("06-wide-fit", WIDE)
        assert fit["rect"] != self.receipts["camera-100-percent"]["rect"]
        self.receipts["camera-fit"] = fit

        self.record("07-wide-file-open", FILE_MENU, "mousedown", "file-open",
                    lambda: self.click_id(FILE_TRIGGER), WIDE)
        assert self.box(FILE_MENU) == [13,49,208,222]
        self.shot("08-wide-file-open", WIDE)
        self.record("09-wide-file-escape", FILE_MENU, "keydown", "file-close",
                    lambda: self.key("Escape"), WIDE)
        self.file_close("wide-file-focus-trigger")
        assert self.art("09b-wide-file-closed", WIDE) == fit

        self.selection()
        wide_with_inspector = self.open_zoom("wide-zoom-with-inspector")
        assert wide_with_inspector[0] < 1102-100 and str(INSPECTOR) in self.ui()["ids"]
        self.shot("10-wide-zoom-inspector", WIDE)
        self.key("Escape")
        self.close_zoom("wide-inspector-escape")
        self.open_file_menu()
        self.shot("10b-wide-file-inspector", WIDE)
        self.click_id(FILE_TRIGGER)
        self.file_close("wide-file-click-trigger-again")
        self.expect_selection(["square-card"], "wide-file-keeps-selection")
        self.resize(NARROW)
        self.move(195, 60)
        narrow_before = self.art("10c-narrow-before", NARROW)
        self.record("11-narrow-zoom-open", ZOOM_MENU, "mousedown", "zoom-open",
                    lambda: self.click_id(ZOOM_TRIGGER), NARROW, True)
        self.settled_zoom("narrow-zoom-inspector")
        self.shot("12-narrow-zoom-stable", NARROW)
        self.record("13-narrow-zoom-escape", ZOOM_MENU, "keydown", "zoom-close",
                    lambda: self.key("Escape"), NARROW, True)
        self.close_zoom("narrow-zoom-focus-editor")
        narrow_after = self.art("13b-narrow-closed", NARROW)
        assert narrow_before == narrow_after, (narrow_before, narrow_after)
        self.receipts["narrow-opening-closing-camera"] = narrow_before
        self.open_zoom("narrow-zoom-choose-fit")
        self.click_id(ZOOM_FIT)
        self.close_zoom("narrow-zoom-after-fit")
        narrow_fit = self.zoom_percent()
        self.open_zoom("narrow-zoom-choose-selection")
        for _ in range(4):
            self.key("ArrowDown")
        self.expect_keyboard_active(ZOOM_MENU, ZOOM_SELECTION)
        self.key("Enter")
        self.close_zoom("narrow-zoom-after-selection")
        self.expect_selection(["square-card"], "zoom-keeps-selection")
        assert self.zoom_percent() > narrow_fit
        self.receipts["camera-selection"] = self.art("14-narrow-selection-fit", NARROW)

        before = self.position("square-card")
        self.key("ArrowRight")
        until(lambda: self.position("square-card"), lambda x: x == before+1,
              "Zoom close failed to return editing shortcuts")
        assert next(n for n in all_nodes(json.loads(disk.read_text())) if n["id"] == "square-card")["x"] == before
        self.record("15-narrow-file-open", FILE_MENU, "mousedown", "file-open",
                    lambda: self.click_id(FILE_TRIGGER), NARROW)
        self.shot("16-narrow-file-open", NARROW)
        x,y,w,h = self.box(FILE_MENU)
        self.move(x+w/2,y+h/2)
        self.input("mouse", "wheel", "--dy", "400")
        self.update("narrow-file-scroll", lambda u: str(FILE_NEW) not in u["ids"])
        self.shot("17-narrow-file-scroll", NARROW)
        self.record("18-narrow-file-escape", FILE_MENU, "keydown", "file-close",
                    lambda: self.key("Escape"), NARROW)
        self.file_close("narrow-file-focus-trigger")
        self.key("Enter")  # Semantic button re-enters the shared File menu.
        self.update("keyboard-opens-file-trigger", lambda u: u["focusId"] == str(FILE_MENU))
        self.key("Home")
        for _ in range(4):
            self.key("ArrowDown")
        self.expect_keyboard_active(FILE_MENU, FILE_SAVE)
        self.key("Enter")
        saved_request = until(lambda: self.js("window.__dashAudit.requests"),
                              lambda rows: {"path":"/api/file/save", "status":200} in rows,
                              "Keyboard File Save did not get HTTP 200")
        saved = json.loads(disk.read_text())
        assert next(n for n in all_nodes(saved) if n["id"] == "square-card")["x"] == before+1
        assert saved["editorMeta"]["scenario"] == "slides" and len(saved["pages"]) == 2
        self.receipts["real-save-to-disk"] = {"requests":saved_request, "x":before+1}

        self.open_file_menu()
        self.click_id(FILE_NEW)
        new = until(self.document, lambda doc: all(n.get("id") not in {"board-1", "square-card"}
                    for n in all_nodes(doc)), "File New did not replace the saved scene")
        self.receipts["new"] = {"fixtureRemoved":True, "nodeCount":len(list(all_nodes(new)))}
        self.shot("19-file-new", NARROW)
        self.open_file_menu()
        self.click_id(FILE_OPEN)
        self.open_local(disk)
        self.receipts["file-change"] = until(lambda: self.js("window.__menuFileChanges"),
                                            bool, "No actual file input change")
        self.receipts["reopened-visible"] = until(
            lambda: self.art("20-file-reopened", NARROW, require=False), bool, "The saved sample never rendered")
        # Local Open is intentionally unbound from server Save. Verify the
        # reopened browser model through its real Save As payload, not a
        # possibly older daemon snapshot for another document.
        reopened = self.save_reopened_as()
        assert next(n for n in all_nodes(reopened) if n["id"] == "square-card")["x"] == before+1
        assert reopened["editorMeta"]["scenario"] == "slides" and len(reopened["pages"]) == 2
        self.receipts["reopened"] = {"x":before+1, "scenario":"slides", "pages":len(reopened["pages"])}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--headless", action="store_true", help="Use independent Chrome and real CDP input")
    replay = MenusReplay(parser.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
    print("Zoom motion, File focus and real file round trip passed", flush=True)
