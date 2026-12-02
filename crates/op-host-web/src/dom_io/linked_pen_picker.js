// This lists only file labels granted by the loopback daemon. The result
// is the index in that grant, not a path reconstructed from a browser File.
export function pickPenLibrary(title, fileLabels, action) {
  return new Promise((resolve) => {
    const dialog = document.createElement("dialog");
    dialog.setAttribute("aria-labelledby", "op-pen-library-picker-title");
    dialog.style.cssText = "inline-size:min(420px, 84vw);padding:20px;border:1px solid GrayText;border-radius:10px;background:Canvas;color:CanvasText;color-scheme:light dark;font:14px system-ui;";
    const heading = document.createElement("h2");
    heading.id = "op-pen-library-picker-title";
    heading.textContent = title;
    heading.style.cssText = "margin:0 0 10px;font-size:16px;overflow-wrap:anywhere;";
    const help = document.createElement("p");
    help.textContent = "Choose a .lib.pen file in the consumer’s folder. Save the consumer to keep the link.";
    const form = document.createElement("form");
    form.style.cssText = "display:grid;gap:14px;";
    const list = document.createElement("fieldset");
    list.setAttribute("aria-label", "Pen library file");
    list.style.cssText = "display:grid;gap:2px;max-block-size:240px;overflow:auto;min-inline-size:0;margin:0;padding:4px;border:1px solid GrayText;border-radius:8px;";
    for (const [index, label] of JSON.parse(fileLabels).entries()) {
      const row = document.createElement("label");
      row.style.cssText = "display:flex;align-items:center;gap:8px;padding:6px;min-block-size:22px;overflow-wrap:anywhere;cursor:pointer;";
      const input = document.createElement("input");
      input.type = "radio";
      input.name = "library";
      input.value = String(index);
      row.append(input, label);
      list.append(row);
    }
    const buttons = document.createElement("div");
    buttons.style.cssText = "display:flex;justify-content:space-between;gap:10px;";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.textContent = "Cancel";
    cancel.addEventListener("click", () => dialog.close());
    const submit = document.createElement("button");
    submit.type = "submit";
    submit.textContent = action;
    submit.disabled = true;
    list.addEventListener("change", () => {
      submit.disabled = list.querySelector("input:checked") === null;
    });
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const selected = list.querySelector("input:checked");
      if (selected) dialog.close(selected.value);
    });
    for (const type of ["keydown", "keyup", "paste", "drop"]) {
      dialog.addEventListener(type, (event) => event.stopPropagation());
    }
    dialog.addEventListener("close", () => {
      resolve(dialog.returnValue === "" ? null : Number(dialog.returnValue));
      dialog.remove();
    }, { once: true });
    buttons.append(cancel, submit);
    form.append(list, buttons);
    dialog.append(heading, help, form);
    document.body.append(dialog);
    try {
      dialog.showModal();
    } catch (error) {
      dialog.remove();
      throw error;
    }
  });
}
