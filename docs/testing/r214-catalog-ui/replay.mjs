// The exact staged editor, an isolated daemon/file, and trusted Chrome input.
import assert from 'node:assert/strict';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';

const [output, bundlePath, daemonPath, requestedLane] = process.argv.slice(2);
assert(output && bundlePath && daemonPath && (!requestedLane || ['wide', 'compact'].includes(requestedLane)),
  'Usage: node replay.mjs OUTPUT BUNDLE DAEMON [wide|compact]');
const out = resolve(output);
const [bundle, daemon] = await Promise.all([bundlePath, daemonPath].map(path => realpath(path)));
const json = async file => JSON.parse(await readFile(new URL(file, import.meta.url), 'utf8'));
const file = new URL('../r208-goodies-gallery/geometry.jsonl', import.meta.url);
const reference = (await readFile(file, 'utf8')).trim().split('\n').map(line => JSON.parse(line));
const registry = await json('../../../crates/op-editor-core/assets/pen-shader-catalog-v1.json');
const reviewed = await json('../r208-goodies-gallery/reviewed-posters.json');
const mediaHost = 'https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com';
const posterPath = name => '/goodies/shader-library/images/' + name;
const allowed = new Set(reviewed.map(row => row.origin + row.path));
const indexPath = '/pkg/assets/pen-shader-catalog-v1.json';
const sourceHost = 'https://app.pen.dev';
const sourcePath = '/goodies/shader-library/assets/ascii-echo.glsl';
const bodies = new Map(registry.families.flatMap(f => f.tiles.map(t =>
  ['Use shader example: ' + f.family + ' — ' + t.variant, posterPath(t.still)])));
const actionLabels = ['Use Shader Example', 'Add Shader Fill', 'Apply Shader Effect', 'Copy Fill'];
const first = 'ASCII Echo — Real usage scene';
const hero = 'Use shader example: ' + first;
const secondHero = 'Use shader example: Aurō Bevel — Real usage scene';
const tube = 'Use shader example: Tube — Real usage scene';
const galleryButton = 'Shader Gallery…';
const effects = [{type:'shadow', offsetX:0, offsetY:4, blur:4, spread:0, color:'#00000040'}, {type:'shader', visible:true}];
const fixture = join(out, 'catalog-lab.op');
const doc = {version:'1.0.0', pages:[{id:'lab', name:'Catalog lab', children:[{
  type:'rectangle', id:'witness', name:'Catalog witness', x:10, y:40, width:232, height:200,
  fill:[{type:'solid', color:'#CC3668'}], effects,
}]}]};
await mkdir(out, {recursive:true});
await writeFile(fixture, JSON.stringify(doc) + '\n');
process.env.OPENPENCIL_REPLAY_DAEMON = daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
const receipt = {wasm:await hashFile(join(bundle, 'op_host_web_bg.wasm')), lanes:[]};
const save = () => writeFile(join(out, 'receipt.json'), JSON.stringify(receipt, null, 2) + '\n');

function inspect() {
  return [...document.querySelectorAll('[data-op-a11y-id][data-op-bounds]')].map(e => {
    const [x, y, right, bottom] = e.dataset.opBounds.split(',').map(Number);
    return {id:e.dataset.opA11yId, role:e.getAttribute('role'), label:e.getAttribute('aria-label'),
      box:[x,y,right-x,bottom-y], disabled:e.getAttribute('aria-disabled') === 'true',
      selected:e.getAttribute('aria-selected'), expanded:e.getAttribute('aria-expanded'),
      pressed:e.getAttribute('aria-pressed'),
      focus:e === document.activeElement};
  }).filter(r => r.box[2] > 0 && r.box[3] > 0);
}
function recordInput() {
  window.r214Trusted = [];
  for (const type of ['pointerdown','pointermove','keydown','wheel']) {
    addEventListener(type, e => {
      if (e.isTrusted) window.r214Trusted.push({type,key:e.key,delta:e.deltaY,mode:e.deltaMode});
    }, true);
  }
}
const center = ([x,y,w,h]) => [x+w/2,y+h/2];
const exactly = (label, role) => r => r.label === label && (!role || r.role === role);
const shifted = ([x,y,w,h], by) => [x,y-by,w,h];
function clipped([x,y,w,h], [l,t,cw,ch]) {
  const xx = Math.max(x,l), yy = Math.max(y,t);
  return [xx,yy,Math.min(x+w,l+cw)-xx,Math.min(y+h,t+ch)-yy];
}
function near(actual, expected, label) {
  assert(actual?.length === 4 && actual.every((x,i) => Math.abs(x-expected[i]) < 0.04),
    `${label}: ${actual} vs ${expected}`);
}

for (const r of reference.filter(r => !requestedLane || r.lane === requestedLane)) {
  const result = {lane:r.lane, view:r.view, measurements:{}};
  receipt.lanes.push(result);
  await withDaemon(bundle, false, async base => withChrome(async b => {
    const checkBundle = await fetch(base+'/pkg/op_host_web_bg.wasm', {redirect:'error'});
    assert(checkBundle.ok && sha(Buffer.from(await checkBundle.arrayBuffer())) === receipt.wasm);
    const boot = localBoot(base);
    const network = await guardNetwork(b, (u,m,t) => boot(u,m,t) ||
      (m === 'GET' && !u.search && !u.hash && allowed.has(u.origin + u.pathname)));
    const allRequests = () => {
      const {delivered, blocked} = network.result();
      return [...delivered,...blocked];
    };
    const remote = () => allRequests().filter(([,host]) => host === mediaHost).map(([, ,path]) => path);
    // A resize must not replace the media emulation settings.
    const size = (width, height, deviceScaleFactor) => b.cdp('Emulation.setDeviceMetricsOverride', {
      width,height,deviceScaleFactor,mobile:false,
    });
    await size(...r.view);
    // This replay checks the actual poster and static geometry. The motion
    // replay separately enables AV1 and checks its clipping and lifetime.
    await b.cdp('Emulation.setEmulatedMedia',{features:[
      {name:'prefers-color-scheme',value:'dark'},{name:'prefers-reduced-motion',value:'reduce'},
    ]});
    await b.cdp('Emulation.setFocusEmulationEnabled', {enabled:true});
    await b.cdp('Page.addScriptToEvaluateOnNewDocument', {source:'('+recordInput+')()'});
    await b.cdp('Page.navigate', {url:base+'/?theme=dark&locale=en-US'});
    result.chrome = (await b.cdp('Browser.getVersion')).product;
    const read = () => b.js('('+inspect+')()');
    const lookup = async (name,role) => (await read()).find(exactly(name,role));
    const find = (name,role) => until(() => lookup(name,role), name, 12000);
    const click = async (name, role) => b.click(center((await find(name,role)).box));
    const shot = async name => {
      const bytes = Buffer.from(await b.shot(), 'base64');
      await writeFile(join(out, r.lane+'-'+name+'.png'), bytes);
      return bytes;
    };
    const wheel = async (dy, point=[340,300]) => {
      const [x,y] = point;
      // In Chromium's device-metrics emulator a CDP wheel packet is in
      // emulated device pixels. Its trusted WheelEvent has CSS delta / DPR.
      // Native HTML scrollers consume the original packet instead of the JS
      // event, so drive the logical CSS delta explicitly for our canvas.
      await b.cdp('Input.dispatchMouseEvent', {type:'mouseWheel', x, y, deltaX:0, deltaY:dy*r.view[2]});
      await b.stable();
    };
    const refs = r.detail.filter(tile => tile.family === 'ASCII Echo');
    const original = refs[0].box;
    const second = [r.header[1].box[0], r.header[1].box[1] + original[1] - r.header[0].box[1],
      original[2], original[3]];
    const checkTop = async () => {
      const dlg = await find('Goodies','dialog');
      const panel = await find('Shaders','tabpanel');
      near(dlg.box, r.dialog, 'overlay');
      near(panel.box, r.scroll.box, 'scroller');
      assert.equal((await find('Shaders','tab')).selected, 'true');
      const clip = [panel.box[0],panel.box[1],panel.box[2]-10,panel.box[3]];
      for (const tile of refs) {
        const body = await find('Use shader example: ASCII Echo — '+tile.variant,'button');
        near(body.box, clipped(tile.box,clip), tile.variant);
      }
      near((await find(secondHero,'button')).box, clipped(second,clip), 'second family hero');
      return {dialog:dlg.box, scroller:panel.box, hero:(await find(hero,'button')).box,
        second:(await find(secondHero,'button')).box};
    };
    const actions = async () => {
      const controls = await read();
      return actionLabels.map(name => controls.find(exactly(name+': '+first,'button')));
    };
    try {
      await find('Goodies','button');
      assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio,matchMedia("(prefers-color-scheme:dark)").matches,matchMedia("(prefers-reduced-motion:reduce)").matches]'),
        [...r.view,true,true]);
      assert(!allRequests().some(([, ,path]) => path === indexPath));
      assert.equal(remote().length,0);
      await click('Goodies','button');
      await click('Shaders','tab');
      result.measurements.initial = await checkTop();
      await b.stable();
      assert.deepEqual(await checkTop(), result.measurements.initial);
      assert((await actions()).every(row => !row));
      assert(!(await read()).some(({label}) => ['Materials','Motion','Textures'].includes(label)));

      const visible = new Set((await read()).map(e => bodies.get(e.label)).filter(Boolean));
      await until(() => new Set(remote()).size >= visible.size, 'initial visible poster requests', 16000);
      assert.deepEqual(new Set(remote()), visible, 'nothing prefetched past the visible media bounds');
      assert.equal(allRequests().filter(([,host,path]) => host === base && path === indexPath).length,1);
      // Raster pixels, not just the existence of a request or a semantic node.
      const tone = png => new Set(Array.from({length:25},(_,i) => png.pixel(
        Math.floor(2*(original[0]+original[2]*(.22+i%5*.12))),
        Math.floor(2*(original[1]+original[3]*(.19+Math.floor(i/5)*.08)))).slice(0,3).join(','))).size;
      result.initialPosterTones = await until(async () => {
        const n = tone(screenPng(await b.shot()));
        return n > 4 && n;
      }, 'public WebP decoded in the hero', 14000);

      await b.move(r.hover.point);
      result.measurements.actions = await until(async () => {
        const a = await actions();
        return a.every(Boolean) && a;
      }, 'revealed hero action roles');
      assert.equal((await find(hero,'button')).expanded,'true');
      for (const [i,a] of result.measurements.actions.entries()) {
        near(a.box, r.hover.actions[i].box, a.label);
      }
      await shot('first-hover');
      await b.move([r.dialog[0]+12,r.dialog[1]+16]);
      await b.stable();
      assert((await actions()).every(row => !row));

      // Small wheel increments keep exact translation. Afterwards jump close
      // to Tube, then to the end without visiting the intervening tiles.
      const offset = r.lane === 'wide' ? 383 : 73;
      for (const amount of [23, offset-23]) await wheel(amount);
      const cssWheel=(await b.js('r214Trusted')).filter(e=>e.type==='wheel').slice(-2);
      assert.deepEqual(cssWheel.map(e=>[e.delta,e.mode]),[[23,0],[offset-23,0]]);
      const detail = await find('Use shader example: ASCII Echo — Shader only','button');
      near(detail.box, shifted(refs[1].box,offset), 'incremental wheel translation');
      result.measurements.firstScroll = {offset, detail:detail.box};
      const tubeRef = r.detail.find(tile => tile.family === 'Tube').box;
      const lateOffset = Math.round(tubeRef[1] - 210);
      await wheel(lateOffset - offset);
      const late = await find(tube,'button');
      near(late.box, shifted(tubeRef,lateOffset), 'late Tube hero');
      await b.stable();
      assert.deepEqual((await find(tube,'button')).box,late.box);
      result.measurements.late = {offset:lateOffset,tube:late.box};
      await shot('late-tube');

      await wheel(50000);
      const last = (await find('Wireframe Measure','group')).box;
      await wheel(50000);
      assert.deepEqual((await find('Wireframe Measure','group')).box,last);
      result.measurements.end = last;
      if (r.lane === 'wide') {
        await size(820,760,2);
        const compact = await until(async () => {
          const panel = await lookup('Shaders','tabpanel');
          return panel?.box[2] === 786 && await lookup('Wireframe Measure','group');
        }, 'viewport change clamps to compact end');
        await size(...r.view);
        await until(async () => (await lookup('Shaders','tabpanel'))?.box[2] === 1264 &&
          !(await lookup('Wireframe Measure','group')), 're-expand does not resurrect wide end offset');
        result.measurements.reclamp = compact.box;
        assert(await b.js('matchMedia("(prefers-reduced-motion:reduce)").matches'));
      }
      await click('Close Goodies','button');
      await until(async () => !await lookup('Goodies','dialog'), 'ordinary gallery closes');
      // Materialize the real selection and the empty Shader row's own card.
      let layer = await lookup('Catalog witness','treeitem');
      if (!layer) {
        const sidebar = (await read()).find(e => e.id === '1022');
        assert(sidebar, 'sidebar control');
        if ((sidebar.pressed ?? sidebar.expanded) !== 'true') await b.click(center(sidebar.box));
        const layers = (await read()).find(e => e.id === '1011');
        if (layers) await b.click(center(layers.box));
        layer = await find('Catalog witness','treeitem');
      }
      await b.click(center(layer.box));
      const row = await until(async () => (await read()).find(e => e.label === 'Shader' && e.role === 'button' &&
        e.expanded !== null), 'owned Shader row', 12000);
      await b.click(center(row.box));
      const before = (await get(base,'/api/mcp/document')).document;
      const owned = await find(galleryButton,'button');
      await b.click(center(owned.box));
      result.measurements.seeded = await checkTop();
      assert.deepEqual(result.measurements.seeded,result.measurements.initial);
      await b.move([r.dialog[0]+12,r.dialog[1]+16]);
      await b.key('Tab');
      await until(async () => (await lookup(hero,'button'))?.focus, 'first hero receives actual Tab focus',8000);
      const active = await until(async () => (await actions())[2], 'keyboard-revealed scoped effect');
      assert.equal(active.disabled,false);
      result.scopedAction = active;
      await shot('seeded-focus');
      // The exact source is intentionally blocked. A real pointer hit has to
      // dispatch the scoped broker request, but cannot mutate the fixture.
      assert(!allRequests().some(([,host,path]) => host===sourceHost && path===sourcePath));
      await b.click(center(active.box));
      await until(() => network.result().blocked.some(([,host,path]) =>
        host===sourceHost && path===sourcePath), 'scoped Effect dispatched by a trusted pointer');
      assert.deepEqual((await get(base,'/api/mcp/document')).document,before);
      await b.key('Escape');
      await until(async () => !await lookup('Goodies','dialog'), 'Escape dismisses seeded gallery');
      const returned = await until(async () => {
        const returned = await lookup(galleryButton,'button');
        return returned?.focus && returned;
      }, 'focus returns to the still-owned Shader card Gallery button');
      assert.equal(returned.id,owned.id);
      result.returned = returned;
      result.trusted = await b.js('r214Trusted');
      for (const type of ['pointerdown','pointermove','keydown','wheel']) assert(result.trusted.some(e => e.type===type));
      assert(allRequests().filter(([,host]) => host===mediaHost).every(([method,,path]) =>
        method==='GET' && /^\/goodies\/shader-library\/images\/[a-f0-9]{20}\.webp$/.test(path)));
      assert(new Set(remote()).size < 50,'only viewed regions may request posters');
    } catch (error) {
      result.failure = {reason:error.message, controls:await read()};
      await shot('failed');
      throw error;
    } finally {
      result.trusted = await b.js('r214Trusted');
      result.network = network.result();
      await save();
    }
  }), fixture);
}
console.log('Passed ' + receipt.lanes.map(lane => lane.lane).join(', '));
