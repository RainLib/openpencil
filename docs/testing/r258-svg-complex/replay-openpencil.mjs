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
import {anchors, assertEditable, assertPaint, cssFill, readEditable, readPaint} from '../r259-svg-stroke/paint-assertions.mjs';

const [pkgArg, serverArg, outArg, expected, mode] = process.argv.slice(2);
assert(pkgArg && serverArg && outArg && expected && [undefined, 'baseline', 'stroke-css'].includes(mode),
  'node replay-openpencil.mjs PACKAGE SERVER OUTPUT PEN_RECEIPT [baseline|stroke-css]');
const strokeCss = mode === 'stroke-css';
const pkg = resolve(pkgArg), out = resolve(outArg);
const fixture = fileURLToPath(new URL('complex-paint.svg', import.meta.url));
const editorHash = digest(await readFile(join(pkg, 'op_host_web_bg.wasm')));
const reference = JSON.parse(await readFile(expected, 'utf8'));
const pen = reference.pen ?? reference;
const penDash = pen.dashAt112 ?? pen.frames[0].dashAt112;
assert.equal(digest(await readFile(fixture)), pen.hash);
if (strokeCss) assert.equal(penDash?.length, 5, 'same-fixture Pen dash reference');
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
function locate(png, color, minX = 20, minCount = 45, minY = 44) {
  let left = Infinity, top = Infinity, count = 0;
  for (let y=minY; y<png.height-60; ++y) for (let x=minX; x<png.width-20; ++x) {
    if (colorDistance(png.pixel(x,y),color) > 1) continue;
    left = Math.min(x,left);
    top = Math.min(y,top);
    ++count;
  }
  return count >= minCount ? [left,top] : null;
}

async function observeZoom(b, dpr, at) {
  await b.cdp('Input.dispatchMouseEvent', {
    type:'mouseWheel', x:at[0], y:at[1], deltaX:0, deltaY:25*dpr, modifiers:2,
  });
  let diagnostic;
  return until(async () => {
    await b.stable();
    const encoded = await b.shot();
    const png = screenPng(encoded);
    const [a, z] = anchors.map(c=>locate(png,c,20,16));
    diagnostic = {encoded, a, z};
    if (!a || !z) return null;
    const scale = [(z[0]-a[0])/306,(z[1]-a[1])/190];
    diagnostic.scale = scale;
    if (!scale.every(v=>Math.abs(v/dpr-0.7)<0.025)) return null;
    const origin = a.map((v,i)=>v-2*scale[i]);
    const paint = readPaint(png,origin,scale);
    // The last dash runs into an angled bend. At sub-unit zoom compare the
    // four straight bands and its entry, not the exact-colour cutoff of the
    // slanted edge. The full final band is asserted at actual 100% zoom.
    const tolerance = 1.65/scale[0];
    assert.equal(paint.dash.length,penDash.length);
    assertPaint({...paint,dash:paint.dash.slice(0,-1)},penDash.slice(0,-1),tolerance);
    assert(Math.abs(paint.dash.at(-1)[0]-penDash.at(-1)[0])<=tolerance);
    return {encoded,zoom:scale[0]/dpr,origin,paint};
  }, 'actual wheel zoom and patterned-stroke paint').catch(async error => {
    if (diagnostic) {
      const {encoded, ...measured} = diagnostic;
      await writeFile(join(out,`zoom-diagnostic-${dpr}x.png`),Buffer.from(encoded,'base64'));
      await writeFile(join(out,`zoom-diagnostic-${dpr}x.json`),JSON.stringify({at,dpr,...measured},null,2)+'\n');
    }
    throw error;
  });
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
    await writeFile(join(out,`canvas-${dpr}x.png`),Buffer.from(image.data,'base64'));
    if (strokeCss) {
      receipt.editable = assertEditable(imported);
      receipt.strokeCss = readPaint(result, [0,0], [dpr,dpr]);
      assertPaint(receipt.strokeCss, penDash, 1/dpr);
      await new Promise(resolve=>setTimeout(resolve,780));
      const later = await b.cdp('Page.captureScreenshot',{format:'png',
        clip:{x:origin[0],y:origin[1],width:320,height:204,scale:1}});
      assertPaint(readPaint(screenPng(later.data),[0,0],[dpr,dpr]),penDash,1/dpr);
    }
    if (mode === 'baseline') {
      assert(deltas.radialCenter>120 && deltas.rotateB>100);
    } else {
      for (const [name, delta] of Object.entries(deltas)) assert(delta<=7, name+' differs by '+delta);
      const selected = async () => {
        const response = await fetch(base+'/api/mcp/selection', {signal:AbortSignal.timeout(6000)});
        assert.equal(response.status,200);
        return JSON.stringify(await response.json());
      };
      if (strokeCss) {
        const cssPath = readEditable(imported).styled;
        await b.click([origin[0]+175,origin[1]+115]);
        await until(async()=>(await selected()).includes(JSON.stringify(cssPath.id)),'editable CSS vector selected');
        const swatch = await until(async()=>{
          await b.stable();
          const image=screenPng(await b.shot());
          const typeChip=locate(image,cssFill,1150*dpr);
          // The same colour paints the type chip above the editable hex row.
          return typeChip && locate(image,cssFill,1150*dpr,45,typeChip[1]+25*dpr);
        },'CSS fill in the live Inspector');
        await b.click([swatch[0]/dpr+42,swatch[1]/dpr+6]);
        await until(()=>b.js("document.activeElement.id === 'op-ime-input'"),'CSS swatch hex input focused').catch(async error=>{
          await writeFile(join(out,`css-edit-diagnostic-${dpr}x.png`),Buffer.from(await b.shot(),'base64'));
          await writeFile(join(out,`css-edit-diagnostic-${dpr}x.json`),JSON.stringify({swatch, dpr},null,2)+'\n');
          throw error;
        });
        await b.key('a','KeyA',2);
        await b.cdp('Input.insertText',{text:'#2981cd'});
        await b.key('Enter');
        const edited = await until(async()=>{
          const node = readEditable(frame(await document(base))).styled;
          return node.fill[0].color.toLowerCase()==='#2981cd' && node;
        },'typed colour replaced only the CSS fill');
        assert.deepEqual(edited.stroke,cssPath.stroke);
        await b.stable();
        const recolored=screenPng(await b.shot());
        assert(colorDistance(recolored.pixel((origin[0]+175)*dpr,(origin[1]+115)*dpr),[41,129,205])<=2);
        await b.key('z','KeyZ',2);
        await until(async()=>readEditable(frame(await document(base))).styled.fill[0].color.toLowerCase()==='#dd651f',
          'one Undo restores the imported class colour');
        receipt.cssEdit = {edited:edited.fill[0].color,untouchedStroke:edited.stroke};
      }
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
      if (strokeCss) {
        assert.deepEqual(assertEditable(saved),receipt.editable);
        await b.key('Escape');
        const {encoded, ...zoomed} = await observeZoom(b, dpr, [origin[0]+138,origin[1]+97]);
        await writeFile(join(out,`zoom-${dpr}x.png`),Buffer.from(encoded,'base64'));
        receipt.zoomed = zoomed;
        receipt.checked.push('editable patterned stroke and static class paint', 'one typed CSS fill and undo',
          'stationary source motion markers', 'trusted non-unit wheel zoom');
      }
    }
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
    if (strokeCss) assert.deepEqual(assertEditable(frame(await document(base))),receipt.editable);
    receipt.coldPaint = await until(async()=>{
      await b.stable();
      const png = screenPng(await b.shot());
      const [a, z] = anchors.map(c=>locate(png,c));
      if (!a || !z) return null;
      if (!strokeCss) return true;
      assert.deepEqual(z.map((v,i)=>v-a[i]),[306*dpr,190*dpr]);
      const paint = readPaint(png,a.map(v=>v-2*dpr),[dpr,dpr]);
      assertPaint(paint,penDash,1/dpr);
      return paint;
    },'cold browser rendered the saved SVG artwork');
    if (!strokeCss) delete receipt.coldPaint;
    gate.result();
  }),async project=>{
    const file = join(project,'fresh-process.op');
    await copyFile(saved,file);
    return {file};
  });
  receipt.checked.push('new daemon and cold browser');
  await writeFile(name,JSON.stringify(receipt,null,2)+'\n');
}
