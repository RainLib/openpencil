import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {lanes,mediaHost,mid,posterPaths,runLane,stagedFixture} from './browser-kit.mjs';
import {decode,installClipboard} from '../r210-pen-gallery-actions/clipboard.mjs';
import {sha} from '../r137-linear-box/model.mjs';

const [outArg,bundleArg,daemonArg,wanted]=process.argv.slice(2);
assert(outArg&&bundleArg&&daemonArg&&(!wanted||wanted in lanes),'OUTPUT PACKAGE DAEMON [wide|compact]');
const out=resolve(outArg),bundle=resolve(bundleArg),fixture=join(out,'action-fixture.op');
process.env.OPENPENCIL_REPLAY_DAEMON=resolve(daemonArg);
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const family='ASCII Echo — Shader only', body='Use shader example: '+family;
const sourceHost='https://app.pen.dev';
const source='/goodies/shader-library/assets/ascii-echo.glsl';
const example='/goodies/shader-library/examples/ascii-echo.pen.json';
const expectedGlsl='5a2e1f9de8ffc58e5aff11dd2266ddc9810077f0ac85b6fc8e7bef15534177a8';
const reference=JSON.parse(await readFile(new URL('../r210-pen-gallery-actions/receipt.json',import.meta.url),'utf8'));
const referenceChildren=findReferenceExample(reference);
const original={type:'rectangle',id:'witness',name:'Catalog action witness',x:28,y:36,width:232,height:200,
  fill:[{type:'solid',color:'#CC3668'}],
  effects:[{type:'shadow',offsetX:0,offsetY:4,blur:4,spread:0,color:'#00000040'},{type:'shader',visible:true}]};
await mkdir(out,{recursive:true});
await stagedFixture(out,'action-fixture.op',{version:'1.0.0',pages:[{id:'lab',name:'Action lab',children:[original]}]});
const roots=d=>d.pages[0].children;
const witness=d=>roots(d).find(n=>n.id==='witness');

function findReferenceExample(value) {
  if(!value||typeof value!=='object')return null;
  if(value.name===family&&value.width===512&&value.height===288&&value.children?.length===7)
    // Pen is last-on-top, while the OpenPencil model is first-on-top.
    return value.children.toReversed().map(n=>({name:n.name,type:n.type}));
  return Object.values(value).map(findReferenceExample).find(Boolean)??null;
}
assert(referenceChildren,'Pen model paint order was captured for this variant');

for(const lane of Object.keys(lanes).filter(l=>!wanted||l===wanted)) {
  const savedFile=join(out,lane+'-saved.op');
  const allow=(u,m)=>m==='GET'&&!u.search&&(
    u.origin===mediaHost&&posterPaths.includes(u.pathname)||
    u.origin===sourceHost&&[source,example].includes(u.pathname));
  await runLane({bundle,out,lane,fixture,allow,reduced:true,preload:'('+installClipboard+')()'},
    async({b,gate,find,layer,lookup,read,open,click,doc,shot,saved,record,mod})=>{
      const select=async()=>b.click(mid((await layer(original.name)).box));
      await layer(original.name);
      const pristine=await doc(), base=witness(pristine);
      assert(base&&roots(pristine).length===1,'the actual fixture is loaded');
      const close=()=>until(async()=>!await lookup('Goodies','dialog'),'Goodies dismisses',18000);
      const command=async name=>{
        const [x,y,w]= (await find(body,'button')).box;
        await b.move([x+w*.55,y+3]);
        const button=await find(name+': '+family,'button');
        assert(!button.disabled);
        await b.click(mid(button.box));
      };
      const clickBody=async()=>{
        const [x,y,w]=(await find(body,'button')).box;
        await b.click([x+w*.55,y+3]);
      };
      const update=async(pred,label)=>{
        const result=await until(async()=>{const d=await doc();return pred(d)&&d;},label,18500);
        await close();
        return result;
      };
      const undo=async()=>{
        await b.key('z','KeyZ',mod);
        await until(async()=>JSON.stringify(await doc())===JSON.stringify(pristine),'one Undo restores authored document',13000);
      };
      const attachFrame=(d,check)=>roots(d).length===2&&roots(d).find(n=>n.id!=='witness'&&check(n));
      const fillOn=d=>witness(d)?.fill?.at(-1)?.type==='shader';
      const targeted=d=>{
        const es=witness(d)?.effects;
        return es?.length===2&&es[1]?.penShader?.glsl&&sha(Buffer.from(es[1].penShader.glsl))===expectedGlsl;
      };
      const ordinarySource=()=>gate.responses.filter(r=>r.path===example||r.path===source);

      await open();
      await command('Use Shader Example');
      const added=await update(d=>attachFrame(d,n=>n.type==='frame'&&n.children?.length===7),'seven editable original example children');
      const artifact=roots(added).find(n=>n.id!=='witness');
      assert.equal(artifact.name,family);
      assert.equal(artifact.width,512);
      assert.equal(artifact.height,288);
      assert.equal(artifact.clipContent,true);
      const outline=artifact.children.map(n=>({name:n.name,type:n.type}));
      assert.deepEqual(outline,referenceChildren);
      assert(artifact.children.some(n=>n.type==='text'));
      assert(artifact.children.some(n=>n.fill?.some(fill=>fill.type==='shader')));
      assert.deepEqual(witness(added),base);
      assert(ordinarySource().some(r=>r.path===example&&r.status===200));
      record.example={children:artifact.children.map(n=>n.type),outline,size:[artifact.width,artifact.height]};
      await shot('editable-example');
      await undo();

      const examplesSeen=()=>ordinarySource().filter(r=>r.path===example).length;
      const examplesBefore=examplesSeen();
      // With no selection a Fill is a simple editable frame, not an example.
      await b.key('Escape');
      await open();
      await command('Add Shader Fill');
      const simple=await update(d=>attachFrame(d,n=>n.fill?.some(f=>f.type==='shader')),'empty-selection Fill fallback');
      const simpleFrame=roots(simple).find(n=>n.id!=='witness');
      assert(!simpleFrame.children?.length&&simpleFrame.width===512&&simpleFrame.height===288);
      assert.equal(examplesSeen(),examplesBefore);
      await undo();

      await b.key('Escape');
      await open();
      await command('Apply Shader Effect');
      const effectFrame=attachFrame(await update(d=>attachFrame(d,n=>n.effects?.[0]?.penShader),
        'empty-selection Effect fallback'),n=>n.effects?.[0]?.penShader);
      assert.deepEqual([effectFrame.width,effectFrame.height],[512,288]);
      assert.equal(effectFrame.fill[0].color.toLowerCase(),'#ffffff');
      assert.equal(sha(Buffer.from(effectFrame.effects[0].penShader.glsl)),expectedGlsl);
      assert(!effectFrame.children?.length);
      assert.equal(examplesSeen(),examplesBefore);
      await undo();

      await b.key('Escape');
      await open();
      await clickBody();
      const bodyExample=attachFrame(await update(d=>attachFrame(d,n=>n.children?.length===7),
        'empty-selection tile body inserts the same editable example'),n=>n.children?.length===7);
      assert.deepEqual(bodyExample.children.map(n=>({name:n.name,type:n.type})),outline);
      await undo();
      const afterBody=examplesSeen();

      await select();
      await open();
      await clickBody();
      const filled=await update(fillOn,'selected tile body adds a fill');
      assert.equal(roots(filled).length,1);
      assert.deepEqual(witness(filled).fill.slice(0,-1),base.fill);
      assert.deepEqual(witness(filled).effects,base.effects);
      assert.equal(examplesSeen(),afterBody);
      await undo();

      await select();
      await open();
      await command('Use Shader Example');
      const selectedExample=await update(fillOn,'selected Use Example is not an example import');
      assert.deepEqual(selectedExample,filled);
      assert.equal(examplesSeen(),afterBody);
      await undo();

      await select();
      await open();
      await command('Apply Shader Effect');
      const effected=await update(d=>witness(d)?.effects?.length===3&&witness(d).effects[2].penShader,
        'ordinary selected Effect appends in authored order');
      assert.deepEqual(witness(effected).effects.slice(0,2),base.effects);
      assert.deepEqual(witness(effected).fill,base.fill);
      assert.equal(sha(Buffer.from(witness(effected).effects[2].penShader.glsl)),expectedGlsl);
      await undo();

      await select();
      await open();
      const beforeCopy=ordinarySource().length;
      await command('Copy Fill');
      const write=await until(()=>b.js('r210Clipboard.writes[0]'),'verified clipboard promise writes rich HTML',10000);
      const copied=decode(write);
      assert.equal(write.operation,'write');
      assert.deepEqual(Object.keys(copied.data),['text/html']);
      assert.equal(copied.parsed.fills.type,'shader');
      assert.equal(copied.parsed.fills.uniforms.u_rows,68.08);
      assert(copied.parsed.fills.url.endsWith('/shaders/ascii-echo.glsl'));
      await find('Goodies','dialog');
      assert.deepEqual(await doc(),pristine);
      assert.equal(ordinarySource().length,beforeCopy);
      await b.key('Escape');
      await close();
      await b.js('r210Clipboard.stage(0);r210Clipboard.dispatch()');
      const pasted=await update(fillOn,'the same document pastes the copied property HTML');
      assert.deepEqual(witness(pasted).effects,base.effects);
      await undo();

      await select();
      const shaderRow=await until(async()=> (await read()).find(e=>e.role==='button'&&e.label==='Shader'&&e.expanded!==null),
        'original empty Shader row',11000);
      await b.click(mid(shaderRow.box));
      await click('Shader Gallery…','button');
      await command('Apply Shader Effect');
      const replaced=await update(targeted,'same owned effect slot is replaced with the public program');
      assert.deepEqual(witness(replaced).effects[0],base.effects[0]);
      assert.deepEqual(witness(replaced).fill,base.fill);
      assert.equal(witness(replaced).effects[1].uniforms.u_rows,68.08);
      await find('Shader','dialog');
      await shot('applied-owned-row');
      await undo();

      // The scoped edit also survives a real save. Start from the ordinary
      // Goodies trigger while the empty row remains the active card.
      await find('Shader','dialog');
      await open();
      await command('Apply Shader Effect');
      await update(targeted,'ordinary Goodies routes to the still-open active row');
      await b.key('Escape');
      const bytes=await saved();
      assert(targeted(JSON.parse(bytes)));
      await writeFile(savedFile,bytes);
      record.saved={status:200,sha:sha(bytes),program:expectedGlsl};
      record.checks=['ordered editable example','empty fill frame','empty effect frame','empty body example',
        'selected body fill','selected Use Example maps to fill','selected append Effect',
        'HTML-only Copy','same-document Paste','one Undo per edit','targeted replacement','ordinary active replacement'];
    });
  const cold=join(out,lane+'-cold');
  await mkdir(cold,{recursive:true});
  await runLane({bundle,out:cold,lane,fixture:savedFile,allow:()=>false,reduced:true},
    async({layer,doc,gate,shot,record})=>{
      await layer(original.name);
      const effect=witness(await doc()).effects[1];
      assert.equal(sha(Buffer.from(effect.penShader.glsl)),expectedGlsl);
      assert.equal(effect.uniforms.u_rows,68.08);
      assert(!gate.delivered.some(r=>r.host===sourceHost));
      await shot('cold');
      record.offlineReopen={program:expectedGlsl,sourceRequests:0};
    });
}
