import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';

export {inspectAnchor} from '../r202-shader-interaction/inspect-pen.mjs';

function rangeInputs() {
  const card = [...document.querySelectorAll('[role=dialog]')]
    .find(e => e.innerText.includes('Use paper colour') && e.innerText.includes('Rows'));
  const rect = e => { const r = e.getBoundingClientRect(); return [r.x,r.y,r.width,r.height]; };
  return Object.fromEntries(['Rows','Gain','Source colour'].map(label => {
    const input = [...card.querySelectorAll('input')].find(e => e.getAttribute('aria-label') === label);
    let track = input;
    while (rect(track)[2] < 150) track = track.parentElement;
    return [label, {track:rect(track), input:rect(input), displayed:input.value,
      focused:input === document.activeElement, leftInset:rect(track.firstElementChild)[0]-rect(track)[0]}];
  }));
}

// Run after the existing replay has verified boot, loaded only reviewed static
// assets into the synthetic document, and already returned the browser offline.
export async function inspectScrub({b, settle, copy}) {
  assert.equal(await b.js('navigator.onLine'), false);
  const url = 'https://app.pen.dev/goodies/shader-library/assets/ascii-echo.glsl';
  const response = b.events.findLast(e => e.method === 'Network.responseReceived' && e.params.response.url === url);
  const payload = await b.cdp('Network.getResponseBody', {requestId:response.params.requestId});
  const source = Buffer.from(payload.body, payload.base64Encoded ? 'base64' : 'utf8');
  const sha256 = createHash('sha256').update(source).digest('hex');
  assert.equal(sha256, '5a2e1f9de8ffc58e5aff11dd2266ddc9810077f0ac85b6fc8e7bef15534177a8');
  const metadata = Object.fromEntries(Object.entries({
    Rows:'u_rows', Gain:'u_gain', 'Source colour':'u_sourceColour',
  }).map(([label, name]) => {
    const re = new RegExp('/\\*\\*([^/]+)\\*/\\s*uniform (\\w+) '+name+'\\s*;');
    const [, notes, kind] = source.toString().match(re);
    const bounds = notes.match(/@range ([\d.]+),\s*([\d.]+)/);
    return [label, {kind, range:bounds.slice(1).map(Number)}];
  }));

  await b.js(`window.r203Events = [];
    for (const type of ['pointerdown','pointermove','pointerup','gotpointercapture','lostpointercapture','mousedown','dblclick'])
      window.addEventListener(type,e=>{
        if (e.isTrusted) r203Events.push([e.type,e.button,e.buttons,e.detail,e.clientX,e.clientY,e.target.tagName,e.target.getAttribute?.('aria-label') ?? null]);
      },true);`);
  const read = () => b.js('('+rangeInputs+')()');
  const initial = await read();
  const display = async label => (await read())[label].displayed;
  const point = (label,offset) => {
    const [x,y,,h] = initial[label].track;
    return [x+offset,y+h/2];
  };
  const cases = {};
  for (const [label, offsets] of Object.entries({
    Rows:[4,7,8,9,12,16,33,59.5,96,119,140,154.7,178.5,196,205],
    Gain:[4,7,8,9,10,11,12,13,14,15,16,33,59.5,96,119,140,154.7,178.5,196,200],
    'Source colour':[8,59.5,119,178.5,200],
  })) {
    cases[label] = [];
    for (const offset of offsets) {
      await b.click(point(label,offset));
      await settle(60);
      cases[label].push([offset, await display(label)]);
    }
  }

  const [start,mid,end,edge] = [59.5,154.7,178.5,237].map(offset => point('Rows',offset));
  const held = {};
  for (const [first,next] of [['left','left'],['none','left'],['none','none'],['left','none']]) {
    await b.js('r203Events.length=0');
    await b.move(start);
    await b.down(start);
    await settle(100);
    const values = [await display('Rows')];
    for (const [p,button] of [[mid,first],[end,next],[edge,next]]) {
      await b.move(p,{button,buttons:1});
      await settle(100);
      values.push(await display('Rows'));
    }
    await b.up(edge);
    await settle(100);
    values.push(await display('Rows'));
    held[first+'-'+next] = {values, events:await b.js('r203Events')};
  }

  await b.click(end);
  await settle(120);
  const afterTrack = (await read()).Rows;
  const [x,y,w,h] = afterTrack.input, p = [x+w/2,y+h/2];
  await b.js('r203Events.length=0');
  await b.move(p);
  await b.down(p,{clicks:1});
  await b.up(p,{clicks:1});
  const first = (await read()).Rows;
  await b.down(p,{clicks:2});
  await b.up(p,{clicks:2});
  await settle(100);
  const second = (await read()).Rows;
  const events = await b.js('r203Events');
  await b.key('Tab');
  await settle(100);
  const tab = await b.js('({label:document.activeElement.getAttribute("aria-label"),value:document.activeElement.value})');
  await b.key('Escape');
  await settle(100);
  const persisted = await copy('range-rows').catch(e=>({error:e.message}));
  return {sha256, metadata, initial, cases, held, double:{afterTrack, first, second, events}, tab, persisted};
}
