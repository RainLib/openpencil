// Measure the flat icon background without counting the title or the bubble glyph.
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

export function emptyReviewCircle(base64, [left, top, right], dpr, color) {
  const image = screenPng(base64);
  const center = (left + right) / 2;
  const bounds = [image.width, image.height, -1, -1];
  let solidPixels = 0;
  for (let y = Math.floor((top + 100) * dpr); y < Math.ceil((top + 153) * dpr); y++) {
    for (let x = Math.floor((center - 21) * dpr); x < Math.ceil((center + 21) * dpr); x++) {
      const pixel = image.pixel(x, y);
      if (!color.every((value, i) => pixel[i] === value)) continue;
      solidPixels++;
      bounds[0] = Math.min(bounds[0], x);
      bounds[1] = Math.min(bounds[1], y);
      bounds[2] = Math.max(bounds[2], x + 1);
      bounds[3] = Math.max(bounds[3], y + 1);
    }
  }
  return {bounds: bounds.map(n => n / dpr), solidPixels, color};
}
