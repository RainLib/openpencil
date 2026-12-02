// Original editable .op artwork. State names and contents are synthetic.
import {writeFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

export const style = {
  paper: '#f4f4f5', white: '#ffffff', surface: '#ececee', border: '#dbdbe0',
  ink: '#20222a', muted: '#5f626e', faint: '#454956',
  blue: '#0786f9', violet: '#7053d5', red: '#b93044',
};
export const bench = {
  board: [1280, 2340],
  source: [60, 2190], override: [422, 2190], drop: [840, 2190],
  sourceWidth: 184, sourceEditedWidth: 234, overrideWidth: 266, buttonHeight: 70,
};
const {paper, white, surface, border, ink, muted, faint, blue, violet, red} = style;
const fill = color => [{type: 'solid', color}];
const stroke = color => ({thickness: 2, fill: fill(color)});
const box = (id,x,y,width,height,color,radius=0,extra={}) => ({
  type:'rectangle', id, name:id.replaceAll('-',' '), x,y,width,height,cornerRadius:radius,
  fill:fill(color), ...extra,
});
const text = (id,content,x,y,width,size=26,{color=ink,weight=400,...extra}={}) => ({
  type:'text', id, name:content, content, x,y,width,height:Math.ceil(size*1.4),
  fontFamily:'Inter', fontSize:size, fontWeight:weight, textGrowth:'fixed-width-height',
  fill:fill(color), ...extra,
});
const frame = (id,name,x,y,width,height,color,children,radius=0,extra={}) => ({
  type:'frame',id,name,x,y,width,height,layout:'none',cornerRadius:radius,
  // The document's front-to-back order is the reverse of the authored
  // paint stack above (background, then ink on top).
  fill:fill(color),children:children.toReversed(),...extra,
});
const ref = (id,name,target,x,y,descendants) => ({
  type:'ref',id,name,ref:target,x,y,...descendants&&{descendants},
});
const tag = (id,label,x,y,width,color,textColor=faint) => [
  box(id+'-chip',x,y,width,44,color,14),
  text(id+'-label',label,x+13,y+8,width-20,21,{color:textColor,weight:650}),
];
const reusable = {reusable:true};

function button() {
  return frame('rd-button','Button / Release action',...bench.source,bench.sourceWidth,bench.buttonHeight,
    blue,[text('rd-button-label','Review',22,16,135,28,{color:white,weight:700})],17,reusable);
}
function registerRow() {
  return frame('rd-row','Table / Release row',44,178,634,72,white,[
    box('rd-row-back',0,0,634,72,white),
    box('rd-row-rule',0,71,634,1,border),
    text('rd-row-name','Mobile 3.2',20,19,196,25,{weight:650}),
    box('rd-row-badge',230,15,126,42,'#ddecfc',14),
    text('rd-row-status','Ready',243,22,112,21,{color:'#154e96',weight:700}),
    text('rd-row-owner','A. Chen',384,20,128,24),
    text('rd-row-date','Today',518,20,102,24,{color:muted}),
  ],0,reusable);
}
const rows = [
  ['ios','Mobile 3.2','Ready','A. Chen','Today','#ddecfc','#154e96',white],
  ['api','Billing API','In review','M. Patel','Today','#fce9bb','#663c12','#f0f6ff'],
  ['web','Web 2.8','Blocked','J. Diaz','Wed','#fbe0e4','#873344',white],
  ['search','Search index','Draft','S. Park','Thu','#e9e9ed','#575b67',white],
  ['ops','On-call tools','Ready','L. Reyes','Fri','#ddecfc','#154e96',white],
];
function register() {
  const headers = [['Release',20,190],['Status',230,140],['Owner',384,118],['Updated',518,105]];
  return frame('rd-register','Release register / Editable table',48,325,634,505,surface,[
    ...headers.map(([label,x,w])=>text('rd-column-'+label.toLowerCase(),label,x,19,w,22,{color:muted,weight:650})),
    ...rows.map(([id,name,status,owner,date,badge,label,back],i)=>ref('rd-reg-'+id,name,'rd-row',0,62+i*72,{
      'rd-row-name':{content:name}, 'rd-row-status':{content:status,fill:fill(label)},
      'rd-row-badge':{fill:fill(badge)}, 'rd-row-back':{fill:fill(back)},
      'rd-row-owner':{content:owner}, 'rd-row-date':{content:date},
    })),
    text('rd-page-count','1–5 of 24 releases',20,453,240,22,{color:muted}),
    ...tag('rd-page-one','1',431,439,42,white),
    text('rd-page-two','2',496,449,24,22),
    text('rd-page-next','Next  ›',548,449,72,22,{weight:650}),
  ],22);
}

function field() {
  return frame('rd-field','Field / Text input',44,334,464,136,'#ffffff00',[
    text('rd-field-label','Release name',0,0,420,25,{weight:650}),
    box('rd-field-outline',0,41,464,66,white,14,{stroke:stroke(border)}),
    text('rd-field-value','Mobile 3.2',18,60,420,25),
    text('rd-field-chevron','⌄',421,60,32,25,{color:'#00000000'}),
    text('rd-field-hint','Shown in the release register.',0,112,440,19,{color:muted}),
  ],0,reusable);
}
function checkbox() {
  return frame('rd-check','Checkbox / Access',44,510,464,52,'#ffffff00',[
    box('rd-check-box',0,4,36,36,blue,9),
    text('rd-check-mark','✓',7,6,31,24,{color:white,weight:700}),
    text('rd-check-label','Notify approvers',51,6,410,24),
  ],0,reusable);
}
function toggle() {
  return frame('rd-switch','Switch / Notifications',44,625,464,54,'#ffffff00',[
    box('rd-switch-track',0,6,72,38,blue,19),
    box('rd-switch-thumb',38,11,28,28,white,14),
    text('rd-switch-label','Notify on approval',90,9,370,25),
  ],0,reusable);
}
function form() {
  return [
    ref('rd-search','Search field','rd-field',750,314,{
      'rd-field-label':{content:'Search'}, 'rd-field-value':{content:'Search releases…',fill:fill(muted)},
      'rd-field-hint':{content:'Search by release or owner.'},
    }),
    ref('rd-form-normal','Release name / Filled','rd-field',750,481),
    ref('rd-form-invalid','Release name / Invalid','rd-field',750,648,{
      'rd-field-value':{content:'Mobile 3.1'}, 'rd-field-outline':{stroke:stroke(red)},
      'rd-field-hint':{content:'This release name already exists.',fill:fill(red)},
    }),
    ref('rd-form-select','Environment select','rd-field',750,815,{
      'rd-field-label':{content:'Environment'},'rd-field-value':{content:'Staging'},
      'rd-field-chevron':{fill:fill(ink)},
      'rd-field-hint':{content:'Pick one target environment.'},
    }),
    ref('rd-form-checked','Notify approvers / Checked','rd-check',750,990),
    ref('rd-form-empty','Notify owners / Unchecked','rd-check',750,1054,{
      'rd-check-box':{fill:fill(white),stroke:stroke(border)}, 'rd-check-mark':{content:''},
      'rd-check-label':{content:'Notify release owners'},
    }),
    ref('rd-form-on','Notifications / On','rd-switch',750,1148),
    ref('rd-form-off','Notifications / Off','rd-switch',750,1216,{
      'rd-switch-track':{fill:fill('#ccccd2')},'rd-switch-thumb':{x:6},
      'rd-switch-label':{content:'Notify on failure'},
    }),
  ];
}

function card() {
  return frame('rd-card','Card / Workspace activity',730,178,634,375,white,[
    ...tag('rd-card-kicker','SCHEDULE',27,29,142,'#eaf2ff','#154e96'),
    text('rd-card-title','Deployment window',27,94,578,38,{weight:700}),
    text('rd-card-line-a','Thursday, 09:00–12:00 UTC',27,156,575,27,{color:muted}),
    text('rd-card-line-b','Three services share this slot.',27,198,575,27,{color:muted}),
    box('rd-card-separator',27,264,580,1,border),
    text('rd-card-action','View calendar  ›',27,290,525,26,{color:'#175a9d',weight:700}),
  ],24,{...reusable,stroke:stroke(border)});
}
function dialog() {
  return frame('rd-dialog','Dialog / Release decision',730,637,464,292,white,[
    box('rd-dialog-icon-bg',21,22,56,56,'#ddecfc',18),
    text('rd-dialog-icon','i',43,30,26,29,{color:'#154e96',weight:700}),
    text('rd-dialog-title','Approve release?',21,92,421,33,{weight:700}),
    text('rd-dialog-line-a','The change goes to all reviewers.',21,144,422,24,{color:muted}),
    text('rd-dialog-line-b','You can undo before deployment.',21,178,420,24,{color:muted}),
    ...tag('rd-dialog-cancel','Cancel',220,231,94,surface),
    ...tag('rd-dialog-confirm','Approve',326,231,112,blue,white),
  ],24,{...reusable,stroke:stroke(border)});
}

export function makeFixture() {
  const board = frame('rd-board','Release desk / Editable overview',0,0,...bench.board,paper,[
    text('rd-kicker','FIELDWORK    /    RELEASE OPERATIONS',48,42,1040,29,{color:muted,weight:650}),
    text('rd-title','Release desk',48,98,1020,72,{weight:750}),
    text('rd-subtitle','Build, review and hand off without losing the source.',51,195,1120,31,{color:muted}),
    box('rd-divider',48,253,1184,2,'#d9d9df'),
    text('rd-register-heading','Release register',48,275,620,34,{weight:700}),
    register(),
    text('rd-activity-heading','Workspace cards',48,939,620,34,{weight:700}),
    ref('rd-card-a','Deployment window card','rd-card',48,1004),
    ref('rd-card-b','Reviewer access card','rd-card',48,1429,{
      'rd-card-kicker-chip':{fill:fill('#ebf7f0')},'rd-card-kicker-label':{content:'PEOPLE',fill:fill('#276548')},
      'rd-card-title':{content:'Reviewer access'},'rd-card-line-a':{content:'Eight collaborators have access.'},
      'rd-card-line-b':{content:'Two are waiting on approval.'},'rd-card-action':{content:'Manage access  ›'},
    }),
    text('rd-controls-heading','Form controls',750,275,440,34,{weight:700}),
    ...form(),
    text('rd-dialogs-heading','Decision dialogs',750,1336,462,34,{weight:700}),
    ref('rd-dialog-safe','Approve dialog','rd-dialog',750,1398),
    ref('rd-dialog-danger','Pause dialog','rd-dialog',750,1718,{
      'rd-dialog-icon-bg':{fill:fill('#fbe0e4')},'rd-dialog-icon':{content:'!',fill:fill(red)},
      'rd-dialog-title':{content:'Pause deployment?'},'rd-dialog-line-a':{content:'Pending changes will stay queued.'},
      'rd-dialog-line-b':{content:'New approvals are put on hold.'},
      'rd-dialog-confirm-chip':{fill:fill(red)},'rd-dialog-confirm-label':{content:'Pause'},
    }),
    box('rd-bench-back',48,2050,1166,237,'#e5ecf4',22),
    text('rd-bench-title','Linked controls',60,2059,1030,36,{weight:720}),
    text('rd-bench-source','SOURCE',60,2115,330,22,{color:faint,weight:700}),
    text('rd-bench-override','LOCAL OVERRIDE',422,2115,390,22,{color:faint,weight:700}),
    text('rd-bench-place','DRAG PLACEMENT',840,2115,370,22,{color:faint,weight:700}),
    box('rd-bench-target',...bench.drop,275,bench.buttonHeight,'#f4f7fb',17,{stroke:stroke('#cad5e2')}),
  ]);
  return {
    version:'1.2',
    name:'Release desk',
    pages:[
      {id:'rd-main', name:'Release desk', children:[
        ref('rd-button-override','Queue draft / instance','rd-button',...bench.override,{
          'rd-button':{fill:fill(violet)},
          'rd-button-label':{content:'Queue draft',width:155,fontSize:24},
        }),button(),board]},
      {id:'rd-sources',name:'Reusable sources',children:[
        text('rd-source-heading','Release desk / Reusable sources',44,41,1350,47,{weight:700}),
        registerRow(),field(),checkbox(),toggle(),card(),dialog(),
      ]},
    ],
    editorMeta:{activePageIndex:0,preserveAuthoredGeometry:true},
  };
}

// One node per line leaves the generated file inspectable, diffable, and
// directly openable without having to run this script.
export function encode(doc) {
  const line = (object, level) => {
    const pad = '  '.repeat(level);
    const childrenKey = ['pages','children'].find(key => Array.isArray(object[key]));
    if (!childrenKey) return pad+JSON.stringify(object);
    const {[childrenKey]: children, ...props} = object;
    return pad+JSON.stringify(props).slice(0,-1)+', "'+childrenKey+'":[\n'
      + children.map(child=>line(child,level+1)).join(',\n')+'\n'+pad+']}';
  };
  return line(doc,0)+'\n';
}

if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href===import.meta.url) {
  const output = process.argv[2];
  if (!output) throw new Error('Usage: node fixture.mjs NEW_FILE.op');
  await writeFile(output,encode(makeFixture()),{flag:'wx'});
}
