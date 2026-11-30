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
    this.frame = null;
    this.addresses = null;
    this.session = null;
    this.sidebarBound = false;
    this.covered = false;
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
    this.activate = this.button("", () => {
      if (this.view?.url) this.browse();
      else if (this.view?.authorable) this.canEdit("edit");
    });
    this.activate.dataset.browserActivate = "";
    // Only this small affordance claims clicks. The rest of the layer
    // stays selectable and draggable until the guest is activated.
    this.activate.style.cssText = [
      "position:fixed", "pointer-events:auto", "box-sizing:border-box",
      "background:#202831", "border:0", "color:#f1f5f9", "cursor:pointer",
      "max-width:172px", "max-height:29px", "border-radius:6px", "white-space:nowrap",
      "font:500 14px system-ui", "overflow:hidden", "text-overflow:ellipsis",
    ].join(";");
    this.activate.hidden = true;
    // The site is first in the tab order, followed by a safe exit in the host.
    this.root.append(this.clip, this.activate, this.toolbar);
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
      if (e.key === "Escape" && (this.mode === "sidebar" || this.mode === "browse")) {
        e.preventDefault();
        this.toDesign(true);
        this.edit("", "ui", "");
      }
    });
    this.outsidePress = (e) => {
      if (e.button === 0 && ["browse", "address"].includes(this.mode)
        && !this.root.contains(e.target)) {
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
    this.session = null;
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

    if (this.view.authored) {
      const canEmbed = this.resolveAddress(this.view.url);
      this.activate.textContent = canEmbed
        ? (this.frame ? "Resume Browser" : "Click to activate Browser")
        : this.view.configured ? "Browser address unavailable" : "Enter Browser URL";
      if (canEmbed) {
        this.toolbar.append(this.button(this.frame ? "Resume browsing" : "Browse", () => this.browse()));
      }
      if (!canEmbed && this.view.authorable) {
        this.toolbar.append(this.button("Edit URL", () => this.canEdit("edit")));
      }
      if (this.frame) {
        this.toolbar.append(this.button("End session", () => {
          this.destroyFrame();
          this.toDesign(true);
        }));
      }
      if (this.view.configured && !canEmbed) {
        this.status.textContent = "This address is stored, but cannot be embedded here.";
      } else if (!this.isolatedEmbeddingAvailable()) {
        this.status.textContent = "This host does not support credentialless embedding.";
      }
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
    this.session = {key: this.view.key, url};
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
    if (!this.canEdit("activate", url)) return;
    this.ensureLayerFrame(url);
    this.mode = "browse";
    this.renderControls();
    this.place();
    if (!this.clip.hidden) this.frame.focus({ preventScroll: true });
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
    this.root.hidden = !presenting && !sidebar && !inline;
    this.root.style.display = this.root.hidden ? "none" : "block";
    const visible = presenting || sidebar || (inline && this.mode === "browse" && !!this.frame);
    this.activate.hidden = !inline || !view?.authored || this.mode !== "design";
    this.clip.hidden = !visible;
    this.clip.inert = !visible;
    this.clip.style.pointerEvents = sidebar ? "auto" : "none";
    this.clip.style.background = sidebar ? "#191e26" : "transparent";
    if (this.frame) {
      this.frame.tabIndex = visible ? 0 : -1;
      this.frame.style.pointerEvents = visible ? "auto" : "none";
    }
    if (this.root.hidden) return;

    const bounds = this.canvas.getBoundingClientRect();
    if (presenting || sidebar) {
      this.placeNavigation(bounds, sidebar);
      return;
    }
    const sx = bounds.width / view.logicalWidth;
    const sy = bounds.height / view.logicalHeight;
    const box = view.clip;
    this.toolbar.style.left = px(bounds.left + box.left * sx);
    this.toolbar.style.maxWidth = px(box.width * sx);
    this.toolbar.style.top = px(Math.max(bounds.top + view.toolbarTopLimit * sy,
      bounds.top + box.top * sy - this.toolbar.getBoundingClientRect().height - 8 * sy));

    if (!this.activate.hidden) {
      // Leave the layer edge and its selection handles to the editor.
      const inset = 8;
      position(this.activate, bounds.left + box.left * sx + inset, bounds.top + box.top * sy + inset,
        Math.max(0, box.width * sx - inset * 2), Math.max(0, box.height * sy - inset * 2));
    }
    if (!visible) return;
    position(this.clip, bounds.left + box.left * sx, bounds.top + box.top * sy,
      box.width * sx, box.height * sy);
    this.placeFrame((view.rect.left - box.left) * sx, (view.rect.top - box.top) * sy,
      view.documentWidth, view.documentHeight,
      view.rect.width * sx / view.documentWidth, view.rect.height * sy / view.documentHeight, view);
  }

  sync({view, sidebarRequest, sidebarAllowed, covered, play}) {
    if (play && this.mode === "sidebar") {
      // Play owns the full stage. Keep the docked guest mounted and restore
      // its current page after Play rather than revisiting its authored URL.
      this.covered = true;
      this.place();
      return;
    }
    const previous = this.view;
    this.view = view;
    this.covered = covered;
    const blankSidebar = this.mode === "sidebar" && !this.sidebarBound;
    const selectionChanged = view?.key !== previous?.key || view?.url !== previous?.url
      || view?.configured !== previous?.configured;
    if ((!blankSidebar && selectionChanged) || (this.mode === "sidebar" && !sidebarAllowed)) {
      const ownedFocus = this.root.contains(this.doc.activeElement);
      this.destroyFrame();
      this.toDesign(ownedFocus);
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
