#!/usr/bin/env python3
"""Mounted CanvasKit Layers Copy/Paste and a fresh-process editable reopen."""

import argparse
from copy import deepcopy
import json
from pathlib import Path
import shutil
import xml.etree.ElementTree as ET

from editor_menus_replay import NARROW, WIDE, ZOOM_FIT, ZOOM_MENU, ZOOM_TRIGGER
from goodies_asset_center_replay import FILE_SAVE, FILE_TRIGGER, ROOT, until
from layer_copy_as_replay import CHILD, OPENER, PARENT, PROBE, SVG, CopyReplay, box, center, labeled
from layer_copy_html_probe import PROBE as TEXT_PROBE, own_text

COPY, PASTE = 71_258, 71_259
FIXTURE = ROOT/"docs/testing/fixtures/layer-stack-order.op"
IO = r"""(() => {
  const own=location.href;
  window.layerClipboardCalls=[];
  for (const method of ['read','readText','write','writeText']) {
    const call=Clipboard.prototype[method];
    Clipboard.prototype[method]=function(...args) {
      if (location.href!==own) throw Error('not the owned browser page');
      layerClipboardCalls.push({method,at:performance.now()});
      return call.apply(this,args);
    };
  }
  return true;
})()"""


def siblings(doc,page):
    roots=doc["pages"][page]["children"]
    return roots[0]["children"] if page else roots


class DocumentClipboardReplay(CopyReplay):
    def prepare(self,document,ready_labels=("Rectangle",)):
        self.file=self.output/"fixture.op"
        shutil.copyfile(document,self.file)
        self.launch("r45",self.file)
        self.js("(localStorage.setItem('openpencil-rust-web-settings::anon',"
                "'{\"version\":1,\"locale\":\"en-US\"}'),true)")
        self.input("goto","--url",self.url)
        until(self.ui,lambda u:any(labeled(u,"treeitem",name) for name in ready_labels),
              "fixture Layers did not mount")
        self.browser("clipboard-read-permission")
        assert self.js(IO) and self.js(PROBE) and self.js(TEXT_PROBE)

    def row(self,label):
        return until(lambda:labeled(self.ui(),"treeitem",label),bool,f"no {label} row")

    def selected(self):
        return self.js("""[...document.querySelectorAll('[role=treeitem][aria-selected=true]')]
                     .map(e=>e.dataset.opA11yId)""")

    def disabled(self,ident):
        return self.js(f"document.querySelector('[data-op-a11y-id=\"{ident}\"]').ariaDisabled==='true'")

    def select(self,row):
        self.click_id(row)
        until(self.selected,lambda ids:ids==[str(row)],"selection did not follow actual click")

    def close_parent(self,row):
        self.gone(CHILD)
        self.gone(PARENT)
        self.focus(row)

    def doc_is(self,doc,reason):
        return until(self.document,lambda d:d==doc,reason)

    def invokes(self, ident, mode, row):
        if mode=="keyboard":
            self.focus_parent_item(ident)
        if mode=="semantic":
            self.js(f"(document.querySelector('[data-op-a11y-id=\"{ident}\"]').click(),true)")
            self.close_parent(row)
            return {"mode":mode,"focus":row}
        trace=self.record("keydown" if mode=="keyboard" else "mousedown",
                          lambda:self.key("Enter") if mode=="keyboard" else self.click_id(ident))
        final=trace["frames"][-1]
        assert final["focus"]==row and final["parent"] is None and final["child"] is None,final
        self.close_parent(row)
        return trace

    def page(self,index):
        x,y,w,_=box(self.ui(),1000)
        self.click(x+w/2,y+52+32*index)
        if index==1:
            self.row("Outside reference")
        else:
            until(self.ui,lambda u:not labeled(u,"treeitem","Outside reference"),"root page did not open")

    def fit(self,row):
        self.select(row)
        self.click_id(ZOOM_TRIGGER)
        self.wait_id(ZOOM_FIT)
        self.click_id(ZOOM_FIT)
        self.gone(ZOOM_MENU)

    def assert_new(self,base,page,original,anchor):
        doc=until(self.document,lambda d:len(siblings(d,page))==len(siblings(base,page))+1,
                  "no exactly-one paste insertion in the expected sibling group")
        new_node=siblings(doc,page)[0]
        expected=deepcopy(base)
        # The existing allocator-aware cloner materializes an empty child
        # vector for rectangles, including for shortcut paste.
        expected_node={**original,"id":new_node["id"]}
        if original["type"]=="rectangle":
            expected_node["children"]=[]
        assert new_node["id"]!=original["id"]
        siblings(expected,page).insert(0,expected_node)
        assert doc==expected,(new_node,expected_node)
        selected=until(self.selected,lambda ids:len(ids)==1 and ids[0]!=anchor,
                       "the new clone must be selected independently of row focus")[0]
        self.focus(anchor)
        return doc,new_node["id"],selected

    def copy_as_receipt(self,row,doc,tag):
        self.root(row)
        self.focus_parent_item(OPENER)
        self.key("ArrowRight")
        self.focus_svg_after_open()
        index=self.js("htmlClipboardAudit.writes.length")
        self.key("Enter")
        receipt,loaded=own_text(self.js,self.output,tag,index)
        assert receipt["actualMime"]==["text/plain"]
        svg=ET.fromstring(loaded["text/plain"])
        assert svg.tag.endswith("}svg")
        self.close_parent(row)
        self.doc_is(doc,"Copy as must not alter the clipboard document or insert a node")
        return receipt

    def scenario(self,env,page):
        self.resize(env)
        if page:
            self.page(page)
        tag=f"{env['w']}-{'nested' if page else 'root'}"
        source,target=("Ellipse","Rectangle") if page else ("Rectangle","Ellipse")
        source_row,target_row=self.row(source),self.row(target)
        self.fit(target_row)
        initial=self.document()
        original=next(n for n in siblings(initial,page) if n["name"]==source)
        zoom=self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]
        checkpoint=self.js("layerClipboardCalls.length")
        copy_toast=lambda:self.js("[...document.querySelectorAll('[role=status]')].some(e=>e.ariaLabel?.startsWith('Copied as '))")
        until(copy_toast,lambda on:not on,"the preceding export notice has not retired",8)

        root=self.root(target_row)
        assert self.disabled(PASTE), "empty or off-page clipboard must not be offered"
        assert box(root,COPY)[1]+28==box(root,OPENER)[1] and box(root,OPENER)[1]+28==box(root,PASTE)[1]
        self.shot(tag+"-unavailable",env)
        self.click_id(PASTE)
        assert box(self.ui(),PARENT)
        self.key("Escape")
        self.close_parent(target_row)
        self.doc_is(initial,"disabled Paste edited the document")

        self.root(source_row)
        self.shot(tag+"-copy",env)
        copy=self.invokes(COPY,"keyboard" if page else "pointer",source_row)
        assert self.selected()==[source_row]
        self.doc_is(initial,"normal Copy touched the document")
        assert self.js("layerClipboardCalls.length")==checkpoint
        assert not copy_toast()

        self.root(target_row)
        assert not self.disabled(PASTE)
        self.shot(tag+"-paste",env)
        paste=self.invokes(PASTE,"pointer" if page else "keyboard",target_row)
        after,first,selected=self.assert_new(initial,page,original,target_row)
        self.shot(tag+"-pasted",env)
        assert self.js("layerClipboardCalls.length")==checkpoint, "ordinary paste used a host clipboard"
        self.key("Meta+z")
        self.doc_is(initial,"one Undo must return to the original document after Paste")
        until(self.selected,lambda ids:ids==[target_row],"Undo did not restore the paste target selection")
        self.key("Meta+Shift+z")
        self.doc_is(after,"Redo did not reuse the exact first clone")

        # A real Copy as writes SVG to the browser, but must not replace the
        # editable node clipboard. Pick the other shape for that export.
        clip=self.copy_as_receipt(target_row,after,tag+"-svg")
        io_after_svg=self.js("layerClipboardCalls.length")
        self.root(target_row)
        self.invokes(PASTE,"semantic",target_row)
        twice,second,_=self.assert_new(after,page,original,target_row)
        assert first!=second and self.js("layerClipboardCalls.length")==io_after_svg
        self.key("Meta+z")
        self.doc_is(after,"one Undo should remove only the repeated paste")
        self.key("Meta+Shift+z")
        self.doc_is(twice,"redo did not restore repeated paste")
        self.key("Meta+z")
        self.doc_is(after,"leave exactly one clone for the persistence check")
        assert self.ui()["ids"][str(ZOOM_TRIGGER)]["name"]==zoom
        self.receipts[tag]={"viewport":env,"copy":copy,"paste":paste,"newId":first,
            "cloneTreeRow":selected,"pasteTarget":target_row,"normalHostCalls":0,
            "copyAs":clip,"zoom":zoom,"undoRedo":True,"repeatId":second}
        print(tag,"actual clipboard menu, selection/focus, initial and repeat Undo/Redo",flush=True)

    def save(self):
        expect=self.document()
        self.click_id(FILE_TRIGGER)
        self.wait_id(FILE_SAVE)
        self.click_id(FILE_SAVE)
        request=until(lambda:self.js("""performance.getEntriesByType('resource')
            .filter(entry=>new URL(entry.name).pathname==='/api/file/save')
            .map(entry=>({path:new URL(entry.name).pathname,status:entry.responseStatus}))"""),
            bool,"no request from the actual File > Save button")
        def read():
            try:
                return json.loads(self.file.read_text())
            except (ValueError,OSError):
                return None
        persisted=until(read,lambda d:d and d.get("pages")==expect["pages"],
                        "browser save never reached the synthetic local file")
        self.receipts["fileSave"]={"actualRequests":request,"matchesDisk":True}
        return persisted["pages"]

    def check_reopened(self,original,ids):
        base=until(self.document,lambda d:d.get("pages")==original,"fresh process did not load both saved clones")
        self.resize(NARROW)
        checks={}
        for page,old in ids.items():
            self.page(page)
            self.select(old["cloneTreeRow"])
            self.root(old["cloneTreeRow"])
            assert self.disabled(PASTE),"the document clipboard must not survive a fresh process"
            self.key("Escape")
            self.close_parent(old["cloneTreeRow"])
            before=self.document()
            assert siblings(before,page)[0]["id"]==old["newId"]
            expected=deepcopy(before)
            expected_node=siblings(expected,page)[0]
            expected_node["x"]+=1
            self.key("ArrowRight")
            self.doc_is(expected,"the reopened clone is not editable as an actual node")
            self.shot(f"reopened-{'nested' if page else 'root'}-edit",NARROW)
            self.key("Meta+z")
            self.doc_is(before,"Undo should restore only the reopen nudge")
            checks[str(page)]={"id":old["newId"],"editable":True,"xBefore":expected_node["x"]-1,
                               "xAfter":expected_node["x"]}
        assert self.js("layerClipboardCalls.length")==0
        assert self.document()["pages"]==base["pages"]
        self.receipts["reopen"]={"activatedInFreshDaemonAndProfile":True,"checks":checks}
        print("Fresh daemon and profile reopened both clones and moved each with a real key",flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--daemon",type=Path,required=True)
    cli.add_argument("--bundle",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    cli.set_defaults(headless=True)
    args=cli.parse_args()
    first=DocumentClipboardReplay(args)
    try:
        first.prepare(FIXTURE)
        first.scenario(WIDE,0)
        first.scenario(NARROW,1)
        saved=first.save()
    finally:
        first.close()
    args.out/=Path("reopened")
    second=DocumentClipboardReplay(args)
    try:
        second.prepare(first.file)
        second.check_reopened(saved,{0:first.receipts["1298-root"],1:first.receipts["820-nested"]})
    finally:
        second.close()
