import assert from 'node:assert/strict';
import {readFile, writeFile} from 'node:fs/promises';
import {dirname, join} from 'node:path';
import {assets, sha} from './network.mjs';
import {actions} from './ui.mjs';

const [widePath,compactPath,output]=process.argv.slice(2);
assert(widePath&&compactPath,'Usage: node verify.mjs WIDE_RECEIPT COMPACT_RECEIPT [COMPACT_EVIDENCE_JSON]');
const inputs=await Promise.all([widePath,compactPath].map(async path=>{
  const bytes=await readFile(path,'utf8');
  assert(!/file:\/\/\/(?!<scratch-doc>)/.test(bytes),'no scratch document IDs leaked');
  const r=JSON.parse(bytes);
  assert(r.complete,'browser replay completed');
  for(const [scenario,p] of Object.entries(r.profiles)) {
    assert.equal(p.network.serviceOrProviderResponses,0);
    for(const request of p.network.admittedStatic) {
      assert.equal(request.method,'GET');
      assert(assets.some(a=>a.name===request.asset&&a.origin===request.origin&&a.path===request.path&&
        a.types.includes(request.type)),'only original reviewed official assets passed');
    }
    for(const response of p.network.responses.filter(x=>x.sha256)) {
      assert.equal(response.status,200);
      assert.equal(response.sha256,assets.find(a=>a.name===response.asset).sha256);
    }
    for(const s of Object.values(p.screenshots)) {
      const png=await readFile(join(dirname(path),s.file));
      assert.equal(sha(png),s.sha256,'screenshot digest for '+scenario);
      assert.deepEqual([png.readUInt32BE(16),png.readUInt32BE(20)],r.view.slice(0,2).map(x=>x*r.view[2]));
    }
  }
  return r;
}));
const [wide,compact]=inputs;
assert.deepEqual(wide.view,[1298,900,2]);assert.deepEqual(compact.view,[820,760,2]);
const {empty,selected,targeted}=wide.profiles;
assert(empty&&selected&&targeted,'the three distinct authored contexts are required');
const use='Use Shader Example', add='Add Shader Fill', effect='Apply Shader Effect', copy='Copy Fill', body='Tile body';
const cases=[...actions,body];
const ref='file:///<scratch-doc>/shaders/ascii-echo.glsl';
const values={u_rows:68.08,u_paper:'#004a25ff',u_ink:'#57f7ffff'};
const node=(p,a)=>{
  const items=p.checks[a].authored?.nodes;
  assert.equal(items?.length,1,'one selected serialized node for '+a);
  return items[0];
};
const sameFillAndEffect=(a,b)=>{assert.deepEqual(a.fill,b.fill);assert.deepEqual(a.effect,b.effect);};
const shader=(f,enabled)=>{
  assert.equal(f.type,'shader');
  assert.equal(f.url,ref);
  assert.deepEqual(f.uniforms,values);
  assert.equal(f.enabled,enabled);
};
const beforeNodes=p=>p.baseline.model.nodes[0];
for(const p of [empty,selected,targeted]) {
  for(const action of cases) {
    const c=p.checks[action];
    assert.equal(c.clicks.length,1);
    assert(c.clicks[0].trusted&&c.clicks[0].name.startsWith(action===body?'Use shader example:':action+':'));
    assert.equal(c.after.galleryOpen,action===copy);
    if(action!==body)assert(c.control.hit&&!c.control.disabled&&c.control.role==='button');
  }
  const payload=p.checks[copy].outgoing;
  assert.equal(payload.operation,'write');
  assert.deepEqual(payload.items,[{'text/html':{bytes:296,empty:false}}]);
  assert.deepEqual(payload.htmlEnvelope.attributes,['data-pen-property-clipboard']);
  assert.deepEqual(payload.htmlEnvelope.tags,['span']);
  assert(payload.htmlEnvelope.innerTextEmpty);
  assert.equal(payload.htmlEnvelope.payloadEncoding,'base64 of UTF-8 JSON');
  assert.equal(payload.plainTextMeaning,'absent');
  assert.deepEqual(payload.base64JSONShape,{fills:{type:'string',enabled:'boolean',url:'string',
    uniforms:{u_rows:'number',u_paper:'string',u_ink:'string'}}});
  shader(payload.decodedPaints[0].fields,true);
  assert.deepEqual(p.checks[copy].after.layers,p.checks[copy].before.layers);
}
const useExample=node(empty,use);
assert.equal(useExample.type,'frame');
assert.equal(useExample.name,'ASCII Echo — Shader only');
assert.deepEqual([useExample.width,useExample.height],[512,288]);
assert.equal(useExample.clip,true);
assert.equal(useExample.children.length,7);
assert.equal(empty.checks[use].artifact.count,5);
assert.equal(empty.checks[use].artifact.index1.width,512);
assert.equal(empty.checks[use].artifact.index1.height,288);
assert.deepEqual(empty.checks[use].layersExpanded.slice(1,-1).map(x=>x.name),
  useExample.children.map(x=>x.name).reverse());
assert(empty.checks[use].layersExpanded[0].selected==='true'&&empty.checks[use].layersExpanded[0].expanded==='true');
const svg=empty.checks[use].svg;
assert(svg.available&&svg.imageElement&&!svg.pathElement);
assert.deepEqual([svg.width,svg.height,svg.viewBox],['512','288','0 0 512 288']);
shader(useExample.children.at(-1).fill,true);
assert.deepEqual(useExample,node(empty,body));
for(const action of [add,effect]) {
  const n=node(empty,action);
  assert.equal(n.type,'frame');
  assert(!n.children?.length,'only Use Example (or body) inserts the example children');
  assert.deepEqual(empty.checks[action].after.geometry,{X:-63,Y:-144,W:512,H:288});
  assert.deepEqual(empty.checks[action].afterUndo.layers,empty.baseline.layers);
}
shader(node(empty,add).fill,true);
assert.equal(node(empty,effect).fill,'#ffffff');
shader(node(empty,effect).effect,undefined);

for(const p of [selected,targeted]) {
  const prev=beforeNodes(p);
  for(const action of [use,add,body]) {
    const n=node(p,action);
    assert.equal(n.type,'rectangle');
    assert.equal(n.fill.length,2);
    assert.equal(n.fill[0],prev.fill);
    shader(n.fill[1],true);
    assert.deepEqual(n.effect,prev.effect);
    assert.deepEqual(p.checks[action].afterUndo.model.nodes,p.baseline.model.nodes);
  }
  const n=node(p,effect);
  assert.equal(n.fill,prev.fill);
  assert.equal(n.effect.length,2);
  assert.deepEqual(n.effect[0],Array.isArray(prev.effect)?prev.effect[0]:prev.effect);
  shader(n.effect[1],undefined);
  sameFillAndEffect(node(p,copy),prev);
  assert.deepEqual(p.checks[effect].afterUndo.model.nodes,p.baseline.model.nodes);
}
assert.equal(targeted.baseline.model.nodes[0].effect[1].url,'');
assert(targeted.checks[effect].after.card?.sourceField);
assert(targeted.checks[effect].after.card.text.includes('u_backdrop'));
assert(!selected.checks[effect].after.card);
const ordinaryWithOpenShader='Apply Shader Effect via ordinary Goodies';
const sameOpenRow=targeted.checks[ordinaryWithOpenShader];
assert.equal(sameOpenRow.galleryEntry.via,'ordinary Goodies');
assert.deepEqual(sameOpenRow.galleryEntry.card?.types,['Shader']);
assert(sameOpenRow.after.card?.text.includes('u_backdrop'));
assert.deepEqual(node(targeted,ordinaryWithOpenShader),node(targeted,effect));
const pasted=selected.checks[copy].paste;
assert(pasted.menuChanged&&pasted.menu.events.some(e=>e.type==='clipboard.read'));
assert.deepEqual(pasted.menu.result.nodes,selected.checks[add].authored.nodes);
assert.deepEqual(pasted.afterUndo,pasted.baseline);

const fields=(p,action)=>{
  const c=p.checks[action], after=c.after;
  return {click:c.clicks[0],entry:c.galleryEntry.via,cardInGallery:c.galleryEntry.card?.types??null,
    galleryAfter:after.galleryOpen,cardAfter:after.card?.types??null,
    selected:after.layers.filter(x=>x.selected==='true').map(x=>x.name),layerRows:after.layers.length,
    positionAndSize:after.geometry,fillSection:after.fill,effectsSection:after.effects,
    model:action===body&&p===empty?'same as Use Shader Example':c.authored?.nodes,
    matchedUndo:c.afterUndo?(p===empty?true:JSON.stringify(c.afterUndo.model?.nodes)===JSON.stringify(p.baseline.model.nodes)):undefined,
    toast:after.notices.filter(x=>/Applied ASCII Echo|Fill copied/.test(x)),
    svg:c.svg,
  };
};
const layout={};
for(const [i,r] of inputs.entries()) {
  const g=r.profiles.layout.geometry;
  assert.deepEqual(g.large.hoverActions.map(x=>x.box[3]),[20,20,20,20]);
  assert.deepEqual(g.small.hoverActions.map(x=>x.box[3]),Array(4).fill(i===0?20:16));
  for(const t of [g.large,g.small]) {
    assert(t.hoverActions.every(x=>x.hit&&!x.disabled&&x.role==='button'));
    assert(t.idleActions.every(x=>!x[1]));
    assert(t.bodyPoint?.owner.startsWith('Use shader example:'));
  }
  layout[r.lane]=g;
}
const staticReceipts=Object.fromEntries(inputs.map(r=>[r.lane,Object.fromEntries(Object.entries(r.profiles).map(([key,p])=>[key,{
  bootRequests:p.network.bootRequests,
  blockedCounts:p.network.blockedCounts,
  uniqueAssets:p.network.responses.filter(x=>x.sha256).map(({asset,bytes,status,mime,sha256})=>({asset,bytes,status,mime,sha256}))
    .filter((x,i,list)=>list.findIndex(y=>x.asset===y.asset)===i),
  serviceOrProviderResponses:p.network.serviceOrProviderResponses,
}]))]));
const evidence={
  fixture:wide.variant,
  chrome:wide.profiles.layout.chrome,
  view:{wide:wide.view,compact:compact.view},
  layout,
  baseline:{empty:empty.baseline,selected:selected.baseline.model,targeted:targeted.baseline.model},
  contexts:Object.fromEntries(Object.entries({empty,selected,targeted}).map(([context,p])=>[
    context,Object.fromEntries(Object.keys(p.checks).map(a=>[a,fields(p,a)])),
  ])),
  example:{artifact:empty.checks[use].artifact,expandedLayers:empty.checks[use].layersExpanded},
  copy:{...selected.checks[copy].outgoing,observedContexts:['empty','selected','targeted']},
  sameDocumentPaste:{keyboardEvents:pasted.events,keyboardChangedModel:pasted.changed,contextMenuEvents:pasted.menu.events,
    contextMenuChangedModel:pasted.menuChanged,copiedFillMatchesDirectAction:true,oneUndoMatchesBaseline:true},
  staticReceipts,
  screenshots:inputs.flatMap(r=>Object.values(r.profiles).flatMap(p=>Object.values(p.screenshots)))
    .filter(s=>['wide-large-hover.png','compact-small-hover.png','wide-example-selected.png','wide-targeted-effect.png'].includes(s.file)),
};
// One line per action/geometry subobject keeps the committed receipt
// navigable without repeating hundreds of numeric box lines.
function compactJson(value,depth=0) {
  if(!value||Array.isArray(value)||typeof value!=='object'||depth>=4)return JSON.stringify(value);
  const entries=Object.entries(value).filter(([,v])=>v!==undefined);
  if(!entries.length)return '{}';
  const next='  '.repeat(depth+1);
  return '{\n'+entries.map(([k,v])=>next+JSON.stringify(k)+': '+compactJson(v,depth+1)).join(',\n')+
    '\n'+'  '.repeat(depth)+'}';
}
if(output)await writeFile(output,compactJson(evidence)+'\n');
console.log('Verified signed-out gallery action matrix, scoped assets, paste, and screenshot hashes');
