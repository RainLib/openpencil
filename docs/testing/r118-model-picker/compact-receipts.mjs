// Reduce raw disposable-profile logs to comparable geometry and input witnesses.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';

const [penDir,opDir]=process.argv.slice(2);
assert(penDir&&opDir,'Usage: node compact-receipts.mjs PEN_OUT OP_OUT');
const read=async (dir,name)=>{
  const row=JSON.parse(await readFile(join(dir,name+'.json'),'utf8'));
  assert.equal(row.error,undefined,name);return row;
};
const pick=['blank','selected','draft-no-layer','selected-draft'];
const pReady=t=>[t.dialog.box,t.trigger.box,t.text,t.chips.map(x=>x.text)];
const pGroup=t=>t.groups.map(x=>[x.text.replace('\n',' / '),x.box,x.tab,x.disabled,x.expanded]);
const pSub=t=>({box:t.menus.at(-1).box,items:t.items.map(x=>[x.text,x.box,x.disabled])});
const focus=t=>t.active?(t.active.role||t.active.label||t.active.text||t.active.tag):null;
const statuses=t=>({dialogOpen:t.trigger.expanded==='true',focus:focus(t),
  image:t.groups.find(x=>x.text.startsWith('Image model'))?.expanded??null,
  svg:t.groups.find(x=>x.text.startsWith('SVG provider'))?.expanded??null});
const receipts={};
for(const lane of ['narrow','wide'])for(const theme of ['dark','light']){
  const tag=lane+'-'+theme;
  const p=await read(penDir,tag), op=await read(opDir,'baseline-'+tag+'-empty');
  const {trace:t}=p;
  assert.equal(t.blank.theme,theme);
  assert.deepEqual(p.view,op.view);
  assert(t['before-footer']&&t.footer.dialogs.some(d=>d.text.includes('Connect your AI provider')));
  assert(p.network.delivered.every(a=>a[0]==='GET'&&a[1]==='https://app.pen.dev'));
  assert(p.input.length>100 && op.input.length>50);
  const views=Object.fromEntries(pick.map(name=>[name,pReady(t[name])]));
  const candidateControls=Object.fromEntries(pick.map(name=>{
    const nodes=op.steps[name], find=(label,role)=>nodes.find(n=>n.label===label&&(!role||n.role===role));
    const card=find('Choose model','dialog'), tr=find('Choose model','button');
    assert.deepEqual(card.box.slice(2),[240,120]);
    return [name,[card.box,tr.box,nodes.filter(n=>n.role==='note').map(n=>n.label)]];
  }));
  receipts[tag]={view:p.view, penEntry:p.network.delivered.find(a=>/\/page-[a-z\d]+\.js$/.test(a[2]))[2],
    pen:{states:views,cardCss:t.blank.dialog.css,search:t.blank.search.box,status:t.blank.status.box,
      groups:pGroup(t.blank),image:pSub(t['image-pointer']),svg:pSub(t['svg-pointer']),
      opens:Object.fromEntries(['image-hover','image-trigger-click','image-arrow','image-escape','svg-hover','svg-outside','selected-draft-child-escape',
        'draft-keyboard-open','draft-tab-0','draft-tab-1'].map(k=>[k,statuses(t[k])])),
      localLabelsAfterChoice:[pGroup(t['blank-after-image-choice'])[0][0],pGroup(t['blank-after-svg-choice'])[1][0]],
      caret:[t['draft-before'].caret,t['draft-after'].caret],
      footer:{box:t.footer.dialogs[0].box,seen:t.footer.dialogs[0].text.split('\n').filter(l=>/^(Settings|Agents|Connect your AI provider|Not connected)$/.test(l))},
      sendDomDisabled:[t.blank.send.disabled,t['selected-draft'].send.disabled],
      sendColors:[t.blank.send.css.slice(0,2),t['selected-draft'].send.css.slice(0,2)],
      trustedInputs:p.input.length,allowedPublicBootGets:p.network.delivered.length,
      blockedAtRequestStage:p.network.blocked.length,noInteractionRequestsDelivered:true},
    baseline:{states:candidateControls,sha256:op.sha256,trustedInputs:op.input.length,
      blankItems:op.steps.blank.filter(n=>!['group','dialog','combobox','listbox'].includes(n.role)).map(n=>n.label),
      blockedRoutes:[...new Set(op.network.blocked.map(a=>a[2]))].sort(),
      deliveredAiRequests:op.network.delivered.filter(a=>a[2].startsWith('/api/ai/')).length}};
}
const saved=await read(opDir,'baseline-narrow-dark-saved');
const searchSaved=saved.steps['space-open'].filter(n=>n.role==='option').map(n=>n.label);
assert.deepEqual(searchSaved,['r118-piano','r118-cello']);
receipts.baselineSaved={sha256:saved.sha256,case:'narrow-dark',visibleTextModels:searchSaved,
  selectedAfterTrustedInput:saved.steps['space-open'].find(n=>n.role==='button'&&n.label==='Choose model').description,
  trustedInputs:saved.input.length,noAiRequestsDelivered:saved.network.delivered.every(a=>!a[2].startsWith('/api/ai/'))};
// One scenario per line keeps the checked fixture reviewable and below the
// source-line cap. Raw logs and all screenshots stay in the replay output.
const lines=Object.entries(receipts).map(([k,row])=>'  '+JSON.stringify(k)+': '+JSON.stringify(row));
process.stdout.write('{\n'+lines.join(',\n')+'\n}\n');
