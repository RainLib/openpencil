// CanvasKit still paints the document. This overlay owns one transient, opaque
// browsing context for the currently selected Browser slot.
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
    this.entries = [initial];
    this.index = 0;
  }

  get current() { return this.entries[this.index]; }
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

class LiveBrowserOverlay {
  constructor(canvas, edit, daemonOrigin) {
    this.canvas = canvas;
    this.doc = canvas.ownerDocument;
    this.edit = edit;
    this.daemonOrigin = daemonOrigin;
    this.view = null;
    this.frame = null;
    this.addresses = null;
    this.cancelFragmentRestore = null;
    this.mode = "design";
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
    // The site is first in the tab order, followed by a safe exit in the host.
    this.root.append(this.clip, this.toolbar);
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
    this.outsidePress = (e) => {
      if (e.button === 0 && this.mode !== "design" && !this.root.contains(e.target)) {
        this.toDesign(false);
      }
    };
    this.doc.addEventListener("pointerdown", this.outsidePress, true);
  }

  dispose() {
    this.doc.removeEventListener("pointerdown", this.outsidePress, true);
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
  }

  focusCanvas() {
    if (!this.canvas.hasAttribute("tabindex")) this.canvas.tabIndex = -1;
    this.canvas.focus({ preventScroll: true });
  }

  toDesign(restoreFocus) {
    const wasPresenting = this.mode === "present";
    this.mode = "design";
    if (wasPresenting) {
      this.root.close();
      this.root.setAttribute("open", "");
      this.root.setAttribute("role", "presentation");
      this.root.removeAttribute("aria-label");
      this.root.style.background = "transparent";
      this.root.style.pointerEvents = "none";
      this.toolbar.style.width = "max-content";
      this.toolbar.style.borderRadius = "7px";
    }
    this.renderControls();
    this.place();
    if (restoreFocus) this.focusCanvas();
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
    if (!this.view) return;
    if (this.mode === "present") {
      this.renderPresentationControls();
      return;
    }
    if (this.mode === "address") {
      this.renderAddressForm();
      return;
    }

    if (this.mode === "browse") {
      this.toolbar.append(this.button("Exit to design", () => this.toDesign(true)));
      this.status.textContent = "If blank or blocked, exit or ";
      const link = this.doc.createElement("a");
      link.href = this.view.url;
      link.target = "_blank";
      link.rel = "noopener noreferrer";
      link.textContent = "open source separately";
      link.style.color = "#bde7ff";
      this.status.append(link);
      this.toolbar.append(this.status);
      return;
    }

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

  renderPresentationControls() {
    this.toolbar.setAttribute("aria-label", "Browser presentation controls");
    const address = this.doc.createElement("input");
    address.type = "url";
    address.required = true;
    address.maxLength = 2048;
    address.autocomplete = "off";
    address.spellcheck = false;
    address.setAttribute("aria-label", "Presentation address");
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
      this.loadAddress(next, reload);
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
    const exit = this.button("Exit to design", () => this.toDesign(true));
    exit.title = "Return to the selected layer. Esc works from this toolbar.";
    exit.autofocus = true;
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
    hint.textContent = "Address history follows this bar";
    hint.style.cssText = "color:#aab6c2;white-space:nowrap";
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
    this.addresses = new BrowserAddressHistory(url);
  }

  browse() {
    const url = this.resolveAddress(this.view.url);
    if (!url) {
      this.status.textContent = "This source address cannot be embedded. The placeholder is unchanged.";
      return;
    }
    if (!this.isolatedEmbeddingAvailable()) {
      this.status.textContent = "This browser lacks isolated embedding. Keep the placeholder or use a compatible browser.";
      return;
    }
    if (!this.canEdit("activate")) return;
    this.ensureFrame(url);
    this.mode = "browse";
    this.renderControls();
    this.place();
    if (!this.clip.hidden) this.frame.focus({ preventScroll: true });
  }

  present() {
    const url = this.resolveAddress(this.view?.url);
    if (!url || !this.supportsPresentation()) return false;
    if (this.mode === "present") return true;
    this.ensureFrame(url);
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

  placePresentation(bounds) {
    this.toolbar.style.left = px(bounds.left);
    this.toolbar.style.top = px(bounds.top);
    this.toolbar.style.width = px(bounds.width);
    this.toolbar.style.maxWidth = px(bounds.width);
    this.toolbar.style.borderRadius = "0";
    const top = this.toolbar.getBoundingClientRect().bottom;
    const height = Math.max(0, bounds.bottom - top);
    position(this.clip, bounds.left, top, bounds.width, height);
    position(this.frame, 0, 0, bounds.width, height);
    this.frame.style.transform = "none";
  }

  place() {
    const view = this.view;
    const presenting = this.mode === "present" && !!view && !!this.frame;
    this.root.hidden = !presenting && !view?.clip;
    this.root.style.display = this.root.hidden ? "none" : "block";
    const visible = presenting || (!this.root.hidden && this.mode === "browse" && !!this.frame);
    this.clip.hidden = !visible;
    this.clip.inert = !visible;
    if (this.frame) {
      this.frame.tabIndex = visible ? 0 : -1;
      this.frame.style.pointerEvents = visible ? "auto" : "none";
    }
    if (this.root.hidden) return;

    const bounds = this.canvas.getBoundingClientRect();
    if (presenting) {
      this.placePresentation(bounds);
      return;
    }
    const sx = bounds.width / view.logicalWidth;
    const sy = bounds.height / view.logicalHeight;
    const box = view.clip;
    this.toolbar.style.left = px(bounds.left + box.left * sx);
    this.toolbar.style.maxWidth = px(box.width * sx);
    this.toolbar.style.top = px(Math.max(bounds.top + view.toolbarTopLimit * sy,
      bounds.top + box.top * sy - this.toolbar.getBoundingClientRect().height - 8 * sy));

    if (!visible) return;
    position(this.clip, bounds.left + box.left * sx, bounds.top + box.top * sy,
      box.width * sx, box.height * sy);
    position(this.frame, (view.rect.left - box.left) * sx, (view.rect.top - box.top) * sy,
      view.documentWidth, view.documentHeight);
    this.frame.style.transform = `scale(${view.rect.width * sx / view.documentWidth}, ${view.rect.height * sy / view.documentHeight})`;
  }

  sync(view) {
    const previous = this.view;
    this.view = view;
    if (view?.key !== previous?.key || view?.url !== previous?.url
      || view?.configured !== previous?.configured) {
      const ownedFocus = this.root.contains(this.doc.activeElement);
      this.destroyFrame();
      this.toDesign(ownedFocus);
    }
    if (view?.presentationRequested && this.present()) return;
    if (!view?.clip && this.mode !== "design" && this.mode !== "present") {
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

export function disposeLiveBrowserOverlay(overlay) {
  overlay.dispose();
}
