import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import test from 'node:test';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {checkImport, reference} from './check-pen-import.mjs';

const lanes=['r139','isolates'];
const asset=(lane,file)=>readFile(new URL(lane+'/'+file,import.meta.url));
const wide=(file)=>readFile(new URL('../r139-svg-linear-reference/'+file,import.meta.url));
const rgbDelta=(a,b)=>Math.max(...a.map((v,i)=>Math.abs(v-b[i])));
const expand=hex=>hex.length===4 ? '#'+[...hex.slice(1)].map(c=>c+c).join('') : hex;

test('both 760 px guest receipts carry trusted chooser and three true canvas Copies', async()=>{
  for(const lane of lanes) {
    const r=await reference(lane);
    assert.deepEqual(r.view,[760,760,2]);
    assert.equal(r.pen.zoom,'100%');
    assert(r.pen.freshSignedOut&&r.pen.offlineBeforeChooser&&r.pen.nameObserved&&r.pen.notSyncedVisible);
    assert.equal(r.pen.initialLayerCount,0);
    assert.equal(r.pen.network.applicationOrProviderRequestsDelivered,0);
    assert.deepEqual(r.pen.markers,[[291,311,8,8],[513,441,8,8]]);
    assert.deepEqual(r.pen.cropOwnership,Array(9).fill(true));
    const events=r.pen.chooser.events;
    assert.deepEqual(events.map(({kind,trusted,files})=>[kind,trusted,files]),['input','change'].map(kind=>
      [kind,true,[[r.fixture.name,'image/svg+xml',r.fixture.bytes]]]));
    const signals=r.pen.trusted;
    assert.deepEqual(signals.slice(0,2).map(e=>[e.type,e.trusted,e.label]),[
      ['click',true,'Primitives'],['click',true,'Import Image or SVG…'],
    ]);
    assert.deepEqual(signals.filter(e=>e.type==='contextmenu').map(e=>[e.at,e.trusted,e.button]),
      Object.values(r.pen.copies).map(c=>[c.target,true,2]));
    assert.equal(signals.filter(e=>e.trusted&&e.type==='click'&&e.label?.startsWith('Copy')).length,3);
    for(const [id,c] of Object.entries(r.pen.copies)) {
      assert(c.canvasTarget&&c.types.includes('text/html'));
      assert.equal(c.nodes.length,1);
      const [n]=c.nodes;
      assert.equal(n.type,'path');
      assert(n.fill.enabled&&n.fill.type==='gradient'&&n.fill.gradientType==='linear');
      assert.deepEqual(n.fill.colors.map(s=>[s.position,expand(s.color)]),r.chromium.gradients[id].stops);
    }
  }
});

test('the exact R139 artwork and sampled wire geometry reproduce the wide run', async()=>{
  const r=await reference('r139'), predecessor=JSON.parse(await wide('receipt.json'));
  assert.equal(r.fixture.sha256,predecessor.fixture.sha256);
  for(const file of ['pen-artwork.png','chromium-artwork.png'])
    assert.deepEqual(await asset('r139',file),await wide(file));
  for(const id of Object.keys(r.comparison)) {
    assert.equal(r.chromium.gradients[id].href,'#stops');
    assert.deepEqual(r.comparison[id],predecessor.comparison[id]);
  }
});

test('isolates separate gradient-only and shape-only transforms in the two units', async()=>{
  const r=await reference('isolates');
  assert.equal(createHash('sha256').update(await asset('.','affine-isolates.svg')).digest('hex'),r.fixture.sha256);
  const m=[1,0,0,1,0,0], g=r.chromium.gradients, paths=r.chromium.paths;
  assert.deepEqual(Object.values(g).map(grad=>[grad.units,grad.href]),[
    ['objectBoundingBox',null],['objectBoundingBox',null],['userSpaceOnUse',null],
  ]);
  assert.notDeepEqual(g['box-gradient'].transform,m);
  assert.deepEqual(paths['box-gradient-path'].ctm,m);
  for(const id of ['box-shape','user-shape']) {
    assert.deepEqual(g[id].transform,m);
    const [a,b,c,d]=paths[id+'-path'].ctm;
    assert(a&&b&&c&&d&&Math.abs(Math.hypot(a,b)-Math.hypot(c,d))>.1);
  }
  assert(r.comparison['box-gradient'].geometricEndError>.01,
    'the strongest endpoint deviation is recorded, not claimed exact');
});

test('42 sample pairs are actual crop pixels and split the two projection models', async()=>{
  const maxByLane=[[1,1,150],[208,39,27]];
  for(const [i,lane] of lanes.entries()) {
    const r=await reference(lane);
    const png=Object.fromEntries(await Promise.all(['pen','chromium'].map(async key=>
      [key,screenPng((await asset(lane,key+'-artwork.png')).toString('base64'))])));
    for(const p of Object.values(png))assert.deepEqual([p.width,p.height],[460,276]);
    const cases=Object.values(r.comparison);
    assert.deepEqual(cases.map(c=>c.maxChannelError.penVsChromium),maxByLane[i]);
    for(const c of cases) {
      assert(c.stopsMatch&&c.geometricEndError<=.011&&c.boxError<=.0005);
      assert.equal(c.samples.length,7);
      for(const sample of c.samples) {
        for(const key of Object.keys(png))
          assert.deepEqual([...png[key].pixel(...sample.css.map(v=>Math.floor(v*2)))],sample[key]);
        assert(rgbDelta(sample.pen,sample.penPrediction)<=1);
        assert(rgbDelta(sample.chromium,sample.svgPrediction)<=1);
      }
    }
  }
});

// Feed synthetic .op-shaped data to test the acceptance comparator, not a product replay.
function synthetic(r,lineKey,nativeBounds=false) {
  const children=Object.entries(r.comparison).map(([id,c])=>{
    const [x,y,width,height]=nativeBounds ? c.chromiumBox : c.penBox;
    const [a,b]=lineKey==='svgGeometricEndsCss'
      ? c[lineKey].map(([u,v])=>[(u-x)/width,(v-y)/height]) : c[lineKey];
    const [dx,dy]=b.map((v,i)=>v-a[i]);
    const fill={type:'linear_gradient',angle:(Math.atan2(dx,-dy)*180/Math.PI+360)%360,
      boxGeometry:{center:a.map((v,i)=>(v+b[i])/2),length:Math.hypot(dx,dy)},
      stops:r.chromium.gradients[id].stops.map(([offset,color])=>({offset,color}))};
    return {name:id+'-path',type:'path',x,y,width,height,fill:[fill]};
  });
  return {pages:[{children:[{type:'frame',name:r.fixture.name,width:230,height:138,children}]}]};
}

test('local checker accepts the Pen wire and crop on both lanes', async()=>{
  for(const lane of lanes) {
    const r=await reference(lane);
    const result=checkImport(r,synthetic(r,'penBoxLine'),await asset(lane,'pen-artwork.png'));
    assert.equal(Object.keys(result).length,3);
    assert(Object.values(result).every(v=>v.endpointError<1e-11&&v.pixelError===0));
  }
});

test('ideal source endpoints fit the geometry tolerance without imitating Pen precision', async()=>{
  const r=await reference('isolates'), pen=await asset('isolates','pen-artwork.png');
  const result=checkImport(r,synthetic(r,'svgGeometricEndsCss',true),pen);
  assert(result['box-gradient'].endpointError>.01&&result['box-gradient'].endpointError<.02);
});

test('local checker rejects either native-only geometry or native paint alone', async()=>{
  const r=await reference('isolates');
  const [pen,chrome]=await Promise.all(['pen','chromium'].map(key=>asset('isolates',key+'-artwork.png')));
  assert.throws(()=>checkImport(r,synthetic(r,'svgPaintEquivalentBoxLine'),pen),/Pen endpoint mismatch/);
  assert.throws(()=>checkImport(r,synthetic(r,'penBoxLine'),chrome),/Pen pixel mismatch/);
});
