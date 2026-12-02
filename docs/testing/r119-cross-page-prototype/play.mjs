// Locate the real mounted screen and its large button in viewport pixels.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

const fills = {A:[242,246,251], B:[250,246,239], button:[23,50,79]};
const matches = (actual,color)=>actual.every((channel,i)=>Math.abs(channel-color[i])<=1);

function mountedButton(png, page, dpr) {
  const {width,height,pixel}=screenPng(png);
  let surface=0;
  for(let y=64;y<height;y+=24) for(let x=width*.28|0;x<width*.72;x+=24) {
    if(matches(pixel(x,y),fills[page])) surface++;
  }
  if(surface<120)return null;

  let best={width:0,x:0,y:0};
  // The scratch fixture's CTA is 272 px wide. Its dark text and animated
  // vector are much shorter. Pick the right half of the longest solid run.
  for(let y=(height*.32|0);y<height;y+=4) {
    let start=0;
    for(let x=0;x<width;x+=4) {
      if(!matches(pixel(x,y),fills.button)){start=x+4;continue;}
      if(x-start>best.width)best={width:x-start,x:start,y};
    }
  }
  if(best.width<145*dpr)return null;
  const x=best.x+Math.round(best.width*.72);
  let top=best.y,bottom=best.y;
  while(top>0&&matches(pixel(x,top-1),fills.button))top--;
  while(bottom+1<height&&matches(pixel(x,bottom+1),fills.button))bottom++;
  const scale=best.width/272;
  if(Math.abs((bottom-top)/scale-48)>5)return null;
  const y=Math.round((top+bottom)/2);
  // A's shader clock begins once the entrance settles. Do not send a click
  // to a button that is still moving or not yet an interactive device surface.
  const shader=page==='A'?[...pixel(x,Math.round(y-287*scale))]:null;
  if(shader&&(shader[0]<220||shader[1]>100||Math.abs(shader[2]-128)>4))return null;
  return {point:[x/dpr,y/dpr],sampledSurfacePixels:surface,solidCtaSpan:best.width/dpr,shader};
}

export async function playRoundTrip(b,{control,dpr,out,prefix='',verifyUnchanged}) {
  await b.click(await control('Preview'));
  await control('Exit preview');
  const stages=[];
  const stage=async(page,name)=>{
    const frame=await until(async()=>{
      await b.stable();
      const png=await b.shot();
      const button=mountedButton(png,page,dpr);
      return button&&{png,button};
    },'mounted '+page+' with a painted CTA',14000).catch(async error=>{
      const png=await b.shot();
      await writeFile(join(out,prefix+name+'-failure.png'),Buffer.from(png,'base64'));
      throw error;
    });
    await writeFile(join(out,prefix+name+'.png'),Buffer.from(frame.png,'base64'));
    stages.push({page,...frame.button});
    return frame.button.point;
  };
  await b.click(await stage('A','play-a'));
  await b.click(await stage('B','play-b'));
  await stage('A','play-back');
  await b.key('Escape');
  await control('Preview');
  await verifyUnchanged();
  assert.deepEqual(stages.map(r=>r.page),['A','B','A']);
  return stages;
}
