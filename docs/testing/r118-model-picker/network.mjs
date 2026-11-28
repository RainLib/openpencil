import assert from 'node:assert/strict';

// Request-stage default deny. The guest UI can fetch public static resources
// only during boot; after that even a same-origin request is denied.
export async function guardNetwork(browser, allow) {
  const delivered = [], blocked = [], errors = [];
  let frozen = false;
  let deliveredAtFreeze;
  await browser.cdp('Network.setBypassServiceWorker', {bypass:true});
  await browser.cdp('Network.setBlockedURLs', {urls:['ws://*/*','wss://*/*']});
  browser.listen('Fetch.requestPaused', ({requestId, request, resourceType})=>{
    const url = new URL(request.url);
    const receipt = [request.method,url.origin,url.pathname,resourceType];
    const admitted = !frozen && allow(url, request.method, resourceType);
    (admitted?delivered:blocked).push(receipt);
    void browser.cdp(admitted?'Fetch.continueRequest':'Fetch.failRequest',
      admitted?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(error=>errors.push(error.message));
  });
  await browser.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  return {
    async freeze() {
      frozen = true;
      deliveredAtFreeze = delivered.length;
      await browser.cdp('Network.emulateNetworkConditions', {offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
      assert.equal(await browser.js('navigator.onLine'),false);
    },
    result() {
      assert.deepEqual(errors,[]);
      if(frozen)assert.equal(delivered.length,deliveredAtFreeze,'no delivery after freeze');
      return {delivered,blocked};
    },
  };
}

export function publicPenBoot(url, method, type) {
  return method==='GET' && url.origin==='https://app.pen.dev' && (
    (url.pathname==='/' && type==='Document') || url.pathname.startsWith('/_next/static/') ||
    /^\/(?:favicon\.ico|logo[^/]*\.(?:svg|png)|canvaskit\/canvaskit\.(?:js|wasm))$/.test(url.pathname)
  );
}

export function localBoot(base) {
  return (url, method)=>url.origin===base && ((method==='GET' && (
    ['/','/favicon.ico','/api/mcp/server','/api/mcp/document','/api/mcp/selection','/api/mcp/version',
      '/api/mcp/events','/api/mcp/indicators','/api/collab/state'].includes(url.pathname) ||
    ['/pkg/','/canvaskit/','/assets/'].some(dir=>url.pathname.startsWith(dir))
  )) || (method==='POST' && ['/api/mcp/selection','/api/mcp/sync-reset'].includes(url.pathname)));
}
