// Real file chooser, paint, hit test, undo/redo and file-bound save.
import assert from 'node:assert/strict';
import {copyFile, mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {digest, withManagedProject} from '../pen-effect-web/authored-cut/with-project.mjs';
import {bootStatus, byId, byLabel, point} from '../web-bundled-library/browser.mjs';

const [pkgArg, serverArg, outArg, expected, mode] = process.argv.slice(2);
assert(pkgArg && serverArg && outArg && expected && [undefined, 'baseline'].includes(mode),
  'node replay-openpencil.mjs PACKAGE SERVER OUTPUT PEN_RECEIPT [baseline]');
const pkg = resolve(pkgArg), out = resolve(outArg);
const fixture = fileURLToPath(new URL('complex-paint.svg', import.meta.url));
const editorHash = digest(await readFile(join(pkg, 'op_host_web_bg.wasm')));
const pen = JSON.parse(await readFile(expected, 'utf8'));
assert.equal(digest(await readFile(fixture)), pen.hash);
const positions = {radialCenter: [56,50], radialLeft: [20,50], radialTop: [56,20],
  radialFar: [91,50], focusNear: [130,46], focusCenter: [156,52],
  rotateA: [234,34], rotateB: [260,57]};
await mkdir(out, {recursive:true});

async function document(base) {
  const response = await fetch(base + '/api/mcp/document', {signal: AbortSignal.timeout(6000)});
  assert.equal(response.status, 200);
  return (await response.json()).document;
}
function frame(doc) {
  return (doc.pages?.[0]?.children ?? doc.children).find(node => node.name === 'complex-paint.svg');
}
function colorDistance(a, b) { return Math.max(...b.map((v,i)=>Math.abs(v-a[i]))); }
function locate(png, color, minX = 20) {
  let left = Infinity, top = Infinity, count = 0;
  for (let y=44; y<png.height-60; ++y) for (let x=minX; x<png.width-20; ++x) {
    if (colorDistance(png.pixel(x,y),color) > 1) continue;
    left = Math.min(x,left);
    top = Math.min(y,top);
    ++count;
  }
  return count >= 45 ? [left,top] : null;
}

async function mount(b, base, dpr) {
  const gate = await guardNetwork(b, url=>url.origin===base);
  await b.size(1440,960,dpr);
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await until(async()=>await bootStatus(b)==='ok','real editor mount',22000);
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
    && e.params.response.url.startsWith(base+'/api/mcp/document')
    && e.params.response.status===200),'file-bound document loaded',16000);
  return gate;
}

const radialFill = node => node?.children.find(n=>n.name==='radial-rotated')?.fill[0];
const starter = {version:'1.1', pages:[{id:'page-r258', name:'SVG comparison', children:[
  {type:'rectangle', id:'starter', name:'Existing layer', x:0, y:0, width:16, height:16, fill:'#333333'},
]}]};
async function initialFile(project) {
  const file = join(project,'svg-parity.op');
  await writeFile(file,JSON.stringify(starter));
  return {file};
}

for (const dpr of mode === 'baseline' ? [2] : [1,2]) await withManagedProject(resolve(serverArg), pkg, async (project) => {
  const {base,file} = project;
  const response = await fetch(base + '/pkg/op_host_web_bg.wasm', {signal:AbortSignal.timeout(8000)});
  assert.equal(response.status,200);
  assert.equal(digest(Buffer.from(await response.arrayBuffer())),editorHash);
  await withChrome(async b => {
    const gate = await mount(b,base,dpr);
    assert.equal((await document(base)).pages[0].children[0].id,'starter');
    await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    let chooser;
    b.listen('Page.fileChooserOpened', event => {chooser=event;});
    await b.click(point(await byId(b,71000)));
    await byId(b,71105);
    await b.cdp('Runtime.evaluate',{expression:'document.querySelector(\'[data-op-a11y-id="71105"]\').click()',userGesture:true});
    await until(()=>chooser?.backendNodeId,'real SVG file picker');
    await b.cdp('DOM.setFileInputFiles',{backendNodeId:chooser.backendNodeId,files:[fixture]});
    let imported;
    try {
      imported = await until(async()=>frame(await document(base)),'imported viewport frame',12000);
    } catch (error) {
      await writeFile(join(out,`import-diagnostic-${dpr}.png`),Buffer.from(await b.shot(),'base64'));
      const state = await document(base);
      const roots = (state.pages?.[0]?.children ?? state.children).map(n=>[n.id,n.type,n.name]);
      await writeFile(join(out,`import-diagnostic-${dpr}.json`),JSON.stringify({
        roots, network:gate.result(), exceptions:b.events.filter(e=>e.method==='Runtime.exceptionThrown')
          .map(e=>e.params.exceptionDetails.text)
      },null,2)+'\n');
      throw error;
    }
    assert.equal(imported.type,'frame');
    const paths = ['radial-square','radial-focused','radial-rotated'].map(name=>imported.children.find(node=>node.name===name));
    for (const path of paths) {
      assert.equal(path.type,'path', path.name);
      if (mode === 'baseline') assert(!path.fill?.length, path.name+' has no radial paint');
      else {
        assert.equal(path.fill[0].type,'radial_gradient');
        assert.equal(path.fill[0].boxGeometry.axes.length,2);
        assert.deepEqual(path.fill[0].stops.map(s=>s.color),['#fc5279','#2536b1']);
      }
    }
    await b.key('Escape');
    let png;
    const origin = await until(async () => {
      await b.stable();
      png = screenPng(await b.shot());
      const start = locate(png,[7,147,127]), finish = locate(png,[111,51,188]);
      if (!(start&&finish)) return null;
      assert.deepEqual(finish.map((v,i)=>Math.round((v-start[i])/dpr)),[306,190]);
      return start.map(v=>v/dpr-2);
    }, 'both landmarks at the actual pixel origin');
    const image = await b.cdp('Page.captureScreenshot',{format:'png',
      clip:{x:origin[0],y:origin[1],width:320,height:204,scale:1}});
    const result = screenPng(image.data);
    const pixels = Object.fromEntries(Object.entries(positions)
      .map(([name,[x,y]])=>[name,[...result.pixel(x*dpr,y*dpr)]]));
    const deltas = Object.fromEntries(Object.entries(pixels)
      .map(([name,rgb])=>[name,colorDistance(rgb,pen.frames[0].pixels[name])]));
    const receipt = {mode:mode??'verified', editorHash,dpr,origin,pixels,deltas};
    if (mode === 'baseline') {
      assert(deltas.radialCenter>120 && deltas.rotateB>100);
    } else {
      for (const [name, delta] of Object.entries(deltas)) assert(delta<=7, name+' differs by '+delta);
      const selected = async () => {
        const response = await fetch(base+'/api/mcp/selection', {signal:AbortSignal.timeout(6000)});
        assert.equal(response.status,200);
        return JSON.stringify(await response.json());
      };
      await b.click([origin[0]+246,origin[1]+50]);
      await until(async()=>(await selected()).includes(JSON.stringify(paths[2].id)),'direct selection of the editable Path');
      const stopSwatch = await until(async()=>{
        await b.stable();
        const shot = await b.shot();
        return locate(screenPng(shot),[252,82,121],1150*dpr);
      },'painted radial stop swatch in Inspector');
      await b.click([stopSwatch[0]/dpr+42, stopSwatch[1]/dpr+6]);
      await until(()=>b.js("document.activeElement.id === 'op-ime-input'"),'stop owns the normal text input');
      await b.key('a','KeyA',2);
      await b.cdp('Input.insertText',{text:'#34bcf7'});
      await b.key('Enter');
      const edited = await until(async()=>{
        const fill = radialFill(frame(await document(base)));
        return fill?.stops[0].color.toLowerCase() === '#34bcf7' && fill;
      },'one real radial stop edit');
      assert.deepEqual(edited.boxGeometry,paths[2].fill[0].boxGeometry);
      await b.stable();
      await writeFile(join(out,`edited-inspector-${dpr}x.png`),Buffer.from(await b.shot(),'base64'));
      await b.key('z','KeyZ',2);
      await until(async()=>radialFill(frame(await document(base)))?.stops[0].color==='#fc5279',
        'Undo restores the original stop');
      await b.key('z','KeyZ',2);
      await until(async()=>!frame(await document(base)),'one Undo removes the imported viewport');
      await b.key('z','KeyZ',10);
      await until(async()=>frame(await document(base))?.id===imported.id,'one Redo restores it');
      await b.click(point(await byId(b,43540)));
      const first = b.events.length;
      await b.click(point(await byLabel(b,'Save','menuitem')));
      const save = await until(()=>b.events.slice(first).find(e=>e.method==='Network.responseReceived'
        && new URL(e.params.response.url).pathname==='/api/file/save'), 'actual Save request');
      assert.equal(save.params.response.status,200);
      const saved = frame(JSON.parse(await readFile(file,'utf8')));
      assert.deepEqual(saved.children.find(node=>node.name==='radial-rotated').fill,paths[2].fill);
      await copyFile(file,join(out,`saved-${dpr}x.op`));
      receipt.checked = ['trusted picker','direct path select','edit one real stop','undo stop once',
        'undo import once','redo once','save 200'];
    }
    await writeFile(join(out,`canvas-${dpr}x.png`),Buffer.from(image.data,'base64'));
    await writeFile(join(out,`openpencil-${dpr}x.json`),JSON.stringify(receipt,null,2)+'\n');
    gate.result();
  });
}, initialFile);

if (mode !== 'baseline') for (const dpr of [1,2]) {
  const name = join(out,`openpencil-${dpr}x.json`);
  const receipt = JSON.parse(await readFile(name,'utf8'));
  const saved = join(out,`saved-${dpr}x.op`);
  const before = radialFill(frame(JSON.parse(await readFile(saved,'utf8'))));
  await withManagedProject(resolve(serverArg),pkg,({base})=>withChrome(async b=>{
    const gate = await mount(b,base,dpr);
    const after = radialFill(frame(await document(base)));
    assert.deepEqual(after,before);
    await until(async()=>{
      await b.stable();
      const png = screenPng(await b.shot());
      return locate(png,[7,147,127]) && locate(png,[111,51,188]);
    },'cold browser rendered the saved SVG artwork');
    gate.result();
  }),async project=>{
    const file = join(project,'fresh-process.op');
    await copyFile(saved,file);
    return {file};
  });
  receipt.checked.push('new daemon and cold browser');
  await writeFile(name,JSON.stringify(receipt,null,2)+'\n');
}
