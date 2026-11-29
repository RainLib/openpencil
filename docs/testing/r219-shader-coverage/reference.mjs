// Compare real Pen authoring without using an account, a private file, or an API.
import assert from 'node:assert/strict';
import {mkdir,writeFile,readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {gated,origin,sha} from '../r210-pen-gallery-actions/network.mjs';
import {browserUi,small} from '../r210-pen-gallery-actions/ui.mjs';
import {installClipboard,selectedNodes} from '../r210-pen-gallery-actions/clipboard.mjs';

const [capture,out,lane='wide']=process.argv.slice(2);
assert(capture&&out&&['wide','compact'].includes(lane),'CAPTURE OUTPUT [wide|compact]');
const family='Brush Impasto — Shader only';
const view=lane==='wide'?[1298,900,2]:[820,760,2];
const drag=lane==='wide'?[[460,230],[692,430]]:[[105,174],[330,350]];
const assets=JSON.parse(await readFile(join(capture,'assets-receipt.json'),'utf8')).rows;
const locate=(name,label)=>{
  const asset=assets.find(r=>r.name===name);
  assert(asset?.sha256);
  return {name:label,origin,path:'/goodies/shader-library/'+asset.className+'/'+asset.name,
    types:['Fetch','XHR'],sha256:asset.sha256};
};
const approved=[
  locate('brush-impasto.glsl','source'),
  locate('brush-impasto.pen.json','example'),
  {name:'poster',origin:'https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com',
    path:'/goodies/shader-library/images/a7b7a4d32977d76dd6f2.webp',types:['Image']},
];
await mkdir(out,{recursive:true});
const result={lane,view,source:approved[0].sha256};
await withChrome(async b=>{
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  const u=browserUi(b,[small,family]);
  const network=await gated(b,approved);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+installClipboard+')()'});
  await b.cdp('Page.navigate',{url:origin+'/'});
  try {
    await until(()=>b.js('location.origin==="https://app.pen.dev"&&location.pathname==="/"&&/Sign In/.test(document.body?.innerText)&&/untitled[.]pen/i.test(document.body.innerText)&&!!document.querySelector("canvas")'),
      'fresh signed-out scratch',25000);
    await u.choose('Command palette');
    network.lock();
    const mod=await b.js('navigator.platform.includes("Mac")?4:2');
    const frame=async name=>{
      await u.settle(240);
      const bytes=Buffer.from(await b.shot(),'base64');
      await writeFile(join(out,lane+'-'+name+'.png'),bytes);
      return screenPng(bytes.toString('base64'));
    };
    const selected=()=>u.find(s=>s.layers.find(x=>x.selected==='true'),'selected scratch shape');
    if(lane==='compact'&&(await u.read()).buttons.some(x=>x.label==='Layers'&&x.hit))await u.button('Sidebar');
    await u.button('Rectangle');
    await b.drag(...drag);
    const properties=(await u.read()).buttons.find(x=>x.hit&&x.icon?.includes('panel-right-open'));
    if(properties&&!(await u.read()).effect)await u.click(properties);
    await u.keepLayers();
    await selected();
    const before=await frame('before-content-effect');
    network.mark('content effect');
    await u.openGoodies();
    await u.command(family,'Apply Shader Effect',await u.hover(family));
    const shader=await u.find(s=>!s.goodies&&s.effect?.text.includes('brush-impasto.glsl')&&s.effect,
      'Pen added its supported effect',12000);
    await selected();
    const after=await frame('after-content-effect');
    const [[left,top],[right,bottom]]=drag;
    let changed=0;
    for(let y=1;y<=7;y++)for(let x=1;x<=9;x++){
      const a=Math.floor(2*(left+(right-left)*x/10));
      const z=Math.floor(2*(top+(bottom-top)*y/8));
      if(before.pixel(a,z).some((v,i)=>Math.abs(v-after.pixel(a,z)[i])>6))changed++;
    }
    assert(changed>5,'the reference effect changed interior artwork pixels');
    const i=await b.js('r210Clipboard.writes.length');
    await b.key('c','KeyC',mod);
    const write=await until(()=>b.js(`r210Clipboard.writes[${i}]`),'isolated rich-layer copy',5500).catch(()=>null);
    const effect=write&&selectedNodes(write)?.[0]?.effect;
    result.effect={label:shader.text,changed,samples:63,wire:effect??null};
    await b.click(lane==='wide'?[570,645]:[500,494]);
    await u.find(s=>s.layers.every(x=>x.selected!=='true'),'no selection');
    network.mark('editable example');
    await u.openGoodies();
    await u.command(family,'Use Shader Example',await u.hover(family));
    const inserted=await u.find(s=>s.layers.find(x=>x.selected==='true'&&x.label.includes(family)),
      'Pen selected the original example root',14000);
    await frame('editable-content-example');
    result.example={label:inserted.label,geometry:(await u.read()).geometry};
  }catch(error){
    result.failure=error.message;
    result.state=await u.state();
    await writeFile(join(out,lane+'-failure.png'),Buffer.from(await b.shot(),'base64'));
    throw error;
  }
  finally{
    result.network=await network.result();
    await writeFile(join(out,lane+'-reference.json'),JSON.stringify(result,null,2)+'\n');
  }
});
assert(result.network.responses.some(r=>r.asset==='source'&&r.status===200&&r.sha256===approved[0].sha256));
assert(result.network.responses.some(r=>r.asset==='example'&&r.status===200&&r.sha256===approved[1].sha256));
