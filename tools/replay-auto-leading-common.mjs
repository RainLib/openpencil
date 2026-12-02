// Cases and raw PNG analysis shared by the public reference and product replays.
export function leadingMatrix(){
  const specs=[];
  for(const size of [12,16,24]){
    for(const count of [1,2,3]){
      for(const wrap of ['hard','soft']){
        for(const explicit of [false,true]){
          // Use the same glyphs per line to make raster-row deltas comparable.
          const content=Array(count).fill('Studio').join(wrap==='hard'?'\n':' ');
          specs.push({id:`${size}-${wrap}-${count}-${explicit?'150':'auto'}`,
            size,count,wrap,explicit,content,width:wrap==='hard'?210:size*4.5,
            keep:(size===16&&wrap==='soft')||(!explicit&&count===3)});
        }
      }
    }
  }
  for(const explicit of [false,true])specs.push({id:'16-r25-72-'+(explicit?'150':'auto'),
    size:16,count:2,wrap:'soft',explicit,content:'Studio notes',width:72,keep:true});
  return specs;
}

export function leadingBatches(family){
  const designs=leadingMatrix().map(spec=>family?{...spec,family}:spec);
  const batch=(id,list)=>({id,board:[546,744],cases:list.map((s,i,all)=>({
    ...s,x:s.wrap==='hard'?36:300,
    y:24+120*all.slice(0,i).filter(other=>other.wrap===s.wrap).length,
  }))});
  return [
    ...[12,16,24].map(size=>batch('size-'+size,designs.filter(s=>s.size===size&&!s.id.includes('r25-72')))),
    batch('r25-boundary',[
      ...designs.filter(s=>s.id.includes('r25-72')),
      {id:'16-r25-92-roboto',size:16,count:1,wrap:'soft',explicit:false,
        content:'Studio notes',width:92,family:'Roboto'},
    ]),
  ];
}

export function leadingDocument(batch){
  const solid=color=>[{type:'solid',color}];
  return {version:'1.1',name:'R29 '+batch.id,children:[],
    pages:[
      {id:'matrix',name:'Studio',backgroundColor:'#18181B',children:[
        {type:'frame',id:'board',name:'Frame 1',x:0,y:0,width:batch.board[0],height:batch.board[1],
          layout:'none',clipContent:true,fill:solid('#FFFFFF'),children:batch.cases.map(s=>({
            type:'text',id:s.id,name:s.id,x:s.x,y:s.y,width:s.width,content:s.content,
            fontSize:s.size,textGrowth:'fixed-width',fill:solid('#000000'),
            ...(s.family?{fontFamily:s.family,fontWeight:'400'}:{}),
            ...(s.explicit?{lineHeight:1.5}:{}),
          }))},
      ]},
      {id:'untouched-r29',name:'Untouched page',backgroundColor:'#20202A',children:[]},
    ],editorMeta:{activePageIndex:0}};
}

export function inkRows(image,origin,w,h,dpr){
  // A tight slice inside the known white artboard. Blue selection chrome
  // and its label are not dark ink. Record every raw physical row count so
  // half pixels, antialiasing and the grouping are independently checkable.
  const [x0,y0]=origin.map(v=>Math.round(v*dpr));
  const right=Math.min(image.width,Math.ceil((origin[0]+Math.min(w+10,135))*dpr));
  const bottom=Math.min(image.height,Math.ceil((origin[1]+h+25)*dpr));
  const rows=[];
  for(let y=y0-2;y<bottom;y++){
    let dark=0;
    for(let x=x0-1;x<right;x++){
      const rgb=image.pixel(x,y);
      if(rgb.every(v=>v<84))dark++;
    }
    rows.push(dark);
  }
  const bands=[];
  for(let i=0;i<rows.length;i++){
    if(rows[i]<3)continue;
    const at=(i-2)/dpr, prev=bands.at(-1);
    if(prev&&at-prev.bottom<=2/dpr)prev.bottom=at;
    else bands.push({top:at,bottom:at});
  }
  return {dpr,physicalOrigin:[x0,y0],rowOffset:-2,leftOffset:-1,width:right-x0+1,rows,
    bands:bands.filter(b=>b.bottom-b.top>=2/dpr)};
}
