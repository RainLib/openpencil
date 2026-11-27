#!/usr/bin/env node
// Public reference. Normal clicks and text entry in a disposable, offline guest draft.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';
import {leadingMatrix,inkRows} from './replay-auto-leading-common.mjs';

const [,,out]=process.argv;
assert.ok(out,'Usage: node tools/replay-auto-leading-pen.mjs OUTPUT');
await mkdir(out,{recursive:true});
await withChrome(async ({cdp,js,size,click,key,drag,shot,stable,events})=>{
  const anchor=[530,308];
  const modes=['Auto width','Auto height','Fixed size'];
  const trace=[];
  const warmInter=process.env.OPENPENCIL_R29_WARM_INTER==='1';
  let offline=false;
  const write=()=>writeFile(join(out,'pen-leading.ndjson'),trace.map(r=>JSON.stringify(r)).join('\n')+'\n');
  const at=({box:[x,y,w,h]})=>[x+w*.62,y+h/2];
  await size(1298,1029);
  await cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(async()=>{
    try{return await js('document.readyState==="complete" && !!document.querySelector("canvas") && Array.from(document.querySelectorAll("button")).some(e=>e.textContent.trim()==="Sign In") && new URL(location.href).searchParams.has("d")');}
    catch{return false;}
  },'fresh anonymous editor',25000);
  const scratch=await js('location.href');
  assert.match(scratch,/^https:\/\/app\.pen\.dev\/\?d=/);
  await js('document.fonts.ready.then(()=>true)');
  const goOffline=async()=>{
    await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
    await until(()=>js('!navigator.onLine'),'offline guest scratch');
    offline=true;
  };
  if(!warmInter)await goOffline();
  const guard=async()=>assert.equal(await js(
    (offline?'!navigator.onLine && ':'')+'location.href==='+JSON.stringify(scratch)+
    ' && Array.from(document.querySelectorAll("button")).some(e=>e.textContent.trim()==="Sign In")'),true);
  const buttons=label=>js(`Array.from(document.querySelectorAll('button')).filter(e=>
    [e.textContent.trim(),e.getAttribute('aria-label'),e.title].includes(${JSON.stringify(label)}) &&
    e.getBoundingClientRect().left>=0 && e.getBoundingClientRect().width>0).map(e=>{
      const r=e.getBoundingClientRect();return {box:[r.x,r.y,r.width,r.height]};
    })`);
  const press=async label=>{
    await guard();await click(at(await until(async()=> (await buttons(label))[0],label)));await stable();
  };
  const layers=()=>js(`Array.from(document.querySelectorAll('[role=treeitem]'),e=>{
    const r=e.getBoundingClientRect();return {label:e.getAttribute('aria-label'),
      selected:e.getAttribute('aria-selected')==='true',box:[r.x,r.y,r.width,r.height]};
  })`);
  if(!(await buttons('Layers')).length)await press('Sidebar');
  await until(async()=> (await buttons('Frame'))[0]?.box[0]>=390,'tool rail is docked');
  await press('Layers');
  await until(()=>js('!!document.querySelector("[role=tree]")'),'Layers');
  assert.deepEqual(await layers(),[],'Only an empty anonymous editor may be used');
  await press('Frame');
  await drag([462,211],[1008,557]);
  assert.deepEqual((await layers()).map(r=>r.label),['Frame 1']);
  await js(`(()=>{
    const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
    const read=e=>e&&({tag:e.tagName,role:e.getAttribute('role'),label:e.getAttribute('aria-label')||e.title||null,
      text:e.textContent.trim().replace(/\\s+/g,' ').slice(0,64),value:e.matches('input')?e.value:null,
      disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',box:box(e)});
    const pane=e=>{const [x,y,w,h]=box(e);return x>=1067&&x<1290&&y>=52&&w>0&&h>0&&getComputedStyle(e).visibility==='visible';};
    window.r29Read=()=>({
      controls:[...document.querySelectorAll('input,button,[role=combobox]')].filter(pane).map(read),
      headings:[...document.querySelectorAll('h1,h2,h3,h4,div,span,label')].filter(e=>e.childElementCount===0&&pane(e)&&
        ['Position','Dimensions','Typography','Line height'].includes(e.textContent.trim())).map(read),
      focus:read(document.activeElement===document.body?null:document.activeElement),
    });
    window.r29Events=[];
    for(const type of ['pointerdown','keydown','input','focusin','focusout'])document.addEventListener(type,e=>{
      if(e.isTrusted)window.r29Events.push({type,key:e.key??null,data:e.data??null,meta:e.metaKey??null,
        target:e.target.tagName,role:e.target.getAttribute('role'),t:+performance.now().toFixed(2)});
    },true);
  })()`);
  const inspect=()=>js('window.r29Read()');
  const section=(p,label)=>p.headings.find(e=>e.text===label)?.box[1];
  const getFields=p=>{
    const range=(label,low,high)=>p.controls.filter(e=>e.tag==='INPUT'&&e.box[1]>=section(p,label)+low&&e.box[1]<section(p,label)+high);
    const [w,h]=range('Dimensions',12,42).sort((a,b)=>a.box[0]-b.box[0]);
    const [x,y]=range('Position',16,54).sort((a,b)=>a.box[0]-b.box[0]);
    const [line,spacing]=range('Line height',10,32).sort((a,b)=>a.box[0]-b.box[0]);
    const font=range('Typography',40,74).find(e=>e.box[0]>1150);
    assert.ok(w&&h&&font&&line&&spacing,'rendered W/H and typography fields');
    return {w,h,font,line,spacing,x,y};
  };
  const set=async (field,value)=>{
    await guard();
    const e=getFields(await inspect())[field];
    assert.equal(e.disabled,false,field+' must accept input');
    if(e.value===String(value))return;
    await click(at(e));
    assert.deepEqual((await inspect()).focus?.box,e.box,field+' acquired the actual input');
    await key('a','KeyA',4);
    await cdp('Input.insertText',{text:String(value)});
    await key('Enter');
    await stable();
    assert.equal(getFields(await inspect())[field].value,String(value));
  };
  const capture=async spec=>{
    await guard();await stable();
    const panel=await inspect();
    const fields=getFields(panel);
    const labelControls=panel.controls.filter(e=>e.box[1]>=section(panel,'Typography')&&e.box[1]<section(panel,'Typography')+69&&e.tag!=='INPUT');
    const selected=(await layers()).find(e=>e.selected);
    const screenshot=await shot();
    const image=screenPng(screenshot);
    assert.deepEqual([image.width,image.height],[2596,2058]);
    const y=211+Number(fields.y?.value??97), x=462+Number(fields.x?.value??68);
    assert.ok(Math.abs(x-anchor[0])<=1 && Math.abs(y-anchor[1])<=1,JSON.stringify(fields));
    const pixels=inkRows(image,[x,y],Number(fields.w.value),Number(fields.h.value),2);
    const name=spec.keep||process.env.OPENPENCIL_R29_ALL_SHOTS==='1'?spec.id+'.png':null;
    if(name)await writeFile(join(out,name),Buffer.from(screenshot,'base64'));
    trace.push({stage:'case',...spec,observed:{
      width:Number(fields.w.value),height:Number(fields.h.value),heightReadOnly:fields.h.disabled,
      fontSize:Number(fields.font.value),lineHeight:fields.line.value,spacing:fields.spacing.value,
      fonts:labelControls.map(e=>({label:e.label,text:e.text,box:e.box})),selectedLayer:selected?.label??null,
      textOrigin:[x,y],inputs:fields,
    },pixels,screenshot:name});
    await write();
    assert.equal(pixels.bands.length,spec.count,'number of painted ink bands in '+spec.id);
    assert.equal(fields.h.disabled,true);
    assert.equal(Number(fields.w.value),spec.width);
    assert.equal(Number(fields.font.value),spec.size);
    assert.equal(fields.line.value,spec.explicit?'150%':'Auto');
    console.log(spec.id,'W='+fields.w.value,'H='+fields.h.value,'ink top='+pixels.bands.map(b=>b.top).join(','));
  };
  const pattern=process.env.OPENPENCIL_R29_MATCH;
  const moreSizes=[8,9,10,11,13,14,15,17,18,19,20,21,22,23,25,27,31,32,36,48].map(size=>({
    id:size+'-hard-3-auto',size,count:3,wrap:'hard',explicit:false,content:'Studio\nStudio\nStudio',width:210,
    keep:[13,17,20,27,48].includes(size),
  }));
  const tests=(process.env.OPENPENCIL_R29_EXTENDED==='1'?moreSizes:leadingMatrix())
    .filter(spec=>!pattern||new RegExp(pattern).test(spec.id));
  assert.ok(tests.length);
  const erase=async()=>{
    const row=(await layers()).find(r=>r.label!=='Frame 1');
    await click(at(row));
    await cdp('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'Backspace',code:'Backspace',windowsVirtualKeyCode:8});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Backspace',code:'Backspace',windowsVirtualKeyCode:8});
    await until(async()=>(await layers()).length===1,'delete own temporary text only');
  };
  if(warmInter){
    // The app loads the advertised public Inter font lazily, when the first
    // text object exists. Warm it through ordinary anonymous editing, then
    // disconnect the disposable draft before taking the matrix.
    await press('Text');
    await click(anchor);
    await cdp('Input.insertText',{text:'Studio notes'});
    await key('Escape');
    const isInter=url=>/^https:\/\/fonts\.gstatic\.com\/s\/inter\//.test(url);
    const response=()=>events.filter(e=>e.method==='Network.responseReceived'&&e.params.response.status===200&&isInter(e.params.response.url))
      .filter(e=>events.some(done=>done.method==='Network.loadingFinished'&&done.params.requestId===e.params.requestId));
    await until(()=>response().find(e=>e.params.response.url.endsWith('.ttf')),'completed public Inter TTF response',19000);
    for(const receipt of response()){
      const body=await cdp('Network.getResponseBody',{requestId:receipt.params.requestId});
      assert.equal(body.base64Encoded,true);
      const bytes=Buffer.from(body.body,'base64');
      const sha256=createHash('sha256').update(bytes).digest('hex');
      trace.push({stage:'public-font-response',url:receipt.params.response.url,status:receipt.params.response.status,
        mimeType:receipt.params.response.mimeType,resourceType:receipt.params.type,byteLength:bytes.length,sha256});
      if(receipt.params.response.url.endsWith('.ttf')&&process.env.OPENPENCIL_R29_FONT_BYTES_DIR){
        const fontDir=process.env.OPENPENCIL_R29_FONT_BYTES_DIR;
        await mkdir(fontDir,{recursive:true});
        await writeFile(join(fontDir,sha256+'.ttf'),bytes);
      }
    }
    await stable();
    await goOffline();
    await erase();
  }
  trace.push({stage:'environment',observed:await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches,offline:!navigator.onLine})'),
    warmInter});
  for(const spec of tests){
    await press('Text');
    await click(anchor);
    await cdp('Input.insertText',{text:spec.content});
    await key('Escape');
    const row=await until(async()=>(await layers()).find(e=>e.label!=='Frame 1'),'public layer for inserted text',8000);
    const label=row.label.replace(/\s+/g,' ');
    assert.ok(label===spec.content.replace(/\s+/g,' ')||
      (spec.wrap==='hard'&&label===spec.content.split('\n')[0]),label);
    await click(at(row));
    await until(async()=> (await inspect()).controls.some(e=>modes.includes(e.label)),'Text Layout');
    await set('font',spec.size);
    await press('Auto height');
    await set('w',spec.width);
    await set('line',spec.explicit?'150%':'Auto');
    if(process.env.OPENPENCIL_R29_FONT_MENU==='1'){
      await press('Inter');
      const menu=await js(`Array.from(document.querySelectorAll('input,[role=option],[role=listbox],button')).filter(e=>{
        const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&r.top>625&&r.left>820&&getComputedStyle(e).visibility==='visible';
      }).map(e=>({tag:e.tagName,type:e.type,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),placeholder:e.placeholder,text:e.textContent.trim().slice(0,70)})).slice(0,180)`);
      await writeFile(join(out,'font-menu.json'),JSON.stringify(menu,null,2)+'\n');
      await writeFile(join(out,'font-menu.png'),Buffer.from(await shot(),'base64'));
      if(process.env.OPENPENCIL_R29_TRY_LOCAL_FONT==='1'){
        await cdp('DOM.enable');
        await cdp('DOM.getDocument');
        await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
        await press('Add custom fonts');
        const start=events.length;
        await press('Import font file');
        let dialog;
        try{dialog=await until(()=>events.slice(start).find(e=>e.method==='Page.fileChooserOpened'),'public local font chooser',1900);}
        catch{/* A visible account gate or offline UI is still useful evidence. */}
        const visible=()=>js(`Array.from(document.querySelectorAll('button,[role=dialog],[role=alert],input')).filter(e=>{
          const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&r.right>0&&r.bottom>0&&getComputedStyle(e).visibility==='visible';
        }).map(e=>({tag:e.tagName,role:e.getAttribute('role'),title:e.getAttribute('aria-label'),text:e.innerText?.trim().slice(0,100),
          placeholder:e.getAttribute('placeholder'),value:e.matches('input')?e.value:null})).filter(e=>e.role==='dialog'||e.role==='alert'||/font|sign in|account|upload/i.test((e.text??'')+' '+(e.placeholder??'')))`);
        const attempt={chooser:dialog?{mode:dialog.params.mode,hasBackendNodeId:!!dialog.params.backendNodeId}:null,before:await visible()};
        await writeFile(join(out,'local-font-path.png'),Buffer.from(await shot(),'base64'));
        if(dialog){
          await guard();
          try{
            await cdp('DOM.setFileInputFiles',{backendNodeId:dialog.params.backendNodeId,files:[
              fileURLToPath(new URL('../crates/op-host-native/assets/Roboto-Regular.ttf',import.meta.url)),
            ]});
            await stable();
          }catch(e){attempt.fileInputError=String(e.message);}
          attempt.after=await visible();
          await writeFile(join(out,'local-font-fed.png'),Buffer.from(await shot(),'base64'));
        }
        await writeFile(join(out,'local-font-path.json'),JSON.stringify(attempt,null,2)+'\n');
        await press('Cancel');
      }
      await key('Escape');
    }
    await capture(spec);
    await erase();
  }
  trace.push({stage:'trusted-events',events:await js('window.r29Events')});
  await write();
});
