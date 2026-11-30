// Isolated application instance. No personal profile or existing file.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {copyFile, mkdtemp, readFile, realpath, rm, writeFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';

export const repo = fileURLToPath(new URL('../../../', import.meta.url));
export const fixture = join(repo,'docs/testing/r48-deck-fallback/east.op');
export const get = async (base,path) => {
  const r = await fetch(base+path,{cache:'no-store'});
  assert(r.ok,path+' '+r.status);
  return r.json();
};
export async function withDaemon(bundlePath, longer, run, source = fixture, stageAssets, {quiet = false} = {}) {
  const bundle = await realpath(bundlePath);
  const daemon = resolve(process.env.OPENPENCIL_REPLAY_DAEMON ?? 'target/debug/op-host-web-server');
  const scratch = await mkdtemp(join(tmpdir(),'op-r60-deck-'));
  const file = join(scratch,'east.op');
  let child;
  const disconnect = async () => {
    if (child && child.exitCode===null && !child.signalCode) {
      child.kill();
      await Promise.race([new Promise(done=>child.once('exit',done)),delay(1300)]);
    }
    return !child || child.exitCode!==null || child.signalCode!==null;
  };
  try {
    await copyFile(source,file);
    await stageAssets?.(scratch);
    if (longer) {
      const doc = JSON.parse(await readFile(file));
      const {children} = doc.pages[0];
      for(let i=0;i<8;i++) children.push({
        ...children[i%3], id:'r60-extra-'+(i+4), name:'Slide '+(i+4), x:3200+i*1000, y:55,
      });
      await writeFile(file,JSON.stringify(doc));
    }
    child = spawn(daemon,['--serve-web','--managed','--port','0','--file',file,'--config-root',join(scratch,'config')],{
      cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:bundle,
        OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe',quiet?'ignore':'inherit'],
    });
    const {port} = await new Promise((ready,fail)=>{
      createInterface({input:child.stdout}).once('line',line=>{ try { ready(JSON.parse(line)); } catch(e) { fail(e); } });
      child.once('error',fail);
      child.once('exit',code=>fail(Error('daemon exited '+code)));
    });
    assert(port);
    return await run('http://127.0.0.1:'+port,file,scratch,disconnect);
  } finally {
    await disconnect();
    await rm(scratch,{recursive:true,force:true});
  }
}

export function railPixels(decoded,dpr,colors={A:[242,114,100],C:[112,169,248],B:[69,187,137]}) {
  const boxes = Object.fromEntries(Object.keys(colors).map(id=>[id,[Infinity,Infinity,-1,-1]]));
  for(let y=98*dpr;y<710*dpr;y++) for(let x=20*dpr;x<372*dpr;x++) {
    const pix=decoded.pixel(x,y);
    for (const [id,rgb] of Object.entries(colors)) {
      if (Math.max(...rgb.map((v,i)=>Math.abs(v-pix[i])))>1) continue;
      const box=boxes[id];
      box[0]=Math.min(box[0],x);box[1]=Math.min(box[1],y);
      box[2]=Math.max(box[2],x+1);box[3]=Math.max(box[3],y+1);
      break;
    }
  }
  return Object.fromEntries(Object.entries(boxes).filter(([,r])=>r[2]>0).map(([id,r])=>
    [id,[r[0],r[1],r[2]-r[0],r[3]-r[1]].map(v=>v/dpr)]));
}
