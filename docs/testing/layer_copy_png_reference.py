#!/usr/bin/env python3
"""Measure public Pen on a fresh offline scratch page and virtual Chrome clipboard."""

import argparse
import json
from pathlib import Path
import subprocess
import time

from goodies_asset_center_replay import ROOT, until
from png_clipboard_probe import PROBE, own_png, write_report

ORIGIN = "https://app.pen.dev"


class Scratch:
    def __init__(self, out, dpr):
        self.out=out.resolve()
        self.out.mkdir(parents=True,exist_ok=True)
        self.browser=subprocess.Popen(["node", ROOT/"tools/replay-editor-menu-browser.mjs", ORIGIN+"/", "--pen-reference", str(dpr)],
                                      stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
        assert json.loads(self.browser.stdout.readline())=={"result":True}

    def call(self, cmd, value=None):
        self.browser.stdin.write(json.dumps({"cmd":cmd,"value":value})+"\n")
        self.browser.stdin.flush()
        reply=json.loads(self.browser.stdout.readline())
        assert "error" not in reply, reply
        return reply["result"]

    def js(self, source):
        return self.call("eval",source)

    def action(self, command, value=None):
        assert self.js("!navigator.onLine && location.href") == self.address, "Left the private offline sample"
        return self.call(command,value)

    def find(self, selector, name):
        return self.js(f"""(() => {{
          const target=[...document.querySelectorAll({json.dumps(selector)})].find(e => {{
            const {{left,top,right,bottom}}=e.getBoundingClientRect();
            return right>0 && left<innerWidth && top<innerHeight && bottom>0 &&
              [e.getAttribute('aria-label'),e.textContent.trim()].some(s=>s?.startsWith({json.dumps(name)}));
          }});
          if (!target) return null;
          const {{x,y,width,height}}=target.getBoundingClientRect();
          return [x+width/2,y+height/2];
        }})()""")

    def point(self, selector, name):
        return until(lambda:self.find(selector,name),bool,f"missing {name}",8)

    def click(self, point, button="left", modifiers=0):
        self.action("move",point)
        if button=="right":
            self.action("right")
        else:
            self.action("down",modifiers)
            self.action("up",modifiers)

    def draw(self, rectangle, start, end):
        if rectangle:
            self.click(self.point("button","Rectangle"))
        else:
            # The selected Rectangle and its disclosure are separate hit
            # regions on the toolbar. Open its chevron, not the tool itself.
            self.click([412,439])
            time.sleep(.25)
            self.snapshot("primitives")
            # Row center from the visible Primitives shelf, at 1298 × 1029.
            self.click([500,480])
            self.point("button","Ellipse")
        self.action("move",start)
        self.action("down")
        self.action("move",end)
        self.action("up")
        time.sleep(.16)

    def row(self, name):
        return self.point("[role=treeitem]",name)

    def selected(self):
        return self.js("[...document.querySelectorAll('[role=treeitem][aria-selected=true]')].map(e=>e.ariaLabel)")

    def open_menu(self):
        self.click(self.row("Ellipse"),"right")
        self.action("move",self.point("[role=menuitem]","Copy as"))
        self.point("[role=menuitem]","Copy as PNG")
        time.sleep(.18)
        return self.point("[role=menuitem]","Copy as PNG")

    def snapshot(self, tag):
        self.call("shot",str(self.out/f"{tag}.png"))

    def keycheck(self, tag, report):
        n=self.js("pngClipboardAudit.writes.length")
        before={"selected":self.selected(),"focus":self.js("document.activeElement.tagName"),
                "textInput":self.js("document.activeElement.isContentEditable"),
                "menus":self.js("document.querySelectorAll('[role=menu]').length"),
                "dialogs":self.js("document.querySelectorAll('[role=dialog]').length")}
        self.action("key","Meta+Shift+C")
        time.sleep(.50)
        receipts=self.js(f"pngClipboardAudit.writes.slice({n})")
        if receipts:
            got=own_png(self.js,self.out/f"{tag}-payload.png",n)
            report[tag]={**before,"effect":got}
        else:
            report[tag]={**before,"effect":None}
        report[tag]["after"] = self.selected()

    def run(self):
        self.address=until(lambda:self.js("location.origin==='https://app.pen.dev' && [...document.querySelectorAll('button')].some(e=>e.textContent.trim()==='Sign In') && location.href"),
                           bool,"anonymous public editor did not open",25)
        assert self.address.startswith(ORIGIN+"/?d=")
        until(lambda:self.js("document.readyState==='complete' && [...document.querySelectorAll('canvas')].some(c=>c.width>500 && c.height>300)"),
              bool,"canvas surface did not finish its first load",18)
        time.sleep(.8)
        self.call("offline")
        until(lambda:self.js("!navigator.onLine"),bool,"scratch page did not go offline",8)
        assert not self.js("document.querySelector('[role=treeitem]')")
        self.call("clipboard-read-permission")
        assert self.js(PROBE)
        if not self.find("button","Layers"):
            self.click(self.point("button","Sidebar"))
        self.click(self.point("button","Layers"))
        # An unrelated rectangle covers the target crop behind the ellipse.
        # The transparent ellipse corners necessarily prove it is excluded.
        self.draw(True,[522,228],[704,404])
        self.row("Rectangle")
        self.snapshot("rectangle")
        self.draw(False,[548,275],[644,339])
        self.row("Ellipse")
        self.snapshot("scratch-before-row")
        self.click(self.row("Ellipse"))
        assert self.selected()==["Ellipse"],self.selected()
        self.snapshot("scratch-selection")
        report={"environment":self.js("({viewport:[innerWidth,innerHeight],dpr:devicePixelRatio,off:!navigator.onLine,zoom:visualViewport.scale})")}
        target=self.open_menu()
        report["rows"]=self.js("[...document.querySelectorAll('[role=menuitem]')].filter(e=>e.textContent.trim().startsWith('Copy as')).map(e=>[e.textContent.trim(),e.getAttribute('aria-disabled'),e.getBoundingClientRect().toJSON()])")
        self.snapshot("menu-png")
        self.click(target)
        report["pointer"]=own_png(self.js,self.out/"pointer-payload.png",0)
        report["pointer"]["selected"]=self.selected()
        write_report(self.out,"reference.json",report)
        self.keycheck("canvas-shortcut",report)
        if self.js("document.querySelectorAll('[role=menu]').length"):
            self.action("key","Escape")
        self.open_menu()
        self.snapshot("shortcut-submenu")
        self.keycheck("submenu-shortcut",report)
        for _ in range(2):
            if self.js("document.querySelectorAll('[role=menu]').length"):
                self.action("key","Escape")
                time.sleep(.22)
        point=self.js("""(() => {const e=document.querySelector('[contenteditable=true]'); const r=e?.getBoundingClientRect();
          return r && [r.x+r.width/2,r.y+r.height/2]})()""")
        assert point
        self.click(point)
        report["textInputReal"]=self.js("document.activeElement.isContentEditable")
        assert report["textInputReal"]
        self.keycheck("composer-shortcut",report)
        self.click(self.row("Ellipse"))
        self.click(self.row("Rectangle"),modifiers=8)
        until(self.selected,lambda rows:len(rows)==2,"two layers were not selected",4)
        self.keycheck("multi-shortcut",report)
        self.click([970,794])
        until(self.selected,lambda rows:not rows,"sample did not clear selection",4)
        self.keycheck("no-selection-shortcut",report)
        self.click(self.row("Ellipse"))
        self.click(self.point("button","Dashboard"))
        until(lambda:self.js("!!document.querySelector('[role=dialog]')"),bool,"dashboard did not open",8)
        self.keycheck("dialog-shortcut",report)
        self.action("key","Escape")
        report["trustedInputs"]=self.js("pngClipboardAudit.input")
        write_report(self.out,"reference.json",report)

    def close(self):
        self.browser.stdin.close()
        self.browser.wait(timeout=10)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out",type=Path)
    cli.add_argument("--dpr",type=int,choices=[1,2],default=2)
    args=cli.parse_args()
    run=Scratch(args.out,args.dpr)
    try:
        run.run()
    finally:
        run.close()
