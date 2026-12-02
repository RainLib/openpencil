# R86 · Light floating canvas tools

In the public Pen editor, the selected Move and Scale buttons rest on the same `#fafafa` fill as the rail. Their outline carries the selection until the pointer enters, when the fill becomes `#f4f4f5`. OpenPencil's release baseline used a solid grey selection even at rest. R86 changes those paints and the selector's contrast without moving any control or rerouting a tool.

## Live measurements and evidence

Chrome 158.0.8127.37 on macOS, 1298 × 1029 and 820 × 900 with DPR 2. One fresh anonymous Pen tab opened an empty `untitled.pen`, went offline, and selected Light from visible Settings. A separate fresh profile drove the root's unmodified CanvasKit package (`8ee5a3196`, Wasm SHA-256 `2ea71dc2a7c34ae0b4750e7dd52f7339306543149d407d73adb57ae60bc518f2`) against a private loopback daemon and an empty synthetic document. Both ran the same real pointer and keyboard sequence. [Measured RGB, rectangles, trusted inputs, image hashes and narrow glyph masks](evidence/measurements.json)

| Same pixels at both widths | Release baseline | Pen, targeted by this change |
| --- | --- | --- |
| Rail body and quiet gap | `#ffffff` | `#fafafa` |
| Rail and selected button outline | `#d8d8da` | `#e4e4e7` |
| Selected Move or Scale, idle / hovered | `#e4e4e7` / `#e4e4e7` | `#fafafa` / `#f4f4f5` |
| Frame hover | `#f0f0f0` | `#eeeeee` |
| Open Move Tools chevron wash | `#f0f0f0` | `#f4f4f5` |
| Main tool ink / Sidebar ink | `#1d1d1f` / `#68686d` | `#27272a` / `#020202` |
| Move Tools body / inside edge | `#ffffff` / `#eaeaeb` | `#ffffff` / `#e4e4e7` |
| Move Tools hover / glyph ink | `#e0e0e0` / `#1d1d1f` | `#f4f4f5` / `#71717a` |

At 820 × 900, the Move contour measured 13 × 13 CSS px in Pen and 12.5 × 12.5 in the release. Normalized ink areas were 37.42 versus 35.14 CSS px² for Move, 44.00 versus 41.51 for the flat-ended Frame, and 6.36 versus 7.93 for the disclosure chevron. Scale already matched the 13 × 13 px outline and closely matched area (57.99 versus 57.88). The light rail and light selector now share the wider Move glyph and keep the Scale shape. The light Frame, Hand, Text, Variables, split chevrons, and selector check use local optical adjustments. The dark palette, dark glyphs, global theme and icon catalog are unchanged.

| Actual capture | Pen | OpenPencil before R86 |
| --- | --- | --- |
| Wide, Move | [Pen](evidence/pen-light-wide-move.png) | [Baseline](evidence/baseline-light-wide-move.png) |
| Wide, Scale after K | [Pen](evidence/pen-light-wide-scale.png) | [Baseline](evidence/baseline-light-wide-scale.png) |
| Wide, hovered Frame | [Pen](evidence/pen-light-wide-frame-hover.png) | [Baseline](evidence/baseline-light-wide-frame-hover.png) |
| Narrow, Move | [Pen](evidence/pen-light-narrow-move.png) | [Baseline](evidence/baseline-light-narrow-move.png) |
| Narrow, Scale row hovered | [Pen](evidence/pen-light-narrow-menu-scale-hover.png) | [Baseline](evidence/baseline-light-narrow-menu-scale-hover.png) |

Both live captures put the closed rail at `(8,312.5,36,404)` / `(8,248,36,404)` and shifted it +386 px when opening Sidebar. All thirteen slots agreed, with Pen's Sticky Note occupying the position of OpenPencil's real Comment mode. The quiet gap at rail-relative `(18,90)` and gutter at `(2,62)` left the rail raster identical and activated no control. A gap click with Scale armed kept Scale active. Real K/V and pointer selection both switched tools, Move Tools and Primitives were independent, and Escape returned focus to each disclosure. Pointer selection of Scale also returned focus to Move Tools. OpenPencil's document matched its initial JSON content.

## Integration replay

Use the already built package and daemon from the integration worktree. The worker only ran the Pen and baseline captures, formatting and script checks. The following verifies the rebuilt candidate, including both light widths and pixel equality for seven dark rail/selector regions at each width. It also checks the narrower glyph masks for closer coverage. Neither script builds anything or opens the live preview.

```sh
proof="$(mktemp -d)"
OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server" \
  node docs/testing/r86-light-tool-rail/replay.mjs product "$proof/candidate" "$PWD/target/web-package"
node docs/testing/r86-light-tool-rail/evidence.mjs verify \
  docs/testing/r86-light-tool-rail/evidence/measurements.json "$proof/candidate"
```

To capture fresh public reference evidence, run `node docs/testing/r86-light-tool-rail/replay.mjs pen "$(mktemp -d)/pen"`. Use `evidence.mjs record PEN_DIR BASELINE_DIR SUMMARY.json` to compare or store two completed runs. `OPENPENCIL_CHROME_BIN` can select the Chrome executable.

The canvas behind the rail stays `#f3f3f3` in OpenPencil versus `#f6f6f6` in Pen. The shell layout, native focus ring and tooltip, menu content, and application semantics are out of scope, as is Pen's outer CSS popup shadow. Matching inset swatches and glyph coverage do not imply identical antialiasing at the wide half-pixel origin or whole-window parity. Numeric Scale in the Inspector is a separate slice.
