#!/usr/bin/env python3
"""Verify a real Layers JSON text clipboard on CanvasKit with an owned fixture."""

import argparse
import json
from pathlib import Path
import shutil

from editor_menus_replay import NARROW, WIDE, ZOOM_TRIGGER
from editor_navigation_replay import all_nodes
from goodies_asset_center_replay import ROOT, until
from layer_copy_as_replay import CHILD, DIALOG, FLIP, GOODIES, HTML, JSON, OPENER, PARENT, PNG, SVG, TAILWIND
from layer_copy_as_replay import CopyReplay, PROBE as MOTION_PROBE, box, center, is_blue, labeled
from layer_copy_html_probe import PROBE, own_text
from layer_copy_html_replay import painted_signature

FRAME, RECT = "Copy JSON frame", "Copy JSON rectangle"
LABELS = ("Copy as HTML + CSS","Copy as HTML + Tailwind","Copy as JSON","Copy as PNG","Copy as SVG")
DENIED = (
    "RUNTIME_BOUND_VALUE","RUNTIME_BOUND_EXPRESSION","R31_USER","R31_PASSWORD","R31_PATH",
    "R31_QUERY","DOC_HOST_ONLY","OTHER_LAYER","PAGE_ONLY","HIDDEN_ONLY",
)


def node_ids(node):
    return [node["id"],*[ident for child in node.get("children",[]) for ident in node_ids(child)]]


class JsonReplay(CopyReplay):
    def prepare(self):
        fixture=self.output/"json-scratch.op"
        shutil.copyfile(ROOT/"docs/testing/fixtures/layer-copy-json.op",fixture)
        self.launch("r31",fixture)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon','{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto","--url",self.url)
        until(self.ui,lambda u:labeled(u,"treeitem",FRAME),"active-page frame did not mount")
        self.browser("clipboard-read-permission")
        assert self.js(MOTION_PROBE) and self.js(PROBE)

    def selected(self,row):
        state=until(self.ui,lambda u:u["ids"].get(row,{}).get("selected")=="true",
                    "the chosen fixture row was not selected")
        assert [i for i,n in state["ids"].items() if n["role"]=="treeitem" and n["selected"]=="true"]==[row]
        return state

    def select(self,label):
        row=labeled(self.ui(),"treeitem",label)
        assert row,label
        self.click_id(row)
        self.selected(row)
        return row

    def steady(self):
        ui=until(self.ui,lambda u:box(u,CHILD) and box(u,CHILD)[3]==148,"five real rows")
        rows=[ui["ids"][str(i)] for i in (HTML,TAILWIND,JSON,PNG,SVG)]
        assert tuple(r["name"] for r in rows)==LABELS
        assert all(r["role"]=="menuitem" for r in rows)
        assert [row["box"][1]-rows[0]["box"][1] for row in rows]==[0,28,56,84,112]
        return ui

    def hover(self,row):
        root=self.root(row)
        self.move(*center(box(root,OPENER)))
        return self.steady()

    def navigate(self,row):
        self.root(row)
        self.key("ArrowDown")
        self.key("ArrowDown")
        self.focus(OPENER)
        self.key("ArrowRight")
        self.focus(HTML)
        self.key("ArrowDown")
        self.focus(TAILWIND)
        self.key("ArrowDown")
        self.focus(JSON)

    def receipt(self,tag,index,current_x,rectangle):
        receipt,content=own_text(self.js,self.output,tag,index)
        assert receipt["origin"]==self.url.rstrip("/") and receipt["actualMime"]==["text/plain"]
        raw=content["text/plain"]
        assert not any(value in raw for value in DENIED),raw
        value=json.loads(raw)
        assert isinstance(value,dict) and "version" not in value and "pages" not in value
        if rectangle:
            assert value["type"]=="rectangle" and node_ids(value)==["json-rect"]
            assert (value["x"],value["y"],value["width"],value["height"])==(38,52,180,106)
            assert value["cornerRadius"]==8 and value["fill"]==[{"type":"solid","color":"#F4A25D"}]
            assert "children" not in value
        else:
            assert value["type"]=="frame" and node_ids(value)==["json-frame","json-caption","json-rect"]
            assert (value["x"],value["y"],value["width"],value["height"])==(current_x,87,293,230)
            assert value["clipContent"] and "clip" not in value
            assert value["layout"]=="none" and value["fill"]==[{"type":"solid","color":"#FAFAFA"}]
            caption=value["children"][0]
            assert (caption["x"],caption["y"])==(56,74)
            assert caption["content"]==[{"text":"Selected JSON R31","fontWeight":700}]
            assert not ({"state","bindings","editorMeta"}&value.keys())
        # Preserve the actual UTF-8 clipboard bytes as readable JSON too.
        (self.output/f"{tag}.json").write_bytes(raw.encode("utf-8"))
        self.gone(PARENT)
        return {**receipt,"rootId":value["id"],"coordinates":[value["x"],value["y"]],"ids":node_ids(value)}

    def scenario(self,env):
        self.resize(env)
        w=env["w"]
        row=self.select(FRAME)
        eye=labeled(self.ui(),"button",FRAME+" · Toggle Visibility")
        assert eye
        original=self.document()
        raw_doc=json.dumps(original)
        assert all(value in raw_doc for value in DENIED),"source fixture lost a privacy sentinel"
        before_x=next(node["x"] for node in all_nodes(original) if node["id"]=="json-frame")
        self.key("ArrowRight")
        edited=until(self.document,lambda s:any(node["id"]=="json-frame" and node["x"]>before_x for node in all_nodes(s)),
                     "pre-copy nudge did not land")
        current_x=next(node["x"] for node in all_nodes(edited) if node["id"]=="json-frame")
        zoom=self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]
        before=self.shot(f"{w}-before",env)
        parent=self.root(row)
        opening=self.record("pointermove",lambda:self.move(*center(box(parent,OPENER))))
        panel=self.steady()
        px,_,pw,_=box(parent,PARENT)
        cx,_,cw,_=box(panel,CHILD)
        assert abs(cx-(px+pw+4))<.025 and abs(cw-160.445)<.025
        assert any(frame["child"] and frame["child"][2]<cw-.15 for frame in opening["frames"])
        self.move(*center(box(panel,JSON)))
        self.focus(JSON)
        hover=self.shot(f"{w}-json-hover",env)
        assert is_blue(hover,box(panel,JSON))
        escaped=self.record("keydown",lambda:self.key("Escape"))
        self.gone(CHILD)
        self.focus(OPENER)
        assert any(frame["child"] and frame["child"][2]<cw-.15 for frame in escaped["frames"])
        self.key("Escape")
        self.gone(PARENT)
        self.focus(eye)
        ledger=self.js("htmlClipboardAudit.writes.length")

        evidence={}
        for mode in ("pointer","enter","space","semantic"):
            rect=mode=="pointer"
            label=RECT if rect else FRAME
            active=self.select(label)
            eye_for_row=labeled(self.ui(),"button",label+" · Toggle Visibility")
            if rect:
                popup=self.hover(active)
                self.move(*center(box(popup,JSON)))
                self.focus(JSON)
                self.shot(f"{w}-rectangle-hover",env)
                self.click_id(JSON)
            elif mode=="semantic":
                self.root(active)
                self.click_id(OPENER)
                self.steady()
                self.js("(document.querySelector('[data-op-a11y-id=\"71274\"]').click(),true)")
            else:
                self.navigate(active)
                self.key("Enter" if mode=="enter" else " ")
            shape="rectangle" if rect else "frame"
            evidence[mode]=self.receipt(f"{w}-{shape}-{mode}",ledger+len(evidence),current_x,rect)
            self.focus(eye_for_row)
            self.selected(active)
            assert self.document()==edited
        assert len({r["payloads"]["text/plain"]["sha256"] for m,r in evidence.items() if m!="pointer"})==1
        after=self.shot(f"{w}-after",env)
        assert painted_signature(before,env)==painted_signature(after,env)
        assert self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]==zoom
        self.key("Meta+z")
        until(self.document,lambda doc:doc==original,"copy must not add an Undo entry")
        self.receipts[str(w)]={"viewport":env,"open":opening,"childEsc":escaped,"writes":evidence,
            "rects":{str(i):box(panel,i) for i in (PARENT,CHILD,HTML,TAILWIND,JSON,PNG,SVG)},"oneUndo":True,"zoom":zoom}

    def guards(self):
        self.resize(WIDE)
        row=self.select(FRAME)
        row_y=center(box(self.ui(),row))[1]
        before=self.js("htmlClipboardAudit.writes.length")
        self.key("Meta+Shift+C")
        self.selected(row)
        self.click_id(GOODIES)
        self.wait_id(DIALOG)
        self.right(199,row_y)
        assert not box(self.ui(),PARENT) and not box(self.ui(),CHILD)
        self.key("Escape")
        self.gone(DIALOG)
        row=self.select(FRAME)
        other=labeled(self.ui(),"treeitem","OTHER_LAYER")
        self.move(*center(box(self.ui(),other)))
        self.browser("down",8)
        self.browser("up",8)
        until(self.ui,lambda u:sum(n["role"]=="treeitem" and n["selected"]=="true" for n in u["ids"].values())>=2,
              "Shift did not establish a real range selection")
        multi=self.root(row)
        opener=labeled(multi,"menuitem","Copy as")
        assert opener
        disabled=self.js(f"document.querySelector('[data-op-a11y-id=\"{opener}\"]').getAttribute('aria-disabled')")
        assert disabled=="true"
        self.move(*center(box(multi,opener)))
        self.click_id(opener)
        assert not box(self.ui(),CHILD) and not box(self.ui(),JSON)
        self.key("Escape")
        self.gone(PARENT)
        assert self.js("htmlClipboardAudit.writes.length")==before
        self.click(905,720)
        self.resize(FLIP)
        selected=labeled(self.ui(),"treeitem",FRAME)
        panel=self.hover(selected)
        x,y,w,h=box(panel,CHILD)
        assert x>=8 and x+w+3.9<=box(panel,PARENT)[0]
        self.shot("520-json-flip",FLIP)
        self.key("Escape")
        self.gone(CHILD)
        self.key("Escape")
        self.gone(PARENT)
        self.receipts["guards"]={"clipboardWrites":0,"noGlobalChord":True,"goodiesBlocksCopy":True,
                                 "multiSelectionBlocksCopy":True,"flip":[x,y,w,h]}

    def run(self):
        self.prepare()
        for env in (WIDE,NARROW):
            self.scenario(env)
            print(f"PASS {env['w']}×{env['h']} DPR2 JSON, privacy, keys, camera, selection and Undo",flush=True)
        self.guards()
        self.receipts["trustedInput"]=self.js("htmlClipboardAudit.input")
        print("PASS modal/multi/hidden-menu guards, two Esc levels and 520 px left flip",flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.set_defaults(headless=True)
    replay=JsonReplay(cli.parse_args())
    try:
        replay.run()
    finally:
        replay.close()
