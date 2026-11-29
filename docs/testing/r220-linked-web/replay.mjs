#!/usr/bin/env node
// Runs only on coordinator-provided binaries. Creates disposable files,
// managed loopback processes (port 0), and cold Chromium profiles.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdir, mkdtemp, readFile, realpath, rename, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';

const [output, packageDir, server] = process.argv.slice(2);
assert(output && packageDir && (server || process.env.OPENPENCIL_REPLAY_DAEMON),
  'Usage: node replay.mjs OUTPUT STAGED_PACKAGE WEB_SERVER');
const repo = fileURLToPath(new URL('../../../', import.meta.url));
const bundle = await realpath(packageDir);
const daemon = await realpath(server || process.env.OPENPENCIL_REPLAY_DAEMON);
const out = resolve(output);
const requireFront = process.env.OPENPENCIL_EXPECT_FRONT_REF === '1';
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const wasm = sha(await readFile(join(bundle, 'op_host_web_bg.wasm')));
const name = 'Saffron sibling badge';
const color = [242, 137, 17];
const sibling = 'sibling.lib.pen';
const source = Buffer.from(JSON.stringify({
  version:'2.26',
  children:[{type:'frame', id:'badge', name, reusable:true,
    x:840, y:910, width:138, height:86, layout:'none', fill:'#f28911',
    children:[{type:'rectangle', id:'detail', x:14, y:14, width:20, height:20, fill:'#681a97'}]}],
}, null, 2) + '\n');
const consumer = imports => Buffer.from(`{
  "version": "2.26", ${imports ? `"imports":${JSON.stringify(imports)},` : ''}
  "future": {"exact": 0.123456789012345678901, "encoded": "\\u00e9"},
  "children": [{"type":"page","id":"canvas","name":"Canvas","children":[
    {"type":"rectangle","id":"paper","name":"R220 paper","width":420,"height":310,"fill":"#c9d2d9"},
    {"type":"frame","id":"local","name":"Local reusable badge","x":26,"y":34,
     "width":65,"height":36,"layout":"none","reusable":true,"fill":"#50419a"}
  ]}]
}
`);
const nativeRoots = document => document.children[0].children;
const editorRoots = document => document.pages[0].children;
const mid = ([l, t, r, b]) => [(l+r)/2, (t+b)/2];
await mkdir(out, {recursive:true});

async function withDaemon(file, project, use) {
  const config = await mkdtemp(join(project, 'config-'));
  const child = spawn(daemon, [
    '--serve-web','--managed','--host','127.0.0.1','--port','0','--file',file,'--config-root',config,
  ], {cwd:repo, env:{...process.env, OPENPENCIL_WEB_BUNDLE_DIR:bundle,
    OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit'),
    OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER:'0'}, stdio:['pipe','pipe','inherit']});
  const exit = new Promise(done => child.once('exit', done));
  let lineReader;
  try {
    const {port} = await new Promise((ready, fail) => {
      lineReader = createInterface({input:child.stdout});
      lineReader.once('line', line => {
        try { ready(JSON.parse(line)); }
        catch (error) { fail(error); }
      });
      child.once('error', fail);
      child.once('exit', code => fail(Error('Managed daemon exited '+code)));
    });
    assert(port > 0);
    return await use('http://127.0.0.1:'+port);
  } finally {
    lineReader?.close();
    child.stdin.end();
    await Promise.race([exit, delay(1000)]);
    if (child.exitCode===null && child.signalCode===null) {
      child.kill();
      await Promise.race([exit, delay(1000)]);
    }
    await rm(config, {recursive:true,force:true});
  }
}

async function lane(project, file, size, run) {
  let result;
  await withDaemon(file, project, base => withChrome(async b => {
    const local = localBoot(base);
    const network = await guardNetwork(b, (u,m,t) => local(u,m,t) || u.origin===base && m==='POST' && [
      '/api/mcp/document','/api/file/save','/api/file/pen-libraries/options','/api/file/pen-libraries/stage',
    ].includes(u.pathname));
    await b.size(...size, 2);
    await b.cdp('Emulation.setFocusEmulationEnabled', {enabled:true});
    await b.cdp('Page.navigate', {url:base+'/?locale=en-US&theme=dark'});
    const served = await fetch(base+'/pkg/op_host_web_bg.wasm');
    assert(served.ok && sha(Buffer.from(await served.arrayBuffer()))===wasm);

    async function document() {
      const res = await fetch(base+'/api/mcp/document', {cache:'no-store'});
      assert.equal(res.status, 200);
      return res.json();
    }
    const read = () => b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id][data-op-bounds]'), e=>({
      id:e.dataset.opA11yId, label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
      description:e.getAttribute('aria-description'),pressed:e.getAttribute('aria-pressed'),
      box:e.dataset.opBounds.split(',').map(Number)
    }))`);
    const find = (label, role) => until(async()=> (await read()).find(r => r.label===label && (!role || r.role===role)), label, 15000);
    const control = id => until(async()=> (await read()).find(r=>r.id===String(id)), 'control '+id, 15000);
    const click = async (label, role='button') => b.click(mid((await find(label,role)).box));
    const tab = async id => {
      await b.click(mid((await control(id)).box));
      await until(async()=> (await control(id)).pressed==='true', 'active tab '+id);
    };
    function responses(path, after = 0) {
      return b.events.slice(after).filter(e=>e.method==='Network.responseReceived'
        && e.params.response.url===base+path);
    }
    async function ack(path, after) {
      const note = await until(()=> responses(path,after)[0], 'actual '+path+' response', 12000);
      assert.equal(note.params.response.status, 200, JSON.stringify(note.params.response));
    }
    async function save() {
      await b.click(mid((await control(43540)).box));
      const after = b.events.length;
      await click('Save','menuitem');
      await ack('/api/file/save',after);
      return readFile(file);
    }
    const picker = 'dialog[open][aria-labelledby="op-pen-library-picker-title"]';
    const chooserRoot = `document.querySelector(${JSON.stringify(picker)})`;
    const chooserFiles = `${chooserRoot}?.querySelector('fieldset[aria-label="Pen library file"]')`;
    const chooser = () => until(()=>b.js(`(() => {
      const files=${chooserFiles};
      return files && [...files.querySelectorAll('label')].map(row=>row.textContent);
    })()`), 'actual bound library chooser');
    const chooserClose = () => until(()=>b.js(`!${chooserRoot}`), 'chooser closed');
    async function chooserButton(label) {
      const rect = await b.js(`(() => {
        const button=[...${chooserRoot}.querySelectorAll('button')]
          .find(button=>button.textContent===${JSON.stringify(label)});
        if(!button) return null;
        const r=button.getBoundingClientRect();
        return [r.left,r.top,r.right,r.bottom];
      })()`);
      assert(rect, 'actual chooser button '+label);
      await b.click(mid(rect));
    }
    async function choose(expected, action) {
      assert.deepEqual(await chooser(), [expected]);
      assert(await b.js(`${chooserRoot}.querySelector('button[type=submit]').disabled`));
      const row = await b.js(`(() => {
        const row=[...${chooserFiles}.querySelectorAll('label')]
          .find(row=>row.textContent===${JSON.stringify(expected)});
        const box=row.getBoundingClientRect();
        return [box.left,box.top,box.right,box.bottom];
      })()`);
      await b.click(mid(row));
      assert.equal(await b.js(`${chooserFiles}.querySelector('input:checked')?.closest('label').textContent`), expected);
      assert.equal(await b.js(`${chooserRoot}.querySelector('button[type=submit]').disabled`), false);
      const after = b.events.length;
      await chooserButton(action);
      await ack('/api/file/pen-libraries/stage',after);
      await chooserClose();
    }
    async function paint(tag, min=150) {
      await b.stable();
      const png = await b.shot();
      await writeFile(join(out, tag+'.png'),Buffer.from(png,'base64'));
      const pixels = screenPng(png);
      let count=0;
      for(let y=0;y<pixels.height;y+=2) for(let x=0;x<pixels.width;x+=2) {
        if(pixels.pixel(x,y).every((v,i)=>Math.abs(color[i]-v)<=2)) count++;
      }
      assert(count>=min, 'sibling library fill must appear in real CanvasKit pixels: '+count);
      return count;
    }
    async function insert(target) {
      await tab(1013);
      await find('Insert instance: Local reusable badge','button');
      const row=await find('Insert instance: '+name,'button');
      assert.equal(row.description,target);
      await b.click(mid(row.box));
      const ref = await until(async()=>editorRoots((await document()).document)
        .find(row=>row.type==='ref' && row.ref===target),'daemon receives actual authored ref',10000);
      if (requireFront) assert.equal(editorRoots((await document()).document)[0].id,ref.id);
      assert.equal(ref.name,name);
      assert.equal(ref.children,undefined);
      await b.stable();
      return ref;
    }
    await find('R220 paper','treeitem');
    assert.equal((await document()).projectFileName,'consumer.pen');
    result = await run({b,read,document,find,click,tab,save,chooser,chooserButton,chooserClose,choose,insert,paint,responses});
    assert(network.result().delivered.every(([,origin])=>origin===base));
  }));
  return result;
}

function verifyWrite(opened, written, ref, imports) {
  assert(written.toString().includes('0.123456789012345678901'));
  assert(written.toString().includes('"encoded": "\\u00e9"'));
  const after=JSON.parse(written);
  const rows=nativeRoots(after);
  const index=rows.findIndex(row=>row.id===ref.id);
  assert(index>=0, 'the native Pen file contains the browser-inserted ID');
  if (requireFront) {
    // This native Pen format stores siblings from back to front, unlike
    // the canonical editor projection the replay checks before Save.
    assert.equal(index,rows.length-1,'the frontmost insertion survives the native byte splice');
  }
  const [inserted]=rows.splice(index,1);
  assert.equal(inserted.type,'ref');
  assert.equal(inserted.ref,ref.ref);
  assert.equal(inserted.children,undefined);
  assert.deepEqual(after,{...JSON.parse(opened),imports},'no source, page, or unrelated consumer edits');
}

const report = {wasm, daemon:sha(await readFile(daemon)), prelinked:[], repair:null};
for (const size of [[1298,900],[820,760]]) {
  const project = await mkdtemp(join(tmpdir(),'op-r220-prelinked-'));
  const file = join(project,'consumer.pen');
  const initial = consumer({nav:'./'+sibling});
  try {
    await writeFile(file,initial);
    await writeFile(join(project,sibling),source);
    const placed = await lane(project,file,size,async ui => {
      await ui.tab(1014);
      await ui.find('./'+sibling+' (nav) · 1');
      await ui.find('Import UI kit','button');
      const ref=await ui.insert('nav:badge');
      const rendered=await ui.paint(size[0]+'-placed');
      assert.deepEqual(await readFile(file),initial, 'insert is not yet on disk');
      assert.deepEqual(await readFile(join(project,sibling)),source);
      const written=await ui.save();
      verifyWrite(initial,written,ref,{nav:'./'+sibling});
      assert.deepEqual(await readFile(join(project,sibling)),source);
      return {ref,rendered,saved:sha(written)};
    });
    const cold = await lane(project,file,size,async ui => {
      await ui.find(name,'treeitem');
      const coldNode=editorRoots((await ui.document()).document).find(row=>row.id===placed.ref.id);
      assert.deepEqual(coldNode,placed.ref);
      if (requireFront) assert.equal(editorRoots((await ui.document()).document)[0].id,placed.ref.id);
      assert.equal(sha(await readFile(file)),placed.saved);
      return {rendered:await ui.paint(size[0]+'-cold'),sha:sha(await readFile(file))};
    });
    report.prelinked.push({size, source:sha(source), placed, cold});
  } finally {
    await rm(project,{recursive:true,force:true});
  }
}

const project=await mkdtemp(join(tmpdir(),'op-r220-chooser-'));
const file=join(project,'consumer.pen'), actual=join(project,sibling), size=[1298,900];
try {
  const initial=consumer(null);
  await writeFile(file,initial);
  await writeFile(actual,source);
  const added=await lane(project,file,size,async ui=>{
    await ui.tab(1014);
    await ui.click('Add linked Pen library');
    assert.deepEqual(await ui.chooser(),[sibling]);
    await ui.chooserButton('Cancel');
    await ui.chooserClose();
    assert.equal(ui.responses('/api/file/pen-libraries/stage').length,0);
    assert.deepEqual(await readFile(file),initial);
    await ui.click('Add linked Pen library');
    await ui.choose(sibling,'Add library');
    await ui.find(sibling+' (lib) · 1');
    const ref=await ui.insert('lib:badge');
    assert.deepEqual(await readFile(file),initial,'stage and placement do not write');
    const written=await ui.save();
    verifyWrite(initial,written,ref,{lib:sibling});
    return {ref, sha:sha(written)};
  });
  const moved='moved/'+sibling;
  await mkdir(join(project,'moved'));
  await rename(actual, join(project,moved));
  const repaired=await lane(project,file,size,async ui=>{
    await ui.tab(1014);
    await ui.click(sibling);
    await ui.find('Locate the missing library?','dialog');
    await ui.click('Cancel');
    assert.equal(ui.responses('/api/file/pen-libraries/options').length,0);
    await ui.click(sibling);
    await ui.click('Locate '+sibling);
    await ui.choose(moved,'Use this library');
    await ui.find(moved+' (lib) · 1');
    assert.equal(sha(await readFile(file)),added.sha, 'Locate is pending until Save');
    const written=await ui.save();
    verifyWrite(initial,written,added.ref,{lib:moved});
    assert.deepEqual(await readFile(join(project,moved)),source);
    return {sha:sha(written),uri:moved};
  });
  const reopened=await lane(project,file,size,async ui=>{
    const ref=editorRoots((await ui.document()).document).find(row=>row.id===added.ref.id);
    assert.deepEqual(ref,added.ref);
    assert.equal(sha(await readFile(file)),repaired.sha);
    return {rendered:await ui.paint('repaired-cold'),ref};
  });
  report.repair={added,repaired,reopened,source:sha(source)};
} finally {
  await rm(project,{recursive:true,force:true});
}
await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
console.log('Verified native linked Pen insertion, Save, cold reopen, Add and Locate on disposable files.');
