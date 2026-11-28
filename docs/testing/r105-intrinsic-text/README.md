# R105 · Professional Auto width measures the canvas paint

The existing professional scene measurement now consumes the same plain-run advance that CanvasKit and native Skia use to draw. An unconstrained Auto box takes the widest hard line, including fractional pixels. Its height counts all hard lines, including blank lines and a trailing newline, using the painter's existing pitch. For a resolved regular Inter face, the existing R29 Auto line box also supplies the pitch and first baseline for Auto width. Otherwise the current explicit multiplier or the painter's existing `1.2 × size` applies. Font selection and fallback are unchanged.

See the [combined Web report](../r103-r106-release/README.md) for candidate results, including the byte-matched public Inter control and the R104 regression.

The dimensions go into the per-root layout clone and the harvested scene rect. Taffy still positions the nodes. Its pixel rounding does not replace the fractional advance, which can otherwise make shrink-to-fit spuriously scale the text down. None of this changes the canonical document. The existing Fixed size action writes the exact live dimensions, and one Undo restores Auto without numeric axes. Fixed text still uses its existing layout and paint rules. The existing scene invalidation on font registration and normal document revisions covers font-ready and edited text.

## Verified reference and baseline

The baseline replay used the existing web package, a private Chromium profile, an ephemeral daemon port and a scratch copy of the fixture. DevTools traced the advance consumed by the real CanvasKit/Canvas2D draw calls and withheld the regular Inter request until after measuring the fallback. The matched-font lane fed the exact 874,708-byte public Pen Inter TTF to the ordinary OpenPencil font registration path and verified the registered SHA-256. It did not replace any package files or change the paint algorithm. Fixed size and Undo were real clicks and keystrokes. The edit was a canvas double-click, typed text and Enter keys, followed by a real Save. Disk had the edited content, unchanged font authorship and neither automatic axis written. The unchanged Wasm hash and measurements are in [baseline.json](baseline.json).

| 16 px case | Baseline Frozen W × H | Observed advance × paint pitch total, the new assertion |
| --- | ---: | ---: |
| Unauthored `Text for alignment` | 167 × 21 | 130.09375 × 19.2 |
| Explicit Inter before registration | 167 × 21 | 130.09375 × 19.2 |
| Explicit Inter, exact public TTF registered | 167 × 21 | 138 × 19 |
| Same Inter file at authored W68, Auto height control | 68 × 38 | 68 × 38, unchanged |
| Four hard lines, two blank | 241 × 83 | 194.921875 × 76.8 |
| After typing a wider line and one blank line | 371 × 62 | 283.6171875 × 57.6 |

The new equality assertions were **not run on a rebuilt candidate** in this dispatch. The Rust unit tests cover exact subpixel scene size, hard lines, fallbacks, styles, scoping, cache invalidation and changed content. They are staged for the integration build owner. Native Skia and CanvasKit source use their own paint metrics, but the changed native raster path was not executed here. Changed-file formatting, diff cleanliness, the line cap and the text measurement guard passed. The duplication guard requires `vendor/jian` populated in the integration worktree.

## Scope and remaining Pen differences

- Explicit `textGrowth: auto` with no stored dimensions, min/max bounds or axis constraints. The existing collection walk covers page roots and descendants of explicitly `layout: none`, fixed-size, non-component frames. It does not extend to Groups, Rectangle containers, tabs, hugging or flow layout, instances, breakpoint frames, or runtime bindings. Normal reading mode, authored geometry, Preview and export keep their existing paths.
- One nonblank plain ASCII run style with hard LF breaks. Weight, italic, explicit leading and the painter's default size use the same paint settings. Rich runs, non-ASCII and control characters, text/family/size/weight tokens, tracking, and multiline justification that can draw glyph by glyph are outside the new path. The existing fixed-width Auto-height route retains its prior wrap budget and scope. Legacy missing growth and Auto text with stored axes remain unchanged.
- In the public Pen audit after Inter loaded, Auto was **138 × 22** and W68 was **68 × 57**. On OpenPencil the system default still draws **130.09375 px**, so a future Pen-style default for **new** text would need to account for the **7.90625 px** difference. The exact public Inter file produced a **138 px** advance in this one matched control, but its 19 px regular line pitch is not Pen's 22 px single-line Auto box. At W68 the existing OpenPencil wrapper keeps the 73 px `alignment` token on one line and paints two lines. The Pen screenshot breaks it into `alignme` and `nt`, making three lines at 19 px each. A font default would not fix the Auto-box/leading distinction or the long-word break. Matching one advance on the same bytes is not typography parity.

## Exact replay

Use an already built CanvasKit package and daemon. The optional font file must match the recorded Pen response. Without it, the script tests the original bundled Inter and reports its actual hash separately. The script never writes to the served package and edits only a disposable document on a random port.

```sh
scratch=$(mktemp -d)
curl --fail --silent --show-error \
  https://fonts.gstatic.com/s/inter/v20/UcCo3FwrK3iLTfvlaQc78lA2.ttf \
  -o "$scratch/Inter-from-Pen.ttf"

OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/op-host-web-server \
OPENPENCIL_R105_PUBLIC_INTER="$scratch/Inter-from-Pen.ttf" \
  node docs/testing/r105-intrinsic-text/replay.mjs /absolute/path/to/baseline-package "$scratch/baseline" --observe

OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/op-host-web-server \
OPENPENCIL_R105_PUBLIC_INTER="$scratch/Inter-from-Pen.ttf" \
  node docs/testing/r105-intrinsic-text/replay.mjs /absolute/path/to/candidate-package "$scratch/candidate"
```

Each run emits a JSON receipt and pre-Fixed selection screenshots. Compare the actual font source, line baselines, line contents and exact dimensions in the JSON. The verifying lane rejects the baseline even when the pixels for the text itself already look correct.
