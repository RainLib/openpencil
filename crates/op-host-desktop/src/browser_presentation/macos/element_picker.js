globalThis.__openPencilPick?.cancel();
const old = new AbortController();
return await new Promise((resolve) => {
  const outline = document.createElement("div");
  const style = outline.style;
  const set = (key, value) => style.setProperty(key, value, "important");
  set("all", "initial");
  set("position", "fixed");
  set("border", "2px solid #31c997");
  set("background", "#31c99730");
  set("box-sizing", "border-box");
  set("pointer-events", "none");
  set("z-index", "2147483647");
  set("display", "none");
  document.documentElement.append(outline);
  const pick = (globalThis.__openPencilPick = {
    element: null,
    cancel() {
      old.abort();
      outline.remove();
      resolve("cancelled");
    },
  });
  const options = { capture: true, signal: old.signal };
  const target = (event) => {
    if (!event.isTrusted) return null;
    const element = document.elementFromPoint(event.clientX, event.clientY);
    return element && element !== outline ? element : null;
  };
  window.addEventListener("pointermove", (event) => {
    const element = target(event);
    if (!element) {
      set("display", "none");
      return;
    }
    const rect = element.getBoundingClientRect();
    set("display", "block");
    set("left", `${rect.left}px`);
    set("top", `${rect.top}px`);
    set("width", `${rect.width}px`);
    set("height", `${rect.height}px`);
  }, options);
  window.addEventListener("click", (event) => {
    const element = target(event);
    if (!element) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    pick.element = element;
    old.abort();
    outline.remove();
    resolve("picked");
  }, options);
});
