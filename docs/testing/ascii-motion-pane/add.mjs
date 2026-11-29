// Exercise the painted Inspector Effects menu without preauthoring a shader.
import assert from 'node:assert/strict';
import {mkdir,readFile,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';
import {frame,node,page} from '../r144-goodies-effect/model.mjs';

const [outArg,pkgArg,daemonArg]=process.argv.slice(2);
assert(outArg&&pkgArg&&daemonArg,'Usage: node add.mjs NEW_OUT WEB_PACKAGE WEB_SERVER');
const out=resolve(outArg),pkg=await realpath(pkgArg);
const daemon=await realpath(daemonArg);
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out,{recursive:true});
const fixture=fileURLToPath(new URL('../r144-goodies-effect-reference/witness.op',import.meta.url));
const record={wasm:await hashFile(join(pkg,'op_host_web_bg.wasm')),daemon:await hashFile(daemon),view:[1298,1029,2]};
try {
  await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
    const local=localBoot(base);
    await guardNetwork(b,(u,m)=>local(u,m)||m==='POST'&&u.origin===base&&u.pathname==='/api/mcp/document');
    await b.size(...record.view);
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
    const wasmUrl=base+'/pkg/op_host_web_bg.wasm';
    await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
      &&e.params.response.url===wasmUrl&&e.params.response.status===200),'browser loaded this Wasm');
    assert.equal(sha(Buffer.from(await (await fetch(wasmUrl)).arrayBuffer())),record.wasm);
    const doc=async()=>(await get(base,'/api/mcp/document')).document;
    const digest=await hashFile(file);
    const by=id=>b.js(`(() => {
      const n=[...document.querySelectorAll('[data-op-a11y-id]')].find(e=>e.dataset.opA11yId===${JSON.stringify(String(id))}
        ||e.getAttribute('aria-label')===${JSON.stringify(id)});
      const a=n?.dataset.opBounds?.split(',').map(Number);
      return a&&a[2]>a[0]&&a[3]>a[1]?a:null;
    })()`);
    const find=id=>until(()=>by(id),String(id));
    const click=async id=>{const [l,t,r,z]=await find(id);await b.click([(l+r)/2,(t+z)/2]);};
    const shot=async name=>{await b.stable();const bytes=Buffer.from(await b.shot(),'base64');
      await writeFile(join(out,name+'.png'),bytes);return sha(bytes);};
    await find(4000);
    if(!(await by(1000))){if(!(await by(1011)))await click(3010);await click(1011);}
    await click('R144 Frame');
    await until(async()=>(await get(base,'/api/mcp/selection')).selectedIds?.[0]===frame,'Frame selected');
    await find(2000);
    const initial=await doc();
    assert.deepEqual(node(initial,frame).effects.map(e=>e.type),['shadow']);
    // Fixed DPR/viewport. These are the painted Effects + and ASCII Motion
    // menu row, registered to the actual Inspector in the saved screenshot.
    record.before=await shot('before-effect');
    await b.click([1267,733]);
    record.menu=await shot('open-effects-menu');
    await b.click([1190,884]);
    const added=await until(async()=>{
      const current=await doc();return node(current,frame).effects.length===2&&current;
    },'trusted Effects menu adds one filter');
    assert.equal(node(added,frame).effects[1].preset,'ascii_motion');
    const remove=structuredClone(page(added));
    node({pages:[remove]},frame).effects.pop();
    assert.deepEqual(remove,page(initial));
    record.applied=node(added,frame).effects[1];
    record.appliedPng=await shot('applied-effect');
    const mod=await b.js('navigator.platform.includes("Mac")?4:2');
    await b.key('z','KeyZ',mod);
    await until(async()=>JSON.stringify(page(await doc()))===JSON.stringify(page(initial)),'one Undo removes the shader');
    assert.equal(await hashFile(file),digest);
    record.undo=true;
  }),fixture);
  console.log('PASS actual Effects + adds ASCII Motion and Undo removes it');
} catch(error) {record.failure=error.message;throw error;}
finally {await writeFile(join(out,'receipt.json'),JSON.stringify(record,null,2)+'\n');}
