// Use an existing CanvasKit package and daemon, never build or modify either.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {mkdir, mkdtemp, readFile, readdir, realpath, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {isDeepStrictEqual} from 'node:util';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [,, dest, pkg, mode = 'verify'] = process.argv;
assert.ok(dest && pkg && ['observe', 'verify'].includes(mode),
  'Usage: node docs/testing/r84-inspector/product.mjs OUTPUT BUNDLE [observe|verify]');
const repo = fileURLToPath(new URL('../../../', import.meta.url));
const fixture = await readFile(new URL('fixture.op', import.meta.url));
const bundle = await realpath(pkg);
const daemon = resolve(process.env.OPENPENCIL_REPLAY_DAEMON ?? 'target/release/op-host-web-server');
const out = resolve(dest);
const dpr = 2;
const viewports = [[1298, 1029], [820, 900]];
const records = [];
await mkdir(out, {recursive:true});

async function withApp(use) {
  const work = await mkdtemp(join(tmpdir(), 'op-r84-app-'));
  let worker;
  try {
    const file = join(work, 'r84.op');
    await writeFile(file, fixture);
    worker = spawn(daemon, ['--serve-web', '--managed', '--port', '0', '--file', file,
      '--config-root', join(work, 'config')], {
      cwd:repo, env:{...process.env, OPENPENCIL_WEB_BUNDLE_DIR:bundle,
        OPENPENCIL_CANVASKIT_DIR:join(repo, 'crates/op-host-web/assets/canvaskit')},
      stdio:['pipe', 'pipe', 'inherit']
    });
    const {port} = await new Promise((ready, fail) => {
      createInterface({input:worker.stdout}).once('line', line => {
        try { ready(JSON.parse(line)); } catch (error) { fail(error); }
      });
      worker.once('error', fail);
      worker.once('exit', code => fail(Error('daemon exit '+code)));
    });
    assert.ok(port);
    await use('http://127.0.0.1:'+port, work);
  } finally {
    if (worker && worker.exitCode === null && !worker.signalCode) {
      worker.kill();
      await Promise.race([new Promise(done => worker.once('exit', done)), delay(1600)]);
    }
    await rm(work, {recursive:true, force:true});
  }
}

const at = ({b:[x,y,r,b]}) => [(x+r)/2, (y+b)/2];
const labels = {rectangle:'Rectangle', frame:'Frame 1'};

for (const [width, height] of viewports) await withApp((url, work) => withChrome(async b => {
  const {cdp, js, size, click, move, key, stable} = b;
  const prefix = 'product-'+width+'-';
  const ui = () => js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
    id:+e.dataset.opA11yId, name:e.getAttribute('aria-label'), role:e.getAttribute('role'),
    selected:e.getAttribute('aria-selected'), disabled:e.getAttribute('aria-disabled'),
    expanded:e.getAttribute('aria-expanded'), value:e.getAttribute('aria-description'),
    readonly:e.getAttribute('aria-readonly'), b:e.dataset.opBounds.split(',').map(Number)
  }))`);
  const by = async id => (await ui()).find(e => e.id === id);
  const row = async kind => (await ui()).find(e => e.role === 'treeitem' && e.name === labels[kind]);
  const get = async path => {
    const response = await fetch(url+path, {cache:'no-store'});
    assert.equal(response.status, 200);
    return response.json();
  };
  const document = async () => (await get('/api/mcp/document')).document;
  const canvasFrame = async () => (await document()).pages[0].children[0];
  const docsEqual = async (expected, label) => until(async () => {
    const current = await document();
    return isDeepStrictEqual(current, expected) && current;
  }, label, 7000).catch(async error => {
    await writeFile(join(out, prefix+'document-mismatch.json'),
      JSON.stringify({label, expected, observed:await document()}, null, 2)+'\n');
    throw error;
  });
  const undo = () => key('z', 'KeyZ', 2);
  const focus = () => js(`(() => {
    const e=document.activeElement, r=e.getBoundingClientRect(); return {id:e.id,x:r.x,y:r.y};
  })()`);
  const expectIme = y => until(async () => {
    const e = await focus();
    return e.id === 'op-ime-input' && (y === undefined || Math.abs(e.y-y) <= 2) && e;
  }, 'browser text-input focus at '+(y ?? 'next row'));
  const type = async text => {
    await key('a', 'KeyA', 2);
    await cdp('Input.insertText', {text});
  };
  const wheel = async deltaY => {
    await cdp('Input.dispatchMouseEvent', {type:'mouseWheel', x:width-105, y:height-135, deltaX:0, deltaY});
    await delay(230);
    await stable();
  };
  const capture = async (name, afterMove = true) => {
    if (afterMove) await move([width-3, 40]);
    await stable();
    const {data} = await cdp('Page.captureScreenshot', {format:'png', clip:{
      x:width-232, y:0, width:232, height, scale:1
    }});
    await writeFile(join(out, prefix+name+'.png'), Buffer.from(data, 'base64'));
    const image = screenPng(data);
    assert.deepEqual([image.width, image.height], [232*dpr, height*dpr]);
    return image;
  };
  const select = async (kind, modifiers = 0) => {
    await click(at(await until(() => row(kind), labels[kind])), {modifiers});
    await until(async () => (await row(kind))?.selected === 'true', labels[kind]+' selected');
    await wheel(-1900);
  };
  const inspector = async name => {
    const p = await until(() => by(2000), 'real Inspector card');
    const all = (await ui()).filter(e => e.b[0] >= p.b[0] && e.id !== 2000 && e.id < 3000);
    const img = await capture(name);
    const x = p.b[0] - (width - 232);
    const same = (a,b) => a.every((v,i) => v === b[i]);
    // The thin divider ends before the rounded card edge. Use three
    // uninterrupted samples, clear of control fills and the scrollbar.
    const base = img.pixel(2*(x+6), 2*(p.b[1]+42));
    const dividers = [];
    for (let y=2*(p.b[1]+32); y<2*(p.b[3]-8); y++) {
      const color=img.pixel(2*(x+6),y);
      if (!same(color,base) && [10,180,207].every(dx => same(color,img.pixel(2*(x+dx),y))) &&
          same(img.pixel(2*(x+6),y-1),base)) {
        dividers.push({y:y/2, rgb:[...color]});
      }
    }
    return {pane:p, controls:all, dividers};
  };
  const ys = stage => stage.dividers.map(e => e.y);

  await size(width, height, dpr);
  await cdp('Page.navigate', {url:url+'/?locale=en-US&theme=dark'});
  await until(() => row('rectangle').catch(() => false), 'synthetic document in CanvasKit', 20000);
  const env = await js(`[innerWidth, innerHeight, devicePixelRatio,
    matchMedia('(prefers-color-scheme: dark)').matches, document.querySelector('canvas').width]`);
  assert.deepEqual(env, [width,height,2,true,width*2]);
  const record = {env, stages:{}};
  for (const kind of ['rectangle', 'frame']) {
    await select(kind);
    await until(async () => (await get('/api/mcp/selection')).selectedIds.includes('r84-'+kind),
      'bound document selection: '+kind, 7000);
    record.stages[kind] = await inspector(kind);
  }
  const charts = {rectangle:[124,163,239,345,459,535,611,650,689,789],
    frame:[124,163,239,345,495,593,669,708,747,847]};
  for (const kind of ['rectangle','frame']) assert.deepEqual(ys(record.stages[kind]), charts[kind]);

  const initial = await document();
  await select('rectangle', 8);
  await until(async () => (await get('/api/mcp/selection')).selectedIds.length === 2, 'actual mixed selection');
  record.stages.mixed = await inspector('mixed');
  assert.deepEqual(ys(record.stages.mixed), [87,220,348,422,462], 'mixed layout keeps its own profile');
  await select('frame');
  const free = record.stages.frame;
  const layoutY = free.dividers[3]?.y;
  assert.equal(layoutY, 345);
  const x = free.pane.b[0];
  const hit = (dx, y) => click([x+dx, y]);
  await hit(110, layoutY+48);
  await until(async () => (await canvasFrame()).layout === 'vertical', 'real Vertical sets the frame layout');
  const vertical = await document();
  const captureFlex = async () => {
    const layout = await inspector('frame-vertical');
    assert.ok(ys(layout).includes(mode === 'verify' ? 651 : 777), 'active Layout → Appearance position');
    record.stages['frame-vertical'] = layout;
  };
  await captureFlex();

  if (mode === 'verify') {
    const disclosure = () => hit(195, 365);
    await disclosure();
    assert.deepEqual(ys(await inspector('vertical-collapsed')), charts.frame,
      'layout disclosure shows freeform-sized rows without changing the layout value');
    await docsEqual(vertical, 'collapse did not change the document');
    await disclosure();
    await docsEqual(vertical, 'reopen did not change the document');

    // The first/last absolute input and action coordinates are independent
    // of CanvasKit's DOM bridge. All pointer/key input is trusted CDP input.
    for (const [dx,y] of [[47,440], [31,452], [39,556]]) {
      await hit(dx,y);
      assert.notEqual((await focus()).id,'op-ime-input', 'a gutter is not an editor');
    }
    await docsEqual(vertical, 'no action in the grid and padding gutters');
    for (const [dx,y,axis] of [[95,488,'end'], [31,440,'start']]) {
      await hit(dx,y);
      await until(async () => {
        const frame = await canvasFrame();
        return frame.justifyContent === axis && frame.alignItems === axis;
      }, 'grid cell edits both axes to '+axis);
      await undo();
      await docsEqual(vertical, 'one Undo restores both axes');
    }

    await hit(169, 463);
    await until(async () => (await canvasFrame()).justifyContent?.replace('-', '_') === 'space_between',
      'real Space Between distributes the gap');
    await hit(169, 439);
    assert.notEqual((await focus()).id, 'op-ime-input', 'distributed gap does not accept input');
    await undo();
    await docsEqual(vertical, 'Undo restores numeric-gap mode');

    await hit(169, 439);
    record.gapIme = await expectIme(450);
    await type('17');
    await key('Tab');
    record.paddingIme = await expectIme(546);
    const gapDocument = structuredClone(vertical);
    gapDocument.pages[0].children[0].gap = 17;
    await docsEqual(gapDocument, 'Tab commits real gap only');
    await key('Escape');
    await undo();
    await docsEqual(vertical, 'one Undo restores the original gap');

    await hit(65, 534);
    await expectIme(546);
    await key('Tab');
    await expectIme();
    await type('556');
    await key('Enter');
    const sizeDocument = structuredClone(vertical);
    sizeDocument.pages[0].children[0].width = 556;
    await docsEqual(sizeDocument, 'untouched padding remains missing and Tab reached Width');
    await undo();
    await docsEqual(vertical, 'one Undo restores real Width');

    await hit(196,511);
    await capture('padding-menu', false);
    await docsEqual(vertical, 'opening the padding menu does not change the document');
    await hit(90,617); // Existing third (individual sides) item, reanchored to its real gear.
    const individual = await inspector('individual-padding');
    assert.ok(ys(individual).includes(681), 'the second padding row makes room');
    const sideDocument = structuredClone(vertical);
    sideDocument.pages[0].children[0].padding = [0,0,0,0];
    await docsEqual(sideDocument, 'changing serialized padding shape retains all four values');
    await hit(62,564);
    await expectIme(576); // bottom edge of the last padding row, not Dimensions
    await key('Escape');
    await undo();
    await docsEqual(vertical, 'one Undo restores the absent padding');
  }

  await wheel(1800);
  const bottom = (await by(2000)).b[3];
  const scrolled = await capture('scroll-bottom');
  const downloads = join(work, 'downloads');
  await mkdir(downloads);
  await cdp('Browser.setDownloadBehavior', {behavior:'allow', downloadPath:downloads});
  await hit(110,bottom-28); // Export layer, last visible row.
  const png = await until(async () => {
    const file = (await readdir(downloads)).find(name => name.endsWith('.png'));
    if (!file) return false;
    const bytes = await readFile(join(downloads,file));
    return bytes.subarray(-8,-4).toString() === 'IEND' && bytes;
  }, 'actual Inspector PNG download', 12000);
  record.exportPx = [png.readUInt32BE(16),png.readUInt32BE(20)];
  assert.deepEqual(record.exportPx, [1092,818], 'real 2x PNG of the selected 546 × 409 frame');
  await docsEqual(vertical, 'export does not author document values');

  await hit(110,bottom-136); // Existing Open Code button, not a substitute command.
  await delay(200);
  const code = await capture('code');
  let changed = 0;
  for (let y=56*dpr; y<122*dpr; y+=4) {
    for (let x=18*dpr; x<198*dpr; x+=4) {
      if (!code.pixel(x,y).equals(scrolled.pixel(x,y))) changed++;
    }
  }
  assert.ok(changed > 50, 'Open Code changes the pinned chrome, outside the button hover');
  await docsEqual(vertical, 'opening Code is view-only');

  await undo();
  await until(async () => (await canvasFrame()).layout === 'none', 'Undo restores freeform frame');
  await docsEqual(initial, 'one Undo restores the original freeform document');
  records.push(record);
  await writeFile(join(out, 'product.json'), JSON.stringify(records, null, 2)+'\n');
}));
