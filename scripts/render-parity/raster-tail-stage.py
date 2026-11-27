"""Instrument a *copy* of wasm-bindgen's JS snippets for raster-only FX-06 tracing."""

import argparse
from pathlib import Path
from shutil import copytree


def staged_source(site, name):
    matches = list((site / "pkg/snippets").glob(f"*/src/{name}"))
    if len(matches) != 1:
        raise ValueError(f"Expected one staged {name}, got {matches}")
    file = matches[0]
    source = file.read_text()

    def tap(anchor, replacement):
        nonlocal source
        if source.count(anchor) != 1:
            raise ValueError(f"Trace anchor no longer unique: {anchor!r}")
        source = source.replace(anchor, replacement)

    return file, tap, lambda: file.write_text(source)


def stage(original, output):
    copytree(original, output)
    _, tap, emit = staged_source(output, "op_ck_bridge.js")
    tap(
        "try { paint(); }\n      finally { surface = previous; canvas = previousCanvas; }",
        """const probe = globalThis.fxRasterTail;
      const armed = probe?.enter(raster);
      try { paint(); }
      finally {
        if (armed) probe.leave(raster);
        surface = previous;
        canvas = previousCanvas;
      }""",
    )
    emit()
    _, tap, emit = staged_source(output, "op_ck_texture_pipeline.js")
    tap(
        "  const stack = [];",
        """  const stack = [];
  // These taps are present only in the scratch evidence bundle.
  const probe = () => globalThis.fxRasterTail?.active ? globalThis.fxRasterTail : null;""",
    )
    tap(
        "      stack.push(capture);",
        """      probe()?.begin(capture, matrix, backdrop);
      stack.push(capture);""",
    )
    tap(
        "      inDeviceSpace(parent.canvas, () => parent.canvas.drawImage(image, x, y, paint));",
        """      probe()?.record('layer-end', target);
      probe()?.record('composite-before', parent, {child: target.traceLayer.id});
      inDeviceSpace(parent.canvas, () => {
        parent.canvas.drawImage(image, x, y, paint);
        probe()?.record('composite-after', parent,
          {child: target.traceLayer.id, ctm: parent.canvas.getTotalMatrix()});
      });""",
    )
    tap(
        "    const children = [];",
        """    probe()?.record('shader-before', target, {sksl, ctm: canvas.getTotalMatrix(), toDevice});
    const children = [];""",
    )
    tap(
        "        const child = image.makeShaderOptions",
        """        if (probe()) {
          const current = target.traceLayer.origin;
          const where = kind === 0 ? current : kind === 1
            ? [current[0] - target.x, current[1] - target.y] : [0, 0];
          probe().record('shader-input', target, {kind, childMatrix: matrix}, image, where);
        }
        const child = image.makeShaderOptions""",
    )
    tap(
        "      canvas.drawRect(rect(x, y, w, h), paint);",
        """      canvas.drawRect(rect(x, y, w, h), paint);
      probe()?.record('shader-after', target);
      probe()?.unclipped(target, rect(x, y, w, h), paint);""",
    )
    emit()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("original", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    stage(args.original, args.output)
