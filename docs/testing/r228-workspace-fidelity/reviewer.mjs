// An actual published snapshot, not a browser-side editability toggle.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {withSnapshotDaemon} from '../../../tools/fixtures/snapshot-review/verify-thread-api.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {photo,recordChrome,view} from './raster.mjs';

const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const at=([x,y,w,h],u=.5,v=.5)=>[x+u*w,y+v*h];
const rounded=values=>values.map(v=>Math.round(v*100)/100);

async function reviewerPage(b,origin,token) {
  const guard=await guardNetwork(b,(url,method)=>url.origin===origin&&(
    method==='GET'&&['/api/auth/status','/favicon.ico'].includes(url.pathname)
    || /^(?:\/api)?\/review(?:\/|$)/.test(url.pathname)
  ));
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCookie',{url:origin,name:'op_hub_session',value:token,path:'/',sameSite:'Strict'});
  await b.cdp('Log.enable');
  const get=selector=>b.js(`(()=>{
    const e=document.querySelector(${JSON.stringify(selector)});
    if(!e||e.closest('[hidden]'))return null;
    const {x,y,width,height}=e.getBoundingClientRect();
    if(!width||!height)return null;
    return {box:[x,y,width,height],text:e.textContent};
  })()`);
  const find=selector=>until(()=>get(selector),selector,12000);
  const has=(selector,text)=>until(async()=>(await get(selector))?.text.includes(text),selector+' includes '+text);
  const click=async selector=>b.click(at((await find(selector)).box));
  const http=async(suffix,since,status)=>{
    const event=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'
      &&new URL(e.params.response.url).pathname.endsWith(suffix)),suffix+' actual response',15000);
    assert.equal(event.params.response.status,status);
  };
  return {get,find,has,click,http,navigate:url=>b.cdp('Page.navigate',{url}),guard};
}

async function zoom40(b,ui) {
  const layout=await ui.find('#preview');
  const natural=await b.js('document.querySelector("#preview").naturalWidth');
  const ratio=layout.box[2]/natural;
  const [x,y]=at(layout.box);
  await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,
    deltaY:view[2]*Math.log(ratio/.4)/.0018,modifiers:0});
  await ui.has('#zoom-value','40%');
  const raster=await ui.find('#preview');
  assert(Math.abs(raster.box[2]/natural-.4)<.001,'40% snapshot camera ratio');
  return raster.box;
}

export async function exerciseReviewer(lab,document) {
  return withSnapshotDaemon(lab.server,({origin,request,tokens})=>recordChrome(owner=>
    recordChrome(async viewer=>{
      const o=await reviewerPage(owner,origin,tokens.Owner);
      const v=await reviewerPage(viewer,origin,tokens.Viewer);
      await request('Owner','/api/mcp/document',{document,activePageIndex:0});
      const ownerDoc=async()=>(await request('Owner','/api/mcp/document')).text();
      const before=await ownerDoc();
      const proof=JSON.parse(before).document.pages[0].children;
      assert.deepEqual(proof,document.pages[0].children,'publish the same saved synthetic page');
      await o.navigate(origin+'/review');
      await o.click('#viewer');
      await owner.cdp('Input.insertText',{text:'Viewer'});
      const since=owner.events.length;
      await o.click('#publish-form button[type=submit]');
      await o.http('/api/review',since,201);
      await o.find('#published-link');
      const link=await owner.js('document.querySelector("#published-link").href');
      assert.equal(new URL(link).origin,origin);
      const api='/api'+new URL(link).pathname;
      const {owner:isOwner,canDownload,layers}=await (await request('Viewer',api)).json();
      assert.equal(isOwner,false);
      assert.equal(canDownload,false);
      assert(layers.some(n=>n.name==='Release register / Editable table'));
      await request('Viewer',api+'/download/1',undefined,403);
      const snapshotHash=async()=>sha(new Uint8Array(await (await request('Viewer',api+'/preview/1')).arrayBuffer()));
      const imageBefore=await snapshotHash();

      await v.navigate(link);
      await v.has('#role','Read-only');
      await v.has('.file-cap','Release desk');
      await until(()=>viewer.js('document.querySelector("#preview")?.naturalWidth>0'),'published raster image',14000);
      assert(!await v.get('#manage'));
      assert(!await v.get('#download'));
      assert(!await v.get('#publish-form'));
      const raster=await zoom40(viewer,v);
      const geometry=async selector=>rounded((await v.find(selector)).box);
      const layout={
        zoom:(await v.find('#zoom-value')).text,
        rasterPixels:await viewer.js(`(()=>{
          const image=document.querySelector('#preview');return [image.naturalWidth,image.naturalHeight];
        })()`),
        shownRaster:rounded(raster),
        header:await Promise.all(['.brand-cap','.file-cap','.action-cap'].map(geometry)),
        left:await geometry('.context-main'), leftHeading:(await v.find('#context h2')).text,
        accessFooter:await geometry('.context-account'),
        toolbar:await geometry('.tool-group'), more:await geometry('#more-button'),
        comments:await geometry('#comments-dock'), zoomControl:await geometry('#zoom-controls'),
        tools:await viewer.js(`[...document.querySelectorAll('.tool-group button')].map(e=>e.getAttribute('aria-label'))`),
      };
      assert.deepEqual(layout.toolbar,[394,461,36,164]);
      assert.deepEqual(layout.more,[394,633,36,36]);
      assert.deepEqual(layout.comments,[992,56,280,1066]);
      assert.equal(layout.leftHeading,'Snapshot');
      assert.equal(layout.tools.length,5);
      assert(!layout.tools.some(label=>/draw|rectangle|text/i.test(label)));
      const image=await photo(viewer,lab.out,'reviewer-40');
      layout.panelRgb=[...image.pixel(1016*view[2],973*view[2])];

      const mode=()=>viewer.js('document.querySelector("#viewport").dataset.tool');
      const initial=await mode();
      await viewer.key('r','KeyR');
      assert.equal(await mode(),initial,'shape shortcut cannot arm a reviewer');
      await viewer.key('c','KeyC');
      await until(async()=>(await mode())==='comment','real Comment tool');
      const point=at(raster,.39,.32);
      assert(point[0]>438&&point[0]<992&&point[1]>56&&point[1]<1074);
      await viewer.click(point);
      await v.find('#comment-form');
      const comment='Please double-check the blocked state.';
      await viewer.cdp('Input.insertText',{text:comment});
      const posting=viewer.events.length;
      await v.click('#comment-form button[type=submit]');
      await v.http('/comment',posting,201);
      await v.has('#comments',comment);
      const snapshot=await (await request('Viewer',api)).json();
      assert.equal(snapshot.comments.length,1);
      assert.equal(snapshot.comments[0].text,comment);
      assert(snapshot.comments[0].anchor);
      await photo(viewer,lab.out,'reviewer-feedback');
      assert.equal(await ownerDoc(),before);
      assert.equal(await snapshotHash(),imageBefore);
      for(const [b,ui] of [[owner,o],[viewer,v]]) {
        assert(ui.guard.result().delivered.every(([,url])=>url===origin));
        assert(!b.events.some(e=>e.method==='Log.entryAdded'&&e.params.entry.source==='security'));
      }
      return {layout,publishedSamePage:true,publishHttp:201,downloadHttp:403,
        drawingShortcutIgnored:true,commentHttp:201,unchangedEditableDocument:true,
        unchangedPublishedRasterSha256:imageBefore};
    })));
}
