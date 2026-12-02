import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {test} from 'node:test';
import {applied,dpr,fixture,frame,layout,markers,node,paintDiff,register,text,vector,verifyPaint} from './model.mjs';

const source=JSON.parse(await readFile(new URL('../r144-goodies-effect-reference/witness.op',import.meta.url)));
test('fixture keeps authored Frame and children; effect and Fill are independent',()=>{
  const before=fixture(source);
  assert.deepEqual(node(before,frame),node(source,frame));
  const expected=applied(before,[frame],'effect');
  assert.deepEqual(node(expected,frame).effects.map(e=>e.type),['shadow','shader']);
  for(const id of [frame,text,vector])assert.deepEqual(node(expected,id).fill,node(before,id).fill);
  for(const id of [text,vector])assert.deepEqual(node(expected,id),node(before,id));
  const glyph=applied(before,[text],'effect');
  assert.deepEqual(node(glyph,frame).effects,node(before,frame).effects);
  assert.deepEqual(node(glyph,text).effects,[{type:'shader',preset:'ascii'}]);
  const fill=applied(before,[text,vector],'fill');
  assert.deepEqual(node(fill,frame).effects,node(before,frame).effects);
  assert.equal(node(fill,text).fill[0].preset,'iridescent_glass');
  assert.throws(()=>applied(before,[text,vector],'effect'));
});

test('menu dimensions reject reordered, detached and oversized rows',()=>{
  for(const [panel,wide] of [[[16,66,1266,897],true],[[16,66,728,628],false]]) {
    const w=wide?277.5:154.203,h=w*9/16,row=wide?20:16;
    const p=[49,229,w,h],bottom=p[1]+p[3]-8;
    const a=[p[0]+8,bottom-row*2-2,w-16,row],b=[p[0]+8,bottom-row,w-16,row];
    assert.deepEqual(layout(panel,p,a,b),[row,w-8,8+row*2+2]);
    assert.throws(()=>layout(panel,p,b,a));
    assert.throws(()=>layout(panel,p,a,[b[0]+1,...b.slice(1)]));
  }
});

// This verifies the replay oracle, not the renderer. The browser lane
// independently supplies all actual pixels.
test('two real-size markers and sampled masks can distinguish an effect from a fill',()=>{
  const origin=[132*dpr,204*dpr];
  const get=(x,y,kind)=>{
    const p=[(x-origin[0])/dpr,(y-origin[1])/dpr];
    const inside=([i,j,w,h])=>p[0]>=i&&p[1]>=j&&p[0]<i+w&&p[1]<j+h;
    for(const m of markers)if(inside([...m.at,6,6]))return m.rgb;
    if(inside([42,50,192,53]))return kind==='effect'? [60,60,60]:[0,0,0];
    if(inside([84,167,126,48]))return kind==='effect'? [180,180,180]:[204,204,204];
    if(inside([9,132,180,14]))return kind==='base'?[230,223,213]:[151,128,190];
    return [34,34,34];
  };
  const img=kind=>({width:760*2,height:760*2,pixel:(x,y)=>get(x,y,kind)});
  const base=img('base');
  assert.deepEqual(register(base),origin);
  const stats=kind=>paintDiff(base,img(kind),origin,origin);
  verifyPaint(stats('effect'),'effect');
  verifyPaint(stats('fill'),'fill');
  verifyPaint(stats('base'),'unchanged');
  assert.throws(()=>verifyPaint(stats('fill'),'effect'));
  assert.throws(()=>register(base,[origin[0]+1,origin[1]]));
});
