#!/usr/bin/env node
import { readFile,writeFile } from 'node:fs/promises';
import { draft,palette } from './matrix.mjs';
import assert from 'node:assert/strict';

for(const name of ['west','east']) {
  const {boards,order}=draft(name);
  const data={ version:'1.1', name:`R48 ${name} Deck`, children:[], pages:[{
    id:'deck',name:'Deck',backgroundColor:'#18181B',children:order.map(id=>{
      const [x,y,width,height]=boards[id];
      return {type:'frame',id:`r48-${id.toLowerCase()}`,name:`R48 ${id}`,x,y,width,height,layout:'none',
        clipContent:true,fill:[{type:'solid',color:palette[id]}],children:[]};
    })
  }],editorMeta:{activePageIndex:0,scenario:'slides'}};
  const url=new URL(`./${name}.op`,import.meta.url);
  const content=JSON.stringify(data,null,2)+'\n';
  if(process.argv.includes('--check'))assert.equal(await readFile(url,'utf8'),content);
  else await writeFile(url,content);
}
