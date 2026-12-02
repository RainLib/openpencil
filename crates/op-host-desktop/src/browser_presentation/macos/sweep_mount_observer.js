// Remember sections that materialize only while in view. An insertion into
// an originally empty, stable box is different from a replacement, an
// infinite feed append or a sibling moving between containers.
function observeBrowserMounts(body, sample) {
    const originals = new WeakSet();
    const containerTags = new Set(["div", "section", "article", "aside", "main", "ul", "ol", "li"]);
    const walker = document.createTreeWalker(body, NodeFilter.SHOW_ELEMENT);
    for (let i = 0, node; i < 40000 && (node = walker.nextNode()); i++) {
        if (containerTags.has(node.localName) && !node.firstElementChild && !node.textContent.trim()) {
            originals.add(node);
        }
    }
    const pending = new Set();
    const recorded = new Set();
    let incomplete = false;
    const read = changes => {
        for (const change of changes) {
            const target = change.target;
            if (!originals.has(target) || recorded.has(target) || change.removedNodes.length ||
                change.previousSibling || change.nextSibling || !target.firstElementChild) continue;
            if (pending.size === 96 && !pending.has(target)) {
                incomplete = true;
                continue;
            }
            pending.add(target);
        }
    };
    const observer = new MutationObserver(read);
    observer.observe(body, {childList: true, subtree: true});

    function collect() {
        read(observer.takeRecords());
        for (const anchor of pending) {
            if (!anchor.isConnected || !anchor.firstElementChild) {
                pending.delete(anchor);
                continue;
            }
            const box = anchor.getBoundingClientRect();
            if (box.width < 1 || box.height < 1 || box.right <= 0 || box.left >= innerWidth ||
                box.bottom <= 0 || box.top >= innerHeight) continue;
            let shown = true;
            for (let node = anchor; node && node !== body; node = node.parentElement) {
                const style = getComputedStyle(node);
                if (style.display === "none" || style.visibility !== "visible" ||
                    Number(style.opacity) === 0 || style.position === "fixed" ||
                    node.matches('dialog, [role="dialog"], [role="menu"], [popover]')) {
                    shown = false;
                    break;
                }
            }
            if (!shown || [...recorded].some(parent => parent.contains(anchor))) continue;
            if (recorded.size === 24) {
                incomplete = true;
                break;
            }
            const result = sample(anchor);
            if (result === "empty") continue;
            pending.delete(anchor);
            if (result === "saved") recorded.add(anchor);
            else incomplete = true;
        }
    }

    return {collect, stop: () => { observer.disconnect(); return incomplete; }};
}
