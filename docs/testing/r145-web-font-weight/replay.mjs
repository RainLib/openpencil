// One editable text node: actual Rust Inspector, CanvasKit, saved file, and Skia.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,mkdtemp,readFile,realpath,rm,writeFile} from 'node:fs/promises';
import {homedir,tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {withDaemon} from '../r60-slides-rail/harness.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';
import {session} from '../r142-text-shader/browser.mjs';
import {artwork,edited,extent,paintedBoard,samples,stage} from '../r142-text-shader/model.mjs';

const [dir,pkg,server,native,mode='candidate']=process.argv.slice(2);
assert(dir&&pkg&&server&&native&&['candidate','before'].includes(mode),
  'Usage: node replay.mjs NEW_OUT PACKAGE WEB_SERVER DESKTOP [candidate|before]');
const out=resolve(dir), bundle=await realpath(pkg), desktop=await realpath(native);
const daemon=await realpath(server), wasm=await hashFile(join(bundle,'op_host_web_bg.wasm'));
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
await mkdir(out);
const starter=join(out,'regular.op');
const initial=JSON.parse(await readFile(new URL('../r142-text-shader/witness.op',import.meta.url)));
const ink=doc=>edited(doc).find(n=>n.id==='r142-ink');
ink(initial).fontWeight='400';
await writeFile(starter,JSON.stringify(initial,null,2)+'\n');
const dpr=2;
const receipt={mode,wasm,daemon:await hashFile(daemon),desktop:await hashFile(desktop),
  fixture:await hashFile(starter),lanes:{}};

function inkPixels(image,origin,sha256) {
  const [x,y,w,h]=samples[0][1].map(v=>v*dpr);
  let coverage=0,n=0;
  const bounds=[Infinity,Infinity,-1,-1], data=[];
  for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++) {
    const value=image.pixel(origin[0]+i,origin[1]+j)[0];
    data.push(value);
    const alpha=(value-paintedBoard[0])/(232-paintedBoard[0]);
    if(alpha<=0)continue;
    n++; coverage+=alpha;
    bounds[0]=Math.min(bounds[0],i); bounds[1]=Math.min(bounds[1],j);
    bounds[2]=Math.max(bounds[2],i); bounds[3]=Math.max(bounds[3],j);
  }
  return {n,coverage:Math.round(coverage*100)/100,bounds,inkSha256:sha(Buffer.from(data)),sha256};
}

async function renderNative(file,folder) {
  const scratch=await mkdtemp(join(tmpdir(),'op-r145-skia-'));
  await mkdir(folder);
  try {
    const profile=join(scratch,'profile');
    await mkdir(profile);
    const options=['--render-shots',file,folder,String(dpr)];
    const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')
      ?'/usr/bin/sandbox-exec':null;
    const policy=`(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(),'.openpencil'))}))`;
    execFileSync(sandbox??desktop,sandbox?['-p',policy,desktop,...options]:options,{
      cwd:scratch,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:profile,OPENPENCIL_RENDER_MARGIN:'0'},
      stdio:['ignore','ignore','inherit'],timeout:45000,
    });
    const bytes=await readFile(join(folder,artwork+'.png'));
    const image=screenPng(bytes.toString('base64'));
    assert.deepEqual([image.width,image.height],extent.map(v=>v*dpr));
    assert.deepEqual([...image.pixel(4,4)],[29,207,141]);
    return inkPixels(image,[0,0],sha(bytes));
  } finally {await rm(scratch,{recursive:true,force:true});}
}
const stats=shot=>inkPixels(shot.image,shot.origin,shot.sha256);
const clear=async s=>{await s.b.click([stage[0]+40,stage[1]-60]);await s.noSelection();};

try {
  receipt.nativeRegular=await renderNative(starter,join(out,'native-regular'));
  for(const [lane,width] of [['wide',1100],['narrow',760]]) {
    const folder=join(out,lane), saved=join(folder,'saved.op'), view=[width,760,dpr];
    await mkdir(folder);
    const record=receipt.lanes[lane]={view};
    let expected;
    await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
      const s=await session(base,b,view,folder,wasm);
      await s.position();
      // Font registration is async. Wait for the actual Inter pixels, not a
      // successful fetch alone: the regular crop has the stock-face bounds.
      // Native antialiasing can cover a different number of interior pixels.
      const regular=await until(async()=>{
        const attempt=stats(await s.registered());
        return attempt.coverage>10000&&attempt.bounds.every((v,i)=>
          Math.abs(v-receipt.nativeRegular.bounds[i])<=1)&&attempt;
      },'registered Inter on canvas',12000);
      record.regular=stats(await s.registered('01-regular'));
      assert.equal(record.regular.inkSha256,regular.inkSha256);
      const starting=await s.doc();
      assert.equal(Number(ink(starting).fontWeight),400);
      await s.choose(true);
      if(!(await s.lookup('2000')))await s.click('2010');
      const {bounds:[l,t,r,bot],name}=await s.find('2000');
      assert.equal(name,'Text');
      // The compact solid-fill text inspector puts the weight field 641 CSS
      // px below its panel top. Its 9 options flip above at 760 px height.
      const fieldTop=t+641, field=[l+16+(r-l-36)/4,fieldTop+12];
      const optionTop=fieldTop+28+9*28+6<=bot ? fieldTop+28 : fieldTop-9*28-4;
      const option=[(l+r)/2,optionTop+6*28+14];
      const at=await b.js('r142Input.length');
      await b.click(field);
      await delay(160);
      await b.stable();
      await writeFile(join(folder,'02-weight-menu.png'),Buffer.from(await b.shot(),'base64'));
      await b.click(option);
      const changed=await until(async()=>{
        const d=await s.doc();
        return Number(ink(d).fontWeight)===700&&d;
      },'trusted Inspector selects Bold',8000);
      expected=structuredClone(starting);
      ink(expected).fontWeight=ink(changed).fontWeight;
      assert.deepEqual(changed,expected,'only the text weight changes');
      record.pointer=await b.js(`r142Input.slice(${at})`);
      assert.deepEqual(record.pointer.map(e=>e.at),[field,option].map(p=>p.map(Math.fround)));
      await clear(s);
      record.bold=stats(await s.registered('03-bold'));
      if(mode==='candidate')assert(record.bold.coverage>record.regular.coverage*1.5);
      else assert.equal(record.bold.inkSha256,record.regular.inkSha256,'old picker changes data but not ink');
      await b.key('z','KeyZ',s.mod);
      await s.waitDoc(starting,'Undo restores the original Inspector weight');
      await clear(s);
      assert.equal(stats(await s.registered('04-undo')).inkSha256,record.regular.inkSha256);
      await b.key('Z','KeyZ',s.mod|8);
      await s.waitDoc(expected,'Redo restores the same Bold state');
      await clear(s);
      assert.equal(stats(await s.registered()).inkSha256,record.bold.inkSha256);
      assert.equal(await s.fileSave(),200);
      const bytes=await readFile(file);
      const {editorMeta,...authored}=JSON.parse(bytes);
      assert.equal(editorMeta?.activePageIndex,0);
      assert.deepEqual(authored,expected);
      await writeFile(saved,bytes);
      record.save={status:200,sha256:sha(bytes),undo:true,redo:true};
      assert(s.network());
    }),starter);
    await withDaemon(bundle,false,base=>withChrome(async b=>{
      const s=await session(base,b,view,folder,wasm);
      await s.position();
      assert.deepEqual(await s.doc(),expected);
      record.cold=stats(await s.registered('05-cold'));
      assert.equal(record.cold.inkSha256,record.bold.inkSha256);
      assert(s.network());
    }),saved);
    record.skia=await renderNative(saved,join(folder,'native-bold'));
    const delta=Math.abs(record.bold.coverage/record.skia.coverage-1);
    if(mode==='candidate') {
      assert(delta<.04,`weighted ink area mismatch vs the same saved file in Skia: ${delta}`);
      assert(record.bold.bounds.every((v,i)=>Math.abs(v-record.skia.bounds[i])<=1));
    } else assert(delta>.3,'the old build must reproduce the large cross-host difference');
    record.coverageDelta=Math.round(delta*10000)/100;
    console.log(`PASS ${mode} ${lane}: trusted Inspector → Undo/Redo → Save 200 → cold open, Skia delta ${record.coverageDelta}%`);
  }
} finally {
  await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
}
