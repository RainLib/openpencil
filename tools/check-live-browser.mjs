// Standalone Chrome replay against a disposable WEB-01 editor document.
// Chrome's automation transport observes the test site. The product iframe
// deliberately has no access to this transport or to the editor's origin.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const [appArg, file, output] = process.argv.slice(2);
const chromePath = process.env.CHROME_BIN;
if (!appArg || !file || !output || !chromePath) {
  throw new Error("Set CHROME_BIN and pass <test editor URL> <disposable live-browser-slot.op> <evidence directory>.");
}
const app = new URL(appArg);
assert.equal(app.protocol, "http:");
assert.equal(app.hostname, "127.0.0.1");
const site = "http://127.0.0.1:8741";
assert.notEqual(app.origin, site);
const original = JSON.parse(await readFile(file, "utf-8"));
assert.equal(original.id, "web01-live-browser-slot");
assert.equal(original.children[0].id, "browser-slot");
assert.ok(!original.children[0].children?.length, "Start with a fresh copy of the fixture");
const bound = await fetch(new URL("/api/mcp/document", app)).then((r) => r.json());
assert.equal(bound.document.id, original.id, "The editor must be bound to the test document");
assert.deepEqual(bound.document.children[0], original.children[0]);
await mkdir(output, { recursive: true });

const profile = await mkdtemp(join(tmpdir(), "openpencil-browser-test-"));
const chrome = spawn(chromePath, [
  "--headless=new", "--remote-debugging-pipe", `--user-data-dir=${profile}`,
  "--no-first-run", "--no-default-browser-check", "--disable-background-networking",
  "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "about:blank",
], { stdio: ["ignore", "ignore", "pipe", "pipe", "pipe"] });
const closed = new Promise((resolve) => chrome.once("close", resolve));
let stderr = "";
chrome.stderr.setEncoding("utf8").on("data", (data) => { stderr += data; });
const pending = new Map();
const events = [];
let sequence = 0;
let buffer = "";
let session;

function send(method, params = {}, sessionId = session) {
  const id = ++sequence;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`Chrome did not answer ${method}`));
    }, 8000);
    pending.set(id, (message) => {
      clearTimeout(timer);
      if (message.error) reject(new Error(`${method}: ${message.error.message}`));
      else resolve(message.result);
    });
    chrome.stdio[3].write(JSON.stringify({ id, method, params, sessionId }) + "\0");
  });
}

async function listen(sessionId) {
  await Promise.all(["Page", "Network", "Log"].map((name) => send(`${name}.enable`, {}, sessionId)));
}
chrome.on("error", (error) => { stderr += String(error); });
chrome.stdio[3].on("error", (error) => { stderr += String(error); });
chrome.stdio[4].setEncoding("utf8").on("data", (data) => {
  buffer += data;
  let end;
  while ((end = buffer.indexOf("\0")) >= 0) {
    const message = JSON.parse(buffer.slice(0, end));
    buffer = buffer.slice(end + 1);
    if (message.id) {
      pending.get(message.id)?.(message);
      pending.delete(message.id);
    } else {
      events.push(message);
      if (message.method === "Target.attachedToTarget" && message.params.targetInfo.type === "iframe") {
        listen(message.params.sessionId).catch((error) => { stderr += String(error); });
      }
    }
  }
});

async function evaluate(expression) {
  const result = await send("Runtime.evaluate", { expression, returnByValue: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.text);
  return result.result.value;
}
async function until(label, attempt, timeout = 12000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const result = await attempt();
    if (result) return result;
    await delay(100);
  }
  throw new Error(`Timed out waiting for ${label}`);
}

const frameSelector = 'document.querySelector("[data-op-live-browser] iframe")';
const controlSelector = 'document.querySelector("[aria-label=\\"Browser layer controls\\"]")';
const onEditor = async () => assert.equal(await evaluate("location.href"), app.href);
async function mouse(type, x, y, button = "none", extra = {}) {
  await send("Input.dispatchMouseEvent", { type, x, y, button, ...extra });
}
async function press(x, y) {
  await mouse("mouseMoved", x, y);
  await mouse("mousePressed", x, y, "left", { clickCount: 1, buttons: 1 });
  await mouse("mouseReleased", x, y, "left", { clickCount: 1 });
}
async function canvasOrFrame(x, y) {
  await onEditor();
  await press(x, y);
}
async function control(label) {
  const coords = await until(label, () => evaluate(`(() => {
    const b = Array.from(${controlSelector}?.querySelectorAll("button") ?? [])
      .find((el) => el.textContent === ${JSON.stringify(label)});
    const r = b?.getBoundingClientRect();
    return r?.width ? [r.x + r.width / 2, r.y + r.height / 2] : null;
  })()`));
  await canvasOrFrame(...coords);
}
function editorRegion(id) {
  return `document.querySelector('[data-op-a11y-id="${id}"]')`;
}
async function editorControl(id) {
  const point = await until("editor control " + id, () => evaluate(`(() => {
    const b = ${editorRegion(id)}?.dataset.opBounds?.split(",").map(Number);
    return b?.length === 4 ? [(b[0]+b[2])/2,(b[1]+b[3])/2] : null;
  })()`));
  await canvasOrFrame(...point);
}
async function dismissEditorMenu() {
  for (const type of ["rawKeyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  }
}
async function source(url, replace = false) {
  await control(replace ? "Edit source" : "Add Browser…");
  await until("address input", () => evaluate('document.activeElement?.type === "url"'));
  if (replace) {
    await evaluate("document.activeElement.select()");
  }
  await send("Input.insertText", { text: url });
  assert.equal(await evaluate("document.activeElement.value"), url);
  await control("Save source");
}
async function shot(name) {
  const { data } = await send("Page.captureScreenshot", { format: "png" });
  await writeFile(join(output, `${name}.png`), Buffer.from(data, "base64"));
}
function response(path) {
  return events.findLast((event) => event.method === "Network.responseReceived"
    && event.params.response.url === site + path);
}
function geometry() {
  return evaluate(`(() => {
    const f=${frameSelector};
    if (!f) return null;
    const r=f.getBoundingClientRect();
    return {x:r.x,y:r.y,w:r.width,h:r.height,doc:f.clientWidth,
      same:f===globalThis.__testFrame,opaque:f.contentDocument===null,
      sandbox:f.sandbox.value,isolated:f.credentialless,visible:!f.parentElement.hidden};
  })()`);
}
function assertInert() {
  return evaluate(`(${frameSelector}) === null`).then(assert.ok);
}

const report = {};
try {
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
  await listen(session);
  await send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: false, flatten: true });
  await send("Emulation.setDeviceMetricsOverride", {
    width: 1298, height: 1029, deviceScaleFactor: 2, mobile: false,
  });
  const startUrl = site + "/index.html";
  await send("Network.setCookie", {
    url: startUrl, name: "r9_test_cookie", value: "fixture-only", path: "/index.html", httpOnly: true,
  });
  const jar = await send("Network.getCookies", { urls: [startUrl] });
  assert.ok(jar.cookies.some((cookie) => cookie.name === "r9_test_cookie"));
  await send("Page.navigate", { url: app.href });
  const ready = () => evaluate('!!document.querySelector("[data-op-live-browser]") && document.querySelector("#op")?.width===2596');
  await until("CanvasKit editor", ready, 30000);
  await delay(1500); // The first document pull races initial renderer/font setup.
  report.browser = await evaluate("navigator.userAgent");
  await assertInert();
  await canvasOrFrame(800, 400);
  await source(startUrl);
  await assertInert();
  await control("Browse");
  await until("stylesheet", () => response("/style.css"));
  const requestId = response("/index.html").params.requestId;
  const headers = await until("iframe request headers", () => events.find((row) =>
    row.method === "Network.requestWillBeSentExtraInfo" && row.params.requestId === requestId)?.params.headers);
  assert.ok(!Object.keys(headers).some((name) => ["cookie", "referer"].includes(name.toLowerCase())));
  report.isolation = { seededNormalCookie: true, iframeCookieHeader: false, iframeRefererHeader: false };
  await delay(200);
  await evaluate(`globalThis.__testFrame = ${frameSelector}; true`);
  const initial = await geometry();
  assert.deepEqual([initial.x, initial.y, initial.w, initial.h, initial.doc], [466, 162, 540, 540, 540]);
  assert.ok(initial.same && initial.visible && initial.opaque && initial.isolated);
  assert.equal(initial.sandbox, "allow-scripts allow-forms");
  report.initial = initial;

  await canvasOrFrame(initial.x + 128, initial.y + 220); // Count click
  await canvasOrFrame(initial.x + 191, initial.y + 355); // Test label
  await send("Input.insertText", { text: "WEB01-42" });
  await shot("filled");
  await mouse("mousePressed", 780, 796, "middle", { clickCount: 1, buttons: 4 });
  await mouse("mouseMoved", 817, 822, "middle", { buttons: 4 });
  await mouse("mouseReleased", 817, 822, "middle", { clickCount: 1 });
  const pan = await until("panned frame", async () => {
    const frame = await geometry();
    return frame?.x === initial.x + 37 ? frame : null;
  });
  assert.ok(pan.same);
  assert.equal(pan.y, initial.y + 26);
  // This assertion is about scale, not the default wheel route.
  await mouse("mouseWheel", 817, 822, "none", { deltaY: 42, deltaX: 0, modifiers: 2 });
  const zoom = await until("scaled frame", async () => {
    const frame = await geometry();
    return frame?.w < initial.w ? frame : null;
  });
  assert.ok(zoom.same && zoom.visible);
  assert.equal(zoom.doc, initial.doc);
  report.camera = { pan, zoom };
  await delay(250); // Let Chrome publish the moved iframe's hit-test transform.
  const inside = async (x, y) => {
    // Resume can fit the same iframe without reloading it. Route each
    // trusted click through its current on-screen transform.
    const current = await geometry();
    assert.ok(current?.visible && current.same);
    return canvasOrFrame(current.x + x * current.w / 540, current.y + y * current.h / 540);
  };
  await inside(129, 438); // Open receipt
  await until("receipt carrying both real inputs", () => response("/receipt.html?label=WEB01-42&taps=1"));
  await delay(150);
  await shot("receipt");
  await control("Exit to design");
  assert.ok(await evaluate(`(() => {
    const f=${frameSelector}; return f===globalThis.__testFrame && f.parentElement.hidden
      && f.parentElement.inert && f.tabIndex === -1 && document.activeElement?.id === "op";
  })()`));
  report.modalHandoff = [];
  for (const [name, trigger, panel] of [["run-settings", 43000, 43001], ["primitives", 71000, 71001]]) {
    await editorControl(trigger);
    await until(name + " owns the foreground", () => evaluate(`!!${editorRegion(panel)}
      && document.querySelector('[data-op-live-browser]').hidden
      && ${frameSelector} === globalThis.__testFrame`));
    await shot(name + "-over-retained-browser");
    await dismissEditorMenu();
    await until(name + " returns to design", () => evaluate(`!${editorRegion(panel)}
      && !document.querySelector('[data-op-live-browser]').hidden`));
    report.modalHandoff.push({ name, overlayHidden: true, frameRetained: (await geometry()).same });
  }
  await control("Resume browsing");
  assert.ok((await geometry()).same);
  await delay(250);
  await shot("resumed");
  const firstIndex = response("/index.html");
  await inside(150, 222); // Site's Back link
  await until("site Back navigation", () => response("/index.html") !== firstIndex);
  await onEditor();
  assert.ok((await geometry()).same);
  await control("Exit to design");
  await control("End session");
  await assertInert();

  await editorControl(43540); // File
  await editorControl(43564); // Save
  const saved = await until("File > Save on disk", async () => {
    const bytes = await readFile(file, "utf-8");
    return bytes.includes("openpencil:live-browser:v1") ? bytes : null;
  });
  const shape = JSON.parse(saved).children[0];
  assert.deepEqual([shape.x, shape.y, shape.width, shape.height], [80, 110, 540, 540]);
  assert.equal(shape.children[0].explain, site + "/index.html");
  assert.ok(!/WEB01-42|receipt\.html|taps=|Cookie|history/.test(saved));
  await writeFile(join(output, "saved.op"), saved);
  await send("Page.reload", { ignoreCache: true });
  await until("reopened CanvasKit editor", ready, 30000);
  await delay(1200);
  await assertInert();
  await canvasOrFrame(800, 400);
  await control("Browse");
  await until("fresh iframe", async () => (await geometry())?.visible);
  await control("Exit to design");
  await source(site + "/blocked.html", true);
  await control("Browse");
  const refused = await until("browser enforcement of no embedding", () => events.find((row) => {
    if (row.method === "Log.entryAdded") {
      const text = row.params.entry.text;
      return text.includes("frame-ancestors")
        || (text.includes(site) && text.includes("X-Frame-Options"));
    }
    return row.method === "Page.frameNavigated"
      && row.params.frame.unreachableUrl === site + "/blocked.html";
  }));
  assert.ok(await evaluate(`(${controlSelector}).textContent.includes("If blank or blocked")`));
  await shot("blocked");
  await control("Exit to design");
  await control("End session");
  await assertInert();
  report.blocked = refused;
  report.result = "passed";
} catch (error) {
  report.error = String(error);
  if (session) {
    report.controls = await evaluate(`(${controlSelector})?.textContent`).catch(() => null);
    await shot("failure").catch(() => {});
  }
  throw error;
} finally {
  const traffic = events.filter((row) => row.method === "Network.responseReceived"
    && row.params.response.url.startsWith(site + "/"))
    .map(({ params }) => ({ path: new URL(params.response.url).pathname,
      query: new URL(params.response.url).search, status: params.response.status }));
  await writeFile(join(output, "replay.json"), JSON.stringify({ ...report, traffic }, null, 2) + "\n");
  await writeFile(join(output, "chrome.log"), stderr);
  chrome.kill();
  await closed;
  await rm(profile, { recursive: true, force: true });
}
console.log("Passed independent Chrome replay:", output);
