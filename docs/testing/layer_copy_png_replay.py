#!/usr/bin/env python3
"""Replay real Copy as PNG via CanvasKit and a fresh loopback managed daemon."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import time
from urllib.request import urlopen

from editor_menus_replay import NARROW, WIDE, ZOOM_TRIGGER
from editor_navigation_replay import all_nodes
from goodies_asset_center_replay import ROOT, preview_pixels, until
from layer_copy_as_replay import CHILD, DIALOG, FLIP, GOODIES, HTML, JSON, OPENER, PARENT, PNG, SVG, TAILWIND
from layer_copy_as_replay import CopyReplay, box, center, labeled
from png_clipboard_probe import PROBE as CLIPBOARD_PROBE, own_png

TARGET, SIBLING = "png-ellipse", "png-sentinel"
IDS_BY_LABEL = {"Copy target":TARGET, "Sentinel":SIBLING}


def sentinel_signature(path, env):
    # Sample real canvas pixels, excluding editor chrome. The sentinel fill
    # is distinctive and covers the transparent ellipse's corners on screen.
    w,h = env["w"],env["h"]
    x0,y0,x1,y1 = (415, 65, w-224, h-46)
    raster = preview_pixels(path, (x0,y0,x1,y1))
    bpp = len(raster)//((x1-x0)*(y1-y0))
    assert bpp in [3,4]
    found = [i//bpp for i in range(0,len(raster),bpp)
             if raster[i:i+3]==b"\xe3\x34\x49"]
    gray = sum(raster[i:i+3]==b"\xcc\xcc\xcc" for i in range(0,len(raster),bpp))
    assert len(found)>120 and gray>500, "The ellipse must be painted over the sentinel"
    return {"count":len(found),"mask":hashlib.sha256(
        ",".join(map(str,found)).encode()).hexdigest(),"gray":gray}


class PngReplay(CopyReplay):
    def prepare(self):
        work=self.output/"fixture.op"
        shutil.copyfile(ROOT/"docs/testing/fixtures/layer-copy-png.op",work)
        self.launch("r22",work)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto","--url",self.url)
        until(self.ui,lambda u:labeled(u,"treeitem","Copy target"),"scratch Layers tree did not mount")
        self.browser("clipboard-read-permission")
        assert self.js(CLIPBOARD_PROBE)
        self.writes=0

    def selected(self):
        return sorted(IDS_BY_LABEL[row["name"]] for row in self.ui()["ids"].values()
                      if row["role"]=="treeitem" and row["selected"]=="true")

    def synced_selection(self):
        with urlopen(self.url+"api/mcp/selection",timeout=4) as rsp:
            return sorted(json.load(rsp)["selectedIds"])

    def render_fetches(self):
        return self.js("""performance.getEntriesByType('resource').filter(entry=>
          new URL(entry.name).pathname==='/api/export/raster').map(entry=>({
          origin:new URL(entry.name).origin, duration:entry.duration, request:entry.initiatorType
        }))""")

    def confirmed(self, name):
        index=self.writes
        until(lambda:self.js("pngClipboardAudit.writes.length"),lambda n:n==index+1,
              "The action did not produce a new browser clipboard write")
        out=self.output/f"{name}-payload.png"
        result=own_png(self.js,out,index)
        self.writes+=1
        assert result["origin"]==self.url.rstrip("/") and result["dimensions"]==[192,128],result
        assert result["corner"]==[0,0,0,0] and result["center"]==[204,204,204,255],result
        pixels=preview_pixels(out,(0,0,192,128))
        assert len(pixels)==192*128*4
        # No red pixels from the sibling may survive anywhere in the crop.
        assert all(r==g and g==b for r,g,b,a in zip(pixels[::4],pixels[1::4],
                                                    pixels[2::4],pixels[3::4]) if a)
        assert any(0 < a < 255 for a in pixels[3::4]), "No antialiased ellipse boundary"
        result["sha256"]=hashlib.sha256(out.read_bytes()).hexdigest()
        self.gone(PARENT)
        return result

    def submenu(self, row, pointer):
        root=self.root(row)
        if pointer:
            self.move(*center(box(root,OPENER)))
        else:
            self.key("ArrowDown")
            self.key("ArrowDown")
            self.focus(OPENER)
            self.key("ArrowRight")
        steady=until(self.ui,lambda u:box(u,CHILD) and
                     abs(box(u,CHILD)[3]-(64+28*sum(bool(box(u,id)) for id in (HTML,TAILWIND,JSON))))<.001,
                     "the PNG/SVG child did not settle")
        assert box(steady,PNG) and box(steady,SVG), steady["ids"].get(str(CHILD))
        assert steady["ids"][str(PNG)]["role"]=="menuitem"
        assert box(steady,PNG)[1]<box(steady,SVG)[1]
        return steady

    def focus_png_after_open(self):
        self.wait_id(PNG)
        self.key("End")
        self.key("ArrowUp")
        return self.focus(PNG)

    def unchanged(self, edited, label):
        doc, selection = self.document(), self.selected()
        if doc != edited or selection != [TARGET]:
            (self.output / f"{label}-unexpected.json").write_text(
                json.dumps({"expected":edited,"actual":doc,"selected":selection,
                            "ui":self.ui()},indent=2)+"\n")
        assert doc==edited, f"{label}: document changed"
        assert selection==[TARGET], (label, selection)

    def clear_copy_receipts(self):
        # A success card is painted over the camera sample on narrow windows.
        # Compare the full original region after it leaves, not a smaller mask.
        self.move(200,130)
        until(self.ui,lambda u:not labeled(u,"status","Copied as PNG"),
              "PNG copy feedback did not clear before the camera sample",8)

    def scenario(self, env):
        w=env["w"]
        self.resize(env)
        self.clear_copy_receipts()
        row=labeled(self.ui(),"treeitem","Copy target")
        eye=labeled(self.ui(),"button","Copy target · Toggle Visibility")
        assert row and eye
        self.click_id(row)
        until(self.selected,lambda ids:ids==[TARGET],"the canvas did not select the target")
        base=self.document()
        old_x=next(n["x"] for n in all_nodes(base) if n["id"]==TARGET)
        self.key("ArrowRight")
        edited=until(self.document,lambda d:any(n["id"]==TARGET and n["x"]>old_x for n in all_nodes(d)),
                     "one real pre-copy nudge must enter Undo")
        assert self.selected()==[TARGET]
        sync_before=self.synced_selection()
        baseline=self.shot(f"{w}-selected",env)
        zoom=self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]
        before=len(self.render_fetches())
        steady=self.submenu(row,True)
        assert steady["focusId"]==str(OPENER)
        assert abs(box(steady,CHILD)[0]-sum(box(steady,PARENT)[0:3:2])-4)<.025
        self.move(*center(box(steady,PNG)))
        self.focus(PNG)
        self.shot(f"{w}-png-hover",env)
        self.click_id(PNG)
        pointer=self.confirmed(f"{w}-pointer")
        self.focus(eye)
        self.unchanged(edited,f"{w}-pointer")
        self.shot(f"{w}-copy-feedback",env)
        self.clear_copy_receipts()
        result=self.shot(f"{w}-after-copy",env)
        signature=sentinel_signature(baseline,env)
        assert sentinel_signature(result,env)==signature, "Camera or painted content changed"

        self.submenu(row,False)
        self.focus_png_after_open()
        self.key("ArrowDown")
        self.focus(SVG)
        self.key("ArrowUp")
        self.focus(PNG)
        self.key("Escape")
        self.gone(CHILD)
        self.focus(OPENER)
        self.key("ArrowRight")
        self.focus_png_after_open()
        self.key("Enter")
        keyboard=self.confirmed(f"{w}-keyboard")
        self.focus(eye)
        self.unchanged(edited,f"{w}-keyboard")
        assert pointer["sha256"]==keyboard["sha256"]

        # A real pointer opens the child (and supplies browser activation).
        # Exercise the same mirrored semantic Click that accessibility uses.
        self.root(row)
        self.click_id(OPENER)
        self.wait_id(PNG)
        self.js("(document.querySelector('[data-op-a11y-id=\"71272\"]').click(),true)")
        semantic=self.confirmed(f"{w}-semantic")
        self.focus(eye)
        assert semantic["sha256"]==pointer["sha256"]
        requests=until(self.render_fetches,lambda rows:len(rows)==before+3,
                       "the three real local selected raster requests did not resolve")[before:]
        assert all(req["origin"]==self.url.rstrip("/") and req["request"]=="fetch" for req in requests)
        self.unchanged(edited,f"{w}-semantic")
        sync_after=self.synced_selection()
        assert self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]==zoom
        self.key("Meta+z")
        until(self.document,lambda doc:doc==base,"one Undo must remove precisely the prior nudge")
        self.receipts[str(w)]={"viewport":env,"child":box(steady,CHILD),"png":box(steady,PNG),
            "svg":box(steady,SVG),"focusAfterCopy":eye,"pointer":pointer,"keyboard":keyboard,
            "semantic":semantic,"focusAfterChildEsc":OPENER,"oneUndo":True,"selection":[TARGET],
            "camera":{"zoom":zoom,"canvas":signature},"requests":requests,
            "daemonSelectionBeforeAndAfter":[sync_before,sync_after]}

    def shortcut_guards(self):
        env=WIDE
        self.resize(env)
        row=labeled(self.ui(),"treeitem","Copy target")
        sibling=labeled(self.ui(),"treeitem","Sentinel")
        checks={}

        def no_new_copy(name, expected=None):
            before=self.js("pngClipboardAudit.writes.length")
            requests=len(self.render_fetches())
            selection=self.selected()
            if expected is not None:
                assert selection==expected,(name,selection,expected)
            self.key("Meta+Shift+C")
            time.sleep(.16)
            assert self.js("pngClipboardAudit.writes.length")==before and len(self.render_fetches())==requests
            assert self.selected()==selection
            checks[name]={"visibleIds":selection,"focus":self.ui()["focusId"],"newWrites":0}

        no_new_copy("hidden_menu",[TARGET])
        self.key("Meta+f")
        self.focused("text-input-focused","Find layers")
        self.type_query("Copy target")
        no_new_copy("real_text_input")
        assert self.field()["active"] and self.field()["value"]=="Copy target"
        self.key("Escape")
        self.body("find-escaped")
        self.click_id(row)
        self.move(*center(box(self.ui(),sibling)))
        self.browser("down",8)
        self.browser("up",8)
        until(self.selected,lambda ids:ids==sorted([TARGET,SIBLING]),"Shift selected range missing")
        no_new_copy("multi",sorted([TARGET,SIBLING]))
        self.click_id(row)
        until(self.selected,lambda ids:ids==[TARGET],"select single for modal")
        self.click_id(GOODIES)
        self.wait_id(DIALOG)
        no_new_copy("goodies_modal")
        assert box(self.ui(),DIALOG) and not box(self.ui(),CHILD)
        self.key("Escape")
        self.gone(DIALOG)
        assert self.selected()==[TARGET]
        self.click(705,195)
        until(self.selected,lambda ids:ids==[],"clearing selection")
        no_new_copy("no_selection",[])
        self.receipts["shortcutGuards"]=checks

    def run(self):
        self.prepare()
        for env in [WIDE,NARROW]:
            self.scenario(env)
            print(f"PASS {env['w']}×{env['h']} DPR2 selected PNG, focus, camera and Undo",flush=True)
        self.shortcut_guards()
        self.resize(FLIP)
        row=labeled(self.ui(),"treeitem","Copy target")
        data=self.submenu(row,True)
        root=box(data,PARENT)
        child=box(data,CHILD)
        assert child[0]>=8 and child[0]+child[2]<=root[0]-3.9
        self.shot("520-png-left-flip",FLIP)
        self.receipts["flip"]={"viewport":FLIP,"root":root,"child":child}
        self.key("Escape")
        self.gone(CHILD)
        self.key("Escape")
        self.gone(PARENT)
        self.receipts["trustedInput"]=self.js("pngClipboardAudit.input")
        print("PASS hidden-menu, text, multi, modal, no-selection guards and 520 px flip",flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.set_defaults(headless=True)
    replay=PngReplay(cli.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
