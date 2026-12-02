# R112 · Pen's effective width for emergency wrapping

Pen retains the exact fractional W in its Inspector and selection outline, but lays out this text against **`ceil(W)` document pixels**, using shaped advances. The decisive pair is `alignment` at W68 and W68.01. Both resolve to H38, but W68 shows `alignme / nt` and W68.01 already shows `alignmen / t`. The visible edit box is 68 px and 69 px wide respectively. At W74 and W74.01 the same control goes from `alignmen / t` (H38) to `alignment` (H19), and the visible edit box at W74.01 is 75 px wide. W67.99 and W73.99 still behave like W68 and W74, not like the next integer. This is a break-budget snap, not added padding, an ink-edge check or a constant inset.

## What was measured

The guest scratch starts empty and signed out. The first text insertion allows only public Inter GETs, then the tab goes offline. The actual 874,708 byte Inter TTF response and the face registered through the OpenPencil package both have SHA-256 `0be2399ea925f1f83ff974764761da9860ec50742ed29a5d4c1ffd0c5c7ac3a8`. The table says 2048 units per em, default `opsz` 14 and default `wght` 400. The 22 fresh samples and 99 fixed-width observations were authored after font readiness at 100% canvas scale and Chrome DPR 2. W, font size and `1px` tracking were entered in the actual Inspector. Fixed-mode W was editable and H stayed read-only Auto. Auto width had both inputs read-only. Physical key events moved the caret in the visible inline editor opened by a double-click, and DOM ranges recorded the caret stops and edit box. The colored selection was removed before scanning white ink. These are observable fields and pixels, not access to Pen's source or an authenticated document.

| Warm Inter 16 px | Pen Auto W×H | Pen caret end | Pen ink right edge | Current OpenPencil paint advance |
| --- | ---: | ---: | ---: | ---: |
| `alignme` | 60×19 | 59.34375 | 58.5 | 59 |
| `alignmen` | 69×19 | 68.796875 | 67.5 | 68 |
| `alignment` | 75×19 | 74.03125 | 73.5 | 73 |
| `a` | 9×19 | 8.984375 | 8 | 9 |
| `n` | 10×19 | 9.453125 | 8.5 | 9 |
| `t` | 6×19 | 5.234375 | 5 | 5 |
| `nt` | 15×19 | 14.6875 | 14.5 | 14 |
| `AV` | 21×19 | 20.984375 | 20.5 | 22 |
| `office` | 44×19 | 43.15625 | 42.5 | 44 |

The relevant distinction is **shaping plus the default optical axis**. All caret stops in `alignment` match the default `hmtx` advances at 16 px. This does not hold for `AV` and `office` as unshaped sums (22.078125 and 43.78125). The visible inline CSS reports `font-optical-sizing: none` and normal kerning. Detached Chrome at automatic optical sizing and the active CanvasKit `CK.Font` paint metrics both miss some boundaries. The byte-matched, hinting-disabled CanvasKit Paragraph with its whole-pixel rounding hack disabled reproduces the shaped advances and the break ranges when given `ceil(W)`. Neither Pen's backend nor the glyph rasterization has to be assumed to be that implementation.

| Independent holdout | Pen W×H and painted lines |
| --- | --- |
| `Go alignment` | 38×76 `Go / align / men / t` → 38.01×57 `Go al / ignm / ent` |
| `Go occupation` | 48×57 `Go oc / cupati / on`, 69×38 `Go occu / pation`, 75×57 `Go / occupatio / n`, 88×38 `Go / occupation` |
| `re-alignment` | 68×38 `re-align / ment`, 88×38 `re- / alignment` |
| `Studio notes` | 94×38 `Studio / notes` → 94.01×19 `Studio notes` |
| `AV` and `office` | 20×38 `A / V` → 20.01×19 `AV`, and 43×38 `offic / e` → 43.01×19 `office` |
| `alignment`, 24 px | 103×58 `alignme / nt` → 103.01×58 `alignmen / t`, 111×58 `alignmen / t` → 111.01×29 `alignment` |
| `alignment`, 16 px and tracking `1px` | Caret end moves from 74.03125 to 83.03125. 83×38 `alignmen / t` → 83.01×19 `alignment`. A single `n` advances exactly 1 px more with the same ink width. |

Space and hyphen breaks are available before an emergency split. The remaining space on a preceding line can take part of an overlong word (`Go al`), but not every partial prefix gets used (`Go` alone at W38). `Go occupation` adds a line between W69 and W75 as its exact break sequence changes. These controls reject both “always start the long word on the next line” and “always fill the rest of the current line.” The code reuses the measured solver's ranges instead of encoding either shortcut.

The 16 px pitch is still 19 px and the 24 px pitch is 29 px. R108 established the first 16 px baseline at +16 and the 3 px below the last baseline, along with visible OpenPencil overflow at W68 rather than a hidden third line. The scope is the freeform editor scene, not masked or clipped frames. The raw-width Paragraph solves the integer examples but fails the fractional holds. It does **not** explain the one-pixel jump in the observed edit box. The matched-face cold Inspector value **138×22** is separate from the already updated selected outline **137×19**. Fresh, warmed Auto reads **137×19** for `Text for alignment`, whereas the baseline R105 path is **138×19**. The remaining single-line width difference is independent and not a reason to add leading or switch default fonts.

## Source change and verification scope

For a freeform professional Text node with numeric W, Auto height and leading, one left-aligned regular/upright Inter run and no tracking, the host gets shaped line ranges from the same resolved, covering face. This path is limited to ASCII letters, digits, spaces and hyphens. It opts in only if a range boundary actually splits an alphanumeric token. Both the live height and the canvas painter consume those exact validated byte ranges. Selection, click-to-caret on native and visual-line keys share them. Glyph painting and horizontal caret advances still use OpenPencil's current backend, so this is not glyph or caret-affinity parity. A pending IME string cannot consume a committed string's ranges. Normal text input rebuilds the plan from the new source string. The snapped budget stays transient and the exact authored W and absent H survive Save and Fixed size/Undo.

Ordinary word and hyphen breaks with no emergency stay on the legacy route, even when Pen picks a different ordinary break (e.g. W92 `Studio notes` and W88 `re-alignment`). Fractional cases that no longer need an emergency break keep the legacy height path too. Fixed size captures the live W/H and Undo restores Auto height. Once H is explicit its wrapping is outside this patch. The R112 baseline Inspector stripped the decimal point (trusted `67.99` input authored `6799`), so this replay seeds decimal widths in a copied `.op` and uses the real Inspector for the integer widths. R116 later exercised decimal typing directly. This deliberately does not change Auto width, tracking, explicit heights or leading, hard newlines, mixed fonts or scripts, punctuation beyond ASCII hyphen, unresolved fonts or fallbacks, constrained nodes, flow, Preview or export. A useful next discriminant for broader scope is to repeat the same `W`/`W+.01` pair under a different DPR and zoom with non-Latin shaped clusters, and compare the visible edit box, exact byte boundaries and raster independently before widening the gate.

The pinned baseline is the R103–R106 package, Wasm SHA-256 `037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0`. The metric replay also exercised the new bridge's range method **in memory** against its actual CanvasKit and passed the before/after hash check. That is a bridge check, not a new Wasm/native build. The live Chrome baseline produced 40 rows, including actual input/Undo and five copied decimal fixtures. A concurrent package replacement triggered the final file-integrity guard, so there is no final `saved` block in that receipt. The early R105 regression and in-memory bridge runs against the pin both completed with the unchanged hash. The candidate replay checks exact drawn line strings, including trailing space ownership, two sizes, fractional transitions, an actual typed remeasure, ordinary-wrap controls, R105 intrinsic width, one Undo and saved axes. The build owner still needs to run it on a compiled candidate and run the Rust unit and R29/R104 regressions. No Cargo, Wasm or native build was run here.

## Replay

The raw receipts and PNG clips from this dispatch are `/tmp/op-r112.UVXWgG/pen-final/`, `/tmp/op-r112.UVXWgG/bridge-verified/` and `/tmp/op-r112.UVXWgG/op-verified-baseline/`. The separate R105 baseline replay passed at `/tmp/op-r112.UVXWgG/r105-regression/receipt.json`. [Compact measured receipt](observed.json)

From this worktree root, set `BASE` to an immutable copy of the pinned web package and `OPENPENCIL_REPLAY_DAEMON` to the existing `op-host-web-server` binary. Set `CANDIDATE` to the build owner's package when available. `OPENPENCIL_CHROME_BIN` can select another local Chrome. The harness opens only a private ephemeral daemon with a copied fixture and uses disposable Chrome profiles. To regenerate the committed partial baseline receipt from the raw files above, append its observed final hash `d056a968d866f5c277158141571ca17125b755913b15bf2c44add209d6fca281` to the `compact.mjs` command.

```sh
out=$(mktemp -d /tmp/op-r112.XXXXXX)
node docs/testing/r112-wrap-metric/pen.mjs "$out/pen"
node docs/testing/r112-wrap-metric/op-metrics.mjs "$BASE" "$out/pen/inter.ttf" \
  "$out/metrics" crates/op-host-web/src/op_ck_bridge.js
node docs/testing/r108-long-word-wrap/openpencil.mjs "$BASE" "$out/pen/inter.ttf" \
  "$out/baseline" --r112 --observe
node docs/testing/r112-wrap-metric/compact.mjs "$out/pen/pen.json" \
  "$out/metrics/op-metrics.json" "$out/baseline/openpencil.json" > "$out/observed.json"
node --test docs/testing/r112-wrap-metric/evidence.test.mjs docs/testing/r108-long-word-wrap/evidence.test.mjs

node docs/testing/r108-long-word-wrap/openpencil.mjs "$CANDIDATE" "$out/pen/inter.ttf" \
  "$out/candidate" --r112
OPENPENCIL_R105_PUBLIC_INTER="$out/pen/inter.ttf" node docs/testing/r105-intrinsic-text/replay.mjs \
  "$CANDIDATE" "$out/r105-candidate" --r112
```

The integrated release passed all 40 compiled-candidate rows and 13 saved
nodes with the automatic height omitted. The R105/R29/R104 controls also
passed. R116 exercised the two sides of W68 through real typed input at
both Web widths and the Native Inspector. Use its stronger direct-input
proof for sub-display-resolution widths such as 68.000001. [Final package receipt](../r115-canvaskit-bridge/integrated-observed.json) · [R116](../r116-fractional-inspector/README.md)
