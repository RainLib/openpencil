// Catalogue routes are validated in Rust before entering this transport.
export async function fetchShaderPoster(url, limit) {
  const response = await fetch(url, {
    credentials: "omit", redirect: "error", referrerPolicy: "no-referrer",
    signal: AbortSignal.timeout(12000),
  });
  if (!response.ok || response.url !== url ||
      response.headers.get("content-type")?.split(";")[0] !== "image/webp" ||
      Number(response.headers.get("content-length")) > limit || !response.body) {
    await response.body?.cancel().catch(() => {});
    throw new Error("Shader poster unavailable.");
  }
  const reader = response.body.getReader(), chunks = [];
  let length = 0;
  try {
    for (;;) {
      const {value, done} = await reader.read();
      if (done) break;
      length += value.byteLength;
      if (length > limit) throw new Error("Shader poster exceeds the size cap.");
      chunks.push(value);
    }
    const bytes = new Uint8Array(length);
    let offset = 0;
    for (const chunk of chunks) {
      bytes.set(chunk, offset);
      offset += chunk.byteLength;
    }
    return bytes;
  } finally {
    await reader.cancel().catch(() => {});
  }
}
