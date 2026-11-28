import assert from 'node:assert/strict';
import { join } from 'node:path';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { guardNetwork } from '../r118-model-picker/network.mjs';
import { withDaemon } from '../r60-slides-rail/harness.mjs';
import { browserRun, center, chooser, delta, digest, op, verifiedWasm } from './browser.mjs';

function ui() {
  const get = id => document.querySelector(`[data-op-a11y-id="${id}"]`);
  const box = e => {
    if(!e?.dataset.opBounds)return null;
    const [l,t,r,b]=e.dataset.opBounds.split(',').map(Number);
    return [l,t,r-l,b-t];
  };
  const label = e => e?.getAttribute('aria-label');
  const active = document.activeElement;
  return {active:{tag:active.tagName,label:label(active),role:active.getAttribute('role'),value:active.value},
    inspector:box(get(2000)),selection:label(get(2000)),sidebar:box(get(3010)),
    hasFileMenu:!!get(43540),canvas:box(get(4000)),zoom:label(get(43510)),
    hasGradientLayer:[...document.querySelectorAll('[role=treeitem]')].some(e=>label(e)==='gradient-target')};
}

// The app paints these controls on CanvasKit, not as DOM boxes. These
// CSS-pixel rects use the observed Inspector bounds, source hit layout, and
// the aligned pixels in the full-view shots. Probes verify the swatch/state hits.
function geometry([x,y,w,h], viewportWidth) {
  const headY = y+438, first = headY+96;
  const right = x+w;
  return {inspector:[x,y,w,h], headSwatch:[x+16,headY+2,22,22],
    typeTrigger:[x+44,headY,w-144,30], typeMenu:[x+44,headY+34,w-144,150],
    angle:[x+16,headY+36,w-32,30], stopsHeader:[x+16,headY+72,w-32,24],
    add:[right-38,headY+72,28,24],
    rows:[0,1].map(i=>({hex:[x+16,first+i*34,w-96,30],offset:[right-72,first+i*34,56,30],
      swatch:[x+22,first+5+i*34,16,16]})),
    thirdSwatchWhenAdded:[x+22,first+5+68,16,16], stopColorPicker:[viewportWidth-476,416,240,336]};
}

export async function openpencil(out, view, bundle, binary) {
  const wasmSha256 = await digest(join(bundle,'op_host_web_bg.wasm'));
  assert.equal(wasmSha256,verifiedWasm,'must reuse the verified R122 bundle');
  const serverSha256 = await digest(binary);
  const sourceSha256 = await digest(op);
  await withDaemon(bundle,false,(base,localFile)=>withChrome(async b=>{
    assert.equal(await digest(localFile),sourceSha256,'daemon owns only a temp copy');
    assert(!/:(431[0-5])$/.test(base),'dedicated ephemeral loopback port');
    await b.size(...view);
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    const width = view[0];
    const boot = (url,method,type) => url.origin===base && method==='GET' && (
      (url.pathname==='/' && type==='Document') || url.pathname==='/favicon.ico' ||
      ['/pkg/','/canvaskit/','/assets/'].some(p=>url.pathname.startsWith(p)));
    const gate = await guardNetwork(b,boot);
    const {step,receipt,mod,settled,pickPath,replace,undo,done} = await browserRun(b,out,'openpencil',view,gate,base+'/?locale=en-US&theme=dark');
    receipt.artifacts={wasmSha256,serverSha256};
    receipt.loopbackPort=Number(new URL(base).port);
    const read = () => b.js(`(${ui})()`);
    const at = (tag,opts) => step(tag,read,opts);
    const wait = (pred,label) => until(async()=>pred(await read()),label,15000);
    const click = box => b.click(center(box));
    const esc = () => b.key('Escape');
    const enter = () => b.key('Enter');
    const outside = [110,210];

    await wait(s=>s.canvas,'unbound Studio Home painted');
    receipt.fileChooser = await chooser(b,()=>b.click([width-292,28]),localFile); // Home header Open File
    await wait(s=>s.hasFileMenu&&s.hasGradientLayer,'file opened in the professional canvas');
    await click((await read()).sidebar); // Match the Pen lane's closed left panel.
    await wait(s=>s.canvas?.[0]===0,'sidebar closed');
    if ((await read()).zoom!=='100%') {
      await b.key('0','Digit0',mod);
      await wait(s=>s.zoom==='100%','100% zoom');
    }
    // With the narrow right rail open, its edge would cover the specimen's
    // right tip. Pan left using normal wheel input before selecting it.
    if(width<900) await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:260,y:200,deltaX:85,deltaY:0});
    await settled();
    await b.click(outside);
    await at('artwork',{locate:true});
    const select = async()=>{await pickPath(); await wait(s=>s.selection==='Path','gradient Path selected');};
    await select();
    const initialUI = await read();
    assert.equal(initialUI.inspector[2],221);
    const g = receipt.geometry = geometry(initialUI.inspector,width);
    const [headX,headY] = center(g.headSwatch);
    const color = [g.rows[0].hex[0]+67,center(g.rows[0].hex)[1]];
    const offset = center(g.rows[0].offset);
    const probes = [[headX-5,headY],[headX+5,headY],...g.rows.map(row=>center(row.swatch)),center(g.thirdSwatchWhenAdded)];
    const snapshot = name => at(name,{points:probes});
    const original = await snapshot('editor');
    assert.deepEqual(original.probes.slice(0,4),[[0,0,0],[255,255,255],[8,187,104],[217,43,252]]);
    const samePaint = stage => assert(delta(stage.paint,original.paint)<=1,'paint unchanged or restored');

    await click(g.headSwatch);
    const headClick = await snapshot('head-swatch-click');
    assert.deepEqual(headClick.probes,original.probes);
    samePaint(headClick);
    await click(g.typeTrigger);
    const menuProbe = [g.typeMenu[0]+8,g.typeMenu[1]+3];
    const menu = await at('type-menu',{points:[menuProbe]});
    await esc();
    const menuEsc = await at('type-menu-escape',{points:[menuProbe]});
    assert(menuEsc.inspector&&delta(menu.probes,menuEsc.probes)>2,'type menu opened, Escape dismissed only menu');

    await b.click(color);
    assert.equal((await at('color-focus')).active.tag,'INPUT');
    await b.key('Tab');
    assert.equal((await at('color-tab')).active.label,'Title bar');
    await replace(color,'#FFB020');
    samePaint(await snapshot('color-draft'));
    await enter();
    const recolored = await snapshot('color-applied');
    assert.deepEqual(recolored.probes[2],[255,176,32],'the actual inline swatch changed');
    assert(delta(recolored.paint,original.paint)>100,'the actual gradient changed');
    await undo();
    const colorRestored = await snapshot('color-undo');
    assert.deepEqual(colorRestored.probes,original.probes);
    samePaint(colorRestored);

    await replace(offset,'25');
    await settled();
    await enter();
    const repositioned = await snapshot('offset-applied');
    assert(delta(repositioned.paint,original.paint)>25,'position edit visibly changes interpolation');
    await undo();
    samePaint(await snapshot('offset-undo'));

    await click(g.add);
    const plus = await snapshot('plus-added');
    assert.deepEqual(plus.probes[4],[136,136,136]);
    samePaint(plus); // The new 100% stop shares the original endpoint.
    await undo();
    const plusRestored = await snapshot('plus-undo');
    assert.deepEqual(plusRestored.probes,original.probes);
    samePaint(plusRestored);

    await replace(color,'123ABC');
    await settled();
    await esc();
    const draftEscape = await snapshot('draft-escape');
    assert.equal(draftEscape.active.tag,'BODY');
    assert(draftEscape.inspector);
    assert.deepEqual(draftEscape.probes,original.probes);
    samePaint(draftEscape);

    const [px,py,pw,ph] = g.stopColorPicker;
    const popupProbe = [[px+6,py+14]];
    const showPicker = ()=>click(g.rows[0].swatch);
    await showPicker();
    const popup = await at('stop-color-picker',{paint:false,points:popupProbe});
    // Focus the hex-looking rectangle, then click away. This probe does not
    // type into the generic picker or change its HSV controls.
    await b.click([px+pw/2,py+ph-23]);
    const nonInput = await at('stop-color-hex-click',{paint:false,points:popupProbe});
    assert.equal(nonInput.active.tag,'BODY');
    assert.deepEqual(nonInput.probes,popup.probes);
    await b.click(outside);
    const dismissed = await at('stop-color-outside',{points:popupProbe});
    assert(!dismissed.inspector,'click outside picker also reaches canvas and deselects');
    assert(delta(dismissed.probes,popup.probes)>2,'picker closed on outside click');
    samePaint(dismissed);

    await select();
    await showPicker();
    await settled();
    await esc();
    const escape = await at('stop-color-escape',{paint:false,points:popupProbe});
    assert(!escape.inspector,'Escape deselects Path');
    assert.deepEqual(escape.probes,popup.probes,'the generic picker remains painted after Escape');
    await b.click(outside);
    samePaint(await at('restored'));
    assert.equal(await digest(localFile),sourceSha256,'no saves to even the disposable .op');
    await done();
  }),op);
  assert.equal(await digest(op),sourceSha256);
}
