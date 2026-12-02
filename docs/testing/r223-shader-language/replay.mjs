// Exercise the optimized editor, not a substituted shader transport.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {lanes,mediaHost,mid,runLane,stagedFixture} from '../r218-catalog-release/browser-kit.mjs';
import {sha} from '../r137-linear-box/model.mjs';

const [arg,pkg,daemon,capture,desktop,wanted]=process.argv.slice(2);
assert(arg&&pkg&&daemon&&capture&&desktop&&(!wanted||wanted in lanes),
  'OUTPUT PACKAGE DAEMON CAPTURE DESKTOP [wide|compact]');
const out=resolve(arg),bundle=resolve(pkg),fixture=join(out,'input.op');
process.env.OPENPENCIL_REPLAY_DAEMON=resolve(daemon);
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const assets=JSON.parse(await readFile(join(capture,'assets-receipt.json'),'utf8')).rows;
const name='glass-marbles.glsl';
const digest=assets.find(row=>row.name===name)?.sha256;
assert(digest);
const family='Glass Marbles — Shader only';
const body='Use shader example: '+family;
const base='https://app.pen.dev', prefix='/goodies/shader-library/';
const source=prefix+'assets/'+name, example=prefix+'examples/glass-marbles.pen.json';
const manifest=JSON.parse(await readFile(new URL('../../../crates/op-editor-core/assets/pen-shader-catalog-v1.json',import.meta.url)));
const poster=prefix+'images/'+manifest.families.find(f=>f.family==='Glass Marbles').tiles[1].still;
const allowed=(u,m)=>m==='GET'&&!u.search&&(u.origin===base&&[source,example].includes(u.pathname)
  ||u.origin===mediaHost&&u.pathname===poster);

// An opaque, 7×3 image, to distinguish decoded texels from 102×56 geometry,
// DPR, and the missing sampler's exact 1×1 transparent child.
const image='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAcAAAADCAYAAABfwxXFAAAAEklEQVR4nGPg3nLvPy7MQLYkADDJNs34Q4mdAAAAAElFTkSuQmCC';
const probe=`#version 100
uniform sampler2D picture;
uniform sampler2D unbound;
void main() {
  ivec2 px = textureSize(picture, 0);
  ivec2 missing = textureSize(unbound, 0);
  vec4 clearPixel = texture2D(unbound, vec2(0.5));
  vec4 ink = texture2D(picture, vec2(0.5));
  bool valid = px.x == 7 && px.y == 3 && missing.x == 1 && missing.y == 1 &&
               clearPixel.a < 0.001 && ink.b > 0.8 && ink.a > 0.99;
  gl_FragColor = valid ? vec4(144.0, 202.0, 63.0, 255.0) / 255.0 : vec4(1.0, 0.0, 1.0, 1.0);
}`;
const good=[144,202,63], original=[223,50,146];
const rect=(id,name,x,y,w,h,color)=>({id,name,type:'rectangle',x,y,width:w,height:h,fill:[{type:'solid',color}]});
const measure=rect('extent','Actual texture extent',48,10,102,56,'#294A6B');
measure.effects=[{type:'shader',penShader:{url:'test-extent.glsl',glsl:probe},uniforms:{picture:image}}];
const marbles=rect('marble','Marble witness',48,102,176,112,'#DF3292');
await mkdir(out,{recursive:true});
await stagedFixture(out,'input.op',{version:'1.0.0',pages:[{id:'lab',name:'Catalogue language',children:[measure,marbles]}]});
const page=d=>d.pages[0].children;
const equal=(p,c)=>c.every((v,i)=>p[i]===v);
const snap=async b=>screenPng(await b.shot());
const where=(p,color)=>{
  const found=[];
  for(let y=100;y<p.height-90;y+=6)for(let x=44;x<p.width-64;x+=6){
    if(equal(p.pixel(x,y),color))found.push([x,y]);
  }
  return found;
};
async function visible(b,c,label){
  return until(async()=>{
    const pts=where(await snap(b),c);
    return pts.length>90&&pts;
  },label,16000);
}
async function openOn({b,open,lookup,find},command){
  await open();
  const [,t,,h]=(await find('Shaders','tabpanel')).box;
  for(let i=0;i<55;i++){
    const card=await lookup(body,'button');
    if(card&&card.box[1]>=t+8&&card.box[1]+card.box[3]<t+h-6)break;
    const dy=card&&card.box[1]<t+8?-165:340;
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:370,y:350,deltaX:0,deltaY:2*dy});
    await b.stable();
  }
  const [x,y,w,hh]=(await find(body,'button')).box;
  assert(hh>80&&y>=t+8&&y+hh<t+h-6);
  await b.move([x+w/2,y+2]);
  const action=await find(command+': '+family,'button');
  assert(!action.disabled);
  await b.click(mid(action.box));
  await until(async()=>!await lookup('Goodies','dialog'),'official shader authoring commits',22000);
}

for(const lane of Object.keys(lanes).filter(l=>!wanted||l===wanted)){
  const savedPath=join(out,lane+'-saved.op');
  await runLane({bundle,out,lane,fixture,allow:allowed,reduced:true},async args=>{
    const {b,layer,read,doc,saved,gate,shot,record,mod}=args;
    const initial=await doc();
    assert.equal(page(initial).length,2);
    record.extent={rasterSamples:(await visible(b,good,'both measured sampler sizes and pixels')).length,rgb:good};
    await shot('measured-extent');
    await b.click(mid((await layer(marbles.name)).box));
    const sidebar=(await read()).find(e=>e.id==='1022');
    if((sidebar?.pressed??sidebar?.expanded)==='true')await b.click(mid(sidebar.box));
    await b.stable();
    const points=await visible(b,original,'unedited marble swatch');
    await openOn(args,'Apply Shader Effect');
    const row=await until(async()=>page(await doc()).find(n=>n.id==='marble')?.effects?.[0],
      'actual official program attached',15000);
    assert.equal(sha(Buffer.from(row.penShader.glsl)),digest);
    assert(!Object.hasOwn(row.uniforms,'u_env'));
    const visibleEffect=await until(async()=>{
      const png=await snap(b), tones=new Set(), changed=points.filter(([x,y])=>{
        const p=png.pixel(x,y);
        tones.add(p.join(','));
        return !equal(p,original);
      }).length;
      return changed>points.length*.7&&tones.size>10&&{changed,tones:tones.size};
    },'real official program paints varied pixels',22000);
    await shot('marbles-on-canvas');
    const file=await saved();
    await writeFile(savedPath,file);
    assert.equal(sha(Buffer.from(page(JSON.parse(file)).find(n=>n.id==='marble').effects[0].penShader.glsl)),digest);
    assert(gate.responses.some(r=>r.path===source&&r.status===200));
    record.effect={scenePixels:points.length,...visibleEffect,program:digest,saved:sha(file)};

    await b.key('z','KeyZ',mod);
    await until(async()=>JSON.stringify(await doc())===JSON.stringify(initial),'one Undo restores the original document');
    await b.key('Escape');
    await openOn(args,'Use Shader Example');
    const artifact=await until(async()=>page(await doc()).find(n=>n.name===family),'original editable example');
    assert.deepEqual([artifact.width,artifact.height,artifact.children?.length],[512,288,1]);
    assert(artifact.children.some(child=>child.fill?.some(fill=>fill.type==='shader')));
    assert(gate.responses.some(r=>r.path===example&&r.status===200));
    record.example={size:[artifact.width,artifact.height],children:artifact.children.length};
    await shot('editable-example');
  });
  const cold=join(out,lane+'-cold');
  await mkdir(cold,{recursive:true});
  await runLane({bundle,out:cold,lane,fixture:savedPath,allow:()=>false,reduced:true},async({b,doc,record,gate})=>{
    const node=page(await doc()).find(n=>n.id==='marble');
    assert.equal(sha(Buffer.from(node.effects[0].penShader.glsl)),digest);
    const spots=await visible(b,good,'cold reopen runs both size queries locally');
    record.cold={sourceRequests:gate.delivered.filter(r=>r.host===base).length,program:digest,extentSamples:spots.length};
    assert.equal(record.cold.sourceRequests,0);
  });
}

const named=wanted??'wide';
const saved=join(out,named+'-saved.op'), rendered=join(out,'native');
await mkdir(rendered,{recursive:true});
const bin=resolve(desktop);
const args=['--render-shots',saved,rendered,'2'];
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
const run=spawnSync(sandbox??bin,sandbox?['-p','(version 1)(allow default)(deny network*)',bin,...args]:args,{
  timeout:60000,encoding:'utf8',stdio:['ignore','ignore','pipe'],env:{...process.env,
    OPENPENCIL_RENDER_NO_FETCH:'1',OPENPENCIL_DEV_PROFILE_DIR:join(out,'native-profile'),},
});
assert(!run.error&&!run.signal&&run.status===0,run.stderr);
const r=screenPng((await readFile(join(rendered,'extent.png'))).toString('base64'));
assert.deepEqual([...r.pixel(Math.floor(r.width/2),Math.floor(r.height/2))],good);
const m=screenPng((await readFile(join(rendered,'marble.png'))).toString('base64'));
const palette=new Set();
for(let y=16;y<m.height-16;y+=4)for(let x=16;x<m.width-16;x+=4)palette.add(m.pixel(x,y).join(','));
assert(palette.size>10);
await writeFile(join(out,'native.json'),JSON.stringify({document:sha(await readFile(saved)),desktop:sha(await readFile(bin)),
  extent:good,marbleTones:palette.size,deniedNetwork:!!sandbox})+'\n');
