// Reduce raw screenshots/DPR and visible Pen DOM captures to a receipt.
// Raw references are authored offline from the same synthetic dimensions.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {railPixels} from './harness.mjs';

const [dir] = process.argv.slice(2);
assert(dir,'Usage: compare.mjs /tmp/replay-root');
const json = async (...parts)=>JSON.parse(await readFile(join(dir,...parts)));
const png = async (...parts)=>screenPng((await readFile(join(dir,...parts))).toString('base64'));
const data={};
for(const width of ['wide','narrow']) {
  const penDir='pen-'+width+'-final';
  const penSnapshot=name=>json(penDir,name+'.json');
  const before=await json('web-base',width+'.json');
  const after=await json('web-final',width+'.json');
  const started=await penSnapshot('default');
  const reference=await penSnapshot('complete');
  const rows=s=>s.controls.filter(c=>c.path[0].role==='treeitem');
  const rail=s=>s.controls.find(c=>c.path[0].label==='Slides').path[3].rect;
  const desktop=rows(started);
  const pdf=await penSnapshot('pdf-menu');
  const preScroll=await penSnapshot('before-wheel'),postScroll=await penSnapshot('after-wheel');
  const ui=s=>s.path[0];
  const panelRow=label=>started.controls.find(c=>ui(c).name===label && ui(c).tag==='BUTTON')?.path[0].rect;
  const cssRows=desktop.map(c=>({
    name:ui(c).label, card:ui(c).rect, fill:ui(c).fill,
    selected:ui(c).selected, radius:ui(c).radius, thumbnail:c.children[1].self.rect,
    radiusThumbnail:c.children[1].self.radius, number:c.children[0].self.rect,
  }));
  const edgeCursors=[...new Set(started.edge.flatMap(p=>p.stack.map(e=>e.cursor)))];
  const reorder=Object.fromEntries(await Promise.all(['reorder','reorder-number'].map(async name=>[
    name,rows(await penSnapshot(name)).map(c=>ui(c).label),
  ])));
  const w=width==='wide'?1298:820;
  const rawPen=await png(penDir,'default.png');
  const penColors=Object.fromEntries(cssRows.map(c=>{
    const [x,y,w,h]=c.thumbnail;
    return [c.name.at(-1),[...rawPen.pixel(Math.floor(2*x+w),Math.floor(2*y+h)).slice(0,3)]];
  }));
  const rawNative=await png('native',w+'-default.png');
  const zoomReturn=await json('compat-final','r54-'+width,'blank-split-certified.json');
  data[width]={
    view:after.view,
    pen:{
      offline:reference.offline,boxes:railPixels(rawPen,2,penColors),pixelColors:penColors,cssRows,rail:rail(started),
      title:started.controls.find(c=>ui(c).text==='Slides').path[1].rect,
      footer:['Present','Export PDF'].map(label=>({label,rect:panelRow(label)})),
      menu:pdf.controls.filter(c=>['menu','menuitem'].includes(ui(c).role)).map(c=>ui(c).rect),
      widthAttempts:[rail(await penSnapshot('width-attempt-0')),rail(await penSnapshot('width-attempt-1'))],
      edgeCursors,reorder,pdf:reference.pdfResults,
      keys:reference.events.map(([group,key,focus])=>({group,key,name:focus.name||focus.label,rect:focus.rect,focusVisible:focus.focusVisible})),
      scroll:[preScroll,postScroll].map(s=>({
        viewport:rows(s)[0].path.find(c=>c.overflow==='auto')?.scroll,cardWidth:ui(rows(s)[0]).rect[2],
        sample:rows(s).slice(0,4).map(c=>ui(c).rect),
      })),
    },
    canvasKit:{before:before.boxes,after:after.boxes,probes:[before.samples,after.samples],pdf:after.pdf},
    nativeSkia:{boxes:railPixels(rawNative,2)},
    r54:{zoom:zoomReturn.after.zoom,visible:zoomReturn.after.plates,shown:zoomReturn.shown,edited:zoomReturn.edited,
      recovered:zoomReturn.returnPrediction.residuals},
  };
}
console.log(JSON.stringify(data,null,2));
