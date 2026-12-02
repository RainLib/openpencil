// Observe both uninstrumented renderers using the same compositor API.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {blueBoard} from '../r72-slides-escape/film-optics.mjs';

const round=n=>Math.round(n*1000)/1000;

export async function exercise({b,out,base,view,record,select,locate,wheel}) {
  const call=b.cdp??b.call;
  assert.equal(typeof b.listen,'function');
  const evaluate=async expression=>{
    const result=await call('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
    assert(!result.exceptionDetails,JSON.stringify(result.exceptionDetails));
    return result.result.value;
  };
  const getBundleHash=async()=>{
    if(!base)return null;
    const result=await fetch(base+'/pkg/op_host_web_bg.wasm');
    assert(result.ok);
    return createHash('sha256').update(Buffer.from(await result.arrayBuffer())).digest('hex');
  };
  const hash=await getBundleHash();
  await evaluate(`window.r111Input=[];for(const type of ['mousedown','mouseup'])
    addEventListener(type,e=>{
      if(e.isTrusted)r111Input.push({type,at:performance.timeOrigin+e.timeStamp,
        listener:performance.timeOrigin+performance.now(),x:e.clientX,y:e.clientY});
    },true)`);
  const penAsset=base?null:await evaluate(`performance.getEntriesByType('resource')
    .map(e=>new URL(e.name).pathname).find(p=>/\\/page-[a-z0-9]+\\.js$/i.test(p))?.split('/').at(-1)??null`);
  const results=[];
  for(const [kind,dy,dx,panY] of [['near',16,38,-20],['far',28,-34,27]]){
    for(let index=0;index<(view[0]===820?4:3);index++){
      const tag=`${kind}-${index}`;
      const hold=index===3?170:0;
      await select('C');
      await sleep(360);
      await wheel(dx,panY);
      await wheel(0,dy,2);
      const before=await record(tag+'-before',['C'],{wait:290});
      const rail=before.panel.rail;
      const left=rail?rail[0]+rail[2]+1:before.mask.left;
      const [x,y]=await locate('C');
      const mouse=(type,buttons)=>call('Input.dispatchMouseEvent',{type,x,y,buttons,
        button:type==='mouseMoved'?'none':'left',clickCount:type==='mouseMoved'?0:1});
      await mouse('mouseMoved',0);
      const raw=[],acks=[];
      const unsubscribe=b.listen('Page.screencastFrame',f=>{
        raw.push(f);
        acks.push(call('Page.screencastFrameAck',{sessionId:f.sessionId}).catch(()=>null));
      });
      let recording=false,heldBounds=null;
      try {
        await call('Page.enable');
        await call('Page.startScreencast',{format:'png',maxWidth:760,maxHeight:625,everyNthFrame:1});
        recording=true;
        await sleep(75);
        await evaluate('r111Input.length=0');
        await mouse('mousePressed',1);
        if(hold){
          await sleep(hold);
          const shot=await call('Page.captureScreenshot',{format:'png',fromSurface:true});
          heldBounds=blueBoard(Buffer.from(shot.data,'base64'),view,left)?.bounds??null;
        }
        await mouse('mouseReleased',0);
        await sleep(550);
      } finally {
        if(recording)await call('Page.stopScreencast');
        unsubscribe();
        await Promise.all(acks);
      }
      const input=await evaluate('r111Input');
      assert.deepEqual(input.map(e=>e.type),['mousedown','mouseup'],`${tag} has one trusted click`);
      const [press,release]=input;
      assert.deepEqual([press.x,press.y],[release.x,release.y],`${tag} no drag`);
      assert(release.at-press.at>=hold,`${tag} hold finished before release`);
      if(hold)assert(heldBounds,`${tag} independent pre-release screenshot`);
      assert(raw.length>=5,`${tag} compositor samples: ${raw.length}`);
      const after=await record(tag+'-after',['C'],{shot:index===0,wait:80});
      const frames=raw.map(f=>({
        at:round(f.metadata.timestamp*1000-release.at),
        bounds:blueBoard(Buffer.from(f.data,'base64'),view,left)?.bounds??null,
      }));
      const source=before.plates.C?.bounds??null, destination=after.plates.C?.bounds??null;
      assert(source&&destination,`${tag} opaque blue C witness`);
      const keyframe=frames.findIndex(f=>f.at>92&&f.bounds);
      if(index===0&&keyframe>=0)await writeFile(join(out,tag+'-moving.png'),Buffer.from(raw[keyframe].data,'base64'));
      results.push({tag,press,release,hold,heldBounds,source,destination,left,frames});
    }
  }
  assert.equal(await getBundleHash(),hash,'package stayed stable throughout the private replay');
  const receipt={view,hash,penAsset,results};
  await writeFile(join(out,'paired-optics.json'),JSON.stringify(receipt)+'\n');
  return receipt;
}
