#!/usr/bin/env node
// Replay a compiled candidate in a disposable daemon and Chrome profile.
// All AI POSTs are intercepted before they can leave the browser.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle, output, lane = 'wide', layout = 'legacy'] = process.argv.slice(2);
assert(bundle && output && ['wide', 'narrow'].includes(lane) && ['legacy', 'pinned'].includes(layout),
  'usage: replay.mjs PACKAGE SCRATCH wide|narrow [legacy|pinned]');
const out = resolve(output);
await mkdir(out, {recursive: true});
const fixture = join(out, 'r279-fixture.op');
const file = join(out, 'r279-context.md');
const digest = data => createHash('sha256').update(data).digest('hex');
const wasmSha256 = digest(await readFile(join(bundle, 'op_host_web_bg.wasm')));
const bytes = Buffer.from('# Synthetic context\nUse the fixture spacing rule.\n');
await writeFile(fixture, JSON.stringify({version: '1.0.0', pages: [{id: 'r279', name: 'R279 scratch', children: []}]}));
await writeFile(file, bytes);

await withDaemon(bundle, false, async base => {
  const wasm = await fetch(base+'/pkg/op_host_web_bg.wasm');
  assert(wasm.ok);
  assert.equal(digest(Buffer.from(await wasm.arrayBuffer())), wasmSha256);
  const skills = await get(base, '/api/ai/skills');
  assert(skills.some(s => s.name === 'dashboard' && s.description.length > 0), 'real bundled skill metadata');
  assert(skills.every(s => Object.keys(s).sort().join(',') === 'description,name'), 'web catalog is metadata only');
  const before = (await get(base, '/api/mcp/document')).document;
  await withChrome(async b => {
    await b.size(...(lane === 'wide' ? [1280, 1029, 2] : [820, 900, 2]));
    await b.cdp('Network.setBlockedURLs', {urls: ['https://*/*']});
    await b.cdp('Page.setInterceptFileChooserDialog', {enabled: true});
    await b.cdp('Fetch.enable', {patterns: [{urlPattern: '*/api/ai/*', requestStage: 'Request'}]});
    const mocks = [{provider:'claude-code', builtinProviderId:'r279-fixture',
      value:'builtin:r279-fixture:mock', displayName:'R279 Mock', providerDisplayName:'R279 test only'}];
    const captured = [], unexpected = [], jobs = [];
    let allowSend = false;
    b.listen('Fetch.requestPaused', event => jobs.push((async () => {
      const {requestId, request} = event;
      const {origin, pathname} = new URL(request.url);
      assert.equal(origin, base);
      if (request.method === 'GET' && pathname === '/api/ai/skills') {
        return b.cdp('Fetch.continueRequest', {requestId});
      }
      let type, body;
      if (request.method === 'GET' && pathname === '/api/ai/models') {
        type = 'application/json'; body = JSON.stringify(mocks);
      } else if (allowSend && request.method === 'POST' && pathname === '/api/ai/standard') {
        const payload = request.postData ?? (await b.cdp('Network.getRequestPostData', {requestId: event.networkId})).postData;
        captured.push(JSON.parse(payload));
        type = 'text/event-stream'; body = 'data: {"type":"done"}\n\n';
      } else {
        unexpected.push(request.method + ' ' + pathname);
        return b.cdp('Fetch.failRequest', {requestId, errorReason:'BlockedByClient'});
      }
      await b.cdp('Fetch.fulfillRequest', {requestId, responseCode:200,
        responseHeaders:[{name:'content-type', value:type}], body:Buffer.from(body).toString('base64')});
    })()));
    assert(!(await b.cdp('Page.navigate', {url:base+'/?locale=en-US&theme=dark'})).errorText);

    const nodes = () => b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]')).map(e => ({
      id:Number(e.dataset.opA11yId), label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
      parent:e.parentElement?.getAttribute('aria-label'), description:e.getAttribute('aria-description'),
      box:(e.dataset.opBounds ?? '').split(',').map(Number)
    }))`);
    const by = (name, role) => until(async () => (await nodes()).find(n => (n.label === name || n.id === name) && (!role || n.role === role)), String(name), 12000);
    const click = ({box:[x,y,right,bottom]}) => b.click([(x+right)/2,(y+bottom)/2]);
    const insert = async text => { await b.cdp('Input.insertText', {text}); await b.stable(); };
    const isDraftFocused = () => b.js(`document.activeElement?.id === 'op-ime-input'`);
    const popup = label => (nodes().then(all => all.some(n => n.role === 'listbox' && n.label === label)));
    const close = label => until(async () => !(await popup(label)), `closed ${label}`);
    const shot = async name => {
      let data;
      if (name === 'failure') {
        data = await b.shot();
      } else {
        const {box:[left,,right,bottom]} = await by(7000);
        const clip = {x:Math.max(0, left-8), y:bottom-292, width:right-left+16, height:300, scale:1};
        ({data} = await b.cdp('Page.captureScreenshot', {format:'png', clip}));
      }
      await writeFile(join(out, `${name}-${lane}.png`), Buffer.from(data, 'base64'));
    };
    try {
      await click(await by('Chat', 'button'));
      await click(await by('Choose model', 'button'));
      await click(await by('R279 Mock', 'option'));
      await until(() => b.events.some(event => event.method === 'Network.responseReceived'
        && event.params.response.url === base+'/pkg/op_host_web_bg.wasm'
        && event.params.response.status === 200), 'Chromium loaded candidate Wasm');
      // The pinned input starts at the top of the separate 91 px card.
      const {box:[x,,right,bottom]} = await by(7000);
      const footprint = async () => Promise.all([7000, 'Add to context', 43000, 'Choose model']
        .map(async id => (await by(id)).box));
      let stableFocus;
      if (layout === 'pinned') {
        const hint = (await by(7000)).description;
        assert(hint?.includes('@ context') && hint.includes('/ skills'), 'both available shortcuts announced');
        await shot('empty-hint');
        stableFocus = {before:await footprint()};
      }
      await b.click([Math.min(x + 48, right - 10), bottom - 66]);
      await until(isDraftFocused, 'real chat text input');
      if (stableFocus) {
        stableFocus.after = await footprint();
        assert.deepEqual(stableFocus.after, stableFocus.before, 'focus keeps the draft and controls in place');
      }

      await insert('Synthetic draft ');
      await insert('/');
      await by('Chat skills', 'listbox');
      await insert('dashboard');
      await by('dashboard', 'option');
      await shot('skills');
      // Pointer picks a real catalog item without sending.
      await click(await by('dashboard', 'option'));
      await by('/dashboard', 'note');
      await close('Chat skills');
      assert(await isDraftFocused());

      await insert('@');
      await by('Local document files are desktop-only');
      assert(!(await nodes()).some(node => node.label === 'Workspace files'), 'no daemon project index');
      await insert('archivo');
      const font = await by('Archivo', 'option');
      assert.equal(font.parent, 'Chat context');
      await shot('context');
      await click(font);
      await by(font.label, 'note');
      await close('Chat context');
      // A fresh line gives the last reference and its CJK suffix room even
      // in the narrow dock. Neither is relegated to an attachment shelf.
      await insert('\n');
      await insert('@');
      await insert('attach');
      await by('Attach file…', 'option');
      await b.key('Enter');
      const chooser = await until(() => b.events.find(e => e.method === 'Page.fileChooserOpened'), 'real picker');
      await b.cdp('DOM.setFileInputFiles', {backendNodeId:chooser.params.backendNodeId, files:[file]});
      await by('r279-context.md', 'note');
      assert.equal(captured.length, 0, 'picker Enter is not Send');

      // Escape leaves its marker as ordinary author text, then Backspace
      // removes only the marker. A committed IME candidate remains in the turn.
      await insert('@');
      await by('Chat context', 'listbox');
      await b.key('Escape');
      await close('Chat context');
      assert(await isDraftFocused());
      await b.cdp('Input.dispatchKeyEvent', {type:'rawKeyDown', key:'Backspace', code:'Backspace', windowsVirtualKeyCode:8});
      await b.cdp('Input.dispatchKeyEvent', {type:'keyUp', key:'Backspace', code:'Backspace', windowsVirtualKeyCode:8});
      await b.cdp('Input.imeSetComposition', {text:'文', selectionStart:1, selectionEnd:1});
      await insert('文');
      assert.deepEqual(unexpected, []);
      assert.equal(captured.length, 0);
      let inlineContext;
      if (layout === 'pinned') {
        const options = await nodes();
        const y = await b.js(`document.getElementById('op-ime-input').getBoundingClientRect().top`);
        const chips = options.filter(node => node.role === 'note' &&
          ['r279-context.md', '/dashboard', font.label].includes(node.label));
        assert.equal(chips.length, 3);
        assert(chips.every(chip => chip.parent === 'AI chat'), 'inline references are part of the composer');
        const last = chips.find(chip => chip.label === 'r279-context.md');
        assert(last.box[1] <= y + 16 && last.box[3] >= y,
          'file chip and committed text are on the final line: '+JSON.stringify({box:last.box,caretTop:y}));
        inlineContext = {chips:chips.map(chip => [chip.label, chip.box]), caretTop:y};
      }
      await shot('composer');
      allowSend = true;
      await b.key('Enter');
      const body = await until(() => captured[0], 'intercepted Standard request');
      await Promise.all(jobs);
      assert.deepEqual(unexpected, []);
      assert.equal(captured.length, 1);
      assert.equal(body.user, 'Synthetic draft \n文');
      assert.deepEqual(body.skills, ['dashboard']);
      assert.deepEqual(body.fontFamilies, [font.label]);
      assert.equal(body.attachments[0].name, 'r279-context.md');
      assert.deepEqual(Buffer.from(body.attachments[0].data_base64, 'base64'), bytes);
      assert.deepEqual((await get(base, '/api/mcp/document')).document, before);
      await writeFile(join(out, `receipt-${lane}.json`), JSON.stringify({wasmSha256, user:body.user, skills:body.skills,
        fontFamilies:body.fontFamilies, attachments:body.attachments, providerCalls:0, inlineContext,
        stableFocus}, null, 2)+'\n');
    } catch (error) {
      await shot('failure');
      await writeFile(join(out, `failure-${lane}.json`), JSON.stringify({nodes:await nodes(), unexpected,
        page:await b.js('({url:location.href, text:document.body.innerText.slice(0,1000)})'),
        exceptions:b.events.filter(event => event.method === 'Runtime.exceptionThrown')}, null, 2)+'\n');
      throw error;
    }
  });
}, fixture);
