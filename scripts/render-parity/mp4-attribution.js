// Opt-in evidence tap for the mounted editor, not part of the product bundle.
// Product capture returns the original readPixels result. The separately
// named control replaces only that return value, with a fixed RGBA sequence.
const WIDTH = 384;
const HEIGHT = 240;
const COUNT = 13;
const STRIDE = WIDTH * HEIGHT * 4;
let active;

export async function prepare(control = false) {
  if (active) throw new Error('Finish the previous MP4 evidence capture first');
  if (!window.fx) throw new Error('The offline editor did not mount');
  const CK = await window.CanvasKitInit();
  const source = control ? await fetch('/mp4-control.rgba', { cache: 'no-store' }) : null;
  if (source && !source.ok) throw new Error('The native readback trace is missing');
  const input = source && new Uint8Array(await source.arrayBuffer());
  if (input && input.length !== COUNT * STRIDE) throw new Error('Wrong control input length');

  const raw = new Uint8Array(COUNT * STRIDE);
  const readback = new Uint8Array(COUNT * STRIDE);
  const fed = control && new Uint8Array(COUNT * STRIDE);
  const makeRaster = CK.MakeRasterDirectSurface;
  const file = control ? 'web-encoder-on-native.mp4' : 'web-mount.mp4';
  const previousDownloads = fx.downloads.length;
  const previousMotionRequests = fx.motionRequests.length;
  let index = 0;
  let surface;
  CK.MakeRasterDirectSurface = function(info, memory, rowBytes) {
    const raster = makeRaster.call(CK, info, memory, rowBytes);
    if (!raster || surface || info.width !== WIDTH || info.height !== HEIGHT || rowBytes !== WIDTH * 4) {
      return raster;
    }
    surface = {
      width: info.width, height: info.height, rowBytes,
      rgba8888: info.colorType === CK.ColorType.RGBA_8888,
      premul: info.alphaType === CK.AlphaType.Premul,
      gpu: raster.reportBackendTypeIsGPU(),
    };
    let snapshot = raster.makeImageSnapshot.bind(raster);
    const tap = (...args) => {
      const image = snapshot(...args);
      // The reference mask harness taps the first snapshot. It temporarily
      // resets this property to the real method, so keep our full trace tap.
      if (raster.makeImageSnapshot !== tap) {
        snapshot = raster.makeImageSnapshot.bind(raster);
        raster.makeImageSnapshot = tap;
      }
      const read = image.readPixels.bind(image);
      image.readPixels = (...readArgs) => {
        const pixels = read(...readArgs);
        const info = readArgs[2];
        if (!pixels || pixels.length !== STRIDE || index >= COUNT ||
            info.colorType !== CK.ColorType.RGBA_8888 || info.alphaType !== CK.AlphaType.Unpremul) {
          throw new Error('Unexpected product MP4 readback size or count');
        }
        const offset = index++ * STRIDE;
        raw.set(memory.toTypedArray(), offset);
        readback.set(pixels, offset);
        if (!control) return pixels;
        const fixed = input.subarray(offset, offset + STRIDE);
        fed.set(fixed, offset);
        return fixed;
      };
      return image;
    };
    raster.makeImageSnapshot = tap;
    return raster;
  };
  fx.captureNext(file);
  active = async () => {
    try {
      const download = fx.downloads.slice(previousDownloads).find(item => item.saved === file);
      if (!download || index !== COUNT) throw new Error(`No complete ${file} (${index} frames)`);
      if (!surface.rgba8888 || !surface.premul || surface.gpu ||
          fx.motionRequests.length !== previousMotionRequests) {
        throw new Error('Expected local premultiplied CanvasKit raster, not API or GPU output');
      }
      const metadata = {
        file, frameCount: index, surface, download, motionRequests: fx.motionRequests,
        input: control ? 'native-readback.rgba' : 'unmodified product readPixels',
        userAgent: navigator.userAgent,
      };
      const json = JSON.stringify(metadata, null, 2);
      if (control) {
        await fx.save('web-fed-native.rgba', fed);
        await fx.save('web-fed-native.json', json);
      } else {
        await fx.save('web-raster.rgba', raw);
        await fx.save('web-readback.rgba', readback);
        await fx.save('web-readback.json', json);
      }
      return metadata;
    } finally {
      CK.MakeRasterDirectSurface = makeRaster;
      active = undefined;
    }
  };
  return file;
}

export function finish() {
  if (!active) throw new Error('No MP4 evidence capture is armed');
  return active();
}
