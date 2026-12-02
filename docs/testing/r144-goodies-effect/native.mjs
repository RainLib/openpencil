// Paint the actual saved Web effect in release Skia without OS input.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,mkdtemp,readFile,realpath,rm,writeFile} from 'node:fs/promises';
import {homedir,tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';
import {dpr,frame,node,paintDiff,verifyPaint,zones} from './model.mjs';

const [output,binary,...inputs]=process.argv.slice(2);
assert(output&&binary&&inputs.length,'Usage: node native.mjs NEW_OUT DESKTOP WEB_OUT [...]');
const out=resolve(output),desktop=await realpath(binary);
await mkdir(out);
const scratch=await mkdtemp(join(tmpdir(),'op-r144-skia-'));
const profile=join(scratch,'profile');
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')
  ?'/usr/bin/sandbox-exec':null;
const policy=`(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(),'.openpencil'))}))`;
const report={desktop:await hashFile(desktop),nativeOsInput:false,lanes:{}};

// Register the unselected native frame from its actually painted paper.
function origin(image) {
  let [x,y,r,b]=[image.width,image.height,-1,-1];
  for(let j=0;j<image.height;j++)for(let i=0;i<image.width;i++) {
    const p=image.pixel(i,j);
    if(p[0]!==230||p[1]!==223||p[2]!==213||image.alpha(i,j)!==255)continue;
    x=Math.min(x,i);y=Math.min(y,j);r=Math.max(r,i);b=Math.max(b,j);
  }
  assert(x>=47*dpr&&y>=0,'native shadow capture has matching outside region');
  assert.deepEqual([r-x+1,b-y+1],[318*dpr,275*dpr],'register the exact authored frame');
  return [x,y];
}

function verifyExteriorAlpha(image,[ox,oy]) {
  const [x,y,w,h]=zones.outside.rect.map(v=>v*dpr);
  for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++) {
    assert.equal(image.alpha(ox+i,oy+j),0,'the registered exterior remains transparent');
  }
}

function compareCanvas(native,web,[nx,ny],[wx,wy]) {
  const bg=web.pixel(wx-25*dpr,wy+95*dpr);
  assert.deepEqual([...bg],[24,24,27],'the dark editor canvas behind the exported alpha');
  return Object.fromEntries(Object.entries(zones).map(([name,{rect}])=>{
    const [x,y,w,h]=rect.map(v=>v*dpr);
    let exact=0,max=0,sum=0;
    for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++) {
      const alpha=native.alpha(nx+i,ny+j), source=native.pixel(nx+i,ny+j);
      const canvas=web.pixel(wx+i,wy+j);
      const diff=Math.max(...Array.from(source,(v,k)=>Math.abs(
        Math.round((alpha*v+(255-alpha)*bg[k])/255)-canvas[k])));
      if(diff===0)exact++;
      max=Math.max(max,diff);
      sum+=diff;
    }
    const sampled=w*h;
    if(name!=='glyph')assert.equal(max,0,name+' matches CanvasKit after compositing native alpha');
    return [name,{sampled,exact,max,meanMaxDelta:Number((sum/sampled).toFixed(3))}];
  }));
}

try {
  await mkdir(profile);
  const paint=async(file,dir)=>{
    await mkdir(dir);
    const args=['--render-shots',file,dir,String(dpr)];
    const run=spawnSync(sandbox??desktop,sandbox?['-p',policy,desktop,...args]:args,{
      cwd:scratch,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:profile,OPENPENCIL_RENDER_MARGIN:'64',
        OPENPENCIL_RENDER_NO_FETCH:'1'},
      stdio:['ignore','ignore','pipe'],encoding:'utf8',timeout:45000,
    });
    assert(!run.error&&!run.signal&&run.status===0,run.stderr);
    const bytes=await readFile(join(dir,frame+'.png'));
    return {image:screenPng(bytes.toString('base64')),png:sha(bytes)};
  };
  for(const input of inputs) {
    const root=resolve(input);
    for(const lane of ['wide','narrow']) {
      const recordPath=join(root,lane,'receipt.json');
      if(!existsSync(recordPath))continue;
      const record=JSON.parse(await readFile(recordPath));
      assert.equal(record.phase,'complete');
      assert(record.save?.status===200);
      assert(!report.lanes[lane],'one source per viewport');
      const fixture=join(root,'registered-witness.op'),saved=join(root,lane,'saved.op');
      assert.equal(await hashFile(fixture),record.fixture);
      assert.equal(await hashFile(saved),record.save.sha256);
      const dst=join(out,lane);
      await mkdir(dst);
      const a=await paint(fixture,join(dst,'before')), z=await paint(saved,join(dst,'effect'));
      const at=origin(a.image);
      // The ordered export includes the shadow's 1.5-radius outset, shifted
      // by its authored offset. Height growth does not imply a centered crop.
      const [shadow]=node(JSON.parse(await readFile(saved)),frame).effects;
      assert.equal(shadow.type,'shadow');
      const radius=1.5*shadow.blur, [dx,dy]=[shadow.offsetX,shadow.offsetY];
      const lower=[dx,dy].map(offset=>Math.max(radius-offset,0)*dpr);
      const upper=[dx,dy].map(offset=>Math.max(radius+offset,0)*dpr);
      const expansion=[z.image.width-a.image.width,z.image.height-a.image.height];
      assert.deepEqual(expansion,lower.map((v,i)=>v+upper[i]));
      const atEffect=at.map((p,i)=>p+lower[i]);
      verifyExteriorAlpha(a.image,at);
      verifyExteriorAlpha(z.image,atEffect);
      const pixels=paintDiff(a.image,z.image,at,atEffect);
      verifyPaint(pixels,'effect');
      const webRecord=record.frames['08-parent-effect'];
      const webBytes=await readFile(join(root,lane,'08-parent-effect.png'));
      assert.equal(sha(webBytes),webRecord.sha256);
      const composited=compareCanvas(z.image,screenPng(webBytes.toString('base64')),atEffect,webRecord.origin);
      report.lanes[lane]={saved:record.save.sha256,baselinePng:a.png,effectPng:z.png,
        origin:at,effectOrigin:atEffect,outsideAlpha:0,pixels,composited};
      console.log('PASS native Skia '+lane+': parent effect changes glyph, vector and paper');
    }
  }
  assert(Object.keys(report.lanes).length,'at least one actual Web lane');
  await writeFile(join(out,'native.json'),JSON.stringify(report,null,2)+'\n');
} finally {await rm(scratch,{recursive:true,force:true});}
