// The full-screen overlay shares the editor's floating rail and dock. A chain
// of clip paths keeps both visible pixels and iframe hits outside their shapes.
const SVG_NS = "http://www.w3.org/2000/svg";
let nextClip = 0;

export function roundedHole([x, y, w, h, radius], bounds, sx, sy) {
  x = bounds.left + x * sx;
  y = bounds.top + y * sy;
  w *= sx;
  h *= sy;
  const rx = radius * sx, ry = radius * sy;
  return `M${x + rx} ${y}h${w - 2 * rx}a${rx} ${ry} 0 0 1 ${rx} ${ry}v${h - 2 * ry}a${rx} ${ry} 0 0 1 ${-rx} ${ry}h${2 * rx - w}a${rx} ${ry} 0 0 1 ${-rx} ${-ry}v${2 * ry - h}a${rx} ${ry} 0 0 1 ${rx} ${-ry}Z`;
}

export function installCanvasBrowserClip(overlay) {
  const {root, doc} = overlay;
  const svg = doc.createElementNS(SVG_NS, "svg");
  svg.setAttribute("aria-hidden", "true");
  svg.style.cssText = "position:absolute;width:0;height:0;pointer-events:none";
  root.append(svg);
  const prefix = "op-browser-clip-" + ++nextClip + "-";
  let cached = "";
  overlay.setCanvasMask = (holes, bounds, sx, sy) => {
    const paths = holes.map((hole) => roundedHole(hole, bounds, sx, sy));
    const outer = `M0 0H${root.clientWidth}V${root.clientHeight}H0Z`;
    const key = paths.length ? outer + paths.join("") : "";
    if (key === cached) return;
    cached = key;
    const defs = paths.map((path, i) => {
      const clip = doc.createElementNS(SVG_NS, "clipPath");
      clip.id = prefix + i;
      const shape = doc.createElementNS(SVG_NS, "path");
      shape.setAttribute("d", outer + path);
      shape.setAttribute("clip-rule", "evenodd");
      if (i) shape.setAttribute("clip-path", `url(#${prefix}${i - 1})`);
      clip.append(shape);
      return clip;
    });
    svg.replaceChildren(...defs);
    root.style.clipPath = paths.length ? `url(#${prefix}${paths.length - 1})` : "";
  };
}
