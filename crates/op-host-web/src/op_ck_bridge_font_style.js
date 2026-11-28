// The vendored CanvasKit typeface has no weight/style API. Read only OS/2's
// weight class and bold bit, using the first face as FreeType does for a TTC.
// Unknown faces never receive an extra outline.
function isLightFace(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (view.byteLength < 12) return false;
  let directory = 0;
  if (view.getUint32(0) === 0x74746366) { // 'ttcf'
    if (view.byteLength < 16 || view.getUint32(8) === 0) return false;
    directory = view.getUint32(12);
  }
  if (directory > view.byteLength - 12) return false;
  const count = view.getUint16(directory + 4);
  if (count * 16 > view.byteLength - directory - 12) return false;
  for (let i = 0; i < count; i++) {
    const table = directory + 12 + i * 16;
    if (view.getUint32(table) !== 0x4f532f32) continue; // 'OS/2'
    const offset = view.getUint32(table + 8);
    const length = view.getUint32(table + 12);
    if (length < 64 || length > view.byteLength - offset) return false;
    const weight = view.getUint16(offset + 4);
    const bold = (view.getUint16(offset + 62) & 0x20) !== 0;
    return weight > 0 && weight < 500 && !bold;
  }
  return false;
}

// Match the native single-weight fallback (jian-skia FontResolver and the
// native Skia text paint). CanvasKit exposes Fill and Stroke, but not native
// StrokeAndFill. The two passes share a layer for translucent ink so the
// outline never compounds the authored alpha.
export function createGlyphStyle(CK, getCanvas, setPaintStyle) {
  const lightFaces = new WeakSet();
  const stroke = new CK.Paint();
  const opacity = new CK.Paint();
  setPaintStyle(stroke, CK.PaintStyle.Stroke);
  stroke.setAntiAlias(true);

  function draw(t, x, y, font, fill, bold) {
    const canvas = getCanvas();
    if (!bold) { canvas.drawText(t, x, y, fill, font); return; }
    const color = fill.getColor();
    const alpha = color[3];
    if (alpha === 0) return;
    stroke.setStrokeWidth(font.getSize() * 0.06);
    if (alpha === 1) {
      stroke.setColor(color);
      canvas.drawText(t, x, y, fill, font);
      canvas.drawText(t, x, y, stroke, font);
      return;
    }
    opacity.setAlphaf(alpha);
    canvas.saveLayer(opacity, inkBounds(CK, t, x, y, font, stroke));
    try {
      color[3] = 1;
      stroke.setColor(color);
      fill.setAlphaf(1);
      canvas.drawText(t, x, y, fill, font);
      canvas.drawText(t, x, y, stroke, font);
    } finally {
      fill.setAlphaf(alpha);
      canvas.restore();
    }
  }

  return {
    remember(tf, bytes) { if (isLightFace(bytes)) lightFaces.add(tf); },
    bold: (tf, weight) => weight >= 600 && lightFaces.has(tf),
    width: (font, t, bold) => font.getGlyphWidths(font.getGlyphIDs(t))
      .reduce((sum, v) => sum + v, 0) * (bold ? 1.03 : 1),
    draw,
  };
}

// Bound the alpha layer to its ink instead of allocating a viewport-sized
// layer for each translucent run. The extra two units guard glyph rounding.
function inkBounds(CK, t, x, y, font, paint) {
  const ids = font.getGlyphIDs(t);
  const bounds = font.getGlyphBounds(ids, paint);
  const advances = font.getGlyphWidths(ids);
  let l = x, r = x, top = y, bottom = y;
  for (let i = 0; i < ids.length; i++) {
    const k = 4 * i;
    l = Math.min(l, x + bounds[k]);
    r = Math.max(r, x + bounds[k + 2]);
    top = Math.min(top, y + bounds[k + 1]);
    bottom = Math.max(bottom, y + bounds[k + 3]);
    x += advances[i];
  }
  return CK.LTRBRect(l - 2, top - 2, r + 2, bottom + 2);
}
