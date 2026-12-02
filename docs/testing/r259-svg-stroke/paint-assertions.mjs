import assert from 'node:assert/strict';

export const orange = [242, 73, 25];
export const cssFill = [221, 101, 31];
export const cssStroke = [100, 25, 230];
export const anchors = [[7, 147, 127], [111, 51, 188]];
export const difference = (actual, expected) => Math.max(...expected.map((v, i) => Math.abs(v - actual[i])));

export function findNode(root, name) {
  if (root?.name === name) return root;
  for (const child of root?.children ?? []) {
    const found = findNode(child, name);
    if (found) return found;
  }
}

export function readEditable(frame) {
  return {
    dashed: findNode(frame, 'inherited-dash'),
    styled: findNode(frame, 'css-color'),
  };
}

export function assertEditable(frame) {
  const {dashed, styled} = readEditable(frame);
  assert.equal(dashed?.type, 'path');
  assert.equal(dashed.stroke?.thickness, 8);
  assert.deepEqual(dashed.stroke.dashPattern, [12, 10]);
  assert.equal(dashed.stroke.cap, 'round');
  assert.equal(dashed.stroke.join, 'bevel');
  assert.equal(dashed.stroke.fill[0].color.toLowerCase(), '#f24919');
  assert.equal(dashed.stroke.dashOffset ?? 0, 0);
  assert.equal(styled?.type, 'path');
  assert.equal(styled.fill[0].color.toLowerCase(), '#dd651f');
  assert.equal(styled.stroke?.thickness, 4);
  assert.equal(styled.stroke.fill[0].color.toLowerCase(), '#6419e6');
  return {dash: dashed.stroke, css: {fill: styled.fill, stroke: styled.stroke}};
}

// origin and scale are in actual image pixels. Returned bands are in the
// authored SVG's coordinates so the zero phase is comparable across zooms.
export function dashBands(png, origin, scale, color = orange) {
  const [ox, oy] = origin;
  const [sx, sy] = scale;
  const row = Math.floor(oy + 112 * sy);
  const end = Math.round(ox + 145 * sx);
  const ranges = [];
  let open;
  for (let x = Math.round(ox + 12 * sx); x <= end; ++x) {
    const ink = x < end && difference(png.pixel(x, row), color) <= 3;
    if (ink && open === undefined) open = x;
    if (!ink && open !== undefined) {
      ranges.push([(open - ox) / sx, (x - ox) / sx]);
      open = undefined;
    }
  }
  return ranges;
}

export function assertBands(actual, expected, tolerance) {
  assert.equal(actual.length, expected.length, `${JSON.stringify(actual)} != ${JSON.stringify(expected)}`);
  actual.forEach((band, i) => band.forEach((v, j) => {
    assert(Math.abs(v - expected[i][j]) <= tolerance, `dash ${i} edge ${j}: ${v} vs ${expected[i][j]}`);
  }));
}

export function readPaint(png, origin, scale) {
  const pixel = (x, y) => [...png.pixel(Math.floor(origin[0] + x * scale[0]), Math.floor(origin[1] + y * scale[1]))];
  return {
    dash: dashBands(png, origin, scale),
    cssFill: pixel(175, 115),
    cssStroke: pixel(158, 115),
    cssMarker: pixel(161, 160),
    smilMarker: pixel(27, 160),
  };
}

export function assertPaint(reading, dash, tolerance = 1) {
  assertBands(reading.dash, dash, tolerance);
  for (const [name, rgb] of Object.entries({cssFill, cssStroke, cssMarker: [231,162,12], smilMarker: [20,135,227]})) {
    assert(difference(reading[name], rgb) <= 3, `${name}: ${reading[name]} vs ${rgb}`);
  }
}
