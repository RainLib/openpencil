/* Look at paint commands in the top chrome band. R58 owns the submit and input timestamps. */
(() => {
  let run, frame;
  function observeBridge(bridge) {
    const save = (name, wrap) => {
      const original=bridge[name];
      if (original) bridge[name]=function (...args) {
        if (run) wrap(...args);
        return original.apply(this,args);
      };
    };
    save('beginFrame',()=>{frame={boxes:[],text:[],focus:[],arrows:[]};});
    save('fillRoundRect',(...a)=>{
      if(frame&&a[1]>=39&&a[1]<80&&a[3]>=14&&a[3]<45&&a[2]<400&&a[4]>=4&&a[4]<=10&&
          a[0]>innerWidth-450) frame.boxes.push(a);
    });
    save('strokeRoundRect',(...a)=>{
      if(frame&&a[1]>=9&&a[1]<=15&&a[0]>innerWidth-85&&a[2]<38&&a[3]<38)
        frame.focus.push(a);
    });
    save('fillPolygon',(coords,...a)=>{
      if(frame&&coords?.length===6&&coords[0]>innerWidth-450&&coords[1]>=38&&coords[1]<66)
        frame.arrows.push([Array.from(coords),...a]);
    });
    save('drawText',(...a)=>{
      if(frame&&a[3]>=43&&a[3]<82&&a[2]>innerWidth-450) frame.text.push(a);
    });
    save('endFrame',()=>{if(frame)run.push(frame);frame=undefined;});
    return bridge;
  }
  window.r63={
    observeBridge,
    start(tag,fingerprint=false) { run=[];r58.start(tag,false,fingerprint); },
    stop() {
      const raw=r58.stop();
      if(raw.submits.length!==run.length)throw Error('unpaired tooltip trace');
      const result={...raw,decoration:run};
      run=undefined;
      return result;
    },
  };
})();
