// Real SVG import and bound save, with independent Chromium SVG pixels.
import assert from 'node:assert/strict';
import { mkdir, readFile, realpath, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { guardNetwork, localBoot } from '../r118-model-picker/network.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';
import { digest, sha } from '../r124-gradient-inspector/browser.mjs';

const [output, pkg, server, mode = 'candidate', route = 'picker'] = process.argv.slice(2);
assert(output && pkg && server && ['candidate', 'predecessor'].includes(mode) && ['picker', 'drop'].includes(route),
  'Usage: node replay.mjs NEW_OUT PACKAGE WEB_SERVER [candidate|predecessor] [picker|drop]');
const out = resolve(output), bundle = await realpath(pkg), daemon = await realpath(server);
process.env.OPENPENCIL_REPLAY_DAEMON = daemon;
await mkdir(out);
const source = fileURLToPath(new URL('./linear-geometry.svg', import.meta.url));
const svg = await readFile(source), label = 'linear-geometry.svg';
const wasm = await digest(join(bundle, 'op_host_web_bg.wasm'));
const predecessor = 'a5185a62fd0edd23b231860baba6893286b1f65daaea48cf4d26ad46ed214e4c';
assert.equal(wasm === predecessor, mode === 'predecessor');
const size = [230, 138], dpr = 2;
const samples = {
  'outside-path': [[27, 27], [55, 41], [79, 24], [102, 43]],
  'diagonal-path': [[132, 23], [153, 47], [193, 26], [204, 47], [172, 32]],
  'transformed-path': [[68, 88], [95, 98], [135, 110], [151, 120], [112, 120]],
};
const stops = [[0, '#08bb68'], [0.27, '#f39027'], [0.78, '#2255dd'], [1, '#d92bfc']];
const starter = join(out, 'starter.op');
await writeFile(starter, JSON.stringify({ version: '1.0.0', pages: [{ id: 'r139-page', name: 'Reference', children: [
  { type: 'rectangle', id: 'r139-starter', name: 'R139 Starter', x: 0, y: 0, width: 10, height: 10, visible: false },
] }] }));
const receipt = { mode, route, fixtureSha256: sha(svg), artifacts: { wasm, daemon: await digest(daemon) }, samples, lanes: {} };

function triplets(image, origin = [0, 0]) {
  return Object.fromEntries(Object.entries(samples).map(([name, points]) => [name,
    points.map(([x, y]) => [...image.pixel(origin[0] + x*dpr, origin[1] + y*dpr)]),
  ]));
}

await withChrome(async b => {
  await b.size(280, 190, dpr);
  await b.cdp('Network.setBlockedURLs', { urls: ['http://*/*','https://*/*','ws://*/*','wss://*/*'] });
  const html = `<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#1e1e1e}svg{display:block}</style>${svg}`;
  assert(!(await b.cdp('Page.navigate', {url: `data:text/html;base64,${Buffer.from(html).toString('base64')}`})).errorText);
  await until(() => b.js('!!document.getElementById("transformed-path")').catch(() => false), 'Chromium loaded actual SVG');
  await b.stable();
  const {data} = await b.cdp('Page.captureScreenshot', {format:'png', clip: {x:0,y:0,width:size[0],height:size[1],scale:1}});
  const image = screenPng(data);
  assert.deepEqual([image.width, image.height], size.map(v => v*dpr));
  receipt.oracle = triplets(image);
  assert(Object.values(receipt.oracle).every(rgb => new Set(rgb.map(v => v.join())).size >= 3));
  await writeFile(join(out, 'chromium-svg.png'), Buffer.from(data, 'base64'));
});

const model = async base => (await get(base, '/api/mcp/document')).document;
const artwork = d => (d.pages?.[0]?.children ?? d.children).find(n => n.name === label);
const delta = (a, b) => Math.max(...a.flatMap((p, i) => p.map((v, j) => Math.abs(v-b[i][j]))));
const a11y = b => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
    id:e.dataset.opA11yId, name:e.getAttribute('aria-label'), role:e.getAttribute('role'),
    bounds:e.dataset.opBounds?.split(',').map(Number)
  }))`);
const control = (b, key, role) => until(async () => (await a11y(b)).find(e =>
  (e.id === String(key) || e.name === key) && (!role || e.role === role) && e.bounds?.length === 4), String(key), 14000);
async function click(b, key, role) {
  const {bounds:[l,t,r,h]} = await control(b, key, role);
  await b.click([(l+r)/2,(t+h)/2]);
}

function canonical(frame) {
  assert.equal(frame.type, 'frame');
  assert.deepEqual([frame.width, frame.height], size);
  assert.equal(frame.children.length, 5);
  assert(frame.children.every(n => n.type === 'path'));
  return Object.fromEntries(Object.keys(samples).map(name => {
    const node = frame.children.find(n => n.name === name);
    assert(node && node.fill.length === 1);
    const [fill] = node.fill;
    assert.equal(fill.type, 'linear_gradient');
    assert.equal(Boolean(fill.boxGeometry), mode === 'candidate');
    if (mode === 'candidate') {
      assert(Object.values(fill.boxGeometry).flat().every(Number.isFinite));
      assert(fill.boxGeometry.length > 0);
      assert.deepEqual(fill.stops.map(s => [s.offset, s.color]), stops);
      if (name === 'outside-path') assert(Math.abs(fill.boxGeometry.center[0] - 0.25) < 1e-12);
      if (name === 'diagonal-path') assert(Math.abs(fill.angle - 45) < 1e-12);
    }
    return [name, { id: node.id, bounds: [node.x, node.y, node.width, node.height], fill }];
  }));
}

async function boot(b, base, view) {
  await b.size(...view, dpr);
  const local = localBoot(base);
  const network = await guardNetwork(b, (u,m) => local(u,m) ||
    u.origin === base && m === 'POST' && ['/api/mcp/document','/api/file/save'].includes(u.pathname));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.r139File=[];
    for(const type of ['input','change']) addEventListener(type,e=>{
      if(e.isTrusted&&e.target?.files?.length) r139File.push([type,...[...e.target.files].map(f=>[f.name,f.type,f.size])]);
    },true);
    addEventListener('drop',e=>{
      if(e.isTrusted&&e.dataTransfer?.files?.length) r139File.push(['drop',...[...e.dataTransfer.files].map(f=>[f.name,f.type,f.size])]);
    },true);`});
  assert(!(await b.cdp('Page.navigate', {url:base+'/?locale=en-US&theme=dark'})).errorText);
  const response = await fetch(base+'/pkg/op_host_web_bg.wasm', { cache:'no-store', redirect:'error' });
  assert(response.ok && sha(Buffer.from(await response.arrayBuffer())) === wasm);
  await control(b, 'R139 Starter', 'treeitem');
  if ((await control(b, 4000)).bounds[0] > 0) await click(b, 3010);
  await until(async () => (await control(b, 4000)).bounds[0] === 0, 'sidebar closed');
  if ((await control(b, 43510)).name !== '100%') {
    await b.key('0','Digit0',(await b.js('navigator.platform.includes("Mac")')) ? 4 : 2);
    await until(async () => (await control(b, 43510)).name === '100%','actual 100% zoom');
  }
  return network;
}

async function measure(b, folder, stage) {
  await b.move([4, 92]);
  await delay(260);
  await b.stable();
  const data = await b.shot(), image = screenPng(data);
  await writeFile(join(folder, stage + '.png'), Buffer.from(data, 'base64'));
  const bounds = [image.width, image.height, 0, 0];
  for (let y=18; y<image.height-12; y++) for (let x=16; x<image.width-12; x++) {
    const [r,g,b] = image.pixel(x, y);
    if (r === 21 && g === 159 && b === 136) {
      bounds[0] = Math.min(bounds[0],x); bounds[1] = Math.min(bounds[1],y);
      bounds[2] = Math.max(bounds[2],x+1); bounds[3] = Math.max(bounds[3],y+1);
    }
  }
  const origins = bounds.slice(0,2);
  assert(bounds.slice(2).every((v,i) => Math.abs(v-origins[i]-size[i]*dpr) <= 1),
    `two exact fixture markers must be visible at 100%, got ${bounds}`);
  const pixels = triplets(image, origins);
  const error = Object.fromEntries(Object.entries(pixels).map(([name, value])=>[name, delta(value, receipt.oracle[name])]));
  if (mode === 'candidate') assert(Math.max(...Object.values(error)) <= 2, `${stage} difference: ${JSON.stringify(error)}`);
  return { origins, pixels, error };
}

for (const [lane, view] of [['wide',[1100,760]],['narrow',[760,760]]]) {
  const folder = join(out,lane), saved = join(folder,'saved.op');
  await mkdir(folder);
  const r = receipt.lanes[lane] = { view: [...view,dpr] };
  await withDaemon(bundle,false,(base,file)=>withChrome(async b => {
    const network = await boot(b,base,view);
    if (route === 'drop') {
      const data = {items:[],files:[source],dragOperationsMask:1};
      for (const type of ['dragEnter','dragOver','drop']) await b.cdp('Input.dispatchDragEvent',{type,x:320,y:270,data});
    } else {
      await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
      const from = b.events.length;
      await click(b,71000);
      await click(b,71105);
      const {params:{backendNodeId}} = await until(() => b.events.slice(from).find(e=>e.method==='Page.fileChooserOpened'),'real SVG chooser');
      await b.cdp('DOM.setFileInputFiles',{backendNodeId,files:[source]});
    }
    const art = await until(async () => artwork(await model(base)),'imported editable SVG frame',16000);
    r[route === 'drop' ? 'drop' : 'chooser'] = await b.js('window.r139File');
    for(const event of route === 'drop' ? ['drop'] : ['input','change']) assert((r.drop ?? r.chooser).some(([kind, f])=>kind === event &&
      f[0] === label && f[1] === 'image/svg+xml' && f[2] === svg.length));
    r.authored = canonical(art);
    await b.click([110,185]);
    await until(async () => (await get(base,'/api/mcp/selection')).selectedIds.length===0,'clear selected frame before pixel samples');
    r.mounted = await measure(b,folder,'mounted');
    const initial = b.events.length;
    await click(b,43540);
    await click(b,'Save','menuitem');
    const res = await until(()=>b.events.slice(initial).find(e=>e.method==='Network.responseReceived' &&
      new URL(e.params.response.url).pathname==='/api/file/save'),'File > Save',12000);
    assert.equal(res.params.response.status,200);
    const bytes = await readFile(file);
    assert.deepEqual(canonical(artwork(JSON.parse(bytes))), r.authored);
    await writeFile(saved, bytes);
    r.saved = { status:200, sha256:sha(bytes), frameId:art.id };
    assert(network.result().delivered.every(([,origin]) => origin===base));
  }),starter);
  await withDaemon(bundle,false,base=>withChrome(async b => {
    await boot(b,base,view);
    const art = await until(async () => artwork(await model(base)), 'actual saved file across initial startup');
    assert.deepEqual(canonical(art),r.authored);
    r.cold = await measure(b,folder,'cold');
    assert(Math.max(...Object.keys(samples).map(name => delta(r.mounted.pixels[name], r.cold.pixels[name]))) <= 2);
  }),saved);
  console.log(`PASS ${mode} ${lane}: trusted SVG ${route}, ${Object.values(samples).flat().length} pixels, Save 200 and cold load`);
}
assert.equal(await digest(source), receipt.fixtureSha256);
await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
