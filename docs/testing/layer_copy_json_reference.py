#!/usr/bin/env python3
"""Record real JSON clipboard payloads from a new anonymous offline Pen draft."""

import argparse
import json
from pathlib import Path
import time

from goodies_asset_center_replay import until
from layer_copy_html_probe import own_text
from layer_copy_html_reference import NARROW, Reference

ITEM = "Copy as JSON"
CAPTION = "Selected JSON R31"


class JsonReference(Reference):
    def open_json(self, mode):
        if mode == "pointer":
            self.action("move", self.point("[role=menuitem]", "Copy as"))
            self.point("[role=menuitem]", ITEM)
            time.sleep(.18)
            self.action("move", self.point("[role=menuitem]", ITEM))
        else:
            self.navigate_html()
            self.action("key", "ArrowDown")
            self.action("key", "ArrowDown")
        return until(self.focus, lambda f:f["text"]==ITEM, "JSON row was not focused")

    def inspector(self):
        return self.js("""[...document.querySelectorAll('input')].flatMap(e=>{
            const r=e.getBoundingClientRect(); if (r.x<innerWidth-230 || r.width<12) return [];
            return [{y:Math.round(r.y),label:e.getAttribute('aria-label'),placeholder:e.placeholder,
                title:e.title,value:e.value,near:e.parentElement?.textContent?.slice(0,55)}];
        })""")

    def capture_json(self, report, row, tag, mode):
        self.open_for(row)
        index=self.js("htmlClipboardAudit.writes.length")
        before=self.open_json(mode)
        entry={"before":before,"selection":self.selected(),"menus":self.menu_items(),
               "inspector":self.inspector()}
        self.snapshot(tag+"-menu")
        if mode=="pointer":
            self.click(self.point("[role=menuitem]",ITEM))
        else:
            self.action("key","Enter")
        receipt, content=own_text(self.js,self.out,tag,index)
        entry["receipt"]=receipt
        assert receipt["actualMime"]==["text/plain"],receipt
        entry["after"]=self.closed()
        assert self.selected()==[row]
        value=json.loads(content["text/plain"])
        (self.out/f"{tag}.json").write_text(json.dumps(value,ensure_ascii=False,indent=2)+"\n")
        entry["jsonKeys"]=list(value) if isinstance(value,dict) else None
        entry["jsonType"]=type(value).__name__
        report[tag]=entry
        self.save(report)

    def run(self):
        self.prepare()
        report={"viewport":self.js("({w:innerWidth,h:innerHeight,dpr:devicePixelRatio,offline:!navigator.onLine})")}
        self.click(self.point("button","Frame"))
        self.draw_rect([510,192],[803,422])
        self.row("Frame 1")
        self.draw(True,[548,244],[728,350])
        self.row("Rectangle")
        self.click(self.point("button","Text"))
        self.click([566,266])
        self.action("type",CAPTION)
        self.action("key","Escape")
        self.row(CAPTION)
        # A separate sibling outside the frame must not enter either payload.
        self.draw(False,[860,240],[954,325])
        self.row("Ellipse")
        self.snapshot("scratch")
        report["authoredRows"]=self.rows()
        report["canvasGestures"]={"frame":[510,192,803,422],"rectangle":[548,244,728,350],"text":[566,266]}
        self.capture_json(report,"Rectangle","1298-rectangle","pointer")
        self.capture_json(report,"Frame 1","1298-frame","keyboard")
        self.action("resize",NARROW)
        until(lambda:self.js("innerWidth"),lambda w:w==820,"narrow resize")
        self.capture_json(report,"Frame 1","820-frame","pointer")


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("out",type=Path)
    run=JsonReference(cli.parse_args().out,2)
    try:
        run.run()
    finally:
        run.close()
