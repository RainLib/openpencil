import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {readFile} from 'node:fs/promises';

const jobs={
  op_editor_core:['prototype_screens','interaction_edit'],
  op_editor_ui:['ai_chat_model_picker','composer_model_picker','property_panel_interactions','login_modal'],
  op_host_native:['model_picker','property_panel_interactions'],
  op_host_web:['model_picker','presentation_input'],
  op_orchestrator:['wire_screen_navigation'],
  op_preview_core:['auto_wire','routed_shader_clock'],
  op_i18n:['catalog_integrity'],
};
const manifest=await readFile(process.argv[2],'utf8');
const bins=new Map();
for(const line of manifest.split('\n')){
  if(!line.startsWith('{'))continue;
  const msg=JSON.parse(line);
  if(msg.reason==='compiler-artifact'&&msg.profile?.test&&msg.executable&&Object.hasOwn(jobs,msg.target.name)){
    bins.set(msg.target.name,msg.executable);
  }
}
const totals=[];
for(const [name,filters] of Object.entries(jobs)){
  assert(bins.has(name),'missing native test binary '+name);
  console.log('Suite',name,filters.join(' '));
  const r=spawnSync(bins.get(name),['--test-threads=3',...filters],{encoding:'utf8',maxBuffer:4e6});
  process.stdout.write(r.stdout??'');
  process.stderr.write(r.stderr??'');
  const match=r.stdout?.match(/test result: [^.]*(?:[.])? (\d+) passed; (\d+) failed/);
  totals.push({name,status:r.status,passed:Number(match?.[1]??0),failed:Number(match?.[2]??0)});
}
console.log(JSON.stringify(totals));
assert(totals.every(t=>t.status===0&&t.passed>0),'all suites must exercise at least one successful test');
