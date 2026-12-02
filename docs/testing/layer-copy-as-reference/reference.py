#!/usr/bin/env python3
"""Operate only the caller's isolated, offline public Pen scratch document."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import time
from urllib.parse import urlsplit


def orca(*args):
    run = subprocess.run(["orca", *args, "--json"], check=False, capture_output=True, text=True, timeout=20)
    packet = json.loads(run.stdout)
    if run.returncode or not packet.get("ok"):
        raise RuntimeError(packet.get("error", {}).get("message", "orca call failed"))
    return packet["result"]


class Reference:
    def __init__(self, page, profile, out):
        self.page = page
        self.out = out
        self.out.mkdir(parents=True, exist_ok=True)
        tab = orca("tab", "show", "--page", page)["tab"]
        self.url = tab["url"]
        assert urlsplit(self.url).hostname == "app.pen.dev" and tab["profileId"] == profile
        assert orca("tab", "profile", "show", "--page", page)["profileId"] == profile
        assert self.js("!navigator.onLine")
        assert self.js("[...document.querySelectorAll('button')].some(b=>b.textContent.trim()==='Sign In')")

    def action(self, *args):
        return orca(*args, "--page", self.page, "--expect-url", self.url)

    def js(self, source):
        return json.loads(self.action("eval", "--expression", source)["result"])

    def snapshot(self):
        return orca("snapshot", "--page", self.page, "--interactive")

    def named(self, label, role):
        return [ref for ref, node in self.snapshot()["refs"].items() if (node["name"],node["role"]) == (label,role)]

    def click_named(self, label, role):
        [ref] = self.named(label,role)
        self.action("click", "--element", "@"+ref)

    def move(self, x, y):
        self.action("mouse", "move", "--x", str(round(x)), "--y", str(round(y)))

    def drag(self, x, y, to_x, to_y):
        self.move(x,y)
        self.action("mouse", "down", "--button", "left")
        self.move(to_x,to_y)
        self.action("mouse", "up", "--button", "left")

    def click(self, x, y, btn="left"):
        self.move(x,y)
        self.action("mouse", "down", "--button", btn)
        self.action("mouse", "up", "--button", btn)

    def key(self, name):
        self.action("keypress", "--key", name)

    def save(self, tag, value):
        (self.out/f"{tag}.json").write_text(json.dumps(value,ensure_ascii=False,indent=2)+"\n")

    def shot(self, tag):
        source = orca("screenshot", "--page", self.page)["path"]
        shutil.copyfile(source,self.out/f"{tag}.png")

    def row_menu(self):
        box = self.js("""(() => {
          const el=document.querySelector('[role=treeitem][aria-label=Rectangle]');
          if (!el) return null;
          const {x,y,width,height}=el.getBoundingClientRect();
          return [x+width/2,y+height/2];
        })()""")
        assert box, "Rectangle tree row missing"
        self.click(*box,btn="right")

    def setup(self):
        if self.js("document.querySelector('button[aria-label=Layers]').getBoundingClientRect().left < 0"):
            self.click_named("Sidebar","button")
            time.sleep(.25)  # Sidebar finishes moving the target into view.
        self.click_named("Layers","button")
        assert not self.named("Rectangle","treeitem") and not self.named("Frame 1","treeitem")
        self.click_named("Frame","button")
        self.drag(476,180,1116,600)
        self.click_named("Rectangle","button")
        self.drag(534,260,754,380)
        self.shot("scratch")
        print(self.snapshot()["snapshot"])
        self.click_named("Rectangle","treeitem")
        self.row_menu()
        self.shot("root")
        tree = self.snapshot()["snapshot"]
        self.save("root-tree",tree)
        print(tree)

    def trace(self, tag, event, action):
        self.js(f"r18Reference.arm({json.dumps(event)},650)")
        action()
        for _ in range(25):
            captured = self.js("r18Reference.trace.done ? r18Reference.trace : null")
            if captured:
                self.save(tag,captured)
                self.shot(tag)
                return captured["samples"][-1]
            time.sleep(.055)
        raise AssertionError(tag+" never received a trusted event")

    def measure(self, wide):
        env = self.js(Path(__file__).with_name("reference_probe.js").read_text())
        self.save("environment",env)
        assert env == {"width":1298 if wide else 820,"height":1029 if wide else 760,"dpr":2,
                       "zoom":1,"dark":True,"reduced":False,"visibility":"visible","offline":True}
        if not self.js("!!r18Reference.point('Copy as')"):
            self.row_menu()
        self.save("root",self.js("r18Reference.sample()"))
        self.shot("root")
        point=self.js("r18Reference.point('Copy as')")
        assert point
        self.trace("hover-open","pointermove",lambda:self.move(*point))
        self.trace("arrow-down","keydown",lambda:self.key("ArrowDown"))
        self.trace("arrow-left","keydown",lambda:self.key("ArrowLeft"))
        self.trace("arrow-right","keydown",lambda:self.key("ArrowRight"))
        self.trace("child-escape","keydown",lambda:self.key("Escape"))
        self.trace("parent-escape","keydown",lambda:self.key("Escape"))
        self.row_menu()
        point=self.js("r18Reference.point('Copy as')")
        self.trace("pointer-open","pointerdown",lambda:self.click(*point))
        other=self.js("r18Reference.point('Paste')")
        self.trace("sibling-leave","pointermove",lambda:self.move(*other))
        self.trace("hover-reopen","pointermove",lambda:self.move(*point))
        self.trace("outside","pointerdown",lambda:self.click(env["width"]-24,env["height"]-83))

    def keys(self):
        self.save("environment",self.js(Path(__file__).with_name("reference_probe.js").read_text()))
        if self.js("!!r18Reference.point('Copy as')"):
            self.click(1260,900)
        if not self.js("!!r18Reference.point('Copy as')"):
            self.row_menu()
        for step in range(5):
            if self.js("r18Reference.sample().focus?.text === 'Copy as'"):
                break
            self.trace(f"toward-opener-{step}","keydown",lambda:self.key("ArrowDown"))
        assert self.js("r18Reference.sample().focus?.text === 'Copy as'")
        opened=self.trace("child-open-key","keydown",lambda:self.key("ArrowRight"))
        assert len(opened["menus"])==2
        self.trace("child-next-key","keydown",lambda:self.key("ArrowDown"))
        self.trace("child-left-key","keydown",lambda:self.key("ArrowLeft"))
        self.trace("child-reopen-key","keydown",lambda:self.key("ArrowRight"))
        self.trace("child-escape-key","keydown",lambda:self.key("Escape"))
        self.trace("root-escape-key","keydown",lambda:self.key("Escape"))
        self.row_menu()
        self.move(*self.js("r18Reference.point('Copy as')"))
        time.sleep(.28)
        self.trace("move-into-child","pointermove",lambda:self.move(*self.js("r18Reference.point('Copy as SVG')")))
        self.trace("child-pointer-then-esc","keydown",lambda:self.key("Escape"))
        self.trace("parent-pointer-then-esc","keydown",lambda:self.key("Escape"))
        self.row_menu()
        self.trace("hover-only-open","pointermove",lambda:self.move(*self.js("r18Reference.point('Copy as')")))
        self.trace("hover-only-escape","keydown",lambda:self.key("Escape"))
        if self.js("!!r18Reference.point('Copy as')"):
            self.key("Escape")
        self.click(980,810)
        self.save("no-selection",self.js("r18Reference.sample()"))
        self.click(198,530,btn="right")
        self.trace("unselected-row-right","pointerdown",self.row_menu)
        if self.js("!!r18Reference.point('Copy as')"):
            self.trace("unselected-row-hover","pointermove",lambda:self.move(*self.js("r18Reference.point('Copy as')")))

    def steady(self):
        environment=self.js(Path(__file__).with_name("reference_probe.js").read_text())
        self.save("environment",environment)
        self.click(environment["width"] - 24, environment["height"] - 83)
        self.click_named("Rectangle","treeitem")
        self.row_menu()
        self.trace("hover-open","pointermove",lambda:self.move(*self.js("r18Reference.point('Copy as')")))
        time.sleep(.35)
        self.save("child-steady",self.js("r18Reference.sample()"))
        self.shot("child-steady")


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("page")
    parser.add_argument("profile")
    parser.add_argument("out",type=Path)
    parser.add_argument("--measure",choices=("wide","narrow"))
    parser.add_argument("--keys",action="store_true")
    parser.add_argument("--steady",action="store_true")
    opts=parser.parse_args()
    ref=Reference(opts.page,opts.profile,opts.out)
    if opts.steady:
        ref.steady()
    elif opts.keys:
        ref.keys()
    elif opts.measure:
        ref.measure(opts.measure=="wide")
    else:
        ref.setup()
