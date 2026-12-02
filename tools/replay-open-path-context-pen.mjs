// Observe only the owned, offline scratch and intercept outgoing writes in-page.
// Every text/key/menu operation still enters through the actual guest editor.
import assert from 'node:assert/strict';
import {mkdir,readdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until} from './replay-layer-tree-browser.mjs';

const pause=ms=>new Promise(r=>setTimeout(r,ms));

export async function probePathContextReference({log,save,rows,guard,click,cdp,js,size,key,move,out,
  root,nested,rectangle,settle,at,select,inspect,context,information,sections,disclose}){
  await guard();
  await js(`(()=>{
    const address=location.href;
    const scope=()=>location.href===address&&!navigator.onLine;
    const writes=window.r74Writes=[];
    const outgoing={
      writeText: async text=>{
        if(!scope())throw Error('outside the owned scratch');
        writes.push({types:['text/plain'],text,activation:navigator.userActivation.isActive});
      },
      write: async items=>{
        if(!scope())throw Error('outside the owned scratch');
        const activation=navigator.userActivation.isActive;
        for(const item of items){
          const text=item.types.includes('text/plain')?await (await item.getType('text/plain')).text():null;
          writes.push({types:item.types,text,activation});
        }
      },
    };
    Object.defineProperty(navigator,'clipboard',{value:outgoing,configurable:true});
    document.addEventListener('copy',e=>e.preventDefault(),true);
    const dispatch=document.execCommand.bind(document);
    document.execCommand=(name,...args)=>['copy','cut','paste'].includes(name.toLowerCase())?false:dispatch(name,...args);
  })()`);
  const capture=async(stage,extra={})=>{
    const pane=await inspect();const viewport=await js('[innerWidth,innerHeight,devicePixelRatio]');
    await log('r74-'+stage,{viewport,selected:(await rows()).filter(r=>r.selected==='true'),pane,...extra});
    await save('r74-'+stage);return pane;
  };
  const replace=async text=>{
    await cdp('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'a',code:'KeyA',modifiers:4,commands:['selectAll']});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'a',code:'KeyA',modifiers:4});
    await cdp('Input.insertText',{text});
  };
  const menu=()=>js(`Array.from(document.querySelectorAll('[role=menuitem]'),e=>{
    const r=e.getBoundingClientRect();return {text:e.textContent.trim(),disabled:e.getAttribute('aria-disabled'),box:[r.x,r.y,r.width,r.height]};
  }).filter(e=>e.box[2]>0&&e.box[3]>0)`);
  const copy=async (tag,target)=>{
    await guard();
    const row=(await rows()).find(r=>r.label===target.label&&r.level===target.level);
    await click([row.box[0]+134,row.box[1]+row.box[3]/2],{button:'right'});
    const start=await until(async()=> (await menu()).find(e=>e.text==='Copy as'),'Copy as submenu');
    await move(at(start));
    const item=await until(async()=> (await menu()).find(e=>e.text==='Copy as JSON'),'Copy as JSON item');
    const count=await js('r74Writes.length');await click(at(item));await settle();
    const data=await until(async()=>js('r74Writes['+count+']??null'),'actual outgoing Copy as JSON payload');
    assert.equal(data.activation,true);assert.ok(data.text);
    const value=JSON.parse(data.text);
    await writeFile(join(out,'r74-'+tag+'-copy.json'),data.text);
    await log('r74-'+tag+'-copy',{types:data.types,keys:Object.keys(value),bytes:Buffer.byteLength(data.text)});
  };

  // First measure both widths before any notes change automatic disclosure.
  for(const [w,h] of [[1298,1029],[820,700]]){
    await size(w,h,2);await settle();
    for(const [kind,target] of [['root',root],['nested',nested]]){
      await select(target);const closed=await capture(w+'-'+kind+'-empty');
      assert.equal(context(closed).expanded,'false');
      await disclose(true);const open=await capture(w+'-'+kind+'-opened');
      assert.equal(information(open).box[3],56);
      assert.ok(sections(open).Context.height>sections(closed).Context.height);
      await disclose(false);
    }
  }
  for(const [w,h] of [[1298,1029],[820,700]]){
    await size(w,h,2);await settle();
    for(const [kind,target] of [['root',root],['nested',nested]]){
      const tag=w+'-'+kind;
      await select(target);await disclose(true);
      const field=information(await inspect());await click(at(field));
      const note='R74 '+kind+' '+w+'\nSecond line 中文';
      if(w===1298){
        await replace(note.split('\n')[0]);
        await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13,text:'\r',unmodifiedText:'\r'});
        await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
        await cdp('Input.insertText',{text:'Second line 中文'});await settle();
        const withEnter=await capture(tag+'-enter');
        await log('r74-'+tag+'-enter-result',{value:information(withEnter)?.value??null});
      }
      await replace(note);await settle();
      assert.equal(information(await capture(tag+'-typed')).value,note);
      await key('Escape');await settle();
      await capture(tag+'-escape');
      await select(rectangle);await pause(850);await select(target);await disclose(true);
      const after=await capture(tag+'-selected-again',{escapedDraft:note});
      // A second known note is intentionally committed, independently of
      // whether Escape kept or canceled the first draft on this build.
      await click(at(information(after)));await replace(note+'\nSaved candidate');
      await click([sections(await inspect()).Alignment.x+125,sections(await inspect()).Alignment.y+13]);
      await pause(850);await select(rectangle);await select(target);await disclose(true);
      assert.equal(information(await capture(tag+'-committed')).value,note+'\nSaved candidate');
      await copy(tag,target);
    }
  }

  // Report the actual top bar. Only attempt a recognized public download
  // control; never open an OS dialog or route to a different document.
  await size(1298,1029,2);await settle();await guard();
  const top=await js(`Array.from(document.querySelectorAll('button,[role=button]'),e=>{
    const r=e.getBoundingClientRect();return {label:e.getAttribute('aria-label')||e.title||e.textContent.trim(),
      popup:e.getAttribute('aria-haspopup'),box:[r.x,r.y,r.width,r.height]};
  }).filter(e=>e.box[1]<52&&e.box[2]>0&&e.box[3]>0)`);
  const trigger=top.find(e=>/^(File|Main menu|Menu)$/i.test(e.label))??top.find(e=>e.box[0]<65&&e.popup==='menu');
  if(trigger){await click(at(trigger));await settle();}
  const choices=await menu();
  await capture('file-choices',{top,trigger,choices});
  const download=choices.find(e=>/^(Download|Export|Save)( as)?( a)? \.?pen( file)?$/i.test(e.text)&&e.disabled!=='true');
  if(download){
    const dir=resolve(out,'downloads');await mkdir(dir,{recursive:true});
    await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:dir});
    await click(at(download));await settle();
    const files=await readdir(dir);
    for(const name of files.filter(n=>n.endsWith('.pen'))){
      const bytes=await readFile(join(dir,name));
      await log('r74-pen-download',{name,bytes:bytes.length,containsSyntheticNote:bytes.includes(Buffer.from('Saved candidate'))});
    }
    if(!files.some(n=>n.endsWith('.pen')))await log('r74-save-unverified',{download,files});
  } else await log('r74-save-unverified',{reason:'No explicit .pen download item exposed by the anonymous scratch',choices});

  // A clean browser reload of only this owned URL, with the network still
  // offline. It is not a file reopen. Do not reconnect if boot is blocked.
  await log('r74-trusted-before-reload',{events:await js('r50Input')});
  await key('Escape');await guard();
  await cdp('Page.reload',{ignoreCache:false});
  const editor=await until(()=>js('!navigator.onLine && document.readyState==="complete" && !!document.querySelector("canvas")').catch(()=>false),
    'offline scratch boot',6000).catch(()=>false);
  const sameScratch=await guard().then(()=>true,()=>false);
  const rect=label=>js(`(()=>{const e=Array.from(document.querySelectorAll('button')).find(x=>x.getAttribute('aria-label')===${JSON.stringify(label)}||x.textContent.trim()===${JSON.stringify(label)});if(!e)return null;const r=e.getBoundingClientRect();return r.width>0?[r.x+r.width/2,r.y+r.height/2]:null;})()`);
  if(editor&&sameScratch){
    if(!await rect('Layers')){const sidebar=await rect('Sidebar');if(sidebar){await click(sidebar);await settle();}}
    const layers=await rect('Layers');if(layers){await click(layers);await settle();}
  }
  const status=await js(`({online:navigator.onLine,canvas:!!document.querySelector('canvas'),
    layerCount:document.querySelectorAll('[role=treeitem]').length,
    offlineError:/ERR_INTERNET_DISCONNECTED|no internet/i.test(document.body?.innerText??'')})`).catch(()=>null);
  const values=[];
  if(sameScratch&&status?.layerCount){
    for(const [kind,target] of [['root',root],['nested',nested]]){
      const info=await js(`(()=>{const e=Array.from(document.querySelectorAll('[role=treeitem]')).find(e=>e.getAttribute('aria-label')===${JSON.stringify(target.label)}&&Number(e.getAttribute('aria-level'))===${target.level});if(!e)return null;const r=e.getBoundingClientRect();return [r.x+135,r.y+r.height/2];})()`);
      if(!info)continue;
      await click(info);await settle();
      if(!await js(`!!document.querySelector('textarea[placeholder="Context information"]')`)){
        const contextButton=await rect('Context');if(contextButton){await click(contextButton);await settle();}
      }
      const value=await js(`document.querySelector('textarea[placeholder="Context information"]')?.value??null`);
      values.push({kind,value});
    }
  }
  const notesVerified=values.length===2&&values.every(({kind,value})=>value==='R74 '+kind+' 820\nSecond line 中文\nSaved candidate');
  await log('r74-offline-reload',{editor,status,sameScratch,values,notesVerified});
  await save('r74-offline-reload');
}
