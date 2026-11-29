// Infer each window's actual camera from authored landmarks, then sample the
// design at matching document locations. No browser-only state or input hook.
import assert from 'node:assert/strict';
import {screenPng} from '../../../../tools/replay-editor-pixels.mjs';

export function measureAuthoredCut(base64) {
  const png = screenPng(base64);
  function landmark(expected) {
    let nx = 0, ny = 0, count = 0;
    for (let y = 110; y < png.height - 40; y++) {
      for (let x = 0; x < png.width; x++) {
        const rgb = png.pixel(x, y);
        if (!near(rgb, expected)) continue;
        nx += x;
        ny += y;
        count++;
      }
    }
    assert.ok(count > 40, 'exact authored landmark missing: ' + expected);
    return [nx / count, ny / count];
  }
  const first = landmark([250, 219, 30]);
  const last = landmark([30, 216, 250]);
  const sx = (last[0] - first[0]) / 380;
  const sy = (last[1] - first[1]) / 240;
  assert.ok(sx > 0.3 && sy > 0.3 && Math.abs(sx - sy) < 0.02, 'artboard camera');
  const sample = (x, y) => [...png.pixel(
    Math.round(first[0] + (x - 20) * sx), Math.round(first[1] + (y - 20) * sy),
  )];
  const samples = {
    padded: sample(90, 122),
    inside: sample(109, 122),
    emptyLeft: sample(74, 122),
    emptyAbove: sample(108, 105),
  };
  return {raster: [png.width, png.height], devicePixelsPerDocumentUnit: [sx, sy], samples};
}

export function assertAuthoredCut({samples}) {
  for (const name of ['padded', 'inside']) {
    assert.ok(near(samples[name], [255, 51, 191]), name + ' must sample the earlier green cut: ' + samples[name]);
  }
  for (const name of ['emptyLeft', 'emptyAbove']) {
    assert.ok(near(samples[name], [16, 21, 35]), name + ' must retain the original canvas: ' + samples[name]);
  }
}

function near(actual, expected) {
  return expected.every((v, i) => Math.abs(v - actual[i]) <= 3);
}
