import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

export const view = [1280,1130,2];
const dpr = view[2];
const dark = [39,39,42], cap = [24,24,27];
export const originalReference =
  '/var/folders/k6/xb6x7dcn60z1bwxvmqyls7hr0000gn/T/codex-clipboard-OUjqm3.png';

export const rgb = hex => [1,3,5].map(i=>parseInt(hex.slice(i,i+2),16));
const isColor = (pixel,color,tolerance) => color.every((v,i)=>Math.abs(pixel[i]-v)<=tolerance);
const device = n => Math.round(n*dpr);
const logical = n => n/dpr;
const bounds = ([a,b,c,d]) => [a,b,c-a,d-b];

export function inkBounds(png, region, color, tolerance=0) {
  const [l,t,r,b] = region.map(device);
  let minX=Infinity,minY=Infinity,maxX=-1,maxY=-1,count=0;
  for(let y=t;y<b;y++) for(let x=l;x<r;x++) {
    if(!isColor(png.pixel(x,y),color,tolerance)) continue;
    count++;
    minX=Math.min(x,minX); minY=Math.min(y,minY);
    maxX=Math.max(x,maxX); maxY=Math.max(y,maxY);
  }
  return count ? {box:bounds([minX,minY,maxX+1,maxY+1].map(logical)),devicePixels:count} : null;
}

function bands(png, region, horizontal, color) {
  const [l,t,r,b]=region.map(device);
  const [from,to,low,high]=horizontal?[l,r,t,b]:[t,b,l,r];
  const runs=[];
  let start;
  for(let i=from;i<=to;i++) {
    let count=0;
    if(i<to) for(let j=low;j<high;j++) {
      if(isColor(horizontal?png.pixel(i,j):png.pixel(j,i),color,0)) count++;
    }
    if(count>7) start??=i;
    else if(start!==undefined) {
      if(i-start>=16) {
        const scan=horizontal?[start,t,i,b]:[l,start,r,i];
        const result=inkBounds(png,scan.map(logical),color);
        if(result) runs.push(result.box);
      }
      start=undefined;
    }
  }
  return runs;
}

export function chromePaint(png,{reference=false}={}) {
  assert.deepEqual([png.width,png.height],view.slice(0,2).map(device));
  const box = (region,color=dark,tolerance=0) => inkBounds(png,region,color,tolerance)?.box??null;
  const pixel=(x,y)=>[...png.pixel(device(x),device(y))];
  // The editor's background and cap fills can share #18181b. Use the
  // OpenPencil outlines in three broad regions, not a fill segmentation.
  const header = reference
    ? {headerInterior:bands(png,[8,5,1272,47],true,cap)}
    : {headerOutlines:[[7,4,146,48],[146,4,992,48],[993,4,1274,48]]
      .map(region=>box(region,[49,49,54],2))};
  return {
    // The reference scan clips out the Pen native window border.
    ...header,
    leftInterior:box([8,56,386,1023],dark,2),
    composerInterior:box([8,1031,386,1122]),
    railInteriors:bands(png,[394,62,430,1070],false,dark),
    rightInterior:box([992,56,1272,1122]),
    panelRgb:pixel(1016,973),chatBodyRgb:pixel(20,990),
  };
}

export async function measureReference(file) {
  let data;
  try { data=await readFile(file); }
  catch(error) {
    if(!['ENOENT','EACCES','EPERM'].includes(error.code)) throw error;
    return {
      kind:'checked-in measured 1280×1130 desktop reference',
      viewport:view, displayedZoom:'40%',
      headerApprox:[[8,7,199,39],[215,7,827,38],[1050,6,222,40]],
      leftApprox:[8,56,378,967], composerApprox:[8,1031,378,91],
      railApprox:[394,461,36,164], moreApprox:[394,633,36,36],
      commentsApprox:[992,56,280,1066], panelRgb:dark,
    };
  }
  const png=screenPng(data.toString('base64'));
  return {kind:'read-only original Pen desktop raster',viewport:view,
    displayedZoom:'40%',...chromePaint(png,{reference:true})};
}

export async function photo(b,out,name) {
  await b.move([441,53]);
  await b.stable();
  const data=await b.shot();
  await writeFile(join(out,name+'.png'),Buffer.from(data,'base64'));
  return screenPng(data);
}

export async function recordChrome(run) {
  let result;
  await withChrome(async browser=>{result=await run(browser);});
  return result;
}
