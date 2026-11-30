// Recognize bounded, decorative canvas groups whose visible pixels come
// from the browser compositor, not the canvas's cleared backing buffer.
const backdropCandidates = new Map();
const sameArea = (a, b) => ["left", "top", "width", "height"].every(key => Math.abs(a[key] - b[key]) <= 1);
const insideGuest = box => box.left >= 0 && box.top >= 0 && box.right <= innerWidth + 0.5 &&
    box.bottom <= innerHeight + 0.5 && box.width >= 80 && box.height >= 80;
let checkedCanvases = 0;
for (const canvas of ((requestedRoot || document.body)?.querySelectorAll("canvas") || [])) {
    if (++checkedCanvases > 128 || backdropCandidates.size >= 8) break;
    const box = canvas.getBoundingClientRect();
    if (!insideGuest(box) || getComputedStyle(canvas).pointerEvents !== "none") continue;
    let best = null, current = canvas.parentElement;
    for (let depth = 0; current && depth < 4; depth++, current = current.parentElement) {
        if (requestedRoot && !requestedRoot.contains(current)) break;
        const style = getComputedStyle(current);
        if (style.position !== "absolute" || style.pointerEvents !== "none" ||
            style.opacity !== "1" || style.transform !== "none" ||
            !sameArea(box, current.getBoundingClientRect()) ||
            current.textContent.trim() || current.querySelector("a,button,input,video,iframe,[contenteditable]") ||
            current.querySelectorAll("canvas").length !== 1) break;
        best = current;
    }
    if (best?.parentElement) backdropCandidates.set(best, backdropCandidates.size + 1);
}

const originalBuildElement = buildElement;
buildElement = function (element) {
    const node = originalBuildElement(element);
    const slot = backdropCandidates.get(element);
    if (node && slot) node.backdropCapture = slot;
    return node;
};

let backdropLease = null;
globalThis.__openPencilBackdrop = {
    async prepare(slot) {
        const target = [...backdropCandidates].find(([, key]) => key === slot)?.[0];
        if (backdropLease || !target?.isConnected) return null;
        const box = target.getBoundingClientRect();
        if (!insideGuest(box)) return null;
        const hidden = [];
        const restore = () => {
            for (const entry of hidden.reverse()) {
                const {style, key, value, priority, temporary} = entry;
                if (style.getPropertyValue(key) !== temporary || style.getPropertyPriority(key) !== "important") continue;
                if (value) style.setProperty(key, value, priority);
                else style.removeProperty(key);
            }
        };
        for (const sibling of target.parentElement.children) {
            if (sibling === target || !sibling.style) continue;
            const style = sibling.style;
            for (const [key, temporary] of [["transition-property", "none"], ["opacity", "0"]]) {
                hidden.push({style, key, temporary, value: style.getPropertyValue(key),
                    priority: style.getPropertyPriority(key)});
                style.setProperty(key, temporary, "important");
            }
        }
        const deadline = setTimeout(() => this.release(slot), 2000);
        backdropLease = {slot, restore, deadline};
        // Give compositor updates a frame. A background WebView may not
        // dispatch RAF; its paint capture can still produce a valid surface.
        await new Promise(resolve => {
            const timeout = setTimeout(resolve, 90);
            requestAnimationFrame(() => requestAnimationFrame(() => {
                clearTimeout(timeout);
                resolve();
            }));
        });
        if (!backdropLease || !target.isConnected || !sameArea(box, target.getBoundingClientRect())) {
            this.release(slot);
            return null;
        }
        return JSON.stringify([box.left, box.top, box.width, box.height]);
    },
    release(slot) {
        if (!backdropLease || backdropLease.slot !== slot) return "expired";
        const {restore, deadline} = backdropLease;
        backdropLease = null;
        clearTimeout(deadline);
        restore();
        return "restored";
    },
};
