#!/usr/bin/env node
// Inspect only anonymous, synthetic Pen drafts. No picker file or turn is submitted.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const out = process.argv[2] && resolve(process.argv[2]);
assert(out, 'usage: node pen-reference.mjs SCRATCH_DIR');
await mkdir(out, {recursive: true});

await withChrome(async b => {
  await b.size(1280, 1029, 1);
  await b.cdp('Page.navigate', {url: 'https://app.pen.dev/'});
  const edit = `Array.from(document.querySelectorAll('[contenteditable="true"]')).find(e => {
    const r = e.getBoundingClientRect(); return r.width > 0 && r.y > innerHeight / 2;
  })`;
  const center = await until(() => b.js(`(() => {
    if (!document.body?.innerText.match(/Sign In/i) || !document.body.innerText.match(/untitled\\.pen/i)) return null;
    const e = ${edit}; const r = e?.getBoundingClientRect();
    return r && [r.x + r.width / 2, r.y + r.height / 2];
  })()`), 'anonymous Pen draft', 25000);
  await b.cdp('Network.emulateNetworkConditions', {offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0});
  assert.equal(await b.js('navigator.onLine'), false);
  const receipt = {};
  const capture = async name => {
    await b.stable();
    receipt[name] = await b.js(`(() => {
      const bounds = e => { const r = e.getBoundingClientRect(); return [r.x,r.y,r.width,r.height]; };
      const e = ${edit};
      const menus = Array.from(document.querySelectorAll('[role="menu"],[role="listbox"],[role="option"],[data-radix-popper-content-wrapper]'))
        .filter(e => bounds(e)[2] > 0 && bounds(e)[3] > 0);
      return {draft:e?.innerText, focused:document.activeElement === e,
        menus:menus.map(m => ({text:m.innerText.slice(0,1800), box:bounds(m)})),
        body:document.body.innerText.split('\\n').filter(line=>/attach|font|skills?|project files|no matches|no results/i.test(line)).slice(-24)};
    })()`);
  };
  const type = text => b.cdp('Input.insertText', {text});
  await b.click(center);
  await type('Synthetic draft ');
  await capture('before');
  await type('/');
  await capture('slash');
  await type('design');
  await capture('slashFiltered');
  await b.key('Escape');
  await capture('slashEscape');
  await b.click(center);
  await b.key('End');
  await type(' ');
  await type('@');
  await capture('at');
  await type('font');
  await capture('atFiltered');
  await b.key('Escape');
  await capture('atEscape');
  await writeFile(join(out, 'pen-reference.json'), JSON.stringify(receipt, null, 2) + '\n');
});
