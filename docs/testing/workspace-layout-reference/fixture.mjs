// An original editable comparison document for the panel and component
// workflow. No product screenshot, personal file or external design kit.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';

const [path]=process.argv.slice(2);
assert(path,'Usage: node fixture.mjs OUTPUT.op');
const fill=color=>[{type:'solid',color}];
const ink='#23262f',muted='#595e71',accent='#2384ff';
const title=(id,content,x,y,size=14,style={})=>({
  type:'text',id,name:content,content,x,y,fontFamily:'Inter',fontSize:size,
  textGrowth:'fixed-width-height',width:Math.max(110,Math.ceil(content.length*size*0.7)),
  height:Math.ceil(size*1.5),
  fill:fill(ink),...style,
});
function panel(id,name,x,y,w,h,base,items,radius=10,style={}) {
  return {type:'frame',id,name,x,y,width:w,height:h,cornerRadius:radius,layout:'none',
    fill:fill(base),children:items,...style};
}
const box=(id,x,y,w,h,color,radius=5)=>({
  type:'rectangle',id,x,y,width:w,height:h,cornerRadius:radius,fill:fill(color),
});
const reusable={reusable:true};
const button=panel('sample-button','Button / Primary',32,118,152,42,accent,[
  title('sample-button-label','Continue',36,12,14,{fill:fill('#ffffff'),fontWeight:600}),
],9,reusable);
const input=panel('sample-input','Field / Search',32,252,286,46,'#ffffff',[
  title('sample-input-placeholder','Search designs',16,13,14,{fill:fill(muted)}),
],9,{...reusable,stroke:{thickness:1,fill:fill('#dfe3eb')}});
const card=panel('sample-card','Card / Announcement',32,395,286,143,'#ffffff',[
  title('sample-card-title','New workspace',16,15,17,{fontWeight:600}),
  title('sample-card-description','Bring your reusable parts together.',16,48,12,{fill:fill(muted)}),
  ref('sample-card-button','sample-button',16,85,'Open workspace'),
],14,reusable);
const toggle=panel('sample-toggle','Switch / Enabled',32,637,55,29,accent,[
  box('sample-toggle-thumb',30,4,21,21,'#ffffff',11),
],15,reusable);
const alert=panel('sample-alert','Dialog / Confirm',32,765,286,180,'#ffffff',[
  title('sample-alert-title','Archive this design?',20,20,18,{fontWeight:600}),
  title('sample-alert-description','You can restore it from Recent.',20,61,12,{fill:fill(muted)}),
  ref('sample-alert-button','sample-button',20,111,'Archive'),
],15,reusable);
function ref(id,target,x,y,label) {
  const n={type:'ref',id,name:label??id,ref:target,x,y};
  if(target==='sample-button'&&label) n.descendants={'sample-button-label':{content:label}};
  return n;
}
const art=panel('sample-catalog','Workspace component catalog',80,70,940,1040,'#f3f4f7',[
  title('catalog-title','Workspace components',32,26,30,{fontWeight:650}),
  title('catalog-description','Original component sources and linked examples',32,68,14,{fill:fill(muted)}),
  button,input,card,toggle,alert,
  title('catalog-buttons','Linked buttons',370,96,15,{fontWeight:600}),
  ref('button-save','sample-button',370,118,'Save'),ref('button-next','sample-button',551,118,'Next'),
  title('catalog-fields','Linked search',370,219,15,{fontWeight:600}),
  ref('search-instance','sample-input',370,252,'Search example'),
  title('catalog-cards','Linked announcement',370,362,15,{fontWeight:600}),
  ref('card-instance','sample-card',370,395,'Announcement instance'),
  title('catalog-switches','Linked switch',370,605,15,{fontWeight:600}),
  ref('toggle-instance','sample-toggle',370,637,'Switch instance'),
  title('catalog-dialogs','Linked dialog',370,731,15,{fontWeight:600}),
  ref('alert-instance','sample-alert',370,765,'Confirm instance'),
],12);
const doc={version:'1.2',pages:[{id:'component-gallery',name:'Component Gallery',children:[art]}],
  editorMeta:{activePageIndex:0,preserveAuthoredGeometry:true}};
await writeFile(path,JSON.stringify(doc,null,2)+'\n',{flag:'wx'});
