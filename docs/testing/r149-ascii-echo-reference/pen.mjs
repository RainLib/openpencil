import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {runGuest} from './guest.mjs';
import {inspectPane} from './pane.mjs';
import {center,sha} from '../r124-gradient-inspector/browser.mjs';

const [out,lane='both']=process.argv.slice(2);
assert(out&&['both','wide','narrow'].includes(lane),'Usage: node pen.mjs OUT [both|wide|narrow]');
const r144=JSON.parse(await readFile(new URL('../r144-goodies-effect-reference/reference.json',import.meta.url)));
const shader=node=>node.effect.at(-1);
const uniforms=node=>shader(node).uniforms??{};
const shape=node=>({...node,effect:node.effect.slice(0,-1)});
const withoutUniforms=node=>({...shader(node),uniforms:null});
const selected=layers=>layers.filter(n=>n.selected==='true').map(n=>n.label);

for(const [name,view] of [['wide',[1298,1029,2]],['narrow',[760,760,2]]]) {
  if(lane!=='both'&&name!==lane)continue;
  await runGuest(out,name,view,async({b,step,pause,report,targetA,copy,mod,arrow,wheel,dir,select})=>{
    const badge=r144[name].cases['frame-effect'].canvasLabel.clickedAt;
    const pane=()=>b.js('('+inspectPane+')()');
    report.pane={};report.motion={};report.trials=[];report.undos={};
    const capture=async tag=>{await step(tag);return report.pane[tag]=await pane();};
    const open=async()=>{
      if(!(await pane()).open)await b.click(badge);
      await pause(100);
      assert((await pane()).open,'actual shader-name badge opens the Inspector pane');
    };
    const field=async n=>{
      let p=await pane(), f=p.inputs[n]?.field??p.swatches[n]?.input;
      assert(f,'public input '+n);
      if(p.pane&&f.box[1]+f.box[3]>Math.min(view[1]-4,p.pane.box[1]+p.pane.box[3])) {
        await wheel(view[0]-82,view[1]-26,130);
        p=await pane();f=p.inputs[n]?.field??p.swatches[n]?.input;
      }
      return f;
    };
    const enter=async(n,value)=>{
      const f=await field(n);
      await b.click(center(f.box));
      await pause(65);
      let focus=(await pane()).focus;
      assert.equal(focus.tag,'INPUT','visible number or hex text receives actual focus');
      if(f.label)assert.equal(focus.label,n);
      else assert.deepEqual(focus.box,f.box,'actual swatch hex text field');
      const clicked=focus;
      await b.key('a','KeyA',mod);
      focus=(await pane()).focus;
      if(focus.selection[0]!==0||focus.selection[1]!==focus.value.length) {
        const length=focus.value.length;
        for(let i=0;i<=length;i++)await arrow('ArrowRight',39,0);
        for(let i=0;i<length;i++)await arrow('ArrowLeft',37,8);
        focus=(await pane()).focus;
      }
      assert.deepEqual(focus.selection,[0,focus.value.length],'real selection in that input');
      await b.cdp('Input.insertText',{text:String(value)});
      return {point:center(f.box),clicked,selectedBeforeTyping:focus.selection};
    };
    const burst=async tag=>{
      const shots=report.motion[tag]=[];
      for(let i=0;i<3;i++){
        await pause(i===0?80:175);
        const ms=performance.now(),png=Buffer.from(await b.shot(),'base64');
        const file=tag+'-motion-'+i+'.png';
        shots.push({file,elapsedMs:+(ms-(shots[0]?.ms??ms)).toFixed(1),ms,sha:sha(png)});
        await writeFile(join(dir,file),png);
      }
      return shots;
    };
    const first=report.baseline.node;
    assert.equal(uniforms(first).u_rows,68.08);
    const original=report.fixture.node;
    assert.deepEqual(shape(first),{...original,effect:[original.effect]});
    const packet=async()=>{
      const p=await copy(targetA);
      assert.deepEqual(selected(p.layers),[targetA]);
      assert.deepEqual(shape(p.node),shape(first),'original shadow, fill, text and vector are unchanged');
      assert.deepEqual(withoutUniforms(p.node),withoutUniforms(first),'same applied shader effect');
      return p.node;
    };
    async function undo(tag,expected,{photo=true}={}) {
      // Outside a text draft, this is the same global Undo from the canvas.
      await b.key('z','KeyZ',mod);await pause();
      if(photo)await capture(tag);
      const actual=await packet();
      assert.deepEqual(actual,expected,'one Undo only restores that edit');
      report.undos[tag]=actual;
      return actual;
    }
    async function number(tag,n,value,expected,{key='Enter',draft=false,photos=true,motion=false,initial=first}={}) {
      await open();
      const t={tag,input:n,value,key,before:uniforms(initial),focus:await enter(n,value)};
      report.trials.push(t);
      if(draft)await capture(tag+'-draft');
      await b.key(key);await pause(150);
      if(photos)await capture(tag);
      t.after=(await pane());
      if(motion)await burst(tag);
      t.node=await packet();
      if(expected)assert.deepEqual(uniforms(t.node),{...uniforms(initial),...expected},'actual pane commit '+tag);
      return t;
    }
    const modeValue=p=>Object.entries(p.modes).find(([,m])=>m.attrs['aria-pressed']==='true')?.[0]??null;
    async function mode(tag,target,initial,pixels=true) {
      await open();
      const p=await pane(), button=p.modes[target];
      assert(button?.hasHit,'actual '+target+' segment');
      const t={tag,mode:target,beforeMode:modeValue(p),point:center(button.box),before:uniforms(initial)};
      report.trials.push(t);
      await b.click(t.point);
      const current=await capture(tag);
      t.afterMode=modeValue(current);
      assert.equal(t.afterMode,target);
      if(pixels)await burst(tag);
      t.node=await packet();
      return t;
    }

    await open();
    await capture('open');
    await burst('base');
    const low=await number('rows-low','Rows',24,{u_rows:24},{draft:true,motion:true});
    const high=await number('rows-high','Rows',112,{u_rows:112},{key:'Tab',initial:low.node,draft:true,motion:true});
    assert.equal(high.after.focus.label,'Key');
    const canceled=await number('rows-escape','Rows',39,{},{
      key:'Escape',draft:true,initial:high.node,
    });
    assert(canceled.after.open&&canceled.after.inputs.Rows.field.value==='112');
    await open();
    await b.key('Escape');
    assert(!(await capture('pane-escape')).open,'second Escape dismisses only the shader pane');
    await packet();
    await undo('undo-high',low.node);
    await undo('undo-low',first);
    await open();
    await capture('rows-restored');

    if(name==='wide'){
      const f=await field('Rows');
      const untouched={tag:'rows-no-typing',input:'Rows',key:'Enter',before:uniforms(first),point:center(f.box)};
      report.trials.push(untouched);
      await b.click(untouched.point);
      untouched.focus=(await pane()).focus;
      assert.equal(untouched.focus.label,'Rows');
      await b.key('Enter');
      await capture('rows-no-typing');
      untouched.node=await packet();
      if(!Object.is(uniforms(untouched.node).u_rows,uniforms(first).u_rows))await undo('undo-no-typing',first,{photo:false});
      for(const [tag,value] of [['fractional','42.75'],['below','-17'],['above','1000'],['invalid','oops']]){
        const t=await number('rows-'+tag,'Rows',value,null,{draft:tag==='fractional',photos:true});
        if(!Object.is(uniforms(t.node).u_rows,uniforms(first).u_rows))await undo('undo-'+tag,first,{photo:false});
      }
    }

    const stopped=await number('speed-zero','Speed',0,null,{motion:true});
    assert.deepEqual(uniforms(stopped.node),{...uniforms(first),u_speed:0});
    const object=await mode('source-object','Object',stopped.node);
    assert.equal(uniforms(object.node).u_backdrop,'pencil:object');
    const background=await mode('source-background','Background',object.node);
    assert.deepEqual(uniforms(background.node),uniforms(stopped.node),'Background is restored by removing the explicit binding');
    await undo('undo-background',object.node);
    await undo('undo-object',stopped.node);
    await undo('undo-speed',first);

    if(name==='wide'){
      const speed=await number('speed-fast','Speed','2.00',null,{motion:true});
      if(!Object.is(uniforms(speed.node).u_speed,uniforms(first).u_speed))await undo('undo-fast',first,{photo:false});
      for(const [tag,input,value] of [
        ['key','Key','0.25'],['gain','Gain','2.1'],['shimmer','Shimmer','0'],
        ['stars','Stars','0'],['echo','Echo','0'],['use-paper','Use paper colour','0'],
        ['source-color','Source colour','0.25'],['ink','Ink','FF7A28'],['paper','Paper','432189'],
      ]){
        const t=await number(tag,input,value,null,{motion:['gain','echo','paper'].includes(tag)});
        if(JSON.stringify(uniforms(t.node))!==JSON.stringify(uniforms(first)))await undo('undo-'+tag,first,{photo:false});
      }
      const image=await mode('source-image','Image',first,false);
      if(JSON.stringify(uniforms(image.node))!==JSON.stringify(uniforms(first)))await undo('undo-image',first,{photo:false});
    }
    if((await pane()).open)await b.key('Escape');
    await select('ECHO 144');
    report.text=await copy('ECHO 144');
    assert.deepEqual(report.text.node,first.children.find(n=>n.type==='text'));
    await select('R144 Vector');
    report.vector=await copy('R144 Vector');
    assert.deepEqual(report.vector.node,first.children.find(n=>n.type==='rectangle'));
    await select(targetA);
    report.final=await packet();
    assert.deepEqual(report.final,first,'all exploratory edits were undone or canceled');

    if(name==='wide'){
      // Do not assume drag changes share the field commit's history path.
      // This is last so a different Undo outcome cannot mask later probes.
      await open();
      const r=(await pane()).inputs.Rows.row.box;
      const a=[r[0]+r[2]*.18,r[1]+r[3]*.5], z=[a[0]+54,a[1]];
      const t={tag:'rows-scrub',gesture:[a,z],before:uniforms(first)};
      report.trials.push(t);
      await b.move(a);await b.down(a);
      for(let i=1;i<=6;i++)await b.move([a[0]+(z[0]-a[0])*i/6,a[1]],{buttons:1});
      t.held=(await capture('rows-scrub-held')).inputs.Rows?.field.value;
      await b.up(z);
      t.released=(await capture('rows-scrub-up')).inputs.Rows?.field.value;
      t.node=await packet();
      await b.key('z','KeyZ',mod);
      await capture('undo-scrub');
      t.undo=await copy(targetA);
      await b.key('Z','KeyZ',mod|8);
      await capture('redo-scrub');
      t.redo=await copy(targetA);
    }
  });
}
