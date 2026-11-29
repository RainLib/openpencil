// Actual shared Inspector input on a disposable CanvasKit editor and daemon.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {copyFile,mkdir,readFile,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

const [outArg,bundleArg,serverArg,feature,desktopArg,...flags] = process.argv.slice(2);
assert(outArg&&bundleArg&&serverArg,'OUTPUT BUNDLE SERVER [--parameters [DESKTOP] [--anchors] [--ranges] [--colors]]');
const anchors=flags.includes('--anchors');
const rangeProbe=flags.includes('--ranges')?await import('../r203-shader-range/product-range.mjs'):null;
const colorProbe=flags.includes('--colors')?await import('../r207-shader-color/product-color.mjs'):null;
const out=resolve(outArg), [bundle,server]=await Promise.all([bundleArg,serverArg].map(p=>realpath(p)));
const nativeProbe = [204,54,104], marker=[255,2,202], dpr=2;
const samplePath='/goodies/shader-library/assets/ascii-echo.glsl';
const sampleOrigin='https://app.pen.dev';
const expectedSample='5a2e1f9de8ffc58e5aff11dd2266ddc9810077f0ac85b6fc8e7bef15534177a8';
const shadow={type:'shadow',offsetX:0,offsetY:4,blur:4,spread:0,color:'#00000040'};
const rect=(id,x,y,width,height,fill,extra={})=>({type:'rectangle',id,name:id,x,y,width,height,fill,...extra});
const doc={version:'1.0.0',pages:[{id:'shader-lab',name:'Shader lab',children:[
  {type:'frame',id:'artboard',name:'Shader lab',x:0,y:0,width:380,height:245,layout:'none',fill:'#E3E5E9',children:[
    rect('reference-marker',24,12,12,12,'#FF02CA'),
    rect('Shader witness',57,50,151,142,'#CC3668',{effects:[shadow]}),
    rect('Other layer',258,96,53,42,'#0E6B39'),
  ]},
]}]};
const glsl=(rgb)=>'#version 100\nprecision highp float;\nvoid main() { gl_FragColor = vec4('+rgb+', 1.0); }\n';
const linkedFragment='#version 100\nprecision highp float;\n'
  +'/** @label Gain @default 0.24 @range 0, 1 */\nuniform float gain;\n'
  +'void main() { gl_FragColor = vec4(gain, 0.45, 0.83, 1.0); }\n';
const files=[
  ['chroma.glsl',glsl('0.15, 0.72, 0.42')],
  ['linked.frag',linkedFragment],
  ['invalid.glsl','#version 100\nvoid main() { gl_FragColor = notDeclared; }\n'],
];
await mkdir(out,{recursive:true});
for(const [file,source] of files) await writeFile(join(out,file),source);
const fixture=join(out,'shader-lab.op'), saved=join(out,'saved.op');
await writeFile(fixture,JSON.stringify(doc,null,2)+'\n');
process.env.OPENPENCIL_REPLAY_DAEMON=server;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const receipt={wasm:await hashFile(join(bundle,'op_host_web_bg.wasm')),lanes:[]};
const stage=dir=>copyFile(join(out,'linked.frag'),join(dir,'linked.frag'));

function elements() {
  return Array.from(document.querySelectorAll('[data-op-a11y-id][data-op-bounds]'),e=>({
    id:e.dataset.opA11yId, parent:e.parentElement?.dataset.opA11yId,
    box:e.dataset.opBounds.split(',').map(Number), label:e.getAttribute('aria-label'),
    role:e.getAttribute('role'), selected:e.getAttribute('aria-selected'),
    pressed:e.getAttribute('aria-pressed'), expanded:e.getAttribute('aria-expanded'),
    value:e.getAttribute('aria-description'),
  })).filter(e=>e.box.length===4&&e.box[2]>e.box[0]&&e.box[3]>e.box[1]);
}
const boxCenter=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
const named=(role,label)=>e=>e.label===label&&(!role||e.role===role);
const mode=e=>e.role==='dialog'&&e.label==='Shader';
const row=e=>e.role==='button'&&e.label==='Shader'&&e.expanded!==null;
const referenceAnchors={
  1298:{empty:[801,471.5,1065,890.25],loaded:[801,148,1065,890]},
  820:{empty:[323,331.5,587,750.25],loaded:[323,10,587,752]},
};
const paper=[0,74,37], paperProbes=[[72,84],[92,93],[110,105],[146,118],[181,151]];
const rgbaMatches=(actual,expected)=>actual.every((v,i)=>Math.abs(v-expected[i])<=2);

function register(base64) {
  const png=screenPng(base64);
  const matches=(x,y)=>Array.from(png.pixel(x,y)).every((c,i)=>c===marker[i]);
  for(let y=0;y<png.height-12*dpr;y++) for(let x=0;x<png.width-12*dpr;x++) {
    if(matches(x,y)&&matches(x+12*dpr-1,y)&&matches(x,y+12*dpr-1)) {
      return {position:[x/dpr,y/dpr],pixel:(u,v)=>Array.from(png.pixel(x+(u-24)*dpr,y+(v-12)*dpr))};
    }
  }
  return null;
}

async function lane(viewport, cold=false) {
  await withDaemon(bundle,false,async(base,file)=>withChrome(async b=>{
    const result={viewport,steps:[]};
    const served=await fetch(base+'/pkg/op_host_web_bg.wasm',{cache:'no-store',redirect:'error'});
    assert(served.ok&&sha(Buffer.from(await served.arrayBuffer()))===receipt.wasm,'exact staged production package served');
    const key=(k,code,modifier)=>b.key(k,code,modifier);
    await b.size(...viewport,dpr);
    await b.cdp('DOM.enable');
    await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    const boot=localBoot(base);
    const network=await guardNetwork(b,(u,m,t)=>boot(u,m,t)
      || (u.origin===base&&m==='POST'&&['/api/file/save','/api/file/shader-source','/api/mcp/document'].includes(u.pathname))
      || (!cold&&u.origin===sampleOrigin&&u.pathname===samplePath&&m==='GET'));
    await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    const mod=await b.js('navigator.platform.includes("Mac") ? 4 : 2');
    const list=()=>b.js('('+elements.toString()+')()');
    const lookup=async pred=>(await list()).find(pred);
    const find=async(pred,label)=>{
      try { return await until(()=>lookup(pred),label,13000); }
      catch(error) {
        await writeFile(join(out,'failed-ax.json'),JSON.stringify(await list(),null,2)+'\n');
        await artifact('failed');
        throw error;
      }
    };
    const click=el=>b.click(boxCenter(el.box));
    const artifact=async(name)=>{
      await b.stable();
      const png=await b.shot();
      await writeFile(join(out,String(viewport[0])+'-'+name+'.png'),Buffer.from(png,'base64'));
      return png;
    };
    const docState=async()=>(await get(base,'/api/mcp/document')).document;
    const effects=async()=>(await docState()).pages[0].children[0].children.find(n=>n.id==='Shader witness').effects;
    const check=async(label,pred)=>{
      try {
        await until(async()=>{
          const list=await effects();
          return pred(list)&&list;
        },label,16000);
      } catch (error) {
        const responses=b.events.filter(e=>e.method==='Network.responseReceived'
          &&e.params.response.url.includes('/shader-source'))
          .map(e=>[new URL(e.params.response.url).pathname,e.params.response.status]);
        await writeFile(join(out,'failed-state.json'),JSON.stringify({label,
          effects:(await effects()).map(e=>({...e,penShader:e.penShader?{url:e.penShader.url,glsl:!!e.penShader.glsl}:undefined})),
          responses,network:network.result().blocked,controls:await list()},null,2)+'\n');
        await artifact('failed-state');
        throw error;
      }
      const current=await effects();
      assert.deepEqual(current[0],shadow,'sibling drop shadow is unchanged');
      const shape=(await docState()).pages[0].children[0].children.find(n=>n.id==='Other layer');
      assert(!shape.effects?.length,'other layer stays unchanged');
      result.steps.push(label);
      return current[1];
    };
    const goTo=async(pred,label)=>{
      const el=await find(e=>e.id==='2000','Inspector');
      const [x,y]=boxCenter(el.box);
      for(let i=0;i<7;i++) {
        const shown=await lookup(pred);
        if(shown&&shown.box[3]-shown.box[1]>=12) return shown;
        await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaY:355,deltaX:0});
        await b.stable();
      }
      throw Error('no reachable '+label);
    };
    const pixel=async(expected,label)=>{
      let samples;
      try {
        const measure=await until(async()=>{
          const probe=register(await b.shot());
          if(!probe) return false;
          const positions=expected===paper?paperProbes:[[110,105]];
          samples=positions.map(([x,y])=>probe.pixel(x,y));
          return samples.find(read=>rgbaMatches(read,expected));
        },label,18000);
        result.steps.push({label,measure});
      } catch(error) {
        await artifact('failed-pixel');
        throw Error(label+' expected '+JSON.stringify(expected)+' but measured '+JSON.stringify(samples),{cause:error});
      }
    };
    await find(e=>e.id==='4000','editor mounted');
    const sidebar=await find(e=>e.id==='1022','layer sidebar');
    if((sidebar.pressed??sidebar.expanded)!=='true') await click(sidebar);
    await click(await find(e=>e.id==='1011','Layers tab'));
    await click(await find(named('treeitem','Shader witness'),'authoring test shape'));
    const sidebarNow=await find(e=>e.id==='1022','sidebar toggle');
    if((sidebarNow.pressed??sidebarNow.expanded)==='true') await click(sidebarNow);
    await b.stable();
    // Move the witness clear of both the empty and loaded cards before sampling.
    const registered=await until(async()=>register(await b.shot()),'100% marked artboard');
    const target=[70,156], delta=target.map((v,i)=>v-registered.position[i]);
    const ranges=[[88,viewport[0]-249],[70,viewport[1]-74]];
    const steps=Math.max(1,...delta.map((v,i)=>Math.ceil(Math.abs(v)/(ranges[i][1]-ranges[i][0]-24))));
    const move=delta.map(v=>v/steps);
    const start=ranges.map(([lo,hi],i)=>(Math.max(lo,lo-move[i])+Math.min(hi,hi-move[i]))/2);
    const finish=start.map((v,i)=>v+move[i]);
    for(let i=0;i<steps;i++) {
      await b.move(start);
      await b.down(start,{button:'middle',buttons:4});
      await b.move(finish,{button:'middle',buttons:4});
      await b.up(finish,{button:'middle'});
      await b.stable();
    }
    result.marker=await until(async()=>{
      const point=register(await b.shot())?.position;
      return point?.every((v,i)=>Math.abs(v-target[i])<=2)&&point;
    },'canvas pan left both Shader card states unobscured');
    const input=async()=> {
      const card=await find(mode,'Shader inspector');
      return find(e=>e.parent===card.id&&e.role==='textbox'
        &&(e.label==='Shader path or URL'||(feature!=='--parameters'&&e.label===null)), 'path/URL field');
    };
    const openCard=async()=> {
      if(!await lookup(mode)) await click(await goTo(row,'Shader row'));
      return find(mode,'open effect card');
    };
    const choose=async(path)=>{
      await openCard();
      const since=b.events.length;
      await click(await find(named('button','Choose shader file'),'real file chooser control'));
      const chooser=await until(()=>b.events.slice(since).find(e=>e.method==='Page.fileChooserOpened'),
        'Chrome dispatched the file chooser',10000);
      assert.equal(chooser.params.mode,'selectSingle');
      await b.cdp('DOM.setFileInputFiles',{files:path?[join(out,path)]:[],backendNodeId:chooser.params.backendNodeId});
    };
    const url=body=>body[1]?.penShader?.url;
    const loaded=(body,source)=>body.length===2&&url(body)===source&&Boolean(body[1].penShader.glsl);
    if(cold) {
      const loadedEffect=await check('saved exact embedded program reopened',e=>loaded(e,'shaders/ascii-echo.glsl'));
      assert.equal(sha(Buffer.from(loadedEffect.penShader.glsl)),expectedSample);
      assert.equal(await hashFile(file),receipt.save);
      result.loaded=(await openCard()).box;
      if(anchors) assert.deepEqual(result.loaded,referenceAnchors[viewport[0]].loaded);
      await pixel(paper,'cold-open exact program renders without any shader source request');
      await artifact('cold-open');
      result.sourceRequests=network.result().delivered.filter(([,o])=>o===sampleOrigin).length;
      assert.equal(result.sourceRequests,0);
      receipt.cold=result;
      return;
    }
    await click(await goTo(named('button','Effects +'),'Effects add'));
    await click(await find(e=>e.label==='Shader'&&['menuitem','button'].includes(e.role)&&e.expanded===null,
      'generic Shader menu option'));
    const dialog=await find(mode,'the add opened the generic Shader card immediately');
    const [l,t,r,bot]=dialog.box;
    assert.equal(r-l,264,'reference width');
    assert(Math.abs((bot-t)-418.75)<=1,'reference empty-card height '+(bot-t));
    result.empty=dialog.box;
    if(anchors) assert.deepEqual(result.empty,referenceAnchors[viewport[0]].empty);
    await check('one empty Shader',e=>e.length===2&&e[1].type==='shader'&&!e[1].penShader);
    await pixel(nativeProbe,'empty Shader preserves the canvas');
    await artifact('empty');
    await choose('chroma.glsl');
    const embedded=await check('file chooser installed the raw fragment into the active row',e=>loaded(e,'chroma.glsl'));
    assert.equal(embedded.penShader.glsl,files[0][1]);
    await pixel([38,184,107],'real Web shader compilation and changed pixels');
    await choose(null);
    await check('cancelling the chooser preserves the working source',e=>loaded(e,'chroma.glsl'));
    await choose('invalid.glsl');
    await find(e=>e.label?.includes('notDeclared'),'actual compiler error on the Shader card');
    await check('compiler rejection did not replace the working effect',e=>loaded(e,'chroma.glsl'));
    await key('z','KeyZ',mod);
    await check('one Undo goes straight back to the empty card',e=>e.length===2&&!e[1].penShader);
    await find(mode,'card remained open after Undo');
    await pixel(nativeProbe,'file import undone exactly');
    await click(await input());
    await b.stable();
    const active=()=>b.js('({id:document.activeElement?.id, value:document.activeElement?.value})');
    const pathFocus=await active();
    await key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text:'./linked.frag'});
    const pathDraft=await active();
    result.pathInput={before:pathFocus,after:pathDraft};
    await writeFile(join(out,'path-focus.json'),JSON.stringify(result.pathInput,null,2)+'\n');
    await key('Enter','Enter');
    const linked=await check('relative path loaded actual .frag from the bound project',e=>loaded(e,'./linked.frag'));
    assert.equal(linked.penShader.glsl,linkedFragment);
    await pixel([61,115,212],'local path drives real canvas');
    if(feature==='--parameters') {
      await click(await find(named('textbox','Gain'),'actual linked Gain control'));
      await b.stable();
      await key('a','KeyA',mod);
      await b.cdp('Input.insertText',{text:'0.55'});
      await key('Enter','Enter');
      await check('typed Gain changes only the live uniform',e=>loaded(e,'./linked.frag')
        &&Math.abs(e[1].uniforms?.gain-0.55)<0.0001&&e[1].penShader.glsl===linkedFragment);
      await pixel([140,115,212],'typed Gain drives the tested rendered pixel');
      await key('z','KeyZ',mod);
      await check('one Undo resets the typed Gain to the authored default',e=>loaded(e,'./linked.frag')&&!e[1].uniforms?.gain);
      await pixel([61,115,212],'Gain Undo also restores the exact pixel');
    }
    await key('z','KeyZ',mod);
    await check('one Undo returns to empty after the path change',e=>e.length===2&&!e[1].penShader);
    await click(await find(named('button','ASCII Echo — Alternate palette'),'working inline ASCII Echo sample'));
    const sample=await check('the official inline effect replaced the empty row',
      e=>loaded(e,'shaders/ascii-echo.glsl')&&e[1].uniforms?.u_ink==='#ff5763ff');
    assert.equal(sha(Buffer.from(sample.penShader.glsl)),expectedSample);
    await pixel(paper,'original ASCII Echo paper visible');
    await artifact('inline-sample');
    await key('z','KeyZ',mod);
    await check('inline sample Undo reverts the current row',e=>e.length===2&&!e[1].penShader);
    await find(mode,'Undo leaves the card open again');
    if(feature==='--parameters') {
      await key('Z','KeyZ',mod|8);
      await check('Redo restores the exact inline sample',e=>loaded(e,'shaders/ascii-echo.glsl')
        && e[1].uniforms?.u_ink==='#ff5763ff');
      await until(async()=>!await lookup(mode),'reference inline sample Redo closes the card');
      await openCard();
      await key('z','KeyZ',mod);
      await check('the re-opened card can undo the restored inline sample',e=>e.length===2&&!e[1].penShader);
      await find(mode,'same card after the second Undo');
    }
    await click(await find(named('button','Shader Gallery…'),'targeted Gallery'));
    await click(await find(named('button','Textures'),'actual Goodies texture category'));
    const preview=await find(named('button','Shader only · ASCII'),'actual ASCII preview in the targeted Gallery');
    await b.move(boxCenter(preview.box));
    await click(await find(named('button','Apply Shader Effect · ASCII'),'targeted Gallery apply action'));
    await check('Gallery uses other variant and replaces the same active row',
      e=>loaded(e,'shaders/ascii-echo.glsl')&&e[1].uniforms?.u_ink==='#57f7ffff');
    result.loaded=(await find(mode,'successful Gallery apply restores the card')).box;
    if(anchors) assert.deepEqual(result.loaded,referenceAnchors[viewport[0]].loaded);
    await artifact('gallery-applied');
    if(rangeProbe) result.range=await rangeProbe.probeProductRange({b,find,effects,check,mode,mod,artifact});
    if(colorProbe) result.color=await colorProbe.probeProductColor({b,find,lookup,effects,check,mode,mod,artifact,viewport});
    if(feature==='--parameters') {
      const rows=named('textbox','Rows');
      const exposed=await find(rows,'real reflected Rows control');
      assert(Math.abs(Number(exposed.value)-68.08)<0.001,'name and live value are independently exposed');
      await click(exposed);
      await b.stable();
      await key('a','KeyA',mod);
      await b.cdp('Input.insertText',{text:'42.75'});
      await key('Enter','Enter');
      await check('exact authored Rows value',e=>e[1]?.uniforms?.u_rows===42.75);
      await artifact('rows-42-75');
      await key('z','KeyZ',mod);
      await check('Rows Undo preserves source and variant',e=>loaded(e,'shaders/ascii-echo.glsl')
        && Math.abs(e[1].uniforms.u_rows-68.08)<0.001 && e[1].uniforms.u_ink==='#57f7ffff');
      const object=named('button','Object');
      const objectButton=await find(object,'real reflected Object sampler mode');
      assert.equal(objectButton.pressed,'false');
      await click(objectButton);
      await check('Object sampler overrides only its declared texture',e=>e[1]?.uniforms?.u_backdrop==='pencil:object'
        && Math.abs(e[1].uniforms.u_rows-68.08)<0.001 && e[1].uniforms.u_ink==='#57f7ffff');
      await find(e=>object(e)&&e.pressed==='true','accessibility follows the actual selected mode');
      await key('z','KeyZ',mod);
      await check('Object sampler Undo restores its declared backdrop default',e=>loaded(e,'shaders/ascii-echo.glsl')
        && !e[1]?.uniforms?.u_backdrop && e[1].uniforms.u_ink==='#57f7ffff');
      if(anchors) {
        const title=named('combobox','Shader');
        const trigger=await find(title,'visible shader type trigger over the chrome');
        await click(trigger);
        await find(e=>title(e)&&e.expanded==='true','the covered upper chrome lets the shader menu open');
        await artifact('type-over-chrome');
        await key('Escape','Escape');
        await b.stable();
        await openCard();
        const lower=await find(named('textbox','Source colour'),'full card exposes the last field');
        const hit=boxCenter(lower.box);
        if(viewport[0]===820) {
          assert(boxCenter(trigger.box)[1]<52,'upper click is in the topbar band');
          assert(hit[1]>viewport[1]-56&&hit[1]<viewport[1]-12,'lower click is in the composer band');
        }
        await click(lower);
        await b.stable();
        await key('a','KeyA',mod);
        await b.cdp('Input.insertText',{text:'0.5'});
        await key('Enter','Enter');
        await check('last shader field receives text rather than the underlying composer',
          e=>loaded(e,'shaders/ascii-echo.glsl')&&e[1]?.uniforms?.u_sourceColour===0.5);
        await artifact('last-field-over-composer');
        await key('z','KeyZ',mod);
        await check('one Undo restores the last shader field',e=>loaded(e,'shaders/ascii-echo.glsl')
          && !e[1]?.uniforms?.u_sourceColour && e[1].uniforms.u_ink==='#57f7ffff');
        result.overlap={title:boxCenter(trigger.box),last:hit};
      }
    }
    if(viewport[0]===1298) {
      await key('Escape','Escape');
      await click(await find(e=>e.id==='43540','File menu'));
      const since=b.events.length;
      await click(await find(named('menuitem','Save'),'Save'));
      const reply=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+'/api/file/save'),'real Save acknowledgement');
      assert.equal(reply.params.response.status,200);
      receipt.saveStatus=reply.params.response.status;
      const bytes=await readFile(file);
      await writeFile(saved,bytes);
      receipt.save=sha(bytes);
    }
    const delivered=network.result().delivered;
    assert(delivered.some(([m,o,p])=>m==='GET'&&o===sampleOrigin&&p===samplePath));
    result.sourceRequests=delivered.filter(([,o])=>o===sampleOrigin).length;
    receipt.lanes.push(result);
  }),cold?saved:fixture,cold?undefined:stage);
}

await lane([1298,900]);
await lane([820,760]);
await lane([820,760],true);
if(desktopArg) {
  const desktop=await realpath(desktopArg), shots=join(out,'native');
  await mkdir(shots,{recursive:true});
  const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
  const args=['--render-shots',saved,shots,String(dpr)];
  const processResult=spawnSync(sandbox??desktop,sandbox?['-p','(version 1)(allow default)(deny network*)',desktop,...args]:args,{
    encoding:'utf8',timeout:60000,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:join(out,'native-profile'),
      OPENPENCIL_RENDER_MARGIN:'32',OPENPENCIL_RENDER_NO_FETCH:'1'},stdio:['ignore','ignore','pipe'],
  });
  assert(!processResult.error&&!processResult.signal&&processResult.status===0,processResult.stderr);
  const image=join(shots,'artboard.png');
  const render=register((await readFile(image)).toString('base64'));
  assert(render,'native file has the registered marker');
  const measured=paperProbes.map(([x,y])=>render.pixel(x,y)).find(v=>rgbaMatches(v,paper));
  assert(measured,'native Skia paints the same saved embedded ASCII program');
  receipt.native={measured,image:await hashFile(image),desktop:await hashFile(desktop)};
}
await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
