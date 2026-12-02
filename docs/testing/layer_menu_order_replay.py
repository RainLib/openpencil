#!/usr/bin/env python3
"""Layers stacking, real Copy as focus and controls on mounted CanvasKit."""

import argparse
from copy import deepcopy
from pathlib import Path
import shutil
import xml.etree.ElementTree as ET

from editor_menus_replay import NARROW, WIDE, ZOOM_FIT, ZOOM_MENU, ZOOM_TRIGGER
from goodies_asset_center_replay import ROOT, preview_pixels, until
from layer_copy_as_replay import CHILD, OPENER, PARENT, PROBE, SVG, CopyReplay, box, center, labeled
from layer_copy_html_probe import PROBE as TEXT_PROBE, own_text

FRONT, BACK = "Bring to Front", "Send to Back"
MENU = ["Copy","Copy as","Paste","Paste to replace",FRONT,BACK,"Group Selection","Frame selection",
        "Add flex layout","Create Component","Flip horizontal","Flip vertical","Delete","Layer actions","Settings"]


def reordered(doc, page, front, nested=False):
    result=deepcopy(doc)
    roots=result["pages"][page]["children"]
    siblings=roots[0]["children"] if nested else roots
    index=next(i for i,n in enumerate(siblings) if n["name"]=="Rectangle")
    moved=siblings.pop(index)
    siblings.insert(0 if front else len(siblings),moved)
    return result


class StackReplay(CopyReplay):
    def prepare(self):
        work=self.output/"fixture.op"
        shutil.copyfile(ROOT/"docs/testing/fixtures/layer-stack-order.op",work)
        self.launch("r40",work)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto","--url",self.url)
        until(self.ui,lambda u:labeled(u,"treeitem","Rectangle"),"fixture did not reach Layers")
        self.browser("clipboard-read-permission")
        assert self.js(PROBE) and self.js(TEXT_PROBE)

    def row(self,name="Rectangle"):
        return until(lambda:labeled(self.ui(),"treeitem",name),bool,name+" missing")

    def select(self,row):
        self.click_id(row)
        until(self.ui,lambda u:u["ids"][row]["selected"]=="true","target was not selected")

    def returned(self, row):
        self.gone(PARENT)
        self.gone(CHILD)
        current=self.focus(row)
        assert current["ids"][row]["role"]=="treeitem" and current["ids"][row]["selected"]=="true"
        return current

    def doc(self, expected, why):
        return until(self.document,lambda d:d==expected,why)

    def menu_layout(self, root):
        disabled=set(self.js("""[...document.querySelectorAll('[role=menuitem][aria-disabled=true]')]
                             .map(e=>e.dataset.opA11yId)"""))
        layout=sorted((node["box"][1],node["name"],node["box"],ident in disabled)
                      for ident,node in root["ids"].items()
                      if node["role"]=="menuitem")
        assert [row[1] for row in layout]==MENU,layout
        items={name:bounds for _,name,bounds,_ in layout}
        bottom=lambda name:items[name][1]+items[name][3]
        assert items["Paste to replace"][1]-bottom("Paste")==0
        assert next(off for _,name,_,off in layout if name=="Paste to replace")
        assert items[FRONT][1]-bottom("Paste to replace")==9
        assert items[BACK][1]-bottom(FRONT)==0
        assert items["Group Selection"][1]-bottom(BACK)==9
        return layout

    def action(self,row,label,mode):
        root=self.root(row)
        target=labeled(root,"menuitem",label)
        assert target and root["ids"][target].get("disabled")!="true"
        if mode=="semantic":
            self.js(f"(document.querySelector('[data-op-a11y-id=\"{target}\"]').click(),true)")
            self.returned(row)
            return {"focus":row,"activation":"semantic"}
        if mode=="keyboard":
            visited=[]
            for _ in range(9):
                active=self.ui()["focusId"]
                visited.append(active)
                if active==target:
                    break
                self.key("ArrowDown")
                self.js("new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))")
            assert self.ui()["focusId"]==target,(label,target,visited)
        trace=self.record("keydown" if mode=="keyboard" else "mousedown",
                          lambda:self.key("Enter") if mode=="keyboard" else self.click_id(target))
        assert trace["frames"][-1]["focus"]==row,trace["frames"][-1]
        self.returned(row)
        return trace

    def copying(self,env,row,base):
        w=env["w"]
        result={}
        start_writes=self.js("htmlClipboardAudit.writes.length")
        for mode in ("pointer","keyboard"):
            root=self.root(row)
            if mode=="pointer":
                self.move(*center(box(root,OPENER)))
                steady=until(self.ui,lambda u:box(u,CHILD) and box(u,CHILD)[2]>160.44,
                             "pointer child did not settle")
                self.move(*center(box(steady,SVG)))
                self.focus(SVG)
            else:
                self.focus_parent_item(OPENER)
                self.key("ArrowRight")
                self.focus_svg_after_open()
            index=self.js("htmlClipboardAudit.writes.length")
            trace=self.record("keydown" if mode=="keyboard" else "mousedown",
                              lambda:self.key("Enter") if mode=="keyboard" else self.click_id(SVG))
            receipt,typed=own_text(self.js,self.output,f"{w}-{mode}",index)
            svg=ET.fromstring(typed["text/plain"])
            nodes={elem.get("id") for elem in svg.iter()}
            assert "stack-rect" in nodes and "stack-ellipse" not in nodes and "stack-frame" not in nodes
            assert trace["frames"][-1]["focus"]==row
            self.returned(row)
            self.shot(f"{w}-after-{mode}-copy",env)
            self.doc(base,"copy changed the document")
            result[mode]={"trace":trace,"receipt":receipt}
        assert self.js("htmlClipboardAudit.writes.length")==start_writes+2
        assert (result["pointer"]["receipt"]["payloads"]["text/plain"]["sha256"]==
                result["keyboard"]["receipt"]["payloads"]["text/plain"]["sha256"])
        return result

    def escape(self, env, row):
        self.root(row)
        direct=self.record("keydown",lambda:self.key("Escape"))
        self.returned(row)
        self.root(row)
        self.focus_parent_item(OPENER)
        self.key("ArrowRight")
        self.focus_svg_after_open()
        self.shot(f"{env['w']}-child-open",env)
        child=self.record("keydown",lambda:self.key("Escape"))
        self.gone(CHILD)
        self.focus(OPENER)
        self.shot(f"{env['w']}-after-child-esc",env)
        second=self.record("keydown",lambda:self.key("Escape"))
        self.returned(row)
        for trace, focus, parent in ((direct,row,False),(child,str(OPENER),True),(second,row,False)):
            final=trace["frames"][-1]
            assert (final["focus"],final["parent"] is not None,final["child"])==(focus,parent,None),final
        return {"direct":direct,"child":child,"second":second}

    def pixels(self,env,before,front,back):
        # The menu doesn't intersect this interior slice of the fitted canvas.
        x0,y0,x1,y1=(434,140,env["w"]-237,env["h"]-80)
        dat=[preview_pixels(p,(x0,y0,x1,y1)) for p in (before,front,back)]
        ps=[len(d)//((x1-x0)*(y1-y0)) for d in dat]
        orange=bytes((245,171,101))
        gray=bytes((204,204,204))
        def triplets(data,stride):
            return (data[i:i+3] for i in range(0,len(data),stride))
        changed=sum(a==b==orange and f==gray for a,f,b in zip(*map(triplets,dat,ps)))
        assert changed>100,changed
        return changed

    def width(self,env):
        self.resize(env)
        row=self.row()
        self.select(row)
        self.click_id(ZOOM_TRIGGER)
        self.wait_id(ZOOM_FIT)
        self.click_id(ZOOM_FIT)
        self.gone(ZOOM_MENU)
        base=self.document()
        front=reordered(base,0,True)
        zoom=self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]
        root=self.root(row)
        layout=self.menu_layout(root)
        before=self.shot(f"{env['w']}-parent",env)
        self.key("Escape")
        self.returned(row)
        focus=self.escape(env,row)
        traces={"front":self.action(row,FRONT,"pointer")}
        self.doc(front,"front does not use the full sibling cohort")
        front_image=self.shot(f"{env['w']}-front-after",env)
        traces["frontEdge"]=self.action(row,FRONT,"semantic")
        self.doc(front,"front edge changed the stack")
        self.key("Meta+z")
        self.doc(base,"one Undo must reverse the whole Front action and skip its edge no-op")
        self.key("Meta+Shift+z")
        self.doc(front,"one Redo must replay the whole Front action")

        traces["back"]=self.action(row,BACK,"keyboard")
        self.doc(base,"Back must keep all data and restore the original order")
        back_image=self.shot(f"{env['w']}-back-after",env)
        traces["backEdge"]=self.action(row,BACK,"pointer")
        self.doc(base,"Back edge must not change the document")
        self.key("Meta+z")
        self.doc(front,"one Undo must reverse Back and skip its edge no-op")
        self.key("Meta+Shift+z")
        self.doc(base,"one Redo must reapply Back")
        occlusion=self.pixels(env,before,front_image,back_image)
        copies=self.copying(env,row,base)

        self.root(row)
        self.key("Escape")
        self.returned(row)
        self.key("Enter")
        self.doc(base,"Enter on the layer row accidentally activated a child control")
        self.focus(row)
        eye=labeled(self.ui(),"button","Rectangle · Toggle Visibility")
        self.key("Tab")
        self.focus(eye)
        self.key("Enter")
        hidden=until(self.document,lambda d:d!=base,"focused visibility control did not write")
        assert hidden["pages"][0]["children"][-1].get("visible") is False
        self.key("Meta+z")
        self.doc(base,"one Undo must restore layer visibility")
        self.root(row)
        lock=labeled(self.open_layer_actions(),"menuitem","Toggle Lock")
        assert lock
        self.click_id(lock)
        self.gone(PARENT)
        locked=until(self.document,lambda d:d!=base,"the existing lock action did not land")
        assert locked["pages"][0]["children"][-1].get("locked") is True
        self.key("Meta+z")
        self.doc(base,"one Undo must restore the existing lock flag")
        assert self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]==zoom
        self.receipts[str(env["w"])]={"viewport":env,"row":row,"eye":eye,"layout":layout,
            "esc":focus,"copy":copies,"stack":traces,"zoom":zoom,"occlusionPixels":occlusion,
            "oneUndoAndRedo":True,"lockOperable":True}
        print(env["w"],"DPR2 stack order, actual XML bytes, focus, undo/redo and Tab→eye",flush=True)

    def nested(self):
        self.resize(WIDE)
        # Page rows are painted, not exposed as separate nodes by this host.
        # The second 32 px page row is centered at panel y + 84.
        x,y,w,_=box(self.ui(),1000)
        self.click(x+w/2,y+84)
        self.row("Outside reference")
        row=self.row()
        original=self.document()
        expected=reordered(original,1,True,True)
        front=self.action(row,FRONT,"semantic")
        self.doc(expected,"nested reorder changed the parent or another page")
        self.shot("nested-front-after",WIDE)
        back=self.action(row,BACK,"keyboard")
        self.doc(original,"nested Back must stay within the same parent")
        locked=self.root(self.row("Outside reference"))
        assert not labeled(locked,"menuitem",FRONT) and not labeled(locked,"menuitem",BACK)
        self.key("Escape")
        self.returned(self.row("Outside reference"))
        self.receipts["nested"]={"front":front,"back":back,"lockedNoStackCommands":True}
        print("1298 nested siblings, unchanged parent / other page, locked guard",flush=True)

    def run(self):
        self.prepare()
        for env in (WIDE,NARROW):
            self.width(env)
        self.nested()


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.set_defaults(headless=True)
    replay=StackReplay(cli.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
