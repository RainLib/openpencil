#!/usr/bin/env node
// Private headless Chrome for R10 timing when an embedded tab is backgrounded.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as wait} from 'node:timers/promises';

const url = new URL(process.argv[2]);
const penReference = process.argv[3] === '--pen-reference';
const localHtml = process.argv[3] === '--local-html';
if (penReference) assert.equal(url.href, 'https://app.pen.dev/');
else if (localHtml) {
  assert.equal(url.protocol, 'file:');
  assert.ok(url.pathname.endsWith('.html') && !url.host && !url.search && !url.hash);
}
else assert.equal(url.hostname, '127.0.0.1');
const binary = process.env.OPENPENCIL_CHROME_BIN ?? [
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/usr/bin/google-chrome',
  '/usr/bin/chromium',
].find(existsSync);
assert.ok(binary, 'Set OPENPENCIL_CHROME_BIN to a local Chrome');
const profile = await mkdtemp(join(tmpdir(), 'op-r10-menu-browser-'));
const processHandle = spawn(binary, [
  '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
  '--disable-background-timer-throttling', '--disable-renderer-backgrounding',
  '--disable-component-update', '--disable-sync', '--enable-unsafe-swiftshader',
  'about:blank',
], {stdio:'ignore'});
let ws;
try {
  let port;
  for (let i=0; !port && i<200; i++) {
    try {
      port = (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n')[0];
    } catch {
      await wait(50);
    }
  }
  assert.ok(port, 'Private Chrome did not open');
  const tabs = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const [tab] = tabs.filter(target => target.type === 'page');
  assert.equal(tabs.filter(target => target.type === 'page').length, 1, 'Private scratch page only');
  ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((resolve,reject) => {
    ws.addEventListener('open',resolve,{once:true});
    ws.addEventListener('error',reject,{once:true});
  });
  const pending = new Map(), choosers = [], requests = [], saveStatuses = [];
  const localSave = penReference || localHtml ? null : new URL('/api/file/save', url).href;
  let next = 0;
  ws.addEventListener('message', ({data}) => {
    const item = JSON.parse(data);
    if (item.method === 'Page.fileChooserOpened') choosers.push(item.params.backendNodeId);
    if (localHtml && item.method === 'Network.requestWillBeSent') requests.push(item.params.request.url);
    if (localSave && item.method === 'Network.responseReceived' && item.params.response.url === localSave)
      saveStatuses.push(item.params.response.status);
    if (!pending.has(item.id)) return;
    const {resolve,reject} = pending.get(item.id);
    pending.delete(item.id);
    if (item.error) reject(new Error(JSON.stringify(item.error)));
    else resolve(item.result);
  });
  const cdp = (method, params={}) => new Promise((resolve,reject) => {
    const id = ++next;
    pending.set(id,{resolve,reject});
    ws.send(JSON.stringify({id,method,params}));
  });
  const evalJs = async expression => {
    const result = await cdp('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});
    if (result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description);
    return result.result.value ?? null;
  };
  let viewport = {w:1298,h:1029,dpr:penReference && process.argv[4] === '1' ? 1 : 2};
  const resize = async ({w,h,dpr}) => {
    viewport = {w,h,dpr};
    return cdp('Emulation.setDeviceMetricsOverride',{width:w,height:h,deviceScaleFactor:dpr,mobile:false});
  };
  await cdp('Page.enable');
  await cdp('Emulation.setEmulatedMedia',{features:[
    {name:'prefers-color-scheme',value:'dark'},{name:'prefers-reduced-motion',value:'no-preference'},
  ]});
  await resize(viewport);
  if (localHtml) {
    await cdp('Network.enable');
    await cdp('Network.setBlockedURLs',{urls:['http://*','https://*','ws://*','wss://*']});
    await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  }
  await cdp('Page.navigate',{url:url.href});
  process.stdout.write('{"result":true}\n');
  let x=0,y=0,held=false;
  const keycode = {Enter:13,Escape:27,Tab:9,ArrowUp:38,ArrowDown:40,ArrowRight:39,ArrowLeft:37,Home:36,End:35};
  const modifierBits = {Alt:1,Control:2,Meta:4,Shift:8};
  const command = async ({cmd, value}) => {
    switch (cmd) {
      case 'eval': return evalJs(value);
      case 'requests':
        assert.ok(localHtml, 'Request trace is scoped to the local HTML artifact');
        return requests;
      case 'watch-local-save':
        assert.ok(localSave, 'Save tracing is scoped to the disposable local editor');
        saveStatuses.length = 0;
        return cdp('Network.enable');
      case 'local-save-status':
        assert.ok(localSave, 'Save tracing is scoped to the disposable local editor');
        return saveStatuses;
      case 'resize': return resize(value);
      case 'goto': return cdp('Page.navigate',{url:url.href});
      case 'move':
        [x,y] = value;
        return cdp('Input.dispatchMouseEvent',{type:'mouseMoved',x,y,buttons:held ? 1 : 0});
      case 'down':
      case 'up':
        held = cmd === 'down';
        return cdp('Input.dispatchMouseEvent',{type:held?'mousePressed':'mouseReleased',
          x,y,button:'left',buttons:held?1:0,clickCount:1,modifiers:value??0});
      case 'right':
        for (const type of ['mousePressed','mouseReleased']) {
          await cdp('Input.dispatchMouseEvent',{type,x,y,button:'right',
            buttons:type==='mousePressed'?2:0,clickCount:1});
        }
        return true;
      case 'media-motion': return cdp('Emulation.setEmulatedMedia',{features:[
        {name:'prefers-color-scheme',value:'dark'},
        {name:'prefers-reduced-motion',value:value?'reduce':'no-preference'},
      ]});
      case 'clipboard-read-permission': return cdp('Browser.setPermission',{
        permission:{name:'clipboard-read'},setting:'granted',origin:url.origin,
      });
      case 'offline':
        assert.ok(penReference, 'Only the isolated Pen measurement runs offline');
        await cdp('Network.enable');
        return cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
      case 'wheel':
        return cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY:value});
      case 'key': {
        const parts = value.split('+'), key = parts.pop();
        const modifiers = parts.reduce((mask,name)=>mask | modifierBits[name],0);
        const code = key === ' ' ? 'Space' : key.length === 1 ? 'Key'+key.toUpperCase() : key;
        for (const type of ['rawKeyDown','keyUp']) {
          await cdp('Input.dispatchKeyEvent',{type,key,code,modifiers,
            windowsVirtualKeyCode:keycode[key] ?? key.toUpperCase().charCodeAt(0)});
        }
        return true;
      }
      case 'type': return cdp('Input.insertText',{text:value});
      case 'shot': {
        const {w,h,dpr} = viewport;
        const {data} = await cdp('Page.captureScreenshot',{format:'png',
          clip:{x:0,y:0,width:w,height:h,scale:1/dpr}});
        await writeFile(value,Buffer.from(data,'base64'));
        return true;
      }
      case 'intercept': return cdp('Page.setInterceptFileChooserDialog',{enabled:true});
      case 'downloads': return cdp('Page.setDownloadBehavior',{behavior:'allow',downloadPath:value});
      case 'pick': {
        for (let i=0; !choosers.length && i<90; i++) await wait(50);
        assert.ok(choosers.length, 'Chrome did not open the actual file chooser');
        await cdp('DOM.setFileInputFiles',{backendNodeId:choosers.shift(),files:[value]});
        return true;
      }
      default: throw Error(`Unknown test input ${cmd}`);
    }
  };
  for await (const line of createInterface({input:process.stdin})) {
    try {
      process.stdout.write(JSON.stringify({result:await command(JSON.parse(line))})+'\n');
    } catch (error) {
      process.stdout.write(JSON.stringify({error:String(error)})+'\n');
    }
  }
} finally {
  ws?.close();
  processHandle.kill();
  await wait(200);
  await rm(profile,{recursive:true,force:true,maxRetries:4});
}
