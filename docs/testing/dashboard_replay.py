#!/usr/bin/env python3
"""Replay W04/W05 in a real localhost CanvasKit editor with disposable files."""

import argparse
import json
from pathlib import Path
import shutil
import time

from goodies_asset_center_replay import ROOT, WIDE, Replay as Harness, preview_pixels, until


TRIGGER = 43100
DIALOG = 43101
CLOSE, NEW, OPEN, STUDIO, TEMPLATES = range(43110, 43115)
FIGMA, HTML, IMAGE, RECENTS, DRAFTS, SYSTEMS, GRID, LIST = range(43118, 43126)
FIRST_RECENT = 43150
NARROW = {"w": 520, "h": 530, "dpr": 2, "scale": 1, "dark": True}
PANEL = [99, 154.5, 1100, 720]


PROBE = """(() => {
  window.__dashAudit = { trace: null, requests: [], picker: null };
  const audit = window.__dashAudit;
  const read = () => {
    const dialog = document.querySelector('[data-op-a11y-id="43101"]');
    const focus = document.activeElement;
    return {bounds: dialog?.getAttribute('data-op-bounds')?.split(',').map(Number) || null,
            focus: focus?.getAttribute('data-op-a11y-id') || focus?.id || focus?.tagName,
            visible: document.visibilityState};
  };
  audit.arm = (eventType, mode) => {
    const trace = audit.trace = {type: eventType, before: read(), frames: [], done: false};
    const begin = event => {
      if (!event.isTrusted) return;
      window.removeEventListener(eventType, begin, true);
      const start = performance.now();
      let terminal = null;
      let last = JSON.stringify(trace.before.bounds);
      const sample = (source) => {
        const current = read();
        const elapsed = Math.round((performance.now() - start) * 10) / 10;
        const box = JSON.stringify(current.bounds);
        last = box;
        if ((mode === 'open' && box === '[99,154.5,1199,874.5]') ||
            (mode === 'close' && box === 'null') || mode === 'stable') terminal ??= elapsed;
        trace.frames.push({elapsed, source, ...current});
        return elapsed;
      };
      const observation = new MutationObserver(() => {
        if (JSON.stringify(read().bounds) !== last) sample('painted-bounds');
      });
      observation.observe(document.getElementById('op-a11y-mirror'),
        {subtree:true, childList:true, attributes:true, attributeFilter:['data-op-bounds']});
      const tick = () => {
        const elapsed = sample('rAF');
        if (elapsed < 8000 && (terminal === null || elapsed - terminal < 180)) {
          requestAnimationFrame(tick);
        } else {
          observation.disconnect();
          trace.done = true;
        }
      };
      requestAnimationFrame(tick);
    };
    window.addEventListener(eventType, begin, true);
    return true;
  };
  const xhrOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function(method, resource) {
    const u = new URL(resource, location.href);
    if (u.origin === location.origin &&
        ['/api/file/save','/api/file/open-recent'].includes(u.pathname)) {
      this.addEventListener('loadend', () => audit.requests.push(
        {path:u.pathname,status:this.status}), {once:true});
    }
    return xhrOpen.apply(this, arguments);
  };
  const inputClick = HTMLInputElement.prototype.click;
  HTMLInputElement.prototype.click = function() {
    // Test the real browser File/change handler without foregrounding a
    // macOS picker. No service or editor internals are called here.
    if (this.type === 'file') {
      audit.picker = this;
      return;
    }
    return inputClick.apply(this, arguments);
  };
  return true;
})()"""


def ids_in(doc):
    def walk(nodes):
        for n in nodes:
            yield n.get("id")
            yield from walk(n.get("children") or [])
    yield from walk(doc.get("children") or [])
    for page in doc.get("pages") or []:
        yield from walk(page.get("children") or [])


class DashboardReplay(Harness):
    def button(self, ident):
        return self.ui()["ids"][str(ident)]

    def settled(self, label, size):
        box = PANEL if size == WIDE else [16, 16, size["w"] - 32, size["h"] - 32]
        state = self.update(label, lambda u: u["ids"].get(str(DIALOG), {}).get("box") == box)
        assert state["ids"][str(DIALOG)]["modal"] == "true"
        assert state["hierarchy"] if size == WIDE else True
        return state

    def show(self, name, size=WIDE):
        self.click_id(TRIGGER)
        self.settled(name, size)
        self.shot(name, size)

    def absent(self, label):
        self.update(label, lambda u: str(DIALOG) not in u["ids"])

    def tab(self, ident, name, size=WIDE, screenshot=True):
        self.click_id(ident)
        self.settled(name, size)
        assert self.button(ident)["selected"] == "true"
        assert self.ui()["focusId"] == str(ident)
        if screenshot:
            self.shot(name, size)

    def trace(self, name, kind, action, mode):
        assert self.js(f"window.__dashAudit.arm({json.dumps(kind)}, {json.dumps(mode)})")
        action()
        trace = until(lambda: self.js("window.__dashAudit.trace"), lambda t: t and t["done"],
                      "No trusted requestAnimationFrame sample")
        (self.output / f"{name}.json").write_text(json.dumps(trace, indent=2) + "\n")
        frames = [f for f in trace["frames"] if f["bounds"] is not None]
        assert frames, name
        for frame in frames:
            a, b, c, d = frame["bounds"]
            assert abs((a+c)/2 - 649) < 0.02 and abs((b+d)/2 - 514.5) < 0.02, (name, frame)
        widths = [round(f["bounds"][2] - f["bounds"][0], 2) for f in frames]
        if mode == "stable":
            assert len(frames) == len(trace["frames"]) and all(width == 1100 for width in widths)
        else:
            assert any(1044.9 <= width < 1099.9 for width in widths), (name, widths)
            if mode == "open":
                assert widths[-1] == 1100 and widths[0] <= widths[-1]
            else:
                assert trace["frames"][-1]["bounds"] is None and widths[0] >= widths[-1]
        assert frames[-1]["visible"] == "visible"
        self.receipts[name] = {"frameCount": len(trace["frames"]), "visibleSamples": len(frames),
                               "panelWidths": sorted(set(widths)), "before": trace["before"],
                               "end": trace["frames"][-1]}

    def local_open_fixture(self, label, path):
        picker = until(lambda: self.js("({accept:window.__dashAudit.picker?.accept || ''})"),
                       lambda data: ".op" in data["accept"], "Local file picker was not opened")
        self.receipts[label] = picker
        source = path.read_text()
        assert self.js("""(() => {
          const file = new File([SOURCE], NAME, {type:'application/json'});
          const transfer = new DataTransfer();
          transfer.items.add(file);
          const picker = window.__dashAudit.picker;
          picker.files = transfer.files;
          picker.dispatchEvent(new Event('change', {bubbles:true}));
          return true;
        })()""".replace("SOURCE", json.dumps(source)).replace("NAME", json.dumps(path.name)))
        until(self.document, lambda doc: "opened-local-shape" in set(ids_in(doc)), "Local file was not installed")

    def register_fixture(self, path):
        # The daemon registers --file as a Recent, but a new loopback browser
        # origin has an empty local preference history of its own. Seed that
        # real entry in the disposable origin, then let the editor read it at
        # mount. The app (not the probe) performs the subsequent Open Recent.
        assert path.is_file() and self.url.startswith("http://127.0.0.1:")
        key = json.dumps("openpencil-rust-web-settings::anon")
        prefs = json.dumps({"version": 1, "locale": "en-US", "recent_files": [
            {"path": str(path), "modified_at": int(path.stat().st_mtime)}]})
        assert self.js(f"(localStorage.setItem({key}, {json.dumps(prefs)}), true)")
        self.input("goto", "--url", self.url)
        until(self.ui, lambda u: str(TRIGGER) in u["ids"], "Dashboard did not hydrate in the seeded origin", 28)
        self.resize(WIDE)
        self.receipts["recent-setup"] = {"origin": "disposable loopback", "file": path.name}

    def run(self):
        disk = self.output / "dashboard-original.op"
        fixture = ROOT / "docs/testing/fixtures/goodies-shader-shape.op"
        shutil.copyfile(fixture, disk)
        local_file = self.output / "dashboard-local-open.op"
        second = json.loads(fixture.read_text())
        second["children"][0].update({"id": "opened-local-shape", "name": "Opened from Dashboard", "width": 285})
        local_file.write_text(json.dumps(second))
        self.launch("dashboard", disk)
        self.register_fixture(disk)
        assert self.js(PROBE)
        self.click(*self.args.shape)
        self.key("ArrowRight")
        until(self.document, lambda doc: doc["children"][0]["x"] == 91, "Fixture nudge did not sync")
        self.move(640, 315)
        self.input("mouse", "wheel", "--dy", "-45")
        self.move(710, 760)
        selected_dirty = self.document()
        before = self.shot("01-editor-dirty-before", WIDE)
        self.trace("02-opening-motion", "mousedown", lambda: self.click_id(TRIGGER), "open")
        state = self.settled("dashboard-open", WIDE)
        assert state["focusId"] == str(TRIGGER)
        assert self.button(FIRST_RECENT)["name"] == disk.name
        self.shot("03-dashboard-recents", WIDE)
        self.trace("04-closing-motion", "keydown", lambda: self.key("Escape"), "close")
        self.update("direct-escape", lambda u: str(DIALOG) not in u["ids"] and u["focusId"] == str(TRIGGER))
        after = self.shot("05-editor-dirty-returned", WIDE)
        assert self.document() == selected_dirty
        roi = (318, 126, 895, 755)
        assert preview_pixels(before, roi) == preview_pixels(after, roi), "Canvas/selection pixels changed"
        self.receipts["return-evidence"] = {"shapeX": 91, "canvasCrop": roi, "equal": True}

        self.show("06-dashboard-again")
        self.trace("07-tab-no-motion", "mousedown", lambda: self.tab(DRAFTS, "07-drafts"), "stable")
        self.tab(SYSTEMS, "08-design-systems")
        self.tab(RECENTS, "09-recents")
        self.key("Tab")
        self.update("draft-tab-focus-not-selected", lambda u: u["focusId"] == str(DRAFTS) and
                    u["ids"][str(DRAFTS)]["selected"] == "false" and u["ids"][str(RECENTS)]["selected"] == "true")
        self.key("Enter")
        self.update("draft-activated", lambda u: u["ids"][str(DRAFTS)]["selected"] == "true" and
                    u["ids"][str(DIALOG)]["box"] == PANEL)
        self.key("Escape")
        self.absent("w05-escape")
        self.trace("09b-keyboard-opening-motion", "keydown", lambda: self.key("Enter"), "open")
        self.settled("hit-dashboard-by-key", WIDE)
        self.click_id(CLOSE)
        self.update("mouse-close-returns-to-trigger", lambda u: str(DIALOG) not in u["ids"] and
                    u["focusId"] == str(TRIGGER))

        self.resize(NARROW)
        self.show("10-narrow-dashboard", NARROW)
        self.move(283, 350)
        self.input("mouse", "wheel", "--dy", "405")
        self.update("narrow-scroll", lambda u: str(FIRST_RECENT) in u["ids"] and
                    u["ids"][str(FIRST_RECENT)]["box"][3] > 200)
        self.shot("11-narrow-recents-scroll", NARROW)
        self.click_id(LIST)
        self.update("narrow-list", lambda u: u["ids"][str(LIST)]["pressed"] == "true")
        self.shot("12-narrow-list", NARROW)
        self.click_id(GRID)
        self.key("Escape")
        self.absent("narrow-escape")
        self.resize(WIDE)

        self.show("13-dashboard-imports")
        self.click_id(FIGMA)
        self.absent("figma-modal-takes-focus")
        self.shot("14-existing-figma-import", WIDE)
        self.key("Escape")
        self.show("15-dashboard-html")
        self.click_id(HTML)
        self.absent("html-modal-takes-focus")
        self.shot("16-existing-html-import", WIDE)
        self.key("Escape")
        self.show("16b-dashboard-image")
        self.click_id(IMAGE)
        self.receipts["image-picker"] = until(lambda: self.js("({accept:window.__dashAudit.picker?.accept})"),
            lambda p: "image" in p.get("accept", "") or ".svg" in p.get("accept", ""), "Image/SVG picker did not open")
        assert self.document() == selected_dirty
        self.show("17-dashboard-templates")
        self.click_id(TEMPLATES)
        self.update("native-template-gallery", lambda u: "42101" in u["ids"] and str(DIALOG) not in u["ids"])
        self.shot("18-existing-templates", WIDE)
        self.key("Escape")

        # The source copy has unsaved work. Use the existing File-menu Save
        # before explicitly replacing it, then verify it via real Recents.
        self.click(*self.args.file_menu)
        self.click(*self.args.save)
        receipt = until(lambda: self.js("window.__dashAudit.requests"), lambda rs:
                          any(r == {"path": "/api/file/save", "status": 200} for r in rs), "Save fixture not acknowledged")
        assert json.loads(disk.read_text())["children"][0]["x"] == 91
        self.receipts["save-before-replace"] = receipt
        self.show("19-dashboard-new-file")
        self.key("Tab")
        self.update("close-key-focus", lambda u: u["focusId"] == str(CLOSE))
        self.key("Tab")
        self.update("new-file-key-focus", lambda u: u["focusId"] == str(NEW))
        self.key("Enter")
        until(self.document, lambda d: "goodies-shape" not in set(ids_in(d)), "New File did not replace the scene")
        self.shot("20-created-editor", WIDE)
        self.show("21-dashboard-recents-after-new")
        assert self.button(FIRST_RECENT)["name"] == disk.name
        self.click_id(FIRST_RECENT)
        until(self.document, lambda d: "goodies-shape" in set(ids_in(d)), "Recent did not open the registered document")
        self.receipts["open-recent"] = until(lambda: self.js("window.__dashAudit.requests"), lambda rs: any(
            r == {"path": "/api/file/open-recent", "status": 200} for r in rs), "Recent endpoint not acknowledged")
        self.shot("22-opened-registered-recent", WIDE)

        self.show("23-dashboard-open-local")
        self.click_id(OPEN)
        self.local_open_fixture("local-picker", local_file)
        self.shot("24-local-file-opened", WIDE)
        self.show("25-dashboard-studio")
        self.click_id(STUDIO)
        self.absent("left-dashboard-for-studio")
        time.sleep(0.3)
        self.shot("26-existing-studio", WIDE)
        assert "opened-local-shape" in set(ids_in(self.document()))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon", type=Path, required=True)
    cli.add_argument("--bundle", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.add_argument("--shape", type=float, nargs=2, default=[500, 305])
    cli.add_argument("--file-menu", type=float, nargs=2, default=[32, 26])
    cli.add_argument("--save", type=float, nargs=2, default=[80, 196])
    run = DashboardReplay(cli.parse_args())
    try:
        run.run()
    finally:
        run.close()
    print("Dashboard bounds, motions, focus, document preservation and local actions passed", flush=True)


if __name__ == "__main__":
    main()
