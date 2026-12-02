import {createServer} from 'node:http';
import {once} from 'node:events';

export const routes = new Set(['/desk.html', '/edited.html', '/receipt.html', '/denied.html']);
const desk = `<!doctype html><meta charset="utf-8"><title>R275 desk</title>
<style>
body{margin:0;min-height:2000px;background:#ebeee2;color:#24344b;font:16px system-ui}
#layout{position:fixed;right:20px;top:80px;background:#223e45;color:white;padding:12px}
#layout::after{content:"Wide layout"}
@media(max-width:600px){#layout{top:215px;background:#78462c}#layout::after{content:"Compact layout"}}
h1,button,input{position:fixed;box-sizing:border-box}
h1{left:24px;top:5px;font-size:22px}
#count{left:24px;top:55px;width:106px;height:31px}
#label{left:24px;top:104px;width:144px;height:31px}
#send{left:24px;top:153px;width:120px;height:31px}
</style>
<h1>R275 Browser desk</h1><aside id="layout"></aside><form action="/receipt.html">
<button type="button" id="count">Count 0</button>
<input name="label" id="label" aria-label="Receipt label" autocomplete="off">
<input name="taps" id="taps" type="hidden" value="0">
<input name="scroll" id="scroll" type="hidden">
<button id="send">Open receipt</button></form>
<script>
const counter=document.getElementById('count'), clicks=document.getElementById('taps');
counter.onclick=()=>{clicks.value=Number(clicks.value)+1;counter.textContent='Count '+clicks.value};
document.forms[0].onsubmit=()=>{document.getElementById('scroll').value=Math.round(window.scrollY)};
addEventListener('message',event=>{
  if(event.source!==parent||event.data?.type!=='r275:inspect')return;
  event.source.postMessage({type:'r275:sample',id:event.data.id,scroll:window.scrollY,taps:Number(clicks.value),
    viewport:[innerWidth,innerHeight],labelTop:document.getElementById('layout').getBoundingClientRect().top},'*');
});
</script>`;

export async function browserSite() {
  const events = [];
  const server = createServer((req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    if (req.method !== 'GET' || !routes.has(url.pathname)) {
      res.writeHead(404).end();
      return;
    }
    events.push({
      path: url.pathname, query: url.search,
      cookie: Boolean(req.headers.cookie), referrer: Boolean(req.headers.referer),
    });
    const headers = {'Content-Type': 'text/html', 'Cache-Control': 'no-store'};
    if (url.pathname === '/denied.html') {
      headers['Content-Security-Policy'] = "frame-ancestors 'none'";
      headers['X-Frame-Options'] = 'DENY';
    }
    res.writeHead(200, headers).end(url.pathname === '/receipt.html'
      ? '<!doctype html><meta charset="utf-8"><title>R275 receipt</title>'
        + '<body style="background:#d3f0dd"><h1>R275 receipt</h1>Navigation succeeded.'
      : desk);
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return {
    origin: 'http://127.0.0.1:' + server.address().port,
    events,
    close: () => server.close(),
  };
}
