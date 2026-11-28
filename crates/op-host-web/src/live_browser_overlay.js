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

function sourceUrl(value, editorOrigin, daemonOrigin) {
  try {
    const url = new URL(value);
    return ["http:", "https:"].includes(url.protocol)
      && !url.username && !url.password && !url.search && !url.hash
      && url.origin !== editorOrigin && url.origin !== daemonOrigin
      ? url.href
      : null;
  } catch {
    return null;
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
    this.mode = "design";
    this.root = this.doc.createElement("div");
    this.root.dataset.opLiveBrowser = "";
    this.root.hidden = true;
    this.root.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:20";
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
    this.destroyFrame();
    this.root.remove();
  }

  destroyFrame() {
    this.frame?.remove();
    this.frame = null;
  }

  focusCanvas() {
    if (!this.canvas.hasAttribute("tabindex")) this.canvas.tabIndex = -1;
    this.canvas.focus({ preventScroll: true });
  }

  toDesign(restoreFocus) {
    this.mode = "design";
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

  browse() {
    const win = this.doc.defaultView;
    const url = sourceUrl(this.view.url, win.location.origin, this.daemonOrigin);
    if (!url) {
      this.status.textContent = "This source address cannot be embedded. The placeholder is unchanged.";
      return;
    }
    const frame = this.frame ?? this.doc.createElement("iframe");
    if (!this.frame && (!win.isSecureContext || !("credentialless" in frame))) {
      this.status.textContent = "This browser lacks isolated embedding. Keep the placeholder or use a compatible browser.";
      return;
    }
    if (!this.canEdit("activate")) return;
    if (!this.frame) {
      // No credentialed fallback. Set the complete policy before creating a
      // browsing context or assigning its address.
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
    }
    this.mode = "browse";
    this.renderControls();
    this.place();
    if (!this.clip.hidden) this.frame.focus({ preventScroll: true });
  }

  place() {
    const view = this.view;
    this.root.hidden = !view?.clip;
    const visible = !this.root.hidden && this.mode === "browse" && !!this.frame;
    this.clip.hidden = !visible;
    this.clip.inert = !visible;
    if (this.frame) {
      this.frame.tabIndex = visible ? 0 : -1;
      this.frame.style.pointerEvents = visible ? "auto" : "none";
    }
    if (this.root.hidden) return;

    const bounds = this.canvas.getBoundingClientRect();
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
      this.mode = "design";
      this.renderControls();
      if (ownedFocus) this.focusCanvas();
    } else if (!view?.clip && this.mode !== "design") {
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

export function disposeLiveBrowserOverlay(overlay) {
  overlay.dispose();
}
