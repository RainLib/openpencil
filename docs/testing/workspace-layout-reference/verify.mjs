// Compare workspace chrome over a real, editable component document.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

const [url,output,file,bundle]=process.argv.slice(2);
assert(url&&output&&file&&bundle,'Usage: node verify.mjs LOCAL_URL OUTPUT FIXTURE PACKAGE');
const base=new URL(url).origin;
assert.equal(new URL(base).hostname,'127.0.0.1');
const out=resolve(output), initial=await hashFile(file);
const polished=process.env.OPENPENCIL_VERIFY_POLISHED==='1';
const wasm=await hashFile(join(bundle,'op_host_web_bg.wasm'));
await mkdir(out,{recursive:true});
const flatten=nodes=>nodes.flatMap(n=>[n,...flatten(n.children??[])]);
const authored=(await get(base,'/api/mcp/document')).document;
const nodes=flatten(authored.pages.flatMap(p=>p.children));
const origins=nodes.filter(n=>n.reusable===true).map(n=>n.id);
const refs=nodes.filter(n=>n.type==='ref');
assert.equal(origins.length,5);
assert(refs.length===8&&refs.every(n=>origins.includes(n.ref)));
const label=id=>refs.find(n=>n.id===id)?.descendants?.['sample-button-label']?.content;
assert.deepEqual([label('button-save'),label('button-next')],['Save','Next']);
const report={wasm,file:initial,origins,refs:refs.map(n=>({id:n.id,target:n.ref})),views:{}};

function buttons() {
  return [...document.querySelectorAll('[data-op-a11y-id]')].flatMap(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return r>x&&b>y?[{id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),
      role:e.getAttribute('role'),open:e.getAttribute('aria-expanded'),
      pressed:e.getAttribute('aria-pressed'),box:[x,y,r-x,b-y]}]:[];
  });
}
async function open(b,origin,width,height) {
  const local=localBoot(origin);
  const net=await guardNetwork(b,(u,m)=>local(u,m)
    || u.origin===origin&&m==='POST'&&u.pathname==='/api/mcp/document');
  await b.size(width,height,2);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Page.navigate',{url:origin+'/?locale=en-US&theme=dark'});
  const pkg=origin+'/pkg/op_host_web_bg.wasm';
  await until(()=>b.events.find(e=>e.method==='Network.responseReceived'
    &&e.params.response.url===pkg&&e.params.response.status===200),'actual loaded package',12000);
  assert.equal(sha(Buffer.from(await (await fetch(pkg)).arrayBuffer())),wasm);
  const all=()=>b.js(`(${buttons})()`);
  const lookup=async(target,role)=>(await all()).find(e=>(e.id===target||e.name===target)&&(!role||e.role===role));
  const find=(t,r)=>until(()=>lookup(t,r),String(t),10000);
  const click=async(t,r)=>{
    const [x,y,w,h]=(await find(t,r)).box;
    await b.click([x+w/2,y+h/2]);
  };
  const tab=async id=>{
    await click(id);
    await until(async()=>(await lookup(id))?.pressed==='true','tab '+id);
  };
  await until(async()=>{
    if(await lookup('Workspace component catalog','treeitem'))return true;
    const layers=await lookup(1011);
    if(layers&&layers.pressed!=='true')await click(1011);
    const sidebar=await lookup(1022);
    if(!layers&&sidebar?.pressed==='false')await click(1022);
    await delay(180);
    return false;
  },'bound gallery rendered in Layers',16000);
  return {lookup,find,click,tab,net};
}

async function photo(b,name) {
  await b.move([450,50]);
  await delay(240);
  await b.stable();
  const data=await b.shot();
  await writeFile(join(out,name+'.png'),Buffer.from(data,'base64'));
  return screenPng(data);
}
function count(png,rect,test) {
  const [x,y,r,b]=rect;
  let n=0;
  for(let j=y;j<b;j+=2)for(let i=x;i<r;i+=2) if(test(png.pixel(i,j)))n++;
  return n;
}
function welcomeRows(png) {
  const lines=[];
  for(let y=240*2;y<650*2;y++){
    const n=count(png,[34*2,y,345*2,y+1],([r,g,b])=>r>=48&&r<=60&&g>=49&&g<=62&&b>=51&&b<=68);
    if(n>280)lines.push(y);
  }
  const groups=lines.filter((y,i)=>i===0||y-lines[i-1]>3).map(y=>y/2);
  return groups.filter((y,i)=>i+1<groups.length&&Math.abs(groups[i+1]-y-30)<=1.5);
}
for(const [name,w,h] of [['wide',1280,1130],['compact',820,760]]){
  await withChrome(async b=>{
    const ui=await open(b,base,w,h), r=report.views[name]={size:[w,h,2]};
    if(polished) {
      assert.equal((await ui.find(1010)).name,'Chat');
      assert.equal((await ui.find(1000)).box[1],99,'sidebar starts at 56, tabs take 43');
    }
    const camera=() => ui.find(43510).then(e=>e.name);
    await b.key('!','Digit1',8);
    await b.stable();
    const zoom=await camera();
    await ui.click(1022);
    await until(async()=>!(await ui.lookup(1013)),'sidebar folded');
    await ui.click(1022);
    await ui.find(1013);
    assert.equal(await camera(),zoom);
    await ui.click(43100);
    await ui.find(43101);
    await b.key('Escape');
    await until(async()=>!(await ui.lookup(43101)),'Home dismissed');
    assert.equal(await camera(),zoom);
    await ui.click(42100);
    await ui.find(42101);
    await b.key('Escape');
    await until(async()=>!(await ui.lookup(42101)),'Goodies dismissed');
    assert.equal(await camera(),zoom);
    r.homeAndGoodiesPreservedZoom=zoom;
    await ui.tab(1013);
    await ui.find('Insert instance: Button / Primary');
    await photo(b,name+'-components');
    await ui.tab(1014);
    await ui.find('Browse kit: OpenPencil Starter');
    await photo(b,name+'-libraries');
    await ui.tab(1010);
    await ui.click('Comment mode','button');
    r.comments=(await ui.find('Comments','group')).box;
    await ui.find('No comments yet');
    const picture=await photo(b,name+'-chat-comments');
    if(polished&&name==='wide'){
      const edge=([red,green,blue])=>red>=46&&red<=51&&green===red&&blue-red===5;
      const countTop=x=>count(picture,[(x-20)*2,14,(x+20)*2,17],edge);
      r.outlinePixels=[74,570,1160].map(countTop);
      assert(r.outlinePixels.every(n=>n>30),'all three top capsules have a visible edge');
      assert(!edge(picture.pixel(145*2,14)),'capsule gap has no border');
      const [x,y,width]= (await ui.find(6000)).box;
      const center=x+width-56;
      r.zoomOutlinePixels=count(picture,[(center-20)*2,y*2,(center+20)*2,y*2+3],edge);
      assert(r.zoomOutlinePixels>30,'zoom pill has its own visible edge');
    }
    r.blueCanvasSamples=count(picture,[444*2,140*2,(r.comments[0]-8)*2,(h-95)*2],
      ([red,green,blue])=>red<60&&green>=110&&green<155&&blue>=237);
    if(name==='wide'){
      assert(r.blueCanvasSamples>75,'actual blue component pixels between the docks');
      assert.deepEqual(r.comments,[992,56,280,1066]);
      r.sixPromptTops=welcomeRows(picture);
      assert.equal(r.sixPromptTops.length,6,JSON.stringify(r.sixPromptTops));
      assert(r.sixPromptTops.slice(1).every((y,i)=>Math.abs(y-r.sixPromptTops[i]-38)<=1));
      await b.click([100,r.sixPromptTops[5]+15]);
      const withDraft=await photo(b,name+'-sixth-prompt');
      const crop=[38,1040,345,1090];
      r.composerChangedSamples=0;
      for(let y=crop[1]*2;y<crop[3]*2;y+=2)for(let x=crop[0]*2;x<crop[2]*2;x+=2){
        if(Math.abs(withDraft.pixel(x,y)[0]-picture.pixel(x,y)[0])>25)r.composerChangedSamples++;
      }
      assert(r.composerChangedSamples>100,'example click fills the visible composer');
    }
    assert(ui.net.result().delivered.every(([,origin])=>origin===base));
  });
}
if(process.env.OPENPENCIL_REPLAY_DAEMON) {
  await withDaemon(bundle,false,(origin,copy)=>withChrome(async b=>{
    const copySha=await hashFile(copy);
    const ui=await open(b,origin,1280,1130);
    await ui.click(1023);
    await until(async()=>!(await ui.lookup('Workspace component catalog','treeitem')),
      'actual New left the old document');
    await ui.find(4000);
    assert.equal(await hashFile(copy),copySha,'New never overwrites the bound file');
    report.newOnIsolatedCopy=true;
  }),file);
}
assert.equal(await hashFile(file),initial);
report.previewFixtureUntouched=true;
await writeFile(join(out,'workspace-receipt.json'),JSON.stringify(report,null,2)+'\n');
console.log('PASS workspace layout, local toolbar actions and component destinations');
