// Sample the whole output device pixel at its centre when the editor canvas
// is supersampled. Blending different subpixels and then averaging would
// soften a line and brighten its crossing, even for an opaque solid backdrop.
const DISPLAY_SAMPLE_SKSL = `
uniform shader coverage;
uniform float displayScale;
half4 main(float2 p) {
  return coverage.eval((floor(p * displayScale) + 0.5) / displayScale);
}`;

function displayUniforms(names, values, arities, scale) {
  if (!Number.isFinite(scale) || scale <= 0) return null;
  const index = names.indexOf('physicalScale');
  if (index === -1 || arities[index] !== 1) return null;
  let offset = 0;
  for (let i = 0; i < index; i++) offset += arities[i];
  if (!(values[offset] > scale)) return null;
  const adjusted = values.slice();
  adjusted[offset] = scale;
  return adjusted;
}

// Draw an internal coverage shader with a fixed, destination-aware blender.
// The bridge uses its sRGB working target and passes the current SkCanvas.
export function createAdaptiveContrastMaskPainter(CK, makeMask, blenderSksl, displayScale) {
  // Like the source shader cache, keep failed compiles as well as successes.
  let effect, displayEffect;
  const blenderUniforms = new Float32Array(1);
  const samplingUniforms = new Float32Array(1);
  return (canvas, x, y, w, h, maskSksl, names, values, arities, opacity) => {
    if (!(opacity > 0 && opacity <= 1 && w > 0 && h > 0)
        || ![x, y, x + w, y + h].every(Number.isFinite)) return false;
    let blender, mask, displayMask, paint, bounds;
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
        const scale = displayScale?.();
        const adjusted = displayUniforms(names, values, arities, scale);
        mask = makeMask(maskSksl, names, adjusted ?? values, arities, x, y, w, h);
        if (!blender || !mask) return false;
        if (adjusted) {
          if (displayEffect === undefined) {
            displayEffect = null;
            displayEffect = CK.RuntimeEffect.Make(DISPLAY_SAMPLE_SKSL, () => {}) || null;
          }
          if (!displayEffect) return false;
          samplingUniforms[0] = scale;
          displayMask = displayEffect.makeShaderWithChildren(samplingUniforms, [mask]);
          if (!displayMask) return false;
        }
        paint = new CK.Paint();
        paint.setAntiAlias(true);
        paint.setShader(displayMask ?? mask);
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
      displayMask?.delete();
      mask?.delete();
      blender?.delete();
    }
  };
}

export function adaptiveContrastMaskFactory() {
  return createAdaptiveContrastMaskPainter;
}
