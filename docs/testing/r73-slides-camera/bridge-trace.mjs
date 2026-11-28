// Test-only witness layered on the R58/R15 bridge. Record the actual
// document-space board fill and the bridge transform at submission.
export function install(spec) {
  let scene, matrix, stack, frames, current;
  const colors={A:[242,114,100],C:[112,169,248],B:[69,187,137]};
  const attach=(host,name,tap)=>{
    const original=host[name];
    host[name]=function(...args) {
      tap(args);
      return original.apply(this,args);
    };
  };
  window.r11={observeBridge(host) {
    attach(host,'beginFrame',()=>{
      matrix=[1,1,0,0];stack=[];
      current=frames?{at:performance.now(),fills:[]}:null;
    });
    attach(host,'endFrame',()=>{if(current)frames.push(current);current=null;});
    attach(host,'save',()=>{if(matrix)stack.push(matrix.slice());});
    attach(host,'restore',()=>{matrix=stack?.pop()??matrix;});
    attach(host,'translate',([x,y])=>{if(matrix){matrix[2]+=matrix[0]*x;matrix[3]+=matrix[1]*y;}});
    attach(host,'scale',([x,y])=>{if(matrix){matrix[0]*=x;matrix[1]*=y;}});
    const rect=(args,channel)=>{
      if(!current||!matrix)return;
      const id=Object.keys(colors).find(k=>colors[k].every((v,i)=>Math.abs(v-args[channel+i]*255)<.55));
      if(!id)return;
      const [x,y,w,h]=args,[sx,sy,px,py]=matrix;
      const [bx,by,bw,bh]=spec[id];
      const z=w*sx/bw;
      if(!Number.isFinite(z)||z<=0||Math.abs(z-h*sy/bh)>.0015)return;
      const pos=[x*sx+px,y*sy+py];
      current.fills.push({id,pose:[z,pos[0]-bx*z,pos[1]-by*z],rect:[...pos,w*sx,h*sy],
        input:[x,y,w,h],matrix:matrix.slice()});
    };
    attach(host,'fillRect',args=>rect(args,4));
    attach(host,'fillRoundRect',args=>rect(args,5));
    attach(host,'fillRoundRectPerCorner',args=>rect(args,8));
    scene=true;
    return host;
  }};
  window.r73={
    ready:()=>scene===true,
    start(name) {frames=[];window.r15.start(name,false);},
    stop() {const raw=window.r15.stop();const payload={raw,frames};frames=undefined;return payload;},
  };
}
