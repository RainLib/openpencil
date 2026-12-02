# R91 · Goodies Shader preview targets

Clicking the preview itself is an apply action in anonymous Pen. Before R91,
the same gesture in OpenPencil was a no-op, even with an eligible shape
selected. The only pointer apply target was the button over the large sample.

## Pre-change evidence

Both captures used fresh private headless Chrome profiles at 1298 × 1029 CSS
px, DPR 2, dark. The Pen sessions started at [the public editor](https://app.pen.dev/)
with **Sign In** and **Not synced** visible. Each used a newly drawn rectangle,
with no account or uploaded artwork. The OpenPencil sessions used a disposable
loopback daemon with the release Web package identified as `87f5d9a0b` in the
[R85–R88 verification](r85-r88-release/README.md). The daemon opened a copy of
[the existing two-fill fixture](fixtures/goodies-shader-shape.op).

| Test | Pen | OpenPencil before R91 |
| --- | --- | --- |
| Click inside a preview, away from the buttons | On **ASCII Echo → Shader only**, `(212.28, 621.29)` hit the image’s button. The gallery closed, the same rectangle stayed selected, and the apply notice named the sample and one layer. With reduced motion, the large preview at `(371.51, 269.16)` did the same. | Clicks at `(375, 345)` on the main Iridescent Glass sample and `(170, 622)` on its lower-left sample left the gallery open and both old fills unchanged. The separate Add Shader Fill button worked. |
| Edit and undo | Clicking the shader name above the rectangle exposed Rows. It changed `68 → 16 → 68` through a real edit and Undo. A second Undo removed the shader fill. Both motion preferences passed. | The Add button created a real `iridescent_glass` fill above both existing fills. Editing Sphere saved `[0.5, 0.5, 0.25, 1]` to the live document. Separate Undo steps restored the default and then the exact original fill stack, including its 80% opacity. Tab → Enter on the semantic Add button also applied and undid. |
| Preview while idle and hovered | Photos/posters could arrive before video. Once ready, the first visible clip advanced from `0.0705` to `0.6656` seconds without hovering it. The sampled tiles used posters with no video elements under reduced motion. | Compared two interior pixel regions, excluding the button, in each settled state. Main/secondary changed RGB bytes were `0/0` idle, `96339/0` on main hover, `98876/0` on secondary hover, and `0/0` after leaving. Under reduced motion the corresponding pairs were all `0/0`. |

In a separate anonymous Pen run, directly clicking the same **Shader only**
tile with no selection inserted a new example layer and selected it. This
change does not add example artwork or pretend that the three OpenPencil views
are different presets. [Pen’s shader-editing guide](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies)
describes the full gallery actions.

## Scoped behavior

- Direct activation of the large sample, **Shader only**, and **Detail** uses
  the existing guarded Add Shader Fill command for the eligible selection. The
  hovered tile owns the affordance and preview clock. Captions, gaps and
  clipped areas are not targets. R91 did not insert examples.
- OpenPencil keeps on-demand live SkSL rather than autoplaying all the visible
  tiles like Pen’s media gallery. Idle, clipped and reduced-motion samples do
  not request preview frames. Hover changes no authored state.
- The visual samples are alternative views of the same local preset, so
  Tab and the accessibility tree still expose one Add action per preset. No
  renderer, export path, general Inspector code, media assets, clipboard or
  Shader Effect action changed.

## Replay

The [replay](goodies_shader_tiles_replay.py) runs the public editor or an
already-built OpenPencil package, using Node 22+ and local Chrome (set
`OPENPENCIL_CHROME_BIN` if it is not found). Output goes to a disposable
directory. It neither builds nor connects to the shared user preview.

```sh
r91_dir=$(mktemp -d)
replay=docs/testing/goodies_shader_tiles_replay.py
PYTHONDONTWRITEBYTECODE=1 python3 "$replay" --pen --out "$r91_dir/pen"
PYTHONDONTWRITEBYTECODE=1 python3 "$replay" --pen --reduce --out "$r91_dir/pen-reduced"

# Point these at the coordinator's already-built server and bundle.
server=/absolute/path/to/op-host-web-server
bundle=/absolute/path/to/web-package
PYTHONDONTWRITEBYTECODE=1 python3 "$replay" --daemon "$server" --bundle "$bundle" --out "$r91_dir/local"
PYTHONDONTWRITEBYTECODE=1 python3 "$replay" --daemon "$server" --bundle "$bundle" --reduce --out "$r91_dir/local-reduced"
```

Pass `--baseline` for the original chip-only package. Without it, the replay
expects direct activation on both sample sizes and motion only in the hovered
preview region when reduced motion is off. The no-selection step now checks
[R123 example insertion](goodies-shader-example-r123.md) and its Undo against
the two-fill fixture before exercising the selected-shape R91 behavior.
Before-after screenshots and `receipts.json` stay outside the repo. The
[existing Goodies regression](goodies-asset-center.md) also covers narrow
scrolling, save, and reopen.

The integrated package passed both candidate Chrome replays. On main preview
hover, changed RGB byte counts in the two fixed interior regions were
`96090/0`. On the lower-left preview they were `0/20255`; the idle and exit
measurements were `0/0`. Reduced motion kept both samples unchanged in every
window. Real pointer and keyboard application, two-fill preservation,
parameter editing and separate Undo transactions passed. The third tile's
target and the viewport clipping are also covered in focused Rust tests.
These runs did not drive a physical touch screen or native desktop window.
[Normal replay](r91-goodies-shader-tiles/normal.json) ·
[Reduced motion replay](r91-goodies-shader-tiles/reduced.json)
