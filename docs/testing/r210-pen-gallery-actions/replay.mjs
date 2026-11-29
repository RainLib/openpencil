import assert from 'node:assert/strict';
import {mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {assets, gated, origin, sha} from './network.mjs';
import {installClipboard, layer, selectedNodes, summarizeClipboard} from './clipboard.mjs';
import {actions, browserUi, center, large, small} from './ui.mjs';

const [outArg,lane='wide',scope='all']=process.argv.slice(2);
assert(outArg&&['wide','compact'].includes(lane)&&['all','layout','empty','selected','targeted'].includes(scope),
  'Usage: node replay.mjs OUTPUT wide|compact [all|layout|empty|selected|targeted]');
const out=resolve(outArg), view=lane==='wide'?[1298,900,2]:[820,760,2];
const drag=lane==='wide'?[[460,230],[692,430]]:[[105,174],[330,350]];
await mkdir(out,{recursive:true});
const report={lane,scope,view,drag,variant:{name:small,artifactIndex:1,catalogSize:[512,288]},assets,profiles:{}};
const evidence=join(out,lane+'-receipt.json');
const save=()=>writeFile(evidence,JSON.stringify(report,null,2)+'\n');

async function scenario(context, run) {
  const r=report.profiles[context]={checks:{},screenshots:{}};
  await withChrome(async b=>{
    const u=browserUi(b);
    await b.size(...view);
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    const version=await b.cdp('Browser.getVersion');
    r.chrome=version.product;
    const gate=await gated(b);
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+installClipboard+')()'});
    await b.cdp('Page.navigate',{url:origin+'/'});
    try { await until(()=>b.js('location.origin==="https://app.pen.dev"&&location.pathname==="/"&&!!document.body&&/Sign In/.test(document.body.innerText)&&/untitled[.]pen/i.test(document.body.innerText)&&!!document.querySelector("canvas")'),'fresh signed-out untitled Pen',25000); } catch (e) {
      r.bootDiagnostic=await b.js('({origin:location.origin,title:document.title,signIn:!!document.body?.innerText.includes("Sign In"),untitled:!!document.body?.innerText.includes("untitled.pen"),canvas:!!document.querySelector("canvas")})');
      r.network=await gate.result(); await save(); throw e;
    }
    await u.choose('Command palette');
    const initial=await u.read();
    assert.deepEqual(initial.view,view);
    assert(initial.dark);
    assert.equal(initial.layers.length,0,'empty scratch');
    gate.lock();
    const mod=await b.js('navigator.platform.includes("Mac")?4:2');
    const undo=async()=>{await b.key('z','KeyZ',mod);await u.settle(450);};
    const writeCount=()=>b.js('r210Clipboard.writes.length');
    const writeAt=(i,ms=2200)=>until(()=>b.js('r210Clipboard.writes['+i+']'),'own fake clipboard write',ms).catch(()=>null);
    const screenshot=async name=>{
      await u.settle();
      const data=Buffer.from(await b.shot(),'base64');
      const file=lane+'-'+name+'.png';
      await writeFile(join(out,file),data);
      r.screenshots[name]={file,sha256:sha(data),raster:[data.readUInt32BE(16),data.readUInt32BE(20)]};
    };
    const copy=async()=>{
      const i=await writeCount();
      const before=await u.read();
      if(!['INPUT','TEXTAREA'].includes(before.focus))await b.key('c','KeyC',mod);
      let w=await writeAt(i,800);
      if(!selectedNodes(w)) {
        if((await u.read()).card)await b.key('Escape');
        await u.keepLayers();
        const row=await u.find(s=>{
          const selected=s.layers.filter(x=>x.selected==='true');
          return selected.length===1&&selected[0].hit&&selected[0];
        },'single selected scratch treeitem',2500).catch(()=>null);
        if(!row)return {nodes:null,reason:'no one selected scratch treeitem'};
        await b.click(center(row.box),{button:'right'});
        const copyMenu=await u.find(s=>s.buttons.find(x=>x.hit&&x.role==='menuitem'&&/^Copy(?:\s|$)/.test(x.label)),'scratch layer Copy menu',2000).catch(()=>null);
        if(!copyMenu)return {nodes:null,reason:'no Copy menu'};
        const j=await writeCount();
        await u.click(copyMenu);
        w=await writeAt(j);
      }
      return {nodes:selectedNodes(w),reason:selectedNodes(w)?undefined:'rich node payload not exposed'};
    };
    const seed=async()=>{
      if(lane==='compact'&&(await u.read()).buttons.some(x=>x.label==='Layers'&&x.hit))await u.button('Sidebar');
      await u.button('Rectangle');
      await b.drag(...drag);
      if(!(await u.read()).effect) {
        const panel=(await u.read()).buttons.find(x=>x.hit&&x.icon?.includes('panel-right-open'));
        if(panel)await u.click(panel);
      }
      await u.keepLayers();
      await u.find(s=>s.layers.find(x=>x.selected==='true'),'synthetic Rectangle selected').catch(async error=>{
        const s=await u.read();
        r.seedDiagnostic={state:await u.state(),right:s.buttons.filter(x=>x.hit&&/Layers|Sidebar|Inspector|Rectangle|Properties/.test(x.label)),fill:s.fill,effects:s.effect};
        await screenshot('seed-failure'); throw error;
      });
      await u.settle();
    };
    const deselect=async()=>{
      const before=(await u.read()).layers;
      await b.click(lane==='wide'?[570,645]:[500,494]);
      await u.find(s=>s.layers.length===before.length&&s.layers.every(x=>x.selected!=='true'),'no layers selected');
    };
    const selectRect=async()=>{
      await u.keepLayers();
      await u.click(await u.find(s=>s.layers.find(x=>/^Rectangle(?:\s|$)/.test(x.label)&&x.hit),'seed Rectangle layer'));
      await u.find(s=>s.layers.find(x=>/^Rectangle(?:\s|$)/.test(x.label)&&x.selected==='true'),'seed Rectangle selected');
    };
    const compactGeometry=m=>({
      tile:m.hovered.body.box,bodyPoint:m.bodyPoint,bodyProbes:m.bodyProbes,parent:m.hovered.parent,posterRaster:m.hovered.image,
      idleActions:m.idle.commands.map(x=>[x.label,x.hit,x.opacity,x.visibility]),
      hoverActions:m.hovered.commands.map(({tag,role,label,box,hit,disabled,opacity,pointerEvents})=>
        ({tag,role,label,box,hit,disabled,opacity,pointerEvents})),
    });
    const exercise=async(action,{targeted=false,key=action==='body'?'Tile body':action}={})=>{
      gate.mark(context+' / '+key);
      const row=r.checks[key]={before:await u.state()};
      await u.openGoodies(targeted);
      row.galleryEntry={card:(await u.state()).card,via:targeted?'Shader Gallery...':'ordinary Goodies'};
      const m=await u.hover(small);
      row.control=action==='body'?m.bodyPoint:m.hovered.commands.find(x=>x.label===action+': '+small);
      const i=await writeCount(), clickCount=await b.js('r210Clipboard.clicks.length');
      await u.command(small,action,m);
      if(action==='Copy Fill') {
        const w=await writeAt(i,3700);
        row.outgoing=w?summarizeClipboard(w):null;
        row.writeIndex=w?i:null;
      }
      await u.settle(920);
      row.after=await u.state();
      row.clicks=await b.js('r210Clipboard.clicks.slice('+clickCount+')');
      return row;
    };
    const geometry=async()=>{
      gate.mark('layout');
      const s=await u.openGoodies();
      r.geometry={dialog:s.goodies.box};
      for(const [size,name] of [['large',large],['small',small]]) {
        r.geometry[size]=compactGeometry(await u.hover(name));
        if(lane==='compact'||size==='large')await screenshot(size+'-hover');
      }
      await u.close();
    };
    const expandExample=async()=>{
      const selected=await u.find(s=>s.layers.find(x=>x.selected==='true'&&x.expanded==='false'),'selected collapsed example frame',1800).catch(()=>null);
      if(selected) {
        const found=await b.js((()=>{
          const row=document.querySelector('[role=treeitem][aria-selected=true][aria-expanded=false]');
          const btn=row?.querySelector('button[aria-label*="Expand"],button[title*="Expand"],button');
          if(!btn)return null;
          const {x,y,width:w,height:h}=btn.getBoundingClientRect(); return [x+w/2,y+h/2];
        }).toString().replace(/^/,'(')+')()');
        if(found)await b.click(found);else await b.key('ArrowRight');
        await u.settle();
        await u.find(s=>s.layers.some(l=>l.selected==='true'&&l.expanded==='true'),'actual expanded example layer',1400).catch(()=>{});
      }
      return (await u.state()).layers;
    };
    const paste=async(writeIndex)=>{
      if(writeIndex===null)return {available:false,why:'Copy Fill did not reach fake clipboard'};
      await u.close();
      await selectRect();
      const baseline=await copy();
      const beforeEvents=await b.js('r210Clipboard.events.length');
      await b.js('r210Clipboard.stage('+writeIndex+')');
      await b.key('v','KeyV',mod);
      await u.settle(580);
      const shortcut=await copy();
      const differs=s=>!!baseline.nodes&&!!s?.nodes&&JSON.stringify(s.nodes)!==JSON.stringify(baseline.nodes);
      const changed=differs(shortcut);
      const events=await b.js('r210Clipboard.events.slice('+beforeEvents+')');
      let menu=null, eventFallback=null;
      if(!changed) {
        const row=(await u.read()).layers.find(x=>x.selected==='true'&&x.hit);
        if(row) {
          await b.click(center(row.box),{button:'right'});
          const pasteMenu=await u.find(s=>s.buttons.find(x=>x.hit&&x.role==='menuitem'&&/^Paste$/.test(x.label)),
            'scratch layer Paste menu',900).catch(()=>null);
          menu={present:!!pasteMenu,disabled:pasteMenu?.disabled};
          if(pasteMenu&&!pasteMenu.disabled) {
            await u.click(pasteMenu);
            await u.settle(580);
            menu.result=await copy();
            menu.events=await b.js('r210Clipboard.events.slice('+beforeEvents+')');
          } else await b.key('Escape');
        }
      }
      const menuChanged=differs(menu?.result);
      if(!changed&&!menuChanged) {
        await b.js('r210Clipboard.dispatch()');
        await u.settle(580);
        eventFallback={result:await copy(),events:await b.js('r210Clipboard.events.slice('+beforeEvents+')')};
      }
      const fallbackChanged=differs(eventFallback?.result);
      if(changed||menuChanged||fallbackChanged)await undo();
      return {available:!!baseline.nodes,baseline,shortcut,events,menu,eventFallback,changed,menuChanged,fallbackChanged,afterUndo:await copy()};
    };
    const artifact=()=>{
      const a=gate.example();
      if(!a)return null;
      const entries=Array.isArray(a)?a:a.children??a.nodes??a.examples??[];
      return {topLevel:Array.isArray(a)?'array':Object.keys(a),count:entries.length,
        hero:[entries[0]?.width,entries[0]?.height],index1:layer(entries[1])};
    };
    const exportSvg=async()=>{
      const scrollToExport=async()=>{
        await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:view[0]-66,y:view[1]-149,deltaX:0,deltaY:580});
        await u.settle();
      };
      await scrollToExport();
      const section=(await u.read()).export;
      if(!section)return {available:false,reason:'no visible Inspector Export section'};
      const dir=await mkdtemp(join(tmpdir(),'op-r210-own-export-'));
      const events=[];
      const stopStart=b.listen('Browser.downloadWillBegin',x=>{events.push({kind:'begin',guid:x.guid});});
      const stopProgress=b.listen('Browser.downloadProgress',x=>{if(x.state==='completed')events.push({kind:'done',guid:x.guid});});
      try {
        await b.cdp('Browser.setDownloadBehavior',{behavior:'allowAndName',downloadPath:dir,eventsEnabled:true});
        const plus=section.controls.find(x=>x.hit&&x.icon?.includes('plus'));
        if(plus){await u.click(plus);await u.settle();}
        const group=(await u.read()).export;
        const picker=group?.controls.find(x=>x.hit&&/^(?:PNG|JPG|JPEG|PDF|WEBP|SVG)$/i.test(x.label));
        if(!picker)return {available:false,reason:'no hittable Export format picker',controls:group?.controls,
          visibleCandidates:(await u.read()).buttons.filter(x=>x.hit&&/PNG|SVG|Export/.test(x.label)).map(x=>[x.label,x.box,x.role])};
        if(picker.label!=='SVG') {
          await u.click(picker);
          await u.click(await u.choose('SVG',x=>/option|menuitem/.test(x.role??'')).catch(()=>u.choose('SVG')));
        }
        await scrollToExport();
        const button=await u.sectionButton('export',x=>/^Export(?: |$)/.test(x.label)&&!x.icon?.includes('plus'),'SVG Export button');
        await u.click(button);
        const done=await until(()=>events.find(e=>e.kind==='done'),'own local SVG download',3400).catch(()=>null);
        if(!done)return {available:false,reason:'no completed local SVG download',events:events.map(x=>x.kind),ui:await u.state()};
        const svg=await readFile(join(dir,done.guid),'utf8');
        const open=svg.match(/<svg(?:\s[^>]*?)?>/i)?.[0]??'';
        const svgAttr=k=>open.match(new RegExp('\\b'+k+'=["\']([^"\']+)["\']','i'))?.[1]??null;
        return {available:!!open,width:svgAttr('width'),height:svgAttr('height'),viewBox:svgAttr('viewBox'),
          imageElement:/<image\b/i.test(svg),pathElement:/<path\b/i.test(svg),bytes:Buffer.byteLength(svg)};
      } catch(e) {
        return {available:false,reason:e.message};
      } finally {
        stopStart();stopProgress();
        await b.cdp('Browser.setDownloadBehavior',{behavior:'deny'});
        await rm(dir,{recursive:true,force:true});
      }
    };
    try {
      await run({b,u,gate,r,seed,deselect,selectRect,copy,undo,screenshot,exercise,geometry,expandExample,paste,artifact,exportSvg});
    } finally {
      r.network=await gate.result();
      await save();
    }
  });
}

async function doLayout({geometry}) {
  await geometry();
}

async function doEmpty({r,u,seed,deselect,exercise,copy,expandExample,artifact,exportSvg,undo,screenshot}) {
  await seed();await deselect();
  r.baseline=await u.state();
  for(const action of ['Add Shader Fill','Apply Shader Effect','Copy Fill','body','Use Shader Example']) {
    await deselect();
    const row=await exercise(action);
    await u.close();
    if(row.after.layers.some(x=>x.selected==='true'))row.authored=await copy();
    if(action==='Use Shader Example') {
      row.layersExpanded=await expandExample();
      row.artifact=artifact();
      await screenshot('example-selected');
      row.svg=await exportSvg();
    }
    if(action!=='Use Shader Example'&&row.after.layers.length>row.before.layers.length) {
      await undo();
      row.afterUndo=await u.state();
    }
  }
}

async function doSelected({r,u,seed,exercise,copy,selectRect,undo,paste,screenshot}) {
  await seed();
  await u.addEffect('Drop Shadow');
  r.baseline={ui:await u.state(),model:await copy()};
  for(const action of ['Copy Fill','Add Shader Fill','Apply Shader Effect','body','Use Shader Example']) {
    await selectRect();
    const row=await exercise(action);
    await u.close();
    row.authored=await copy();
    if(action==='Copy Fill')row.paste=await paste(row.writeIndex);
    else {
      if(action==='Apply Shader Effect')await screenshot('ordinary-effect');
      await undo();
      row.afterUndo={ui:await u.state(),model:await copy()};
    }
  }
}

async function doTargeted({r,u,b,seed,exercise,copy,selectRect,undo,screenshot}) {
  await seed();
  await u.addEffect('Drop Shadow');
  if((await u.read()).card)await b.key('Escape');
  await selectRect();
  await u.addEffect('Shader');
  r.baseline={ui:await u.state(),model:await copy()};
  for(const action of ['Copy Fill','Add Shader Fill','Apply Shader Effect','body','Use Shader Example']) {
    await selectRect();
    const row=await exercise(action,{targeted:true});
    await u.close();
    if(action==='Apply Shader Effect')await screenshot('targeted-effect');
    row.authored=await copy();
    if(action!=='Copy Fill') {
      await undo();
      row.afterUndo={ui:await u.state(),model:await copy()};
    }
  }
  await selectRect();
  await u.click(await u.sectionButton('effect',x=>x.label==='Shader','empty Shader row still available'));
  const ordinary=await exercise('Apply Shader Effect',{key:'Apply Shader Effect via ordinary Goodies'});
  await u.close();
  ordinary.authored=await copy();
}

for(const [name,run] of [['layout',doLayout],['empty',doEmpty],['selected',doSelected],['targeted',doTargeted]]) {
  if(scope===name||scope==='all'&&(lane==='wide'||name==='layout'))await scenario(name,run);
}
report.complete=true;
await save();
// Guard the written receipt itself from unredacted scratch document/file IDs.
assert.equal(/file:\/\/\/(?!<scratch-doc>)/.test(await readFile(evidence,'utf8')),false,'scratch IDs must be redacted');
console.log(evidence);
