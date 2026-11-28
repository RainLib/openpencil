import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {setTimeout as pause} from 'node:timers/promises';

export const repo = process.env.R107_REPO ?? process.cwd();
const fromRepo = f => import(pathToFileURL(join(repo, f)).href);
export const {withChrome,until} = await fromRepo('tools/replay-layer-tree-browser.mjs');
export const {screenPng} = await fromRepo('tools/replay-editor-pixels.mjs');
export const {withDaemon,get} = await fromRepo('docs/testing/r60-slides-rail/harness.mjs');
export const sha = bytes => createHash('sha256').update(bytes).digest('hex');
export const mid = ([x,y,w,h]) => [x+w/2, y+h/2];
export const theme = 'dark';
export const penFont = 'https://fonts.gstatic.com/s/inter/v20/UcCo3FwrK3iLTfvlaQc78lA2.ttf';
export const cursorSprites = new Map();
export const round = x => Math.round(x*1000)/1000;
export const stable = async (b, n=55) => { await pause(n); await b.stable(); };

function readUI() {
  const midBox = e => {
    const custom = e.dataset?.opBounds?.split(',').map(Number);
    if (custom?.length===4) return [custom[0],custom[1],custom[2]-custom[0],custom[3]-custom[1]];
    const r=e.getBoundingClientRect(); return [r.x,r.y,r.width,r.height];
  };
  const label = e => e?.getAttribute('aria-label') || e?.title || e?.innerText?.trim() || '';
  const entry = e => ({id:e.dataset.opA11yId??null, label:label(e),role:e.getAttribute('role')||e.tagName.toLowerCase(),
    box:midBox(e), pressed:e.getAttribute('aria-pressed'),selected:e.getAttribute('aria-selected'),
    value:e.value??e.getAttribute('aria-valuetext')??null, disabled:e.disabled??(e.getAttribute('aria-disabled')==='true')});
  const on = e => {const [x,y,w,h]=midBox(e); return w>0 && h>0 && x>=0&&y>=0&&x<innerWidth&&y<innerHeight;};
  const buttons = [...document.querySelectorAll('button,[role=button],[role=menuitem],[role=tab]')].filter(on).map(entry);
  const rows = [...document.querySelectorAll('[role=treeitem]')].filter(on).map(entry);
  const fields = [...document.querySelectorAll('input,[role=textbox]')].filter(e=>on(e)&&midBox(e)[0]>innerWidth-240)
    .map(e=>({...entry(e), near:e.parentElement?.textContent?.trim()?.slice(0,50)??null}));
  const status = [...document.querySelectorAll('span,div')].filter(e=>/^[2-9] selected$/.test(e.textContent?.trim()) && on(e)).at(-1);
  const canvas = document.querySelector('canvas');
  return {view:[innerWidth,innerHeight,devicePixelRatio],offline:!navigator.onLine,
    theme:matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light',
    canvases:canvas?[{box:midBox(canvas),backing:[canvas.width,canvas.height]}]:[],buttons,rows,fields,
    status:status?.textContent?.trim()??null,active:label(document.activeElement),
    missingFont:document.body.innerText.includes('Failed to load font')};
}
export const ui = b => b.js(`(${readUI})()`);
export const button = async (b, key, role) => until(async()=> (await ui(b)).buttons.find(c=>
  (c.label===key || c.id===key) && (!role || c.role===role)), 'control '+key, 5000);
export const tap = async (b, key, role) => b.click(mid((await button(b,key,role)).box));

export async function setPenField(b, label, value, mod) {
  const pick = fields => fields.find(f => typeof label==='string' ? f.near===label : label(f));
  const f = await until(async() => pick((await ui(b)).fields), 'author field '+label);
  if (f.value === value) return;
  await b.click([f.box[0]+f.box[2]*.63,f.box[1]+f.box[3]/2]);
  const params={key:'a',code:'KeyA',modifiers:mod,windowsVirtualKeyCode:65};
  await b.cdp('Input.dispatchKeyEvent',{type:'rawKeyDown',...params,commands:['selectAll']});
  await b.cdp('Input.dispatchKeyEvent',{type:'keyUp',...params});
  await b.cdp('Input.insertText',{text:value});
  await b.key('Enter','Enter');
  await stable(b,85);
}

export async function cachePenFont(b) {
  const read = async () => b.js(`(async()=>{const r=await fetch(${JSON.stringify(penFont)});
    if (!r.ok) throw new Error('font '+r.status);
    const a=await r.arrayBuffer();const h= [...new Uint8Array(await crypto.subtle.digest('SHA-256',a))]
      .map(x=>x.toString(16).padStart(2,'0')).join('');
    return {url:r.url,byteLength:a.byteLength,sha256:h,cacheControl:r.headers.get('cache-control'),offline:!navigator.onLine};})()`);
  const online=await read();
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  const cached=await read();
  assert(cached.offline && !online.offline && cached.sha256===online.sha256 && cached.byteLength>800000);
  return {online,cached};
}

export const installAudit = b => b.js(`(() => {
  const audit=window.r107={events:[],copies:[]};
  for(const t of ['pointermove','pointerdown','pointerup','keydown','keyup','beforeinput','input','contextmenu','copy'])
    addEventListener(t,e=>audit.events.push({t,ms:Math.round(performance.now()*10)/10,
      trusted:e.isTrusted,key:e.key??null,code:e.code??null,x:e.clientX??null,y:e.clientY??null,
      buttons:e.buttons??null,button:e.button??null,shift:e.shiftKey??null,meta:e.metaKey??null,ctrl:e.ctrlKey??null,
      target:e.target?.id||e.target?.getAttribute?.('aria-label')||e.target?.nodeName||null,
      online:navigator.onLine,inputType:e.inputType??null,data:e.data??null}),true);
  if (location.origin==='https://app.pen.dev') for(const method of ['write','writeText']) {
    Clipboard.prototype[method]=async function(value) {
      const row={method,activation:navigator.userActivation.isActive,items:[]};
      row.items=method==='writeText'?[{type:'text/plain',data:value}]:await Promise.all(value.flatMap(item=>
        item.types.filter(t=>/text|json|pen/.test(t)).map(async type=>({type,data:await (await item.getType(type)).text()}))));
      audit.copies.push(row);
    };
  }
  return true;
})()`);

export function canvasInk(image, viewport, area) {
  const [w,h,d] = viewport;
  const roi=area??[63,145,w-238,h-180];
  const [x0,y0,x1,y1]=roi.map(a=>Math.round(a*d));
  const boxes = []; let band;
  const txt = {x:x1,y:y1,r:0,b:0,n:0};
  for(let y=Math.max(0,y0);y<Math.min(image.height,y1);y++) {
    let lo=x1, hi=0;
    for(let x=Math.max(0,x0);x<Math.min(image.width,x1);x++) {
      const [r,g,b]=image.pixel(x,y);
      // Half-coverage threshold for #CCC over #18181b excludes the lower
      // coverage pixel when CanvasKit puts an edge on a subpixel boundary.
      if(r>=115&&r<=207&&Math.abs(r-g)<=1&&Math.abs(g-b)<=2){lo=Math.min(lo,x);hi=Math.max(hi,x+1);}
      if(r>=190&&g>=70&&g<=135&&b>=92&&b<=167&&r-g>75&&b-g>=12) {
        txt.x=Math.min(txt.x,x);txt.y=Math.min(txt.y,y);txt.r=Math.max(txt.r,x+1);txt.b=Math.max(txt.b,y+1);txt.n++;
      }
    }
    if(hi-lo>=10*d){
      if(!band) band={x:lo,y,r:hi,b:y+1};
      else {band.x=Math.min(band.x,lo);band.r=Math.max(band.r,hi);band.b=y+1;}
    } else if(band) {
      if (band.b-band.y>=10*d)boxes.push(band);
      band=null;
    }
  }
  if(band&&band.b-band.y>=10*d)boxes.push(band);
  const xyxy=bb=>[bb.x/d,bb.y/d,bb.r/d,bb.b/d];
  return {roi,rectangles:boxes.map(xyxy),textInk:txt.n>10?{box:xyxy(txt),pixelCount:txt.n}:null};
}

// Actual isolated text-selection stroke. Pick its vertical color-run mode (not
// approximate glyph width, the position assumed by a viewport, or a label width).
export function selectedTextBox(image,[x,y],d,engine) {
  const origin=[Math.round(x*d),Math.round(y*d)];
  const primary=engine==='pen'?[61,153,255]:[59,130,246];
  const accent = (px,py) => {
    if(px<0||py<0||px>=image.width||py>=image.height) return false;
    return image.pixel(px,py).every((v,i)=>v===primary[i]);
  };
  const runs=(start,end,predicate)=>{
    const r=[];
    for(let i=start;i<end;i++)if(predicate(i)){if(r.at(-1)?.at(-1)===i-1)r.at(-1).push(i);else r.push([i]);}
    return r;
  };
  const yRuns=runs(origin[1]-2*d,origin[1]+24*d, yy=>{
    let degree=0;
    for(let xx=origin[0]+9*d;xx<origin[0]+110*d;xx++)if(accent(xx,yy))degree++;
    return degree>=51*d;
  });
  assert(yRuns.length>=2,'measure the outer top and bottom full length strokes '+JSON.stringify(yRuns));
  const middle=l=>(l[0]+l.at(-1)+1)/(2*d);
  const verticalProbe=Math.round(yRuns[0][0]+4.5*d);
  const xRuns=runs(origin[0]-2*d,origin[0]+118*d,xx=>{
    let degree=0;
    for(let yy=verticalProbe;yy<verticalProbe+2*d;yy++)if(accent(xx,yy))degree++;
    return degree>=2*d-1;
  }).filter(r=>r.length<=3*d);
  const left=xRuns.find(r=>Math.abs(middle(r)-x)<1.1), right=xRuns.filter(r=>middle(r)-x>50).at(-1);
  assert(left&&right,'measure the blank vertical strokes '+JSON.stringify(xRuns));
  return [middle(left),middle(yRuns[0]),middle(right),middle(yRuns.at(-1))];
}

export async function cursorAt(b, point, modifiers = 0, move=true) {
  if(move) await b.move(point,{modifiers});
  await stable(b,24);
  const raw=await b.js(`(()=>{const e = document.elementFromPoint(${point.join(',')});
    const canvas=document.querySelector('canvas');return {target:e?.id||e?.getAttribute('aria-label')||e?.tagName,
      element:e?getComputedStyle(e).cursor:null, canvas:canvas?getComputedStyle(canvas).cursor:null};})()`);
  const normalize = v => {
    if(!v?.includes('data:image')) return v;
    const digest=sha(v);
    const png=v.match(/data:image\/png;base64,([^"')]+)/)?.[1];
    if(png&&!cursorSprites.has(digest))cursorSprites.set(digest,Buffer.from(png,'base64'));
    return {kind:'custom',sha256:digest,fallback:v.slice(v.lastIndexOf(',')+1).trim(),sprite:png?`cursors/${digest}.png`:null};
  };
  return {point,modifiers, target:raw.target,element:normalize(raw.element),canvas:normalize(raw.canvas)};
}

export function assetRefs(events) {
  return events.filter(e=>e.method==='Network.responseReceived').flatMap(({params:{requestId,type,response}})=>{
    const {url, status, mimeType, headers,fromDiskCache}=response;
    const u=new URL(url);
    if (status<200||status>=400 || !((u.host==='app.pen.dev'&&(u.pathname==='/'||u.pathname.startsWith('/_next/static/')))
        ||u.host==='fonts.gstatic.com'|| (u.hostname==='127.0.0.1'&&(/\.wasm$|\.js$|^\/$/.test(u.pathname))))) return [];
    return [{requestId,type,url,status,mimeType,fromDiskCache,etag:Object.entries(headers).find(([n])=>n.toLowerCase()==='etag')?.[1]??null}];
  });
}
