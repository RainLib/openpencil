// Decode a user-picked local raster before replacing a working sampler.
// The Blob copies the wasm view before the first await. Neither this check
// nor the committed data URL performs an upload.
export async function decodeShaderImage(bytes, mime) {
  let bitmap;
  try {
    bitmap = await createImageBitmap(new Blob([bytes], { type: mime }));
    return bitmap.width > 0 && bitmap.height > 0;
  } catch {
    return false;
  } finally {
    bitmap?.close();
  }
}
