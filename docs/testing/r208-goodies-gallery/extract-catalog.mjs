// Read the gallery data literal. Do not execute downloaded JavaScript.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,writeFile} from 'node:fs/promises';
import {basename} from 'node:path';

const [chunk,liveOrder,output]=process.argv.slice(2);
assert(chunk&&liveOrder&&output,'CHUNK LIVE_ORDER_JSON OUTPUT');
const bytes=await readFile(chunk);
const sha256=createHash('sha256').update(bytes).digest('hex');
assert.equal(sha256,'f3581a082518be4cda970bab1c5c362fd095cc6dad25555ab8c27af034c7adb5');
const text=bytes.toString('utf8');
const anchor=text.indexOf('[{"id":"oval-stagger"');
assert(anchor>=0&&text.slice(anchor-12,anchor)==="JSON.parse('");
const escapes={n:'\n',r:'\r',t:'\t',b:'\b',f:'\f',v:'\v','\\':'\\',"'":"'","\"":"\"","0":"\0"};
let raw='',closed=false;
for(let i=anchor;i<text.length;i++){
  if(text[i]==="'"){closed=true;break;}
  if(text[i]!=='\\'){raw+=text[i];continue;}
  const kind=text[++i];
  if(kind==='u'||kind==='x'){
    const length=kind==='u'?4:2;
    const number=text.slice(i+1,i+1+length);
    assert(/^[a-f0-9]+$/i.test(number));
    raw+=String.fromCodePoint(parseInt(number,16));
    i+=length;
  } else {
    assert(Object.hasOwn(escapes,kind),'unknown literal escape '+kind);
    raw+=escapes[kind];
  }
}
assert(closed);
const source=JSON.parse(raw);
const order=JSON.parse(await readFile(liveOrder,'utf8'));
assert.equal(order.length,75);
assert.equal(source.length,75);
const byName=new Map(source.map(group=>[group.name,group]));
assert.equal(byName.size,75);
const assets=new Set(), videos=new Set(), examples=new Set(), stills=new Set(), ids=new Set();
const prefix='goodies/shader-library/';
const origin='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com';
const filename=(relative,kind,pattern)=>{
  assert.equal(relative,`${prefix}${kind}/${basename(relative)}`);
  assert(pattern.test(basename(relative)));
  return basename(relative);
};
const media=(url,kind,extension)=>{
  const u=new URL(url);
  assert(u.origin===origin&&!u.search&&!u.hash);
  return filename(u.pathname.slice(1),kind,new RegExp('^[a-f0-9]{20}\\.'+extension+'$'));
};
const safeFile=/^[a-zA-Z0-9][a-zA-Z0-9_-]*\.glsl$/;
const data=order.map(([name,variants])=>{
  const group=byName.get(name);
  assert(group);
  assert(variants.length===5&&group.examples.length===5);
  const tiles=variants.map((variant,i)=>{
    const sample=group.examples[i];
    assert.equal(sample.name,name+' — '+variant);
    assert(!ids.has(sample.id));
    ids.add(sample.id);
    assert(sample.placement===0||sample.placement===1);
    const glsl=filename(sample.glslFile,'assets',safeFile);
    const example=filename(sample.exampleFile,'examples',/^[a-z0-9][a-z0-9_-]*\.pen\.json$/);
    const still=media(sample.thumbnail,'images','webp');
    const video=sample.previewVideo?media(sample.previewVideo,'videos','webm'):null;
    const videoCodec=video?sample.previewCodec:null;
    if(video)assert(/^av01\.0\.(00|04)M\.08\.0\.111\.01\.01\.01\.0$/.test(videoCodec));
    const uniforms=Object.fromEntries(Object.entries(sample.uniforms).map(([key,value])=>{
      assert(/^[a-zA-Z_][a-zA-Z0-9_]*$/.test(key));
      assert(typeof value==='string'||Number.isFinite(value));
      return [key,value];
    }));
    assets.add(glsl);
    examples.add(example);
    stills.add(still);
    if(video)videos.add(video);
    return {variant,label:sample.label,glsl,example,exampleIndex:sample.exampleIndex,still,video,videoCodec,
      size:[sample.width,sample.height],effect:sample.placement===1,uniforms,hasBitmaps:!!sample.bitmaps?.length};
  });
  assert(typeof group.caption==='string'&&group.caption.length>0);
  return {family:name,caption:group.caption,credit:group.credit||null,tiles};
});
assert.equal(ids.size,375);
assert.equal(assets.size,102);
assert.equal(examples.size,75);
const report={version:1,source:{sha256,bytes:bytes.length},counts:{
  families:data.length,tiles:ids.size,programs:assets.size,editableExamples:examples.size,stills:stills.size,videos:videos.size,
},families:data};
await writeFile(output,`{\"version\":${report.version},\"source\":${JSON.stringify(report.source)},\"counts\":${JSON.stringify(report.counts)},\"families\":[\n`+
  data.map(x=>JSON.stringify(x)).join(',\n')+'\n]}\n');
console.log(JSON.stringify(report.counts));
