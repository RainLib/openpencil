// Draw an internal coverage shader with a fixed, destination-aware blender.
// The bridge uses its sRGB working target and passes the current SkCanvas.
export function createAdaptiveContrastMaskPainter(CK, makeMask, blenderSksl) {
  // Like the source shader cache, keep failed compiles as well as successes.
  let effect;
  const blenderUniforms = new Float32Array(1);
  return (canvas, x, y, w, h, maskSksl, names, values, arities, opacity) => {
    if (!(opacity > 0 && opacity <= 1 && w > 0 && h > 0)
        || ![x, y, x + w, y + h].every(Number.isFinite)) return false;
    let blender, mask, paint, bounds;
    try {
      try {
        if (effect === undefined) {
          effect = null;
          if (typeof CK.RuntimeEffect?.MakeForBlender === 'function'
              && typeof CK.Paint?.prototype?.setBlender === 'function') {
            effect = CK.RuntimeEffect.MakeForBlender(blenderSksl, () => {}) || null;
          }
        }
        if (!effect) return false;
        // Keep opacity in a float uniform, not the quantized Paint alpha.
        blenderUniforms[0] = opacity;
        blender = effect.makeBlender(blenderUniforms);
        mask = makeMask(maskSksl, names, values, arities, x, y, w, h);
        if (!blender || !mask) return false;
        paint = new CK.Paint();
        paint.setAntiAlias(true);
        paint.setShader(mask);
        paint.setBlender(blender);
        bounds = CK.LTRBRect(x, y, x + w, y + h);
      } catch (_error) {
        return false;
      }
      // Only setup failures return false. Do not fall back after a draw.
      canvas.drawRect(bounds, paint);
      return true;
    } finally {
      paint?.delete();
      mask?.delete();
      blender?.delete();
    }
  };
}

export function adaptiveContrastMaskFactory() {
  return createAdaptiveContrastMaskPainter;
}
