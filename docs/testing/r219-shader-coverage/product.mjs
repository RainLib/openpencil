// Render the official implicit-content Shader in both editor paint stages.
import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {lanes,mediaHost,mid,runLane,stagedFixture} from '../r218-catalog-release/browser-kit.mjs';
import {sha} from '../r137-linear-box/model.mjs';

const [outArg,bundleArg,daemonArg,capture,wanted]=process.argv.slice(2);
assert(outArg&&bundleArg&&daemonArg&&capture&&(!wanted||wanted in lanes),'OUTPUT PACKAGE DAEMON CAPTURE [wide|compact]');
const out=resolve(outArg),bundle=resolve(bundleArg),fixture=join(out,'content-fixture.op');
process.env.OPENPENCIL_REPLAY_DAEMON=resolve(daemonArg);
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const input=JSON.parse(await readFile(join(capture,'assets-receipt.json'),'utf8')).rows;
const digest=input.find(row=>row.name==='brush-impasto.glsl')?.sha256;
assert(digest);
const origin='https://app.pen.dev';
const path='/goodies/shader-library/';
const program=path+'assets/brush-impasto.glsl';
const example=path+'examples/brush-impasto.pen.json';
const poster=path+'images/a7b7a4d32977d76dd6f2.webp';
const family='Brush Impasto — Shader only';
const body='Use shader example: '+family;
const target='Content witness';
const fill=(color)=>[{type:'solid',color}];
const rect=(id,x,y,width,height,color)=>({type:'rectangle',id,x,y,width,height,fill:fill(color)});
const which=['#FA10CC','#00D4AA'];
const markers=[rect('marker-a',60,20,9,9,which[0]),rect('marker-b',188,32,9,9,which[1])];
const witness={type:'frame',id:'witness',name:target,x:40,y:58,width:220,height:142,layout:'none',
  fill:fill('#ED8A22'),children:[rect('blue-child',111,0,109,142,'#1A95F0')]};
const underlay=rect('underlay',40,51,220,156,'#7431B2');
await mkdir(out,{recursive:true});
await stagedFixture(out,'content-fixture.op',{version:'1.0.0',pages:[{id:'lab',name:'Content lab',
  children:[...markers,witness,underlay]}]});
const readRoot=d=>d.pages[0].children;
const sampleNode=d=>readRoot(d).find(n=>n.id==='witness');
const same=(a,b)=>a.every((x,i)=>x===b[i]);
const changed=(a,b)=>a.reduce((n,x,i)=>n+Number(x.some((v,j)=>Math.abs(v-b[i][j])>6)),0);

function projector(png){
  const colors=[[250,16,204],[0,212,170]];
  const positions=colors.map((c,i)=>({c,x:Infinity,y:Infinity,m:markers[i]}));
  for(let y=100;y<png.height-70;y+=2)for(let x=42;x<png.width-50;x+=2){
    const p=png.pixel(x,y);
    for(const q of positions)if(same(q.c,p)){
      q.x=Math.min(q.x,x);q.y=Math.min(q.y,y);
    }
  }
  if(positions.some(p=>!Number.isFinite(p.x+p.y)))return null;
  const [a,b]=positions;
  const scale=(b.x-a.x)/(b.m.x-a.m.x);
  if(scale<.5||scale>4||Math.abs(b.y-a.y-(b.m.y-a.m.y)*scale)>3)return null;
  return (x,y)=>[Math.round(a.x+(x-a.m.x)*scale),Math.round(a.y+(y-a.m.y)*scale)];
}

function pixels(png,projector){
  const rows=[77,93,119,147,176,187];
  const sample=columns=>rows.flatMap(y=>columns.map(x=>[...png.pixel(...projector(x,y))]));
  return {left:sample([56,73,89,109,139]),right:sample([164,181,197,220,242]),
    backdrop:[...png.pixel(...projector(144,53))]};
}

for(const lane of Object.keys(lanes).filter(l=>!wanted||l===wanted)){
  const savePath=join(out,lane+'-saved.op');
  const allow=(u,m)=>m==='GET'&&!u.search&&(u.origin===origin&&[program,example].includes(u.pathname)
    ||u.origin===mediaHost&&u.pathname===poster);
  await runLane({bundle,out,lane,fixture,allow,reduced:true},async({b,gate,find,layer,lookup,read,open,doc,shot,saved,record,mod})=>{
    const old=await doc();
    assert.equal(readRoot(old).length,4);
    const select=async()=>{
      await b.click(mid((await layer(target)).box));
      if(lane==='compact')await foldSidebar(b,read);
    };
    await select();
    const before=await placeWitness(b,lane);
    const base=pixels(before.snap,before.project);
    assert(base.left.every(p=>same(p,[237,138,34]))&&base.right.every(p=>same(p,[26,149,240])),
      `the original paint is visible in both regions: ${JSON.stringify({left:base.left[0],right:base.right[0]})}`);
    assert.deepEqual(base.backdrop,[116,49,178]);
    await shot('content-before');
    const command=async name=>{
      await open();
      const bottom=(await find('Shaders','tabpanel')).box[1]+(await find('Shaders','tabpanel')).box[3];
      for(let step=0;step<9;step++){
        const card=await lookup(body,'button');
        if(card&&card.box[1]>=136&&card.box[1]+card.box[3]<bottom-6)break;
        const dy=card&&card.box[1]<136?-180:300;
        await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:365,y:330,deltaX:0,deltaY:2*dy});
        await b.stable();
      }
      const [x,y,w,h]=(await find(body,'button')).box;
      assert(h>70&&y>=136&&y+h<bottom-6,'whole card is visible');
      await b.move([x+w*.5,y+2]);
      const action=await find(name+': '+family,'button');
      assert(!action.disabled);
      await b.click(mid(action.box));
      await until(async()=>!await lookup('Goodies','dialog'),'real editor accepts the action',18000);
    };
    await command('Add Shader Fill');
    const madeFill=await until(async()=>{
      const n=sampleNode(await doc());
      return n.fill.length===2&&n.fill[1];
    },'a new authored fill');
    assert.equal(madeFill.type,'shader');
    assert(!Object.hasOwn(madeFill.uniforms,'u_content'));
    assert.equal(sha(Buffer.from(madeFill.sksl.match(/pen-catalog-glsl-base64 ([A-Za-z0-9+/=]+)\s*$/)[1],'base64')),digest);
    const fillFrame=await until(async()=>{
      const img=screenPng(await b.shot()), values=pixels(img,before.project);
      return changed(base.left,values.left)>8&&values;
    },'actual previous-fill samples are transformed',12000);
    assert.deepEqual(fillFrame.right,base.right,'a Fill does not sample or process the child');
    assert.deepEqual(fillFrame.backdrop,base.backdrop);
    await shot('content-fill');
    await b.key('z','KeyZ',mod);
    await until(async()=>JSON.stringify(await doc())===JSON.stringify(old),'one Undo restores the original paints');

    await select();
    const anchored=await placeWitness(b,lane);
    await command('Apply Shader Effect');
    const madeEffect=await until(async()=>sampleNode(await doc()).effects?.find(e=>e.type==='shader'),
      'a new authored effect');
    assert.equal(sha(Buffer.from(madeEffect.penShader.glsl)),digest);
    assert(!Object.hasOwn(madeEffect.uniforms,'u_content'));
    const effectFrame=await until(async()=>{
      const img=screenPng(await b.shot()), values=pixels(img,anchored.project);
      return changed(base.left,values.left)>8&&changed(base.right,values.right)>8&&values;
    },'actual node plus child samples are transformed',12000);
    assert.deepEqual(effectFrame.backdrop,base.backdrop,'the effect did not sample underlying canvas');
    await shot('content-effect');
    const file=await saved();
    await writeFile(savePath,file);
    assert.equal(sha(Buffer.from(sampleNode(JSON.parse(file)).effects[0].penShader.glsl)),digest);
    assert(gate.responses.some(r=>r.path===program&&r.status===200));
    record.content={program:digest,leftSamples:base.left.length,rightSamples:base.right.length,
      fill:[changed(base.left,fillFrame.left),changed(base.right,fillFrame.right)],
      effect:[changed(base.left,effectFrame.left),changed(base.right,effectFrame.right)],
      unchangedBackdrop:base.backdrop,saved:sha(file)};

    await b.key('z','KeyZ',mod);
    await until(async()=>JSON.stringify(await doc())===JSON.stringify(old),'effect also has one Undo');
    await b.key('Escape');
    await command('Use Shader Example');
    const imported=await until(async()=>readRoot(await doc()).find(n=>n.name===family),'official editable example');
    assert(imported.width===512&&imported.height===288&&imported.children?.length>0);
    assert(gate.responses.some(r=>r.path===example&&r.status===200));
    await shot('content-example');
    record.example={width:imported.width,height:imported.height,children:imported.children.length};
  });

  const cold=join(out,lane+'-cold');
  await mkdir(cold,{recursive:true});
  await runLane({bundle,out:cold,lane,fixture:savePath,allow:()=>false,reduced:true},async({b,layer,read,doc,gate,shot,record})=>{
    await layer(target);
    if(lane==='compact')await foldSidebar(b,read);
    const fired=sampleNode(await doc()).effects?.[0];
    assert.equal(sha(Buffer.from(fired.penShader.glsl)),digest);
    await placeWitness(b,lane);
    const data=await until(async()=>{
      const snap=screenPng(await b.shot()), placed=projector(snap);
      if(!placed)return null;
      const v=pixels(snap,placed);
      return !same(v.right[5],[26,149,240])&&v;
    },'cold document still paints the active content effect',12000);
    assert.equal(gate.delivered.filter(r=>r.host===origin).length,0);
    assert.deepEqual(data.backdrop,[116,49,178]);
    await shot('content-cold');
    record.cold={program:digest,sourceRequests:0,painted:true,backdrop:data.backdrop};
  });
}

async function foldSidebar(b,read){
  const sidebar=(await read()).find(e=>e.id==='1022');
  if((sidebar?.pressed??sidebar?.expanded)==='true'){
    await b.click(mid(sidebar.box));
    await until(async()=>!(await read()).some(e=>e.id==='1011'),'left dock no longer covers the witness');
  }
}

async function placeWitness(b,lane){
  const read=()=>until(async()=>{
    const snap=screenPng(await b.shot()), project=projector(snap);
    return project&&{snap,project};
  },'marker registration on the actual canvas',12000);
  const initial=await read();
  if(lane!=='compact'||initial.project(242,93)[0]/2<580)return initial;
  // Compact Inspector can cover the far edge of the frame. Use a real
  // middle-button pan before sampling, without changing zoom or the file.
  const delta=350-initial.project(60,20)[0]/2;
  const [x,y]=[410,400];
  assert(delta<0&&delta>=-180);
  await b.move([x,y]);
  await b.down([x,y],{button:'middle',buttons:4});
  await b.move([x+delta,y],{button:'middle',buttons:4});
  await b.up([x+delta,y],{button:'middle'});
  return until(async()=>{
    const result=await read();
    return result.project(242,93)[0]/2<580&&result;
  },'compact canvas clears the right Inspector',12000);
}
