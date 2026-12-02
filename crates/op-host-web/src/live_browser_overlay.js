// CanvasKit paints the document. This overlay owns one transient, opaque
// browsing context and can resize it across canvas, sidebar and presentation.
const DENIED = [
  "camera", "microphone", "geolocation", "clipboard-read", "clipboard-write",
  "fullscreen", "payment", "publickey-credentials-get", "publickey-credentials-create",
].map((permission) => `${permission} 'none'`).join("; ");

const px = (value) => `${value}px`;

function position(element, left, top, width, height) {
  Object.assign(element.style, {
    left: px(left), top: px(top), width: px(width), height: px(height),
  });
}

export function browserAddress(value, editorOrigin, daemonOrigin, transient = false) {
  if (typeof value !== "string") return null;
  const input = value.trim();
  if (input.length > 2048 || /[\u0000-\u001f\u007f]/u.test(input)) return null;
  try {
    const url = new URL(input);
    return ["http:", "https:"].includes(url.protocol)
      && !url.username && !url.password && (transient || (!url.search && !url.hash))
      && url.href.length <= 2048
      && url.origin !== editorOrigin && url.origin !== daemonOrigin
      ? url.href
      : null;
  } catch {
    return null;
  }
}

// The iframe is opaque. Only addresses explicitly submitted through this
// toolbar belong to its history, never redirects or in-page navigations.
export class BrowserAddressHistory {
  constructor(initial) {
    this.entries = initial ? [initial] : [];
    this.index = this.entries.length - 1;
  }

  get current() { return this.entries[this.index] ?? ""; }
  get canBack() { return this.index > 0; }
  get canForward() { return this.index + 1 < this.entries.length; }

  visit(next) {
    if (next !== this.current) {
      this.entries.splice(++this.index, Infinity, next);
    }
    return this.current;
  }

  step(direction) {
    if (direction === -1 && this.canBack) this.index--;
    else if (direction === 1 && this.canForward) this.index++;
    else return null;
    return this.current;
  }
}

// Responsive uses the layer dimensions at 100%. Fixed devices retain their
// CSS viewport and are fitted/letterboxed; zoom changes display scale, not UA,
// permissions or the frame's live document.
export function browserViewport(width, height, zoom = 1, device = null) {
  if (!device) return {width: width / zoom, height: height / zoom, scale: zoom, left: 0, top: 0};
  const [w, h] = device;
  const scale = Math.min(width / w, height / h) * zoom;
  return {
    width: w, height: h, scale,
    left: Math.max(0, (width - w * scale) / 2),
    top: Math.max(0, (height - h * scale) / 2),
  };
}

class LiveBrowserOverlay {
  constructor(canvas, edit, daemonOrigin) {
    this.canvas = canvas;
    this.doc = canvas.ownerDocument;
    this.edit = edit;
    this.daemonOrigin = daemonOrigin;
    this.view = null;
    this.retained = null;
    this.frame = null;
    this.addresses = null;
    this.session = null;
    this.sidebarBound = false;
    this.covered = false;
    this.cancelFragmentRestore = null;
    this.mode = "design";
    this.inlineDevice = undefined;
    this.inlineZoom = undefined;
    // The same root and iframe serve both modes. Closing and reopening the
    // dialog does not reparent the iframe or replace its browsing context.
    this.root = this.doc.createElement("dialog");
    this.root.dataset.opLiveBrowser = "";
    this.root.setAttribute("open", "");
    this.root.setAttribute("role", "presentation");
    this.root.hidden = true;
    this.root.style.cssText = [
      "position:fixed", "inset:0", "display:none", "pointer-events:none", "z-index:20",
      "width:100%", "height:100%", "max-width:none", "max-height:none",
      "border:0", "padding:0", "margin:0", "background:transparent", "overflow:hidden",
    ].join(";");
    this.clip = this.doc.createElement("div");
    this.clip.style.cssText = "position:fixed;overflow:hidden;pointer-events:none";
    this.clip.hidden = true;
    this.clip.inert = true;

    this.toolbar = this.doc.createElement("div");
    this.toolbar.setAttribute("role", "group");
    this.toolbar.setAttribute("aria-label", "Browser layer controls");
    this.toolbar.style.cssText = [
      "position:fixed", "pointer-events:auto", "box-sizing:border-box", "padding:4px",
      "background:#202831", "color:#f1f5f9", "border:1px solid #53616f",
      "border-radius:7px", "display:flex", "align-items:center", "flex-wrap:wrap",
      "gap:4px", "width:max-content", "font:12px/1.25 system-ui,sans-serif",
      "box-shadow:0 3px 12px #0006",
    ].join(";");
    this.status = this.doc.createElement("div");
    this.status.setAttribute("role", "status");
    this.status.style.cssText = "padding:3px 4px;max-width:100%;overflow-wrap:anywhere";
    this.activate = this.button("", () => {
      const url = this.resolveAddress(this.view?.url);
      if (url) this.canEdit("expand", url);
    });
    this.activate.dataset.browserActivate = "";
    // Only this small affordance claims clicks. The rest of the layer
    // stays selectable and draggable until the guest is activated.
    this.activate.style.cssText = [
      "position:fixed", "pointer-events:auto", "box-sizing:border-box",
      "background:#27272a", "border:1px solid #52525b", "color:#e1e1e4", "cursor:pointer",
      "border-radius:7px", "padding:0", "font:17px system-ui", "overflow:hidden",
    ].join(";");
    this.activate.textContent = "↗";
    this.activate.title = "Expand Browser preview (Enter)";
    this.activate.setAttribute("aria-label", "Expand Browser preview");
    this.activate.hidden = true;
    this.moveHandle = this.doc.createElement("span");
    this.moveHandle.setAttribute("aria-hidden", "true");
    this.moveHandle.dataset.browserMoveHandle = "";
    this.moveHandle.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="white" stroke-width="1.4" aria-hidden="true"><path d="M12 3v18M3 12h18M8 7l4-4 4 4M8 17l4 4 4-4M7 8l-4 4 4 4M17 8l4 4-4 4"/></svg>';
    this.moveHandle.style.cssText = "position:fixed;pointer-events:none;box-sizing:border-box;border-radius:50%;background:#3998fb;border:1px solid #ffffff8c;box-shadow:0 2px 8px #0002;display:none;place-items:center";
    this.footer = this.doc.createElement("div");
    this.footer.dataset.browserInlineFooter = "";
    this.footer.style.cssText = "position:fixed;pointer-events:none;text-align:center;font:11px system-ui;color:#d4d4d8;display:none";
    // The site is first in the tab order, followed by a safe exit in the host.
    this.root.append(this.clip, this.moveHandle, this.activate, this.toolbar, this.footer);
    this.doc.body.append(this.root);

    this.root.addEventListener("cancel", (event) => {
      if (this.mode === "present") {
        event.preventDefault();
        this.toDesign(true);
      }
    });

    for (const event of ["keydown", "keyup", "copy", "cut", "paste", "drop", "contextmenu"]) {
      this.root.addEventListener(event, (e) => e.stopPropagation());
    }
    this.root.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && this.mode === "sidebar") {
        e.preventDefault();
        this.toDesign(true);
        this.edit("", "ui", "");
      }
    });
    this.inlineEscape = (e) => {
      if (e.key !== "Escape" || this.mode !== "browse" || (e.target !== this.canvas && !this.root.contains(e.target))) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      this.closeInline();
    };
    this.doc.addEventListener("keydown", this.inlineEscape, true);
    this.outsidePress = (e) => {
      if (e.button === 0 && ["browse", "address"].includes(this.mode)
        && !this.root.contains(e.target)) {
        if (this.mode === "browse") this.closeInline(false);
        else this.toDesign(false);
      }
    };
    this.doc.addEventListener("pointerdown", this.outsidePress, true);
  }

  dispose() {
    this.doc.removeEventListener("pointerdown", this.outsidePress, true);
    this.doc.removeEventListener("keydown", this.inlineEscape, true);
    if (this.mode === "present") this.root.close();
    this.destroyFrame();
    this.root.remove();
  }

  destroyFrame() {
    this.cancelFragmentRestore?.();
    this.cancelFragmentRestore = null;
    this.frame?.remove();
    this.frame = null;
    this.addresses = null;
    this.session = null;
    this.inlineDevice = undefined;
    this.inlineZoom = undefined;
  }

  focusCanvas() {
    if (!this.canvas.hasAttribute("tabindex")) this.canvas.tabIndex = -1;
    this.canvas.focus({ preventScroll: true });
  }

  toDesign(restoreFocus) {
    const wasPresenting = this.mode === "present";
    const discard = this.mode === "sidebar" && !this.sidebarBound;
    this.mode = "design";
    this.sidebarBound = false;
    if (discard) this.destroyFrame();
    if (wasPresenting) {
      this.root.close();
      this.root.setAttribute("open", "");
      this.root.setAttribute("role", "presentation");
      this.root.removeAttribute("aria-label");
      this.root.style.background = "transparent";
      this.root.style.pointerEvents = "none";
    }
    this.toolbar.style.width = "max-content";
    this.toolbar.style.borderRadius = "7px";
    this.renderControls();
    this.place();
    if (restoreFocus) this.focusCanvas();
  }

  closeInline(restoreFocus = true) {
    this.toDesign(restoreFocus);
    this.edit("", "ui", "");
  }

  browseActive() {
    return this.mode === "browse";
  }

  button(label, run) {
    const button = this.doc.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.style.cssText = [
      "font:inherit", "color:inherit", "background:#313d49", "border:1px solid #627285",
      "border-radius:4px", "padding:4px 7px", "cursor:pointer",
    ].join(";");
    button.addEventListener("click", () => {
      this.status.textContent = "";
      run();
    });
    return button;
  }

  canEdit(command, address = "") {
    if (!this.view?.clip) return false;
    const error = this.edit(this.view.key, command, address);
    this.status.textContent = error;
    return error === "";
  }

  renderAddressForm() {
    const form = this.doc.createElement("form");
    form.style.cssText = "display:flex;align-items:center;gap:4px;flex-wrap:wrap;max-width:100%";
    const label = this.doc.createElement("label");
    label.textContent = "Source URL ";
    const input = this.doc.createElement("input");
    input.type = "url";
    input.required = true;
    input.maxLength = 2048;
    input.autocomplete = "off";
    input.spellcheck = false;
    input.placeholder = "https://example.com/";
    input.value = this.view.url ?? "";
    input.style.cssText = "box-sizing:border-box;max-width:100%;width:15em;font:inherit;padding:4px";
    label.style.maxWidth = "100%";
    label.append(input);
    const submit = this.button("Save source", () => {});
    submit.type = "submit";
    const cancel = this.button("Cancel", () => this.toDesign(true));
    form.append(label, submit, cancel);
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      if (this.canEdit("configure", input.value)) this.toDesign(true);
    });
    form.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        this.toDesign(true);
      }
    });
    this.toolbar.append(form, this.status);
    input.focus({ preventScroll: true });
  }

  renderControls() {
    this.toolbar.replaceChildren();
    this.status.textContent = "";
    this.toolbar.setAttribute("aria-label", "Browser layer controls");
    this.toolbar.style.cssText = [
      "position:fixed", "pointer-events:auto", "box-sizing:border-box", "padding:4px",
      "background:#202831", "color:#f1f5f9", "border:1px solid #53616f",
      "border-radius:7px", "display:flex", "align-items:center", "flex-wrap:wrap",
      "gap:4px", "width:max-content", "font:12px/1.25 system-ui,sans-serif",
      "box-shadow:0 3px 12px #0006",
    ].join(";");
    if (this.mode === "present" || this.mode === "sidebar") {
      this.renderNavigationControls(this.mode === "sidebar");
      return;
    }
    if (!this.view) return;
    if (this.mode === "address") {
      this.renderAddressForm();
      return;
    }

    if (this.mode === "browse") {
      this.renderInlineControls();
      return;
    }

    if (this.view.authored) return;

    const editSource = () => {
      if (!this.canEdit("focus")) return;
      this.mode = "address";
      this.renderControls();
      this.place();
    };
    if (!this.view.configured) {
      this.toolbar.append(this.button("Add Browser…", editSource), this.status);
      return;
    }
    if (this.view.url) {
      this.toolbar.append(this.button(this.frame ? "Resume browsing" : "Browse", () => this.browse()));
    } else {
      this.status.textContent = "The saved source is invalid. Edit it to browse.";
    }
    this.toolbar.append(this.button("Edit source", editSource));
    this.toolbar.append(this.frame
      ? this.button("End session", () => {
        this.destroyFrame();
        this.toDesign(true);
      })
      : this.button("Remove Browser", () => {
        if (this.canEdit("remove")) this.focusCanvas();
      }));
    this.toolbar.append(this.status);
  }

  renderInlineControls() {
    this.toolbar.setAttribute("aria-label", "Browser preview controls");
    this.toolbar.style.cssText = "position:fixed;pointer-events:auto;box-sizing:border-box;display:flex;align-items:center;gap:4px;padding:3px 5px;background:#27272a;border:1px solid #52525b;border-radius:16px;color:#d4d4d8;font:12px system-ui";
    const control = (label, name, fn, capsule = false) => {
      const button = this.button(label, fn);
      button.style.cssText = `font:inherit;color:inherit;background:${capsule ? "#3e3e46" : "transparent"};border:0;border-radius:12px;padding:2px 5px;cursor:pointer;white-space:nowrap;flex:none`;
      button.title = name;
      button.setAttribute("aria-label", name);
      return button;
    };
    const address = this.doc.createElement("input");
    address.value = this.addresses.current;
    address.autocomplete = "off";
    address.spellcheck = false;
    address.maxLength = 2048;
    address.setAttribute("aria-label", "Browser preview address");
    address.style.cssText = "min-width:0;width:100%;box-sizing:border-box;border:0;color:inherit;background:transparent;font:inherit;padding:2px 4px";
    const go = this.doc.createElement("form");
    go.style.cssText = "flex:1;min-width:0";
    go.append(address);
    const load = (next, reload = false) => {
      if (!next) return;
      address.value = next;
      this.loadAddress(next, reload);
      back.hidden = !this.addresses.canBack;
      forward.hidden = !this.addresses.canForward;
    };
    const back = control("‹", "Previous entered address", () => load(this.addresses.step(-1)));
    const forward = control("›", "Next entered address", () => load(this.addresses.step(1)));
    back.hidden = !this.addresses.canBack;
    forward.hidden = !this.addresses.canForward;
    go.addEventListener("submit", (e) => {
      e.preventDefault();
      const entered = address.value.trim();
      const next = this.resolveAddress(entered.includes("://") ? entered : `https://${entered}`, true);
      if (next) load(this.addresses.visit(next));
      else this.status.textContent = "Enter an HTTP(S) address without credentials.";
    });
    const devices = [["Responsive", null, ""], ["Phone", [390, 844], "phone"], ["Tablet", [1180, 820], "tablet-landscape"]];
    const select = (name, choices, current, change) => {
      const menu = this.doc.createElement("select");
      menu.setAttribute("aria-label", name);
      menu.title = name;
      menu.style.cssText = "font:inherit;color:inherit;background:#3f3f46;border:0;border-radius:8px;max-width:92px";
      for (const [label, value] of choices) {
        const option = this.doc.createElement("option");
        option.textContent = label;
        option.value = value;
        menu.append(option);
      }
      menu.value = current;
      menu.addEventListener("change", () => { change(Number(menu.value)); this.place(); });
      return menu;
    };
    const settings = this.inlineSettings();
    const device = select("Browser preview device", devices.map(([label], i) => [label, i]),
      Math.max(0, devices.findIndex(([, dims]) => String(dims) === String(settings.device))), (i) => {
        if (this.view.authored && !this.canEdit("device", devices[i][2])) return;
        this.inlineDevice = devices[i][1];
        if (!this.inlineDevice && this.inlineZoom < .25) this.inlineZoom = .25;
      });
    const zooms = [...new Set([.1, .25, .5, .75, 1, 1.25, 1.5, settings.pageZoom])].sort((a,b)=>a-b);
    const zoom = select("Browser preview zoom", zooms.map((z) => [`${Math.round(z*100)}%`, z]),
      settings.pageZoom, (value) => { this.inlineZoom = Math.max(value, this.inlineSettings().device ? .1 : .25); });
    const exit = control("Esc", "Exit to design", () => this.closeInline(), true);
    const dock = control("◫", "Open in Browser sidebar", () => this.canEdit("sidebar"));
    const present = control("↗", "Present Browser", () => {
      if (this.present()) this.edit("", "ui", "");
    });
    this.toolbar.append(back, forward, control("↻", "Reload Browser page", () => load(this.addresses.current, true)), go, device, zoom, dock, present, exit);
    this.footer.replaceChildren(this.status);
    this.footer.title = "Element picking, screenshots and editable page import are available on desktop.";
    this.status.textContent = "Page capture is available in the desktop app.";
    this.inlineExit = exit;
  }

  inlineSettings(view = this.view) {
    return {...view, device: this.inlineDevice === undefined ? view?.device : this.inlineDevice,
      pageZoom: this.inlineZoom ?? view?.pageZoom ?? 1};
  }

  renderNavigationControls(sidebar) {
    this.toolbar.setAttribute("aria-label", sidebar ? "Browser sidebar controls" : "Browser presentation controls");
    const address = this.doc.createElement("input");
    address.type = "url";
    address.required = true;
    address.maxLength = 2048;
    address.autocomplete = "off";
    address.spellcheck = false;
    address.setAttribute("aria-label", sidebar ? "Browser sidebar address" : "Presentation address");
    address.placeholder = "https://example.com/";
    address.value = this.addresses.current;
    address.style.cssText = "min-width:56px;flex:1 1 auto;box-sizing:border-box;font:inherit;padding:4px";
    const go = this.doc.createElement("form");
    go.style.cssText = "flex:1 1 224px;min-width:0;display:flex;gap:4px;align-items:center";
    const submit = this.button("Go", () => {});
    submit.type = "submit";
    go.append(address, submit);

    const load = (next, reload = false) => {
      if (!next) return;
      address.value = next;
      if (!this.frame) this.ensureFrame(next);
      else this.loadAddress(next, reload);
      back.disabled = !this.addresses.canBack;
      forward.disabled = !this.addresses.canForward;
      this.place();
    };
    const back = this.button("Back", () => load(this.addresses.step(-1)));
    const forward = this.button("Forward", () => load(this.addresses.step(1)));
    const reload = this.button("Reload", () => load(this.addresses.current, true));
    back.disabled = !this.addresses.canBack;
    forward.disabled = !this.addresses.canForward;
    back.title = "Back through entered addresses";
    forward.title = "Forward through entered addresses";
    reload.title = "Reload the address shown here";
    const exit = this.button(sidebar ? "Close sidebar" : "Exit to design", () => {
      this.toDesign(true);
      if (sidebar) this.edit("", "ui", "");
    });
    exit.title = "Return to the selected layer. Esc works from this toolbar.";
    exit.autofocus = !sidebar;
    go.addEventListener("submit", (event) => {
      event.preventDefault();
      const next = this.resolveAddress(address.value, true);
      if (!next) {
        this.status.textContent = "Use an HTTP(S) address outside this editor, without credentials.";
        this.place();
        return;
      }
      load(this.addresses.visit(next));
    });
    const hint = this.doc.createElement("span");
    hint.textContent = sidebar
      ? "Sites may refuse embedding. Web sidebar does not capture pages."
      : "Address history follows this bar";
    hint.style.cssText = "color:#aab6c2;overflow-wrap:anywhere";
    this.toolbar.append(back, forward, reload, go, exit, hint, this.status);
  }

  loadAddress(address, reload) {
    const frame = this.frame;
    this.cancelFragmentRestore?.();
    this.cancelFragmentRestore = null;
    const url = new URL(address);
    if (reload && url.hash) {
      // Assigning the same fragment can be a same-document navigation. Load
      // the document first and only then restore the explicit toolbar anchor.
      const restore = () => {
        this.cancelFragmentRestore = null;
        if (this.frame === frame) frame.src = address;
      };
      frame.addEventListener("load", restore, { once: true });
      this.cancelFragmentRestore = () => frame.removeEventListener("load", restore);
      url.hash = "";
    }
    frame.src = url.href;
  }

  resolveAddress(value, transient = false) {
    return browserAddress(value, this.doc.defaultView.location.origin, this.daemonOrigin, transient);
  }

  isolatedEmbeddingAvailable() {
    const win = this.doc.defaultView;
    return win.isSecureContext && "credentialless" in win.HTMLIFrameElement.prototype;
  }

  supportsPresentation() {
    return this.isolatedEmbeddingAvailable() && typeof this.root.showModal === "function";
  }

  ensureFrame(url) {
    if (this.frame) return;
    // No credentialed fallback. Set the complete policy before creating a
    // browsing context or assigning its address.
    const frame = this.doc.createElement("iframe");
    frame.credentialless = true;
    frame.setAttribute("sandbox", "allow-scripts allow-forms");
    frame.setAttribute("allow", DENIED);
    frame.referrerPolicy = "no-referrer";
    frame.title = "Browser layer website";
    frame.style.cssText = [
      "position:absolute", "display:block", "margin:0", "padding:0",
      "border:0", "transform-origin:top left", "background:#f8fafc",
    ].join(";");
    frame.src = url;
    this.clip.append(frame);
    this.frame = frame;
    this.addresses ??= new BrowserAddressHistory(url);
  }

  ensureLayerFrame(url) {
    if (this.session?.key !== this.view.key || this.session.url !== url) this.destroyFrame();
    this.ensureFrame(url);
    this.session = {key: this.view.key, url, authored: this.view.authored};
  }

  retainedKey() { return this.session?.authored ? this.session.key : undefined; }

  matchesFrame(view) { return !!view && view.key === this.session?.key && view.url === this.session?.url; }

  browse() {
    const url = this.resolveAddress(this.view?.url);
    if (!url) {
      this.status.textContent = "This source address cannot be embedded. The placeholder is unchanged.";
      return false;
    }
    if (!this.isolatedEmbeddingAvailable()) {
      this.status.textContent = "This browser lacks isolated embedding. Keep the placeholder or use a compatible browser.";
      return false;
    }
    if (!this.canEdit("activate", url)) return false;
    this.ensureLayerFrame(url);
    this.mode = "browse";
    this.renderControls();
    this.place();
    if (!this.clip.hidden) this.inlineExit?.focus({ preventScroll: true });
    return true;
  }

  present() {
    const url = this.resolveAddress(this.view?.url);
    if (!url || !this.supportsPresentation()) return false;
    if (this.mode === "present") return true;
    this.ensureLayerFrame(url);
    this.sidebarBound = false;
    this.mode = "present";
    this.root.hidden = false;
    this.root.style.display = "block";
    this.root.style.background = "#18181b";
    this.root.style.pointerEvents = "auto";
    this.root.removeAttribute("role");
    this.root.setAttribute("aria-label", "Browser presentation");
    this.renderControls();
    if (this.root.open) this.root.close();
    this.root.showModal();
    this.place();
    return true;
  }

  openSidebar(bound) {
    if (!this.isolatedEmbeddingAvailable() || this.mode === "present") return;
    if (bound) {
      const url = this.resolveAddress(this.view?.url);
      if (!url) return;
      this.ensureLayerFrame(url);
    } else {
      this.destroyFrame();
      this.addresses = new BrowserAddressHistory("");
    }
    this.mode = "sidebar";
    this.sidebarBound = bound;
    this.renderControls();
    this.place();
    this.toolbar.querySelector("input")?.focus({preventScroll: true});
  }

  placeNavigation(bounds, sidebar) {
    const width = sidebar ? Math.max(0, Math.min(440, bounds.width * 0.60, bounds.width - 24)) : bounds.width;
    const left = sidebar ? bounds.right - width - 12 : bounds.left;
    const header = sidebar ? bounds.top + 61 : bounds.top;
    const bottom = sidebar ? bounds.bottom - 12 : bounds.bottom;
    this.toolbar.style.left = px(left);
    this.toolbar.style.top = px(header);
    this.toolbar.style.width = px(width);
    this.toolbar.style.maxWidth = px(width);
    this.toolbar.style.borderRadius = sidebar ? "8px 8px 0 0" : "0";
    const top = this.toolbar.getBoundingClientRect().bottom;
    const height = Math.max(0, bottom - top);
    position(this.clip, left, top, width, height);
    if (!this.frame) return;
    const settings = !sidebar || this.sidebarBound ? this.view : null;
    this.placeFrame(0, 0, width, height, 1, 1, settings);
  }

  placeFrame(x, y, width, height, sx, sy, settings) {
    const p = browserViewport(width, height, settings?.pageZoom, settings?.device);
    position(this.frame, x + p.left * sx, y + p.top * sy, p.width, p.height);
    this.frame.style.transform = "scale(" + sx * p.scale + ", " + sy * p.scale + ")";
  }

  place() {
    const view = this.view;
    const presenting = this.mode === "present" && !!view && !!this.frame;
    const sidebar = this.mode === "sidebar" && !this.covered;
    const inline = this.mode !== "sidebar" && !!view?.clip;
    const browsing = inline && this.mode === "browse" && !!this.frame;
    const passive = this.mode === "design" && this.session?.authored && !!this.frame
      && [view, this.retained].find((slot) => slot?.clip && this.matchesFrame(slot));
    this.root.hidden = !presenting && !sidebar && !inline && !passive;
    // A retained guest must stay laid out. Chromium can reset its scroll when
    // an ancestor becomes display:none, even though the iframe and form live on.
    this.root.style.display = this.root.hidden && !this.frame ? "none" : "block";
    this.root.style.visibility = this.root.hidden ? "hidden" : "visible";
    const visible = presenting || sidebar || browsing || passive;
    const interactive = visible && !passive;
    this.activate.hidden = !inline || !view?.authored || !this.resolveAddress(view.url) || this.mode !== "design";
    this.clip.hidden = !visible;
    this.clip.style.display = this.frame || visible ? "block" : "none";
    this.clip.style.visibility = visible ? "visible" : "hidden";
    this.clip.inert = !interactive;
    this.clip.style.borderRadius = browsing || passive ? "8px" : "0";
    this.clip.style.boxShadow = browsing ? "0 0 0 1px #3998fb, 0 18px 42px #0005" : passive?.moveHandle ? "0 0 0 1px #3998fb" : "none";
    this.clip.style.pointerEvents = sidebar ? "auto" : "none";
    this.clip.style.background = sidebar ? "#191e26" : "transparent";
    if (this.frame) {
      this.frame.tabIndex = interactive ? 0 : -1;
      this.frame.style.pointerEvents = interactive ? "auto" : "none";
    }
    this.moveHandle.style.display = passive?.moveHandle ? "grid" : "none";
    this.toolbar.style.display = presenting || sidebar || browsing || (inline && !view.authored) ? "flex" : "none";
    this.footer.style.display = browsing ? "block" : "none";
    if (this.root.hidden) return;

    const bounds = this.canvas.getBoundingClientRect();
    if (presenting || sidebar) {
      this.setCanvasMask?.([], bounds, 1, 1);
      this.placeNavigation(bounds, sidebar);
      return;
    }
    const sx = bounds.width / (view ?? passive).logicalWidth;
    const sy = bounds.height / (view ?? passive).logicalHeight;
    this.setCanvasMask?.((passive || view)?.cutouts ?? [], bounds, sx, sy);
    const place = (element, rect) => position(element, bounds.left + rect.left * sx, bounds.top + rect.top * sy, rect.width * sx, rect.height * sy);
    if (view?.clip) {
      const box = view.clip;
      this.toolbar.style.left = px(bounds.left + box.left * sx);
      this.toolbar.style.maxWidth = px(box.width * sx);
      this.toolbar.style.width = browsing ? px(box.width * sx) : "max-content";
      if (browsing) {
        const w = box.width * sx;
        for (const [label, min] of [["Open in Browser sidebar", 278], ["Browser preview zoom", 228],
          ["Present Browser", 178], ["Browser preview device", 125], ["Reload Browser page", 99]]) {
          this.toolbar.querySelector(`[aria-label="${label}"]`)?.style.setProperty("display", w >= min ? "" : "none");
        }
      }
      this.toolbar.style.top = px(Math.max(bounds.top + view.toolbarTopLimit * sy,
        bounds.top + box.top * sy - this.toolbar.getBoundingClientRect().height - 8 * sy));
      if (!this.activate.hidden) {
        place(this.activate, view.expandButton ?? {left:box.left+box.width-39,top:box.top+9,width:28,height:26});
      }
      if (browsing) {
        const bottom = Math.min(box.top + box.height + 6, (view.toolbarBottomLimit ?? view.logicalHeight) - 23);
        place(this.footer, {left:box.left,top:bottom,width:box.width,height:21});
      }
    }
    if (passive?.moveHandle) place(this.moveHandle, passive.moveHandle);
    if (!visible) return;
    const display = passive || view;
    const box = display.clip;
    if (display.corners) this.clip.style.borderRadius = display.corners.map((rounded) => rounded ? "8px" : "0").join(" ");
    place(this.clip, box);
    this.placeFrame((display.rect.left - box.left) * sx, (display.rect.top - box.top) * sy,
      display.documentWidth, display.documentHeight,
      display.rect.width * sx / display.documentWidth, display.rect.height * sy / display.documentHeight,
      {pageZoom:this.inlineSettings(display).pageZoom});
  }

  sync({view, retained, sidebarRequest, sidebarAllowed, scope, covered, play}) {
    if (play && this.mode === "sidebar") {
      // Play owns the full stage. Keep the docked guest mounted and restore
      // its current page after Play rather than revisiting its authored URL.
      this.covered = true;
      this.place();
      return;
    }
    if (play && this.retainedKey() && ["design", "browse"].includes(this.mode)) {
      this.view = this.retained = null;
      this.covered = true;
      this.toDesign(this.root.contains(this.doc.activeElement));
      return;
    }
    const previous = this.view;
    this.view = view;
    this.retained = retained;
    this.covered = covered;
    const blankSidebar = this.mode === "sidebar" && !this.sidebarBound;
    const selectionChanged = view?.key !== previous?.key || view?.url !== previous?.url
      || view?.configured !== previous?.configured;
    const scoped = scope && this.session?.authored;
    const sameDocument = scoped && this.session.key.startsWith(scope);
    if ((scoped && !sameDocument) || (!blankSidebar && selectionChanged)
      || (this.mode === "sidebar" && !sidebarAllowed)) {
      const ownedFocus = this.root.contains(this.doc.activeElement);
      const anotherPage = sameDocument && view?.key !== this.session.key;
      if ((scoped && !sameDocument) || !["design", "browse"].includes(this.mode)
        || (!this.matchesFrame(retained) && !anotherPage)) this.destroyFrame();
      this.toDesign(ownedFocus);
    }
    if (view?.key === previous?.key && String(view?.device) !== String(previous?.device)) {
      this.inlineDevice = undefined;
    }
    if (view?.presentationRequested && this.present()) return;
    if (sidebarAllowed && sidebarRequest === "toggle") {
      if (this.mode === "sidebar") this.toDesign(true);
      else this.openSidebar(false);
    } else if (sidebarAllowed && sidebarRequest === "show") {
      this.openSidebar(true);
    }
    if (!view?.clip && (this.mode === "browse" || this.mode === "address")) {
      // Hiding via modal/window clipping must not leave the hidden document
      // holding focus. Modal inputs already owned by the editor keep focus.
      this.toDesign(this.root.contains(this.doc.activeElement));
      return;
    }
    this.place();
  }
}

export function createLiveBrowserOverlay(canvas, edit, daemonOrigin) {
  return new LiveBrowserOverlay(canvas, edit, daemonOrigin);
}

export function syncLiveBrowserOverlay(overlay, payload) {
  overlay.sync(JSON.parse(payload));
}

export function supportsLiveBrowserPresentation(overlay) {
  return overlay.supportsPresentation();
}

export function supportsLiveBrowserSidebar(overlay) {
  return overlay.isolatedEmbeddingAvailable();
}

export function isLiveBrowserSidebarOpen(overlay) {
  return overlay.mode === "sidebar";
}

export function disposeLiveBrowserOverlay(overlay) {
  overlay.dispose();
}
