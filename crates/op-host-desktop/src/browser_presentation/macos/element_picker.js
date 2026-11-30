// WKWebView calls this body with the generation and stylesheet arguments in
// the private capture world. Only the DOM (not this object) is shared.
globalThis.__openPencilPick?.cancel();

const lifetime = new AbortController();
const captureLeases = new Set();
const options = { capture: true, signal: lifetime.signal };
let finishPicking, finishSession;
const firstPick = new Promise((resolve) => { finishPicking = resolve; });
const ended = new Promise((resolve) => { finishSession = resolve; });
let publishSelectionChange;
const nextSelectionChange = () => new Promise((resolve) => { publishSelectionChange = resolve; });
let selectionChanged = nextSelectionChange();
let pointer = null;
let hover = null;
let frame = 0;

const host = document.createElement("div");
host.dataset.opElementInspector = "";
for (const [name, value] of Object.entries({
  all: "initial", position: "fixed", inset: "0", display: "block",
  contain: "strict", isolation: "isolate", overflow: "hidden",
  "pointer-events": "none", "z-index": "2147483647", direction: "ltr",
})) host.style.setProperty(name, value, "important");

const shadow = host.attachShadow({ mode: "closed" });
try {
  // Constructed sheets keep the inspector styled on strict style-src pages.
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(stylesheet);
  shadow.adoptedStyleSheets = [sheet];
} catch {
  const style = document.createElement("style");
  style.textContent = stylesheet;
  shadow.append(style);
}

const html = (tag, name, parent) => {
  const node = document.createElement(tag);
  node.className = name;
  parent.append(node);
  return node;
};
const svg = (tag, parent) => {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  parent.append(node);
  return node;
};
const text = (node, value) => {
  if (node.textContent !== value) node.textContent = value;
};
const attr = (node, name, value) => {
  value = String(value);
  if (node.getAttribute(name) !== value) node.setAttribute(name, value);
};

const surface = html("div", "surface", shadow);
surface.toggleAttribute("data-inline", typeof inlineMode !== "undefined" && inlineMode === "1");
surface.hidden = true;
const drawing = svg("svg", surface);
drawing.setAttribute("class", "drawing");
drawing.setAttribute("aria-hidden", "true");
const layers = ["margin", "border", "padding", "content"];
const bands = layers.map((layer) => {
  const path = svg("path", drawing);
  path.setAttribute("class", `band ${layer}`);
  return path;
});
const outline = svg("rect", drawing);
outline.setAttribute("class", "outline");
const sides = ["top", "right", "bottom", "left"];
const labels = layers.slice(0, 3).map((layer) => sides.map((side) => {
  const group = svg("g", drawing);
  group.setAttribute("class", `spacing ${layer}`);
  group.dataset.side = side;
  const line = svg("line", group);
  const background = svg("rect", group);
  background.setAttribute("rx", "4");
  return { group, line, background, number: svg("text", group) };
}));

const badge = html("div", "badge", surface);
badge.setAttribute("aria-hidden", "true");
const tag = html("span", "tag", badge);
const dimensions = html("span", "dimensions", badge);
const panel = html("section", "panel", surface);
panel.setAttribute("aria-label", "Element inspector");
const header = html("div", "header", panel);
const mode = html("span", "mode", header);
const trail = html("nav", "trail", header);
trail.setAttribute("aria-label", "Element ancestry");
const facts = html("div", "facts", panel);
function fact(parent, name, kind) {
  const item = html("div", `fact ${kind}`, parent);
  text(html("span", "key", item), name);
  return html("span", "value", item);
}
const size = fact(facts, "Size", "content");
const position = fact(facts, "Position", "position");
const layout = fact(facts, "Layout", "layout");
const edges = html("div", "edges", panel);
const edgeValues = layers.slice(0, 3).map((layer) => {
  const row = html("div", `edge ${layer}`, edges);
  text(html("span", "key", row), `${layer} · px`);
  const values = html("div", "edge-values", row);
  return sides.map((side) => {
    const cell = html("span", "edge-value", values);
    const initial = html("span", "side", cell);
    initial.setAttribute("aria-hidden", "true");
    text(initial, side[0].toUpperCase());
    return { cell, value: html("span", "number", cell) };
  });
});
const missing = html("div", "missing", panel);
text(missing, "Element is no longer rendered. Press Esc to clear.");
missing.hidden = true;

function mount() {
  if (host.isConnected) return;
  // Keep page content and all of body's structural selectors untouched.
  if (document.body?.parentElement === document.documentElement) document.body.before(host);
  else document.documentElement.append(host);
  // The top layer keeps the fixed containing block at the viewport even when
  // the site transforms <html>, and outranks the site's z-index stacks.
  if (typeof host.showPopover === "function") {
    host.setAttribute("popover", "manual");
    try { host.showPopover(); } catch { host.removeAttribute("popover"); }
  }
}

const pick = (globalThis.__openPencilPick = {
  generation, element: null, ended, contextRevision: 0, contextAttached: false,
  context() {
    const context = this.contextAttached && this.element?.isConnected
      ? describeContext(this.element) : null;
    return { revision: this.contextRevision, ended: lifetime.signal.aborted, element: context };
  },
  async waitForContext(revision) {
    // The host supplies the last revision it consumed. Never poll a guest
    // or publish a hover to the composer. Cancellation releases this wait.
    if (this.contextRevision === revision && !lifetime.signal.aborted) {
      await selectionChanged;
    }
    return this.context();
  },
  cancel() {
    lifetime.abort();
    cancelAnimationFrame(frame);
    host.remove();
    captureLeases.clear();
    this.element = null;
    this.contextAttached = false;
    publishContext();
    if (globalThis.__openPencilPick === this) delete globalThis.__openPencilPick;
    finishPicking("cancelled");
    finishSession();
  },
  hideForCapture(lease) {
    if (lifetime.signal.aborted || !this.element?.isConnected || this.element.ownerDocument !== document) return null;
    captureLeases.add(lease);
    // Removing the one host excludes it from <html> subtree extraction and
    // from WebKit PDF pixels. The live Element reference is unchanged.
    host.remove();
    cancelAnimationFrame(frame);
    frame = 0;
    return "hidden";
  },
  restoreAfterCapture(lease) {
    if (captureLeases.delete(lease) && !captureLeases.size) {
      mount();
      queue();
    }
  },
});

function publishContext() {
  pick.contextRevision++;
  const resolve = publishSelectionChange;
  selectionChanged = nextSelectionChange();
  resolve();
}

function isRendered(element) {
  return element.isConnected && element.ownerDocument === document && element.getClientRects().length > 0;
}

function describeContext(element) {
  // One exact selector per tree, outer document first. Never serialize
  // the entire subtree, form values or text from the inspected page.
  const selectors = [];
  let target = element;
  let steps = 0;
  while (target && selectors.length < 4) {
    const root = target.getRootNode();
    const path = [];
    for (let node = target; node; node = node.parentElement) {
      if (++steps > 32) return null;
      if (node.id && node.id.length <= 64) {
        const id = `#${CSS.escape(node.id)}`;
        if (root.querySelectorAll(id).length === 1) {
          path.push(id);
          break;
        }
      }
      const tag = CSS.escape(node.localName);
      if (!tag || tag.length > 64) return null;
      let index = 1;
      for (let sibling = node.previousElementSibling; sibling; sibling = sibling.previousElementSibling) {
        if (++index > 4096) return null;
      }
      path.push(`${tag}:nth-child(${index})`);
    }
    const selector = path.reverse().join(" > ");
    // Validate the selector in its own tree, including ambiguous IDs and
    // namespaces. Don't return a label that could refer to a different node.
    if (!selector || selector.length > 800 || root.querySelector(selector) !== target) return null;
    selectors.unshift(selector);
    if (root === document) break;
    target = root.host;
    if (!target || selectors.length === 4) return null;
  }
  const tag = element.localName;
  if (!/^[a-zA-Z][\w:-]{0,63}$/.test(tag)) return null;
  const name = element.getAttribute("data-component")?.trim();
  const component = /^[a-zA-Z][\w.-]{0,63}$/.test(name || "") ? name : null;
  return { selectors, tag, label: component ? `${component} · ${tag}` : tag };
}

function describe(element, brief = false) {
  const id = element.id ? `#${element.id}` : "";
  const count = brief ? (id ? 0 : 1) : 3;
  const classes = Array.from(element.classList).slice(0, count).map((name) => `.${name}`).join("");
  return `${element.localName}${id}${classes}`;
}

let trailEnd = null;
let crumbs = [];
let lastActiveCrumb = null;
let lastTrailWidth = 0;
function drawTrail(element) {
  const chain = [];
  for (let node = trailEnd; node; node = node.parentElement || node.getRootNode().host) {
    chain.push(node);
  }
  // Keep the descendant available so a pick can move back down the trail.
  const next = chain.includes(element) ? chain.reverse() : [element];
  const changed = next.length !== crumbs.length || next.some((node, index) => node !== crumbs[index].node);
  if (changed) {
    trail.replaceChildren();
    crumbs = next.map((node, index) => {
      if (index) {
        const divider = html("span", "divider", trail);
        divider.setAttribute("aria-hidden", "true");
        text(divider, "›");
      }
      const button = html("button", "crumb", trail);
      button.type = "button";
      button.addEventListener("click", (event) => {
        if (!event.isTrusted || !node.isConnected) return;
        event.stopPropagation();
        select(node);
      });
      return { button, node };
    });
  }
  let active = null;
  for (const { button, node } of crumbs) {
    text(button, describe(node, true));
    attr(button, "title", describe(node));
    attr(button, "aria-current", node === element);
    if (node === element) active = button;
  }
  const width = trail.clientWidth;
  if (active && (changed || active !== lastActiveCrumb || width !== lastTrailWidth)) {
    // Scroll only the ancestry rail, never the inspected page.
    const viewport = trail.getBoundingClientRect();
    const item = active.getBoundingClientRect();
    if (item.right > viewport.right) trail.scrollLeft += Math.ceil(item.right - viewport.right);
    else if (item.left < viewport.left) trail.scrollLeft -= Math.ceil(viewport.left - item.left);
    lastActiveCrumb = active;
    lastTrailWidth = width;
  }
}

const compact = (value) => String(Math.round(value * 100) / 100);
const pixels = (value) => value.endsWith("px") ? Number.parseFloat(value) || 0 : 0;
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));
const rectangle = (left, top, right, bottom) => ({ left, top, right, bottom });
function inset(box, [top, right, bottom, left]) {
  let l = box.left + left, r = box.right - right;
  let t = box.top + top, b = box.bottom - bottom;
  if (r < l) l = r = clamp((l + r) / 2, box.left, box.right);
  if (b < t) t = b = clamp((t + b) / 2, box.top, box.bottom);
  return rectangle(l, t, r, b);
}
const pathOf = (r) => `M${r.left} ${r.top}H${r.right}V${r.bottom}H${r.left}Z`;
const overlaps = (a, b) => a.left < b.right + 3 && a.right + 3 > b.left &&
  a.top < b.bottom + 3 && a.bottom + 3 > b.top;

function drawSpacing(boxes, values, width, height, badgeBox) {
  const used = [badgeBox];
  for (let layer = 0; layer < labels.length; layer++) {
    const outer = boxes[layer], inner = boxes[layer + 1];
    const along = [0.24, 0.5, 0.76][layer];
    for (let side = 0; side < sides.length; side++) {
      const label = labels[layer][side];
      const value = values[layer][side];
      label.group.style.display = "none";
      if (value <= 0) continue;
      const horizontal = side % 2 === 0;
      const primary = horizontal ? [inner.left, inner.right] : [inner.top, inner.bottom];
      const thickness = [
        [outer.top, inner.top], [inner.right, outer.right],
        [inner.bottom, outer.bottom], [outer.left, inner.left],
      ][side];
      const start = Math.max(0, primary[0]);
      const end = Math.min(horizontal ? width : height, primary[1]);
      const near = Math.max(0, thickness[0]);
      const far = Math.min(horizontal ? height : width, thickness[1]);
      if (start > end || near >= far) continue;
      const cross = start + (end - start) * along;
      const depth = (near + far) / 2;
      const [anchorX, anchorY] = horizontal ? [cross, depth] : [depth, cross];
      const valueText = `${compact(value)}px`;
      const halfW = valueText.length * 3.3 + 5;
      const halfH = 8;
      if (width < halfW * 2 + 8 || height < halfH * 2 + 8) continue;
      for (const offset of [0, -22, 22, -44, 44, -66, 66]) {
        const x = clamp(anchorX + (horizontal ? offset : 0), halfW + 4, width - halfW - 4);
        const y = clamp(anchorY + (horizontal ? 0 : offset), halfH + 4, height - halfH - 4);
        const place = rectangle(x - halfW, y - halfH, x + halfW, y + halfH);
        if (used.some((other) => overlaps(place, other))) continue;
        used.push(place);
        attr(label.line, "x1", anchorX);
        attr(label.line, "y1", anchorY);
        attr(label.line, "x2", x);
        attr(label.line, "y2", y);
        attr(label.background, "x", place.left);
        attr(label.background, "y", place.top);
        attr(label.background, "width", halfW * 2);
        attr(label.background, "height", halfH * 2);
        attr(label.number, "x", x);
        attr(label.number, "y", y);
        text(label.number, valueText);
        label.group.style.display = "";
        break;
      }
    }
  }
}

let lastGeometry = "";
function drawBox(rect, values) {
  const [margin, border, padding] = values.map((row) => row.map((v) => Math.max(0, v)));
  const width = host.clientWidth, height = host.clientHeight;
  const outer = inset(rect, margin.map((v) => -v));
  const paddingBox = inset(rect, border);
  const contentBox = inset(paddingBox, padding);
  const visible = rect.width > 0 && rect.height > 0 &&
    outer.right > 0 && outer.bottom > 0 && outer.left < width && outer.top < height;
  badge.hidden = !visible;
  drawing.style.display = visible ? "" : "none";
  if (!visible) return;

  const dockTop = surface.hasAttribute("data-inline") && !pick.element
    ? height : panel.getBoundingClientRect().top;
  const badgeW = badge.offsetWidth, badgeH = badge.offsetHeight;
  const usableHeight = Math.min(height, dockTop - 4);
  const preferredY = outer.top - badgeH - 6;
  const y = clamp(preferredY >= 6 ? preferredY : outer.bottom + 6, 6, usableHeight - badgeH - 4);
  const x = clamp(rect.left, 6, width - badgeW - 6);
  const key = [width, usableHeight, x, y, badgeW, badgeH, rect.left, rect.top,
    rect.width, rect.height, ...values.flat()].join("/");
  if (key === lastGeometry) return;
  lastGeometry = key;
  badge.style.transform = `translate(${x}px, ${y}px)`;
  const boxes = [outer, rect, paddingBox, contentBox];
  for (let i = 0; i < bands.length; i++) {
    attr(bands[i], "d", pathOf(boxes[i]) + (boxes[i + 1] ? pathOf(boxes[i + 1]) : ""));
  }
  attr(outline, "x", rect.left);
  attr(outline, "y", rect.top);
  attr(outline, "width", rect.width);
  attr(outline, "height", rect.height);
  drawSpacing(boxes, values, width, usableHeight, rectangle(x, y, x + badgeW, y + badgeH));
}

function render(element) {
  surface.hidden = !element;
  if (!element) return;
  const selected = pick.element !== null;
  surface.toggleAttribute("data-selected", selected);
  text(mode, selected ? "Selected" : "Hover");
  drawTrail(element);
  const rect = element.getBoundingClientRect();
  const rendered = isRendered(element);
  if (selected && pick.contextAttached !== rendered) {
    pick.contextAttached = rendered;
    publishContext();
  }
  missing.hidden = rendered;
  facts.hidden = edges.hidden = !rendered;
  if (!rendered) {
    badge.hidden = true;
    drawing.style.display = "none";
    return;
  }

  const computed = getComputedStyle(element);
  const name = describe(element);
  text(tag, name);
  text(dimensions, `${compact(rect.width)} × ${compact(rect.height)}`);
  text(size, `${computed.width} × ${computed.height}`);
  text(position, computed.position);
  const flex = computed.display.includes("flex");
  const grid = computed.display.includes("grid");
  text(layout, flex ? `${computed.display} · ${computed.flexDirection}` : computed.display);
  attr(size, "title", `Width ${computed.width}, height ${computed.height} (${computed.boxSizing})`);
  attr(position, "title", `${computed.position}; ${sides.map((side) => `${side} ${computed[side]}`).join(", ")}`);
  attr(layout, "title", flex || grid ? `${layout.textContent}, gap ${computed.gap}` : computed.display);

  const values = layers.slice(0, 3).map((layer, index) => sides.map((side, i) => {
    const value = computed.getPropertyValue(`${layer}-${side}${layer === "border" ? "-width" : ""}`);
    const { cell, value: label } = edgeValues[index][i];
    attr(cell, "title", `${layer} ${side}: ${value}`);
    text(label, value.endsWith("px") ? compact(pixels(value)) : value || "–");
    return pixels(value);
  }));
  drawBox(rect, values);
}

function hit(x, y) {
  let element = document.elementFromPoint(x, y);
  if (element === host) return host;
  for (let root = element?.shadowRoot; root; root = element.shadowRoot) {
    const child = root.elementFromPoint?.(x, y);
    if (!child || child === element || child.getRootNode() !== root) break;
    element = child;
  }
  // Capture the SVG viewport. A picked path or <use> on its own loses the
  // original SVG's coordinate system, inherited paint, and local defs.
  while (element instanceof SVGElement && element.ownerSVGElement) {
    element = element.ownerSVGElement;
  }
  return element;
}

function queue() {
  if (frame || lifetime.signal.aborted || captureLeases.size) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    if (!host.isConnected) mount();
    if (!pick.element && pointer) {
      const target = hit(...pointer);
      if (target !== host) trailEnd = hover = target;
    }
    render(pick.element || hover);
    // Read a single box per frame to keep up with nested scroll, motion and
    // changes to a live selection, even when the pointer is stationary.
    if (pick.element || pointer) queue();
  });
}

function select(element) {
  const first = !pick.element;
  const attached = isRendered(element);
  const changed = pick.element !== element || pick.contextAttached !== attached;
  pick.element = element;
  pick.contextAttached = attached;
  if (changed) publishContext();
  queue();
  if (first) finishPicking("picked");
}

window.addEventListener("pointermove", (event) => {
  if (!event.isTrusted || pick.element) return;
  pointer = [event.clientX, event.clientY];
  queue();
}, options);
window.addEventListener("pointerout", (event) => {
  if (!event.isTrusted || event.relatedTarget || pick.element) return;
  pointer = hover = trailEnd = null;
  queue();
}, options);
window.addEventListener("click", (event) => {
  if (!event.isTrusted || pick.element || event.composedPath().includes(host)) return;
  const element = hit(event.clientX, event.clientY);
  if (!element || element === host) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  trailEnd = element;
  select(element);
}, options);
window.addEventListener("keydown", (event) => {
  if (!event.isTrusted || event.key !== "Escape" || event.altKey || event.ctrlKey ||
      event.metaKey || event.shiftKey) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  pick.cancel();
}, options);
window.addEventListener("pagehide", (event) => { if (event.isTrusted) pick.cancel(); }, options);

mount();
return await firstPick;
