#!/usr/bin/env node
// Anonymous Chrome scratch replay. Never signs in, sends, or edits while online.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [dir, lane='narrow', theme='dark'] = process.argv.slice(2);
const view = {narrow:[820,900,2], wide:[1298,1029,2]}[lane];
assert(dir && view && ['dark','light'].includes(theme), 'Usage: node pen-reference.mjs OUT narrow|wide dark|light');
const out = resolve(dir), tag = `${lane}-${theme}`;
await mkdir(out, {recursive:true});

function snapshot() {
  const box = e => {
    const r = e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(x=>Math.round(x*100)/100);
  };
  const shown = e => {
    const [x,y,w,h] = box(e);
    return w>0 && h>0 && x+w>0 && y+h>0 && x<innerWidth && y<innerHeight;
  };
  const edit = [...document.querySelectorAll('[contenteditable="true"]')]
    .find(e=>shown(e)&&box(e)[1]>innerHeight/2);
  if (!edit) return null;
  const chips = [...edit.querySelectorAll('[contenteditable="false"]')].filter(shown);
  const pathOf = node => {
    const path=[];
    while (node && node!==edit) {
      const p=node.parentNode;
      if (!p) return null;
      path.unshift([...p.childNodes].indexOf(node));
      node=p;
    }
    return node===edit?path:null;
  };
  const s=getSelection();
  const elements=[...document.querySelectorAll('input')].filter(e=>shown(e)&&box(e)[0]>innerWidth-229)
    .filter(e=>['X','Y','W','H'].includes(e.parentElement.innerText.trim()))
    .map(e=>[e.parentElement.innerText.trim(),e.value]);
  const text = node => {
    if (node.nodeType===Node.TEXT_NODE) return node.data;
    if (node.nodeType!==Node.ELEMENT_NODE || node.getAttribute('contenteditable')==='false') return '';
    return [...node.childNodes].map(text).join('');
  };
  const styleKeys=['backgroundColor','color','borderColor','borderWidth','borderRadius','padding',
    'fontSize','fontFamily','fontWeight','gap','lineHeight'];
  const segments=[];
  const layout=node=>{
    if (node.nodeType===Node.TEXT_NODE) {
      if(!node.data) return;
      const r=document.createRange();
      r.selectNodeContents(node);
      const bounds=[...r.getClientRects()].map(x=>[x.x,x.y,x.width,x.height].map(v=>Math.round(v*100)/100));
      segments.push({type:'text',value:node.data,rects:bounds});
    } else if (node.nodeType===Node.ELEMENT_NODE) {
      if(node.getAttribute('contenteditable')==='false') segments.push({type:'chip',value:node.innerText,rects:[box(node)]});
      else [...node.childNodes].forEach(layout);
    }
  };
  layout(edit);
  return {edit:box(edit), active:document.activeElement===edit, text:text(edit), rendered:edit.innerText,
    segments,
    caret: pathOf(s?.anchorNode)?{collapsed:s.isCollapsed,anchor:pathOf(s.anchorNode),offset:s.anchorOffset,
      focus:pathOf(s.focusNode),focusOffset:s.focusOffset,segment:s.anchorNode.nodeValue}:null,
    chips:chips.map(e=>{
      const css=getComputedStyle(e);
      return {text:e.innerText, box:box(e), tag:e.tagName, icon:!!e.querySelector('svg'), tab:e.tabIndex,
        styles:Object.fromEntries(styleKeys.map(k=>[k,css[k]]))};
    }), canvas:{count:document.body.innerText.match(/\b(\d+) selected\b/)?.[1]??null, inspector:elements}};
}

await withChrome(async b=>{
  await b.size(...view);
  await b.cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:theme}]});
  assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
  await until(()=>b.js(`Boolean(location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText) &&
    /untitled\\.pen/i.test(document.body.innerText) && document.querySelector('[aria-label="Add to context"]'))`)
    .catch(()=>false),'fresh anonymous Pen',25000).catch(async error=>{
      const ready=await b.js(`({url:location.href,title:document.title,
        text:document.body?.innerText.slice(0,500), context:!!document.querySelector('[aria-label="Add to context"]')})`);
      await writeFile(join(out,`${tag}-startup.json`),JSON.stringify(ready,null,2)+'\n');
      throw error;
    });
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await b.js('navigator.onLine'),false);
  if(theme==='light'){
    const button=expression=>until(()=>b.js(`(()=>{const el=${expression};if(!el)return null;
      const r=el.getBoundingClientRect();return r.width&&[r.x+r.width/2,r.y+r.height/2]})()`),'Pen Appearance');
    await b.click(await button(`document.querySelector('button[aria-label="Settings"]')`));
    await b.click(await button(`[...document.querySelectorAll('[role="dialog"] button')].find(e=>e.innerText.trim()==='Light')`));
    await until(()=>b.js(`!document.documentElement.classList.contains('dark')`),'actual Pen light theme');
    await b.key('Escape','Escape');
    await until(()=>b.js(`![...document.querySelectorAll('[role="dialog"]')].some(e=>e.innerText.startsWith('Settings'))`),'closed Settings');
  }
  const rootTheme=await b.js(`document.documentElement.classList.contains('dark')?'dark':'light'`);
  assert.equal(rootTheme,theme);
  await b.js(`window.r110=[]; for(const t of ['pointerdown','pointerup','keydown','keyup','beforeinput','input'])
    addEventListener(t,e=>{const row={t,key:e.key??null,in:e.inputType??null,trusted:e.isTrusted};r110.push(row);
      queueMicrotask(()=>row.prevented=e.defaultPrevented);},true)`);

  const trace={};
  const state=()=>b.js(`(${snapshot})()`);
  const take=async (name,png=false)=>{
    await b.stable();
    const row=trace[name]=await state();
    assert(row, name);
    if(png) await writeFile(join(out,`${tag}-${name}.png`),Buffer.from(await b.shot(),'base64'));
    return row;
  };
  const chipCaret=async ()=>{
    const chip=(await state()).chips.at(-1);
    assert(chip, 'inline selection chip');
    const [x,y,w,h]=chip.box;
    await b.click([x+w+5,y+h/2]);
    await b.stable();
  };
  const draftEnd=async ()=>{
    const [x,y,w,h]=(await state()).edit;
    await b.click([x+w-5,y+h/2]);
    await b.stable();
  };
  const insideText=async ()=>{
    const last=(await state()).segments.filter(s=>s.type==='text'&&s.value.trim()).at(-1)?.rects.at(-1);
    assert(last,'ordinary text to edit');
    const [x,y,w,h]=last;
    await b.click([x+w*.57,y+h/2]);await b.stable();
  };
  const key=async (key, windowsVirtualKeyCode)=>{
    for(const type of ['rawKeyDown','keyUp']) await b.cdp('Input.dispatchKeyEvent',
      {type,key,code:key,windowsVirtualKeyCode});
  };
  const edit=async text=>{await b.cdp('Input.insertText',{text});await b.stable();};
  const [w,h]=view, base=[Math.round(w*.43),Math.round(h*.36)];
  const a=[base[0]+50,base[1]+30], other=[base[0]+124,base[1]+105];
  const second=[other[0]+29,other[1]+20], blank=[w*.23,h*.65];
  const meta=await b.js('navigator.platform.includes("Mac")')?4:2;
  const activeInspector=row=>row.canvas.inspector.some(([k])=>k==='X');
  let error;
  try {
    await b.key('r','KeyR');
    await b.drag(base,[base[0]+100,base[1]+60]);
    const single=await take('single',true);
    assert(single.chips[0]?.text==='Rectangle'&&activeInspector(single));
    const [x,y,cw,ch]=single.chips[0].box;
    await b.click([x+cw/2,y+ch/2]); await take('chip-body-click');
    await chipCaret(); await take('before-empty');
    await key('Delete',46); await take('forward-delete-empty');
    await key('Backspace',8);
    const removed=await take('remove-empty',true);
    assert(!removed.chips.length&&removed.active);
    assert.deepEqual(removed.canvas,single.canvas);
    await key('Backspace',8); await take('repeat-empty');
    await edit('draft AB'); await take('insert-after-remove');
    await b.click(a); await take('same-selection-click');
    await b.click(blank); await take('clear-selection');
    await b.click(a); await take('reselect-single',true);
    await b.click(blank); await take('clear-with-live-chip');

    await b.click(blank); await b.key('r','KeyR');
    await b.drag(other,[other[0]+58,other[1]+40]);
    await b.click(a); await b.click(second,{modifiers:8});
    const multi=await take('multi',true);
    assert(multi.canvas.count==='2'&&multi.chips.some(c=>c.text==='2 nodes'));
    await insideText(); await take('ordinary-caret');
    await key('Backspace',8); await take('ordinary-backspace');
    await chipCaret(); await take('multi-caret-start');
    await key('Backspace',8); await take('remove-multi-with-text',true);
    await b.key('z','KeyZ',meta); await take('draft-undo');
    if(process.env.R110_MULTI_CLEAR==='1') {
      await draftEnd();
      await b.key('a','KeyA',meta);
      await key('Backspace',8);
      await key('Backspace',8);
      const start=await take('focused-empty-multi',true);
      assert(start.active&&start.canvas.count==='2'&&!start.chips.length,'focused empty draft, two canvas layers');
      await b.click(blank);
      await take('first-blank-after-empty-multi',true);
    }
    await b.click(second,{modifiers:8}); await take('selection-change-after-remove');

    // A real select-all determines whether a text range includes the token.
    // No DOM selection API is used to fabricate the caret or range.
    await b.click(blank); await b.click(a); await draftEnd();
    await b.key('a','KeyA',meta); await take('draft-select-all');
    await key('Backspace',8); await take('backspace-range',true);

    // Typing after a live token can make it an authored part of the draft.
    // Probe that lifecycle separately from simply selecting with existing text.
    await b.click(blank); await b.click(a); await chipCaret();
    await edit(' tail'); await take('type-after-chip',true);
    await b.click(blank); await take('clear-after-typing');
    await b.click(second); const next=await take('new-live-with-previous-chip',true);
    if(next.chips.length>1){
      const [x,y,w,h]=next.chips[0].box;
      await b.click([x+w/2,y+h/2]);await take('old-chip-range');
      await key('Backspace',8);await take('remove-only-previous-chip',true);
    }
  } catch(e) {error=e;}
  const events=await b.js('r110');
  assert(events.length>20&&events.every(e=>e.trusted));
  assert.equal(await b.js('navigator.onLine'),false);
  const asset=await b.js(`performance.getEntriesByType('resource').map(e=>new URL(e.name).pathname)
    .find(p=>/\\/page-[a-z0-9]+\\.js$/i.test(p))?.split('/').at(-1)??null`);
  await writeFile(join(out,`${tag}.json`),JSON.stringify({view,theme,rootTheme,asset,trace,events,error:error?.message},null,2)+'\n');
  console.log(tag, Object.fromEntries(Object.entries(trace).map(([k,v])=>[k,[v.chips.map(c=>c.text),v.text,v.canvas.count,v.active]])));
  if(error)throw error;
});
