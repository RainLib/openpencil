// Trusted browser input on the actual .op that the R260 file picker saved.
import assert from 'node:assert/strict';
import {copyFile, mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {digest, withManagedProject} from '../pen-effect-web/authored-cut/with-project.mjs';
import {bootStatus, byId, byLabel, nodes, point} from '../web-bundled-library/browser.mjs';
import {anchors, assertBands, assertEditable, dashBands, difference, readEditable} from '../r259-svg-stroke/paint-assertions.mjs';

const [pkgArg,serverArg,sourceArg,outArg,viewport='1100x760'] = process.argv.slice(2);
assert(pkgArg && serverArg && sourceArg && outArg, 'node replay.mjs BUNDLE SERVER R260_SAVED_OP OUT [WIDTHxHEIGHT]');
const [width,height] = viewport.split('x').map(Number), dpr=2;
assert(width>=1000 && height>=720);
const pkg=resolve(pkgArg), server=resolve(serverArg), out=resolve(outArg);
const hash=digest(await readFile(join(pkg,'op_host_web_bg.wasm')));
const receipt={viewport:[width,height],dpr,hash,checks:{}};
await mkdir(out,{recursive:true});

async function boundProject(source) {
  return async project => {
    const file=join(project,'svg-parity.op');
    await copyFile(resolve(source),file);
    return {file};
  };
}
async function pull(base,field) {
  const response=await fetch(base+'/api/mcp/'+field,{signal:AbortSignal.timeout(6000)});
  assert.equal(response.status,200);
  return response.json();
}
const imported = doc => (doc.pages?.[0]?.children ?? doc.children)?.find(n=>n.name==='complex-paint.svg');
const geometry = ([l,t,r,b]) => [l,t,r-l,b-t];
const option = (label,value) => label===value || label?.split(/[, :]+/).at(-1)===value;

async function mount(b,base) {
  const response=await fetch(base+'/pkg/op_host_web_bg.wasm',{signal:AbortSignal.timeout(7000)});
  assert.equal(digest(Buffer.from(await response.arrayBuffer())),hash);
  const gate=await guardNetwork(b,url=>url.origin===base);
  await b.size(width,height,dpr);
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await until(()=>bootStatus(b).then(v=>v==='ok'),'actual stroke UI mounted',22000);
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
    && e.params.response.url.startsWith(base+'/api/mcp/document')
    && e.params.response.status===200),'saved SVG workspace loaded',12000);
  return gate;
}

function locate(image,color) {
  let x=Infinity,y=Infinity,count=0;
  for (let i=45*dpr;i<image.height-40*dpr;i++) for (let j=20*dpr;j<image.width;j++) {
    if (difference(image.pixel(j,i),color)>1) continue;
    x=Math.min(x,j);y=Math.min(y,i);count++;
  }
  return count>=30 ? [x,y] : null;
}

async function canvas(b) {
  return until(async()=>{
    await b.stable();
    const png=screenPng(await b.shot());
    const [a,z]=anchors.map(c=>locate(png,c));
    if (!a || !z) return null;
    assert.deepEqual(z.map((v,i)=>v-a[i]),[306*dpr,190*dpr]);
    return {png,origin:a.map(v=>v-2*dpr)};
  },'both SVG anchors at actual 100%');
}

const active = b => b.js(`(() => {
  const el = document.activeElement;
  return {id:el?.id, axId:el?.dataset.opA11yId, label:el?.getAttribute('aria-label'), value:el?.value,
    start:el?.selectionStart, end:el?.selectionEnd};
})()`);
const fieldValue = (b,id) => b.js(`document.querySelector('[data-op-a11y-id="${id}"]')?.getAttribute('aria-description')`);

function bendPixels({png,origin:[ox,oy]}) {
  let painted=0;
  for (let y=97*dpr;y<112*dpr;y++) for (let x=120*dpr;x<137*dpr;x++) {
    if (difference(png.pixel(ox+x,oy+y),[242,73,25])<=3) painted++;
  }
  return painted;
}

let saved;
await withManagedProject(server,pkg,({base,file})=>withChrome(async b=>{
  const gate=await mount(b,base);
  const roots=async()=>imported((await pull(base,'document')).document);
  const readStroke=async()=>readEditable(await roots()).dashed?.stroke;
  const verify=(needle,label)=>until(async()=>{const stroke=await readStroke(); return needle(stroke)&&stroke;},label,6500);
  const expected=assertEditable(await roots());
  const origin=(await canvas(b)).origin.map(v=>v/dpr);
  const spot=[origin[0]+27,origin[1]+112];
  const blank=[Math.max(100,origin[0]+120),origin[1]-50];
  const named=await roots();
  const id=readEditable(named).dashed.id;
  const screenshot=async name=>writeFile(join(out,name+'.png'),Buffer.from(await b.shot(),'base64'));
  const inspect=async()=>{
    await b.click(spot,{modifiers:4});
    return until(async()=>JSON.stringify(await pull(base,'selection')).includes(JSON.stringify(id)), 'painted dash directly selected');
  };
  const control = async (match, description) => {
    for (let i=0;i<4;i++) {
      await b.stable();
      const items=await nodes(b);
      const found=items.find(n=>n.box && n.box[1]>=60 && n.box[3]<=height-9 && match(n));
      if (found) return found;
      if (i<3) await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-86,y:height-103,deltaX:0,deltaY:230*dpr});
    }
    assert.fail('visible Inspector control: '+description);
  };
  const input=label=>control(n=>n.label===label,label);
  const select=async (name,value)=>{
    const menu=await control(n=>n.label===name || n.label?.startsWith(name+',') || n.label?.startsWith(name+':'),name);
    await b.click(point(menu));
    const item=await control(n=>['option','menuitem','button'].includes(n.role) && option(n.label,value),value);
    await b.click(point(item));
  };
  const enter=async (label,value,replacement,key='Enter')=>{
    const field=await input(label);
    await b.click(point(field));
    const matches=observed=>value instanceof RegExp ? value.test(observed) : observed===value;
    // The IME element is an intentionally empty transport. Read the actual
    // canvas field through its accessibility mirror and prove select-all by
    // inserting a replacement without any synthetic selection shortcut.
    await until(async()=>(await active(b)).id==='op-ime-input' && matches(await fieldValue(b,field.id)),
      `${label} ${value} owned the actual input`);
    await b.cdp('Input.insertText',{text:replacement});
    await until(async()=>{
      const draft=await fieldValue(b,field.id);
      return label==='Stroke color'
        ? draft?.replace(/^#/,'').toLowerCase()===replacement.replace(/^#/,'').toLowerCase()
        : draft===replacement;
    },`${label} actually replaced the entire value`);
    await b.key(key);
  };
  const equalPattern=(s,p)=>JSON.stringify(s?.dashPattern ?? [])===JSON.stringify(p);
  const undo=async()=>{
    await b.click(blank);
    await b.key('z','KeyZ',2);
  };
  try {
    await inspect();
    const strokeNames=['Position','Weight','Join','Cap','Style','Dash','Gap'];
    await input('Gap');
    const controls=await nodes(b);
    receipt.controls=Object.fromEntries(strokeNames.map(name=>{
      const node=controls.find(n=>n.box && (n.label===name || n.label?.startsWith(name+',') || n.label?.startsWith(name+':')));
      assert(node, name);
      return [name,geometry(node.box)];
    }));
    const {Position,Weight,Join,Cap,Style,Dash,Gap}=receipt.controls;
    assert(strokeNames.every(name=>Math.abs(receipt.controls[name][3]-24)<=1));
    assert.equal(Position[1],Weight[1]);
    assert.equal(Join[1],Cap[1]);
    assert.equal(Dash[1],Gap[1]);
    assert(Math.abs(Weight[0]-Position[0]-Position[2]-6)<=1);
    assert([Join[1]-Position[1],Style[1]-Join[1],Dash[1]-Style[1]].every(p=>Math.abs(p-46)<=1));
    const [hex,opacity]=await Promise.all([byId(b,2041),byId(b,2042)]);
    receipt.paintRow={hex:geometry(hex.box),opacity:geometry(opacity.box),hexValue:await fieldValue(b,2041)};
    assert.deepEqual(receipt.paintRow.hex.slice(2),[90,24]);
    assert.deepEqual(receipt.paintRow.opacity.slice(2),[48,24]);
    assert.equal(hex.box[2],opacity.box[0]);
    assert.equal(receipt.paintRow.hexValue,'F24919');
    await screenshot('initial-stroke');
    await b.click(point(await input('Weight')));
    receipt.checks.forwardTab=[];
    for (const label of ['Join','Cap','Style']) {
      await b.key('Tab');
      await until(()=>active(b).then(a=>a.label===label),'real Tab focused '+label);
      receipt.checks.forwardTab.push(label);
    }
    for (const [id,label,value] of [[2044,'Dash','12'],[2045,'Gap','10']]) {
      await b.key('Tab');
      await until(async()=>(await active(b)).id==='op-ime-input'&&await fieldValue(b,id)===value,'real Tab focused '+label);
      receipt.checks.forwardTab.push(label);
    }
    await b.key('Tab');
    await until(()=>active(b).then(a=>a.label==='Effects +'),'real Tab focused Effects +');
    receipt.checks.forwardTab.push('Effects +');
    await enter('Dash','12','18');
    await verify(s=>equalPattern(s,[18,10]),'Enter committed just Dash');
    await enter('Gap','10','14','Tab');
    await verify(s=>equalPattern(s,[18,14]),'Tab committed just Gap');
    receipt.checks.gapTabFocus=await active(b);
    assert.equal(receipt.checks.gapTabFocus.label,'Effects +');
    await b.key('Tab','Tab',8);
    await until(async()=>(await active(b)).id==='op-ime-input'&&await fieldValue(b,2045)==='14',
      'Shift-Tab focused Gap');
    await b.cdp('Input.insertText',{text:'19'});
    await until(()=>fieldValue(b,2045).then(v=>v==='19'),'Shift-Tab selected the whole Gap');
    await b.key('Escape');
    await verify(s=>equalPattern(s,[18,14]),'Escape canceled replacement after reverse Tab');
    await screenshot('dash-18-gap-14');
    await undo();
    await verify(s=>equalPattern(s,[18,10]),'Undo only Gap');
    await undo();
    await verify(s=>equalPattern(s,[12,10]),'Undo only Dash');
    await inspect();
    await enter('Dash','12','33','Escape');
    await verify(s=>equalPattern(s,[12,10]),'Esc preserved committed values');

    // Position is real stored state on open Paths. The unchanged pixels are
    // deliberate and were observed in Pen, unlike a closed Path's alignment.
    await select('Position','Inside');
    await verify(s=>s?.align==='inside','Inside changed the stored open-Path position');
    await b.click(blank);
    const inside=await canvas(b);
    receipt.checks.inside=dashBands(inside.png,inside.origin,[dpr,dpr]);
    assertBands(receipt.checks.inside,[[18,38],[40,60],[62,82],[84,104],[106,126]],1);
    await undo();
    await verify(s=>s?.align===expected.dash.align,'Undo of open-Path Position');
    await inspect();

    await enter('Stroke color',/^#?f24919$/i,'#2974E8');
    await verify(s=>s?.fill?.[0]?.color.toLowerCase()==='#2974e8'&&equalPattern(s,[12,10]),'paint change preserves dash settings');
    await undo();
    await verify(s=>s?.fill?.[0]?.color.toLowerCase()==='#f24919','Undo of stroke colour');
    await inspect();
    await enter('Stroke opacity','100','72');
    await verify(s=>Math.abs(s?.fill?.[0]?.opacity-0.72)<0.00001,'actual stroke paint opacity edit');
    await undo();
    await verify(s=>(s?.fill?.[0]?.opacity??1)===1,'Undo of stroke opacity');
    await inspect();
    await b.click(point(await control(n=>n.label==='Hide stroke','Stroke eye')));
    await verify(s=>/^#f2491900$/i.test(s?.fill?.[0]?.color)&&equalPattern(s,[12,10]),'eye hid only the stroke paint');
    // The Inspector still owns the selection and can cover the far-right
    // anchor in a narrow window. The near anchor and the entire stroke
    // remain visible while the actual eye control stays open.
    await b.stable();
    const hidden=screenPng(await b.shot());
    const near=locate(hidden,anchors[0]);
    assert.deepEqual(near,origin.map(v=>(v+2)*dpr));
    assert.equal(dashBands(hidden,near.map(v=>v-2*dpr),[dpr,dpr]).length,0);
    await b.click(point(await control(n=>n.label==='Show stroke','Stroke eye')));
    await verify(s=>/^#f24919$/i.test(s?.fill?.[0]?.color),'eye restored the exact solid paint');
    await b.click(point(await control(n=>n.label==='Remove stroke','Remove stroke')));
    await until(async()=>!await readStroke(),'actual stroke row removed the stroke');
    await undo();
    assert.deepEqual(await verify(s=>equalPattern(s,[12,10]),'Undo restored the exact removed stroke'),expected.dash);
    await inspect();

    await b.click(point(await control(n=>n.id==='2055','Style')));
    await byId(b,2059);
    await b.key('Escape');
    await until(async()=>!(await nodes(b)).some(n=>n.id==='2059'),'Escape closed the Style menu');
    const clearedSelection=async()=>!JSON.stringify(await pull(base,'selection')).includes(JSON.stringify(id));
    receipt.checks.menuEscape={
      closed:true,
      clearedSelection:process.env.OPENPENCIL_REQUIRE_STROKE_ESCAPE_CLEAR==='1'
        ? await until(clearedSelection,'Escape clears the Path selection and syncs to the daemon',5500)
        : await clearedSelection(),
    };
    assert.deepEqual(await readStroke(),expected.dash);
    await inspect();

    await select('Cap','None');
    await verify(s=>s?.cap==='none','Cap changed to None');
    await b.click(blank);
    const butt=await canvas(b);
    receipt.checks.butt=dashBands(butt.png,butt.origin,[dpr,dpr]);
    assertBands(receipt.checks.butt,[[22,34],[44,56],[66,78],[88,100],[110,122]],1);
    await undo();
    await verify(s=>s?.cap==='round','Undo restored Round');
    await inspect();
    await select('Style','Solid');
    await verify(s=>equalPattern(s,[]),'Solid disables the dash');
    assert(!(await nodes(b)).some(n=>n.label==='Dash'||n.label==='Gap'));
    await enter('Weight','8','24');
    await verify(s=>s?.thickness===24,'Weight committed without changing Join');
    await b.click(blank);
    const bevel=bendPixels(await canvas(b));
    await inspect();
    await select('Join','Miter');
    await verify(s=>s?.join==='miter','actual Miter selected');
    await b.click(blank);
    const miter=bendPixels(await canvas(b));
    assert(miter>bevel+20,`measured Miter and Bevel bend masks ${miter} / ${bevel}`);
    receipt.checks.joinBend={bevel,miter};
    await undo();
    await verify(s=>s?.join==='bevel','Undo of Join');
    await undo();
    await verify(s=>s?.thickness===8,'Undo of Weight');
    await inspect();
    await select('Style','Dashed');
    await verify(s=>equalPattern(s,[32,16]),'Dashed defaults scale with Weight 8');
    await select('Style','Custom');
    await verify(s=>equalPattern(s,[32,16,8,16]),'Custom defaults scale with Weight 8');
    await enter('Dashes and gaps','32, 16, 8, 16','18,11,7,14');
    await verify(s=>equalPattern(s,[18,11,7,14]),'Custom input committed all four intervals');
    await screenshot('custom-edited');
    await undo();
    await verify(s=>equalPattern(s,[32,16,8,16]),'Custom edit is one Undo');
    await inspect();
    await enter('Dashes and gaps','32, 16, 8, 16','18,11,7,14');
    const changed=await verify(s=>equalPattern(s,[18,11,7,14]),'Custom after re-entering');
    assert.deepEqual(changed,{...expected.dash,dashPattern:[18,11,7,14]});
    assert.deepEqual(readEditable(await roots()).styled.fill,expected.css.fill);
    await b.click(point(await byId(b,43540)));
    const first=b.events.length;
    await b.click(point(await byLabel(b,'Save','menuitem')));
    const save=await until(()=>b.events.slice(first).find(e=>e.method==='Network.responseReceived'
      && new URL(e.params.response.url).pathname==='/api/file/save'),'actual Save receipt');
    assert.equal(save.params.response.status,200);
    assert.deepEqual(readEditable(imported(JSON.parse(await readFile(file,'utf8')))).dashed.stroke,changed);
    saved=join(out,'saved-custom.op');
    await copyFile(file,saved);
    receipt.checks.saved=changed;
    gate.result();
  } catch(error) {
    receipt.error=error.message;
    receipt.active=await active(b);
    receipt.accessibility=await nodes(b);
    await screenshot('diagnostic');
    throw error;
  } finally {
    await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
  }
}),await boundProject(sourceArg));

await withManagedProject(server,pkg,({base})=>withChrome(async b=>{
  const gate=await mount(b,base);
  const doc=imported((await pull(base,'document')).document);
  assert.deepEqual(readEditable(doc).dashed.stroke,receipt.checks.saved);
  const {png,origin}=await canvas(b);
  const bands=dashBands(png,origin,[dpr,dpr]);
  assert.equal(bands.length,5);
  assertBands(bands.slice(0,4),[[18,44],[47,62],[68,94],[97,112]],1);
  receipt.checks.cold=bands;
  gate.result();
}),await boundProject(saved));
await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
