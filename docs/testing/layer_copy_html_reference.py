#!/usr/bin/env python3
"""Record HTML + CSS from a newly created, anonymous offline Pen scratch."""

import argparse
import json
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_png_reference import ORIGIN, Scratch
from layer_copy_html_probe import PROBE, own_text

ITEM = "Copy as HTML + CSS"
NARROW = {"w": 820, "h": 760, "dpr": 2}
TEXT = "HTML & CSS R28"


class Reference(Scratch):
    def prepare(self):
        self.address = until(
            lambda: self.js("""location.origin==='https://app.pen.dev'
              && [...document.querySelectorAll('button')].some(e=>e.textContent.trim()==='Sign In')
              && location.href"""),
            bool, "anonymous public editor did not open", 25,
        )
        assert self.address.startswith(ORIGIN + "/?d=")
        until(lambda: self.js("""document.readyState==='complete'
              && [...document.querySelectorAll('canvas')].some(c=>c.width>500 && c.height>300)"""),
              bool, "canvas not loaded", 18)
        time.sleep(.8)
        self.call("offline")
        until(lambda: self.js("!navigator.onLine"), bool, "not offline", 8)
        assert not self.js("document.querySelector('[role=treeitem]')")
        self.call("clipboard-read-permission")
        assert self.js(PROBE)
        if not self.find("button", "Layers"):
            self.click(self.point("button", "Sidebar"))
        self.click(self.point("button", "Layers"))
        assert not self.js("document.querySelector('[role=treeitem]')")

    def draw_rect(self, start, end):
        self.action("move", start)
        self.action("down")
        self.action("move", end)
        self.action("up")

    def rows(self):
        return self.js("[...document.querySelectorAll('[role=treeitem]')].map(e=>e.ariaLabel)")

    def focus(self):
        return self.js("""(() => { const e = document.activeElement;
            return {tag:e.tagName,label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
              text:e.matches('[role=menuitem]') ? e.textContent.trim() : '',
              menuCount:document.querySelectorAll('[role=menu]').length};
          })()""")

    def menu_items(self):
        return self.js("""[...document.querySelectorAll('[role=menu]')].map(m=>({
           bounds:m.getBoundingClientRect().toJSON(), state:m.dataset.state,
           animations:m.getAnimations().map(a=>a.effect.getTiming()),
           rows:[...m.querySelectorAll('[role=menuitem]')].map(e=>({
               text:e.textContent.trim(), disabled:e.ariaDisabled, rect:e.getBoundingClientRect().toJSON()
           }))
        }))""")

    def closed(self):
        return until(self.focus,lambda value:value["menuCount"]==0,"menu did not close")

    def open_for(self, name):
        self.click(self.row(name))
        until(self.selected,lambda labels:labels==[name],"did not select the real scratch node")
        self.click(self.row(name),"right")
        self.point("[role=menuitem]", "Copy as")

    def hover_html(self):
        self.action("move", self.point("[role=menuitem]", "Copy as"))
        self.point("[role=menuitem]", ITEM)
        time.sleep(.18)
        return self.point("[role=menuitem]", ITEM)

    def navigate_html(self):
        for _ in range(16):
            if self.focus()["text"] == "Copy as":
                break
            self.action("key","ArrowDown")
            time.sleep(.035)
        assert self.focus()["text"] == "Copy as",self.focus()
        self.action("key","ArrowRight")
        until(self.focus,lambda value:value["text"]==ITEM,"right did not enter HTML row")

    def capture(self, report, name, tag, mode):
        self.open_for(name)
        index=self.js("htmlClipboardAudit.writes.length")
        if mode=="pointer":
            self.action("move", self.hover_html())
            until(self.focus,lambda value:value["text"]==ITEM,"HTML hover not focused")
        else:
            self.navigate_html()
            time.sleep(.18)
        entry={"before":self.focus(),"menus":self.menu_items()}
        self.snapshot(tag+"-menu")
        if mode=="pointer":
            self.click(self.point("[role=menuitem]",ITEM))
        else:
            self.action("key","Enter" if mode=="enter" else " ")
        result, _ = own_text(self.js,self.out,tag,index)
        entry["receipt"]=result
        entry["after"]=self.closed()
        entry["selection"]=self.selected()
        assert entry["selection"]==[name],entry
        self.snapshot(tag+"-closed")
        report[tag]=entry
        self.save(report)

    def save(self, report):
        report["trustedInput"]=self.js("htmlClipboardAudit.input")
        (self.out/"reference.json").write_text(json.dumps(report,indent=2,ensure_ascii=False)+"\n")

    def run(self):
        self.prepare()
        report={"environment":self.js("({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,offline:!navigator.onLine})")}
        self.click(self.point("button","Frame"))
        self.draw_rect([510,192],[803,422])
        self.row("Frame 1")
        self.draw(True,[548,244],[728,350])
        self.row("Rectangle")
        self.click(self.point("button","Text"))
        self.click([566,266])
        self.action("type",TEXT)
        self.action("key","Escape")
        self.snapshot("scratch-frame")
        report["frameRows"]=self.rows()
        self.capture(report,"Frame 1","1298-frame-pointer","pointer")
        self.capture(report,"Frame 1","1298-frame-enter","enter")
        self.capture(report,"Rectangle","1298-rectangle-space","space")

        # Three vertices and an intentional click back on the first anchor
        # make a closed pen path outside the frame.
        self.click([1015,585])
        until(self.selected,lambda rows:not rows,"clear selection before creating a new vector")
        before=self.rows()
        self.click([412,462])
        for point in ([867,444],[966,507],[822,551],[867,444]):
            self.click(point)
            time.sleep(.08)
        self.action("key","Enter")
        self.click([412,375])
        self.snapshot("scratch-vector")
        vector=until(self.rows,lambda rows:len(rows)>len(before),"closed vector layer missing")
        new=[label for label in vector if label not in before]
        assert len(new)==1,(before,vector)
        report["vectorRow"]=new[0]
        self.capture(report,new[0],"1298-vector-pointer","pointer")
        self.action("resize",NARROW)
        until(lambda:self.js("innerWidth"),lambda w:w==820,"narrow resize")
        self.capture(report,"Frame 1","820-frame-enter","enter")
        self.open_for("Frame 1")
        self.navigate_html()
        index=self.js("htmlClipboardAudit.writes.length")
        self.action("key","Escape")
        middle=until(self.focus,lambda f:f["menuCount"]==1 and f["text"]=="Copy as","child Escape")
        self.action("key","Escape")
        report["escape"]={"middle":middle,"after":self.closed(),"selection":self.selected()}
        assert self.js("htmlClipboardAudit.writes.length")==index
        self.save(report)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=Path)
    run=Reference(parser.parse_args().out,2)
    try:
        run.run()
    finally:
        run.close()
