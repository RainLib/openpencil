import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import test from 'node:test';
import {candidateLines} from './expectations.mjs';
import {fontHash,matrix} from './matrix.mjs';

const evidence=JSON.parse(await readFile(new URL('./observed.json',import.meta.url),'utf8'));
const find=(lane,id,width)=>{
  const row=evidence[lane].find(row=>row.id===id&&row.width===width);
  assert(row,`${lane} ${id} W${width}`);
  return row;
};
const paint=(id,width)=>find('openpencil',id,width).lines.map(l=>l.trimEnd());

test('matched Inter bytes, trusted Width input and automatic Height',()=>{
  assert.equal(evidence.font.sha256,fontHash);
  assert.equal(evidence.wasmSha256,'037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0');
  for(const spec of matrix){
    for(const width of spec.widths){
      const pen=find('pen',spec.id,width), op=find('openpencil',spec.id,width);
      assert.equal(pen.widthReadOnly,false);
      assert.equal(pen.heightReadOnly,true);
      assert.deepEqual(pen.inspector,pen.outline);
      assert(pen.trusted.some(e=>e.insert===String(width)));
      assert.deepEqual(op.authored,{width,height:null});
      assert(op.trusted.some(e=>e.insert===String(width)&&e.target==='op-ime-input'));
      assert.equal(op.dimensions[1],19*op.lines.length);
    }
  }
  assert(evidence.saved.every(r=>r.autoHeight));
});

test('overlong breakpoints rule out sharing the current paint advance unchanged',()=>{
  const {canvasKit,canvasKitSubpixel,chromeCanvas2D}=evidence.diagnostics;
  assert.equal(canvasKit.alignmen,68,'an inclusive W68 prefix would admit alignmen');
  assert.equal(canvasKit.alignment,73);
  assert.equal(find('pen','word',74).lines.length,2,'even a strict <74 paint-advance check would fit');
  assert.deepEqual(find('pen','word',75).lines,['alignment']);
  assert.equal(canvasKitSubpixel.alignment,73,'isolated CK subpixel flag did not change the advance');
  assert(chromeCanvas2D.alignment>73&&chromeCanvas2D.alignment<74,'matched Canvas2D does not explain W74');
  assert.deepEqual(paint('sentence',68),['Text for','alignment']);
  assert.deepEqual(candidateLines('sentence',68),['Text for','alignme','nt']);
  assert(find('pen','sentence',68).guides.includes(54),'separate third paint baseline');
  assert.equal(evidence.clipping.openpencilW68[0].exteriorPixels,0,'selection handles are excluded');
  assert(evidence.clipping.openpencilW68[1].exteriorPixels>0,'word is visible beyond the box, not clipped away');
});

test('ordinary spacing, short prefix and hyphen are distinct controls',()=>{
  assert.deepEqual(paint('spaced',72),['Studio','notes']);
  assert.deepEqual(paint('spaced',92),['Studio notes']);
  assert.deepEqual(candidateLines('spaced',92),paint('spaced',92));
  assert.deepEqual(find('pen','spaced',92).lines,['Studio','notes']);
  assert.deepEqual(find('pen','prefix',68).lines,['X alignm','ent']);
  assert.deepEqual(find('pen','hyphen',88).lines,['re-','alignment']);
});

test('fresh warm Auto width does not show a 3 px Pen height addition',()=>{
  assert.deepEqual(find('pen','sentence',null).inspector,[138,22]);
  assert.deepEqual(find('pen','sentence',null).outline,[137,19]);
  assert.deepEqual(find('pen','sentence-warm',null).inspector,[137,19]);
  assert.deepEqual(find('openpencil','sentence',null).dimensions,[138,19]);
});
