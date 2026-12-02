// Use only visible controls in a fresh guest editor. The first text is an
// explicit font-load/stale-Inspector control, never the warm measurement.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {fontHash} from '../r108-long-word-wrap/matrix.mjs';

const cssViewport=[1298,1029];
const warmText='Text for alignment';
const warmAnchor=[833,924];
const midpoint=({box:[x,y,w,h]})=>[x+w/2,y+h/2];

export async function inWarmedGuest(out,dpr,run) {
  await withChrome(async b=>{
    await b.size(...cssViewport,dpr);
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    await b.cdp('Page.navigate',{url:'https://app.pen.dev/'});
    const scratch=await until(()=>b.js(`location.origin==='https://app.pen.dev' &&
      /Sign In/.test(document.body.innerText) && /untitled\.pen/i.test(document.body.innerText) &&
      Boolean(document.querySelector('[aria-label="Move"]')) && !document.querySelector('[role=treeitem]') && location.href`
    ).catch(()=>false),'fresh untitled anonymous Pen',30000);
    const settle=async()=>{await delay(85);await b.stable();};
    const guest=()=>b.js(`location.href===${JSON.stringify(scratch)} && /Sign In/.test(document.body.innerText)`);
    let offline=false;
    const guard=async()=>{
      assert(await guest(),'only this disposable guest scratch may receive input');
      if(offline)assert.equal(await b.js('navigator.onLine'),false,'scratch remains offline');
    };
    await b.js(`(()=>{
      const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
      const read=e=>e&&({tag:e.tagName,role:e.getAttribute('role'),label:e.getAttribute('aria-label')||e.title||null,
        text:e.textContent.trim().replace(/\s+/g,' ').slice(0,64),value:e.matches('input')?e.value:null,
        parent:e.matches('input')?e.parentElement.innerText.trim():null,
        disabled:e.disabled===true||e.readOnly||e.getAttribute('aria-disabled')==='true',box:box(e)});
      const pane=e=>{const [x,y,w,h]=box(e);return x>=1067&&x<1290&&y>=52&&w>0&&h>0&&getComputedStyle(e).visibility==='visible';};
      window.r112Read=()=>({
        controls:[...document.querySelectorAll('input,button,[role=combobox]')].filter(pane).map(read),
        headings:[...document.querySelectorAll('h1,h2,h3,h4,div,span,label')].filter(e=>e.childElementCount===0&&pane(e)&&
          ['Position','Dimensions','Typography','Line height'].includes(e.textContent.trim())).map(read),
        focus:read(document.activeElement===document.body?null:document.activeElement),
      });
      window.r112Inputs=[];
      for(const type of ['pointerdown','keydown','beforeinput','input'])document.addEventListener(type,e=>{
        if(e.isTrusted)window.r112Inputs.push({type,key:e.key??null,data:e.data??null,meta:e.metaKey??null,
          at:e.clientX?[e.clientX,e.clientY]:null,tag:e.target.tagName});
      },true);
    })()`);

    const publicInter=url=>{
      const u=new URL(url);
      return u.protocol==='https:'&&u.hostname==='fonts.gstatic.com'&&
        u.pathname.startsWith('/s/inter/')&&/\.(ttf|woff2)$/.test(u.pathname);
    };
    let inspected=b.events.length,denied=0;
    const errors=[];
    const pump=setInterval(()=>{
      while(inspected<b.events.length){
        const e=b.events[inspected++];
        if(e.method!=='Fetch.requestPaused')continue;
        const {request,requestId}=e.params;
        const allow=request.method==='GET'&&publicInter(request.url);
        if(!allow)denied++;
        void b.cdp(allow?'Fetch.continueRequest':'Fetch.failRequest',
          allow?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(e=>errors.push(e.message));
      }
    },10);
    const create=async(text,anchor)=>{
      await guard();
      await b.click(anchor);
      await b.key('t','KeyT');
      await b.click(anchor);
      await settle();
      await b.cdp('Input.insertText',{text});
      await b.key('Escape');await b.key('v','KeyV');await settle();
    };
    let font;
    try{
      await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
      await create(warmText,warmAnchor);
      const response=await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&e.params.response.status===200&&
        publicInter(e.params.response.url)&&e.params.response.url.endsWith('.ttf')&&
        b.events.some(done=>done.method==='Network.loadingFinished'&&done.params.requestId===e.params.requestId)),
      'completed public Inter TTF',20000);
      const body=await b.cdp('Network.getResponseBody',{requestId:response.params.requestId});
      assert(body.base64Encoded);
      const bytes=Buffer.from(body.body,'base64');
      font={url:response.params.response.url,bytes:bytes.length,sha256:createHash('sha256').update(bytes).digest('hex')};
      assert.equal(font.sha256,fontHash);
      await writeFile(join(out,'inter.ttf'),bytes);
      await settle();
      await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
      offline=true;await guard();
    }finally{
      clearInterval(pump);
      await b.cdp('Fetch.disable');
    }
    assert.deepEqual(errors,[]);

    const inspector=()=>b.js('window.r112Read()');
    const fields=async()=>{
      const panel=await inspector();
      const section=label=>panel.headings.find(e=>e.text===label)?.box[1];
      const inputs=(label,lo,hi)=>panel.controls.filter(e=>e.tag==='INPUT'&&
        e.box[1]>=section(label)+lo&&e.box[1]<section(label)+hi).sort((a,b)=>a.box[0]-b.box[0]);
      const w=panel.controls.find(e=>e.tag==='INPUT'&&e.parent==='W');
      const h=panel.controls.find(e=>e.tag==='INPUT'&&e.parent==='H');
      const [fontSize]=inputs('Typography',40,74).filter(e=>e.box[0]>1150);
      const [line,tracking]=inputs('Line height',10,32);
      const styles=panel.controls.filter(e=>e.box[1]>=section('Typography')&&e.box[1]<section('Typography')+80)
        .map(e=>e.label??e.text).filter(Boolean);
      return {w,h,fontSize,line,tracking,styles,focus:panel.focus};
    };
    const set=async(name,value)=>{
      await guard();
      const control=await until(async()=> (await fields())[name],name+' input');
      assert.equal(control.disabled,false,name+' is editable');
      await b.click(midpoint(control));
      assert.deepEqual((await fields()).focus?.box,control.box,name+' has real focus');
      await b.key('a','KeyA',4);
      await b.cdp('Input.insertText',{text:String(value)});
      await b.key('Enter');await settle();
      return (await fields())[name].value;
    };
    const pressMode=async label=>{
      await guard();
      const at=await until(()=>b.js(`(()=>{
        const e=Array.from(document.querySelectorAll('button')).find(e=>[e.getAttribute('aria-label'),e.title].includes(${JSON.stringify(label)}));
        if(!e)return null;
        const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];
      })()`),label);
      await b.click(at);await settle();
    };
    const key=async(name,virtual,modifiers=0)=>{
      for(const type of ['rawKeyDown','keyUp'])await b.cdp('Input.dispatchKeyEvent',{
        type,key:name,code:name,modifiers,windowsVirtualKeyCode:virtual,
      });
    };
    const clip=async(anchor,{width=220,height=100,margin=8}={})=>{
      const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip:{
        x:anchor[0]-margin,y:anchor[1]-margin,width,height,scale:1,
      }});
      return data;
    };
    const capture=async(name,anchor,opts)=>{
      const data=await clip(anchor,opts);
      await writeFile(join(out,name+'.png'),Buffer.from(data,'base64'));
      return data;
    };
    await run({b,font,environment:{dpr,offline,denied,viewport:cssViewport},warmText,warmAnchor,
      guard,create,fields,inspector,set,pressMode,key,clip,capture,settle});
  });
}
