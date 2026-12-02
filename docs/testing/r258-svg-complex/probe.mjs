// Compare authoring features on a fresh Pen guest versus native SVG pixels.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork, publicPenBoot} from '../r118-model-picker/network.mjs';

const [mode, arg] = process.argv.slice(2);
assert(arg && ['pen', 'oracle'].includes(mode), 'node probe.mjs pen|oracle OUTPUT');
const output = resolve(arg);
const fixture = fileURLToPath(new URL('complex-paint.svg', import.meta.url));
const bytes = await readFile(fixture);
const hash = createHash('sha256').update(bytes).digest('hex');
const object = [320, 204], large = [1100, 760, 2];
const colors = {control: [7,147,127], finish: [111,51,188], smil: [20,135,227], css: [231,162,12]};
const samples = {radialCenter: [56,50], radialLeft: [20,50], radialTop: [56,20],
  radialFar: [91,50], focusNear: [130,46], focusCenter: [156,52],
  rotateA: [234,34], rotateB: [260,57], dash0: [21,112], dash1: [27,112], dash2: [36,112],
  dash3: [49,112], dashEdge: [14,112], cssPaint: [175,115], useShape: [245,108]};
await mkdir(output, {recursive:true});

const png = encoded => Buffer.from(encoded, 'base64');
const close = (actual, expected) => expected.every((v,i) => Math.abs(v-actual[i]) <= 2);
function bounds(render, color, area) {
  const [l,t,r,b] = area;
  let x0 = r, y0 = b, x1 = l, y1 = t;
  for (let y = t; y < b; y++) for (let x = l; x < r; x++) {
    if (!close(render.pixel(x,y), color)) continue;
    x0 = Math.min(x0,x); y0=Math.min(y0,y); x1=Math.max(x1,x+1); y1=Math.max(y1,y+1);
  }
  return x1 > x0 ? [x0,y0,x1,y1] : null;
}

function dashIntervals(render) {
  const result = [];
  let start;
  for (let x=24; x<=290; ++x) {
    const rgb = render.pixel(x,224);
    const ink = x<290 && [242,73,25].every((v,i)=>Math.abs(v-rgb[i])<=3);
    if (ink && start===undefined) start=x;
    if (!ink && start!==undefined) {
      result.push([start/2,x/2]);
      start=undefined;
    }
  }
  return result;
}

async function observe(b, origin, name) {
  const {data} = await b.cdp('Page.captureScreenshot', {format:'png',
    clip:{x:origin[0],y:origin[1],width:object[0],height:object[1],scale:1}});
  await writeFile(join(output, name+'.png'), png(data));
  const render = screenPng(data);
  assert.deepEqual([render.width,render.height], object.map(v=>v*2));
  const p = Object.fromEntries(Object.entries(samples).map(([id,[x,y]]) => [id,[...render.pixel(x*2,y*2)]]));
  const m = c => bounds(render,c,[0,282,620,364])?.map(v=>v/2) ?? null;
  return {pixels:p, smil:m(colors.smil), css:m(colors.css), dashAt112:dashIntervals(render)};
}

function toolbar(name, pattern) {
  const test = pattern ? new RegExp(name, 'i') : null;
  const hit = Array.from(document.querySelectorAll('button,[role^="menuitem"]')).find(e => {
    const r = e.getBoundingClientRect();
    const label = e.getAttribute('aria-label') || e.innerText.trim();
    return r.width && r.height && (test ? test.test(label) : label === name);
  });
  if (!hit) return null;
  const r = hit.getBoundingClientRect();
  return [r.x+r.width/2,r.y+r.height/2];
}

const report = {mode, hash, frames:[]};
try {
  await withChrome(async b => {
    if (mode === 'oracle') {
      await b.size(360,230,2);
      await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
      const html = '<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#fff}svg{display:block}</style>'+bytes;
      await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')});
      await until(() => b.js('!!document.getElementById("smil-clock")').catch(()=>false), 'standalone SVG');
      for (const ms of [0,750,1500]) {
        await b.js(`(()=>{ const svg=document.querySelector('svg'); svg.pauseAnimations(); svg.setCurrentTime(${ms/1000});
          const css=document.getElementById('css-clock').getAnimations()[0]; css.pause(); css.currentTime=${ms}; })()`);
        report.frames.push({ms,...await observe(b,[0,0],`oracle-${ms}`)});
      }
      const unshifted = html.replace(' stroke-dashoffset="3"', '');
      assert.notEqual(unshifted,html);
      await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(unshifted).toString('base64')});
      await until(()=>b.js('document.getElementById("inherited-dash")?.parentElement.getAttribute("stroke-dashoffset") === null'),
        'standalone SVG without the authored dash offset');
      report.withoutDashOffset = (await observe(b,[0,0],'oracle-without-dash-offset')).dashAt112;
      return;
    }

    await b.size(...large);
    const gate = await guardNetwork(b, (url,method,type)=>publicPenBoot(url,method,type) ||
      (url.origin==='https://app.pen.dev'&&method==='GET'&&/^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname)));
    let chooser;
    b.listen('Page.fileChooserOpened', event => { chooser=event; });
    await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    const nav = await b.cdp('Page.navigate',{url:'https://app.pen.dev/'});
    const guest = () => b.js(`location.origin === 'https://app.pen.dev' && /Sign In/.test(document.body?.innerText)
      && /untitled[.]pen/i.test(document.body?.innerText) && !!document.querySelector('canvas')`).catch(()=>false);
    try {
      assert(!nav.errorText, nav.errorText);
      await until(guest,'fresh guest Pen canvas',18000);
    } catch (error) {
      report.network = gate.result();
      report.boot = await b.js(`({origin:location.origin, path:location.pathname,
        title:document.title, text:document.body?.innerText?.slice(0,900), canvas:document.querySelectorAll('canvas').length})`).catch(()=>null);
      throw error;
    }
    assert.equal(await b.js(`document.querySelectorAll('[role=treeitem]').length`),0);
    const tap = async(name,regex=false) => {
      assert(await guest());
      const point = await until(() => b.js(`(${toolbar})(${JSON.stringify(name)},${regex})`),name);
      await b.click(point);
    };
    await tap('Primitives');
    await tap('^Import Image(?: or|\\/) SVG',true);
    await until(()=>chooser?.backendNodeId,'the guest file input');
    await b.cdp('DOM.setFileInputFiles',{backendNodeId:chooser.backendNodeId,files:[fixture]});
    await until(()=>b.js(`/complex-paint[.]svg/.test(document.body.innerText)`),'named editable SVG');
    // Deselect on the clear space above the imported SVG, then infer the
    // actual canvas origin rather than relying on an editor-state API.
    assert(await guest());
    await b.click([690,135]);
    await b.stable();
    const first = screenPng(await b.shot());
    const anchor = bounds(first, colors.control,[300,260,1750,1240]);
    const end = bounds(first, colors.finish,[450,400,1850,1360]);
    assert(anchor && end, 'two exact color anchors in the guest editor');
    const origin = [anchor[0]/2-2,anchor[1]/2-2];
    assert.deepEqual([end[0]/2-origin[0],end[1]/2-origin[1]], [308,192], 'the guest imported at 100%');
    report.origin = origin;
    await gate.freeze();
    for (let i=0;i<4;i++) {
      report.frames.push({index:i,...await observe(b,origin,`pen-${i}`)});
      if (i<3) await delay(371+i*201);
    }
    const mod = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
    await b.click([origin[0]+246,origin[1]+50],{modifiers:mod});
    const swatch = await until(() => b.js(`(()=>{
      const label=[...document.querySelectorAll('div,span')].find(e=>e.childElementCount===0
        && e.innerText.trim()==='Radial' && e.getBoundingClientRect().x>innerWidth-240);
      if (!label) return null;
      const r=label.getBoundingClientRect();
      return [r.x+r.width/2,r.y+r.height/2];
    })()`),'visible Radial fill swatch');
    await b.click(swatch);
    await b.stable();
    const shown = await b.js(`[...document.querySelectorAll('input')].map(e=>e.value.toLowerCase())`);
    const stops = ['fc5279','2536b1'];
    assert(stops.every(hex=>shown.some(value=>value===hex || value==='#'+hex)),
      'both gradient stop colors are editable');
    report.inspector = {type:'Radial', stops:stops.map(hex=>'#'+hex)};
    await writeFile(join(output,'pen-radial-inspector.png'),png(await b.shot()));
    report.network = gate.result();
    report.chooser = {realInput:true,mode:chooser.mode};
  });
} catch(error) {
  report.error = error.message;
  throw error;
} finally {
  await writeFile(join(output,mode+'.json'),JSON.stringify(report,null,2)+'\n');
}
