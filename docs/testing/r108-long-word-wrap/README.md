# R108 · The wrap boundary is not the current paint advance

No product code changed. A word splitter using the active OpenPencil paint advance would raise the sample height but still put the wrong letters on each line. The results below use the same public Inter bytes with regular 16 px text and real Inspector input at 100% zoom and DPR 2. The font response and actual OpenPencil registration both matched SHA-256 `0be2399ea925f1f83ff974764761da9860ec50742ed29a5d4c1ffd0c5c7ac3a8`. This establishes byte identity, not Pen's internal variation-axis, shaping or hinting settings. OpenPencil was the prebuilt R103–R106 package with SHA-256 `037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0`.

## What actually wrapped

| Authored W and text | Pen painted lines and H | OpenPencil painted lines and H |
| --- | --- | --- |
| 64, 68 · `Text for alignment` | `Text for` / `alignme` / `nt` · 57 | `Text for` / `alignment` · 38 |
| 69–74 · same sentence | `Text for` / `alignmen` / `t` · 57 | `Text for` / `alignment` · 38 |
| 75, 76 · same sentence | `Text for` / `alignment` · 38 | `Text for` / `alignment` · 38 |
| 68 · `alignment` alone | `alignme` / `nt` · 38 | `alignment` · 19 |
| 70, 72–74 · same word | `alignmen` / `t` · 38 | `alignment` · 19 |
| 75, 76 · same word | `alignment` · 19 | `alignment` · 19 |
| 68 · `X alignment` | `X alignm` / `ent` · 38 | `X` / `alignment` · 38 |
| 72 · `Studio notes` | `Studio` / `notes` · 38 | `Studio` / `notes` · 38 |
| 92 · `Studio notes` | `Studio` / `notes` · 38 | `Studio notes` · 19 |
| 68 · `re-alignment` | `re-align` / `ment` · 38 | `re-alignment` · 19 |
| 88 · `re-alignment` | `re-` / `alignment` · 38 | `re-alignment` · 19 |

Pen lines were transcribed from the raster clips. OpenPencil lines came from complete CanvasKit draw frames, including actual trailing spaces in the receipt. The Pen W/H fields and selected outline agreed for every fixed-width row. W was typed into the editable field with trusted browser input and H stayed read-only. OpenPencil wrote W but no H while in Auto height, and used real Fixed size and one Undo to read the live box without erasing that distinction. The final Save kept the exact fixture text, explicit Inter and numeric W, and did not write H. The compact receipt keeps the width input events and both line lists. [Measured receipt](observed.json)

At W68 the Pen baselines are 16, 35 and 54 px from the box top. OpenPencil paints at 16 and 35 px. Both boxes end 3 px below their own last baseline. This is 19 px pitch on both sides and an extra line, not extra vertical padding. Pen's W68 ink stays inside the outline. OpenPencil's second line has visible white ink beyond its 68 px edge, so a clip is not hiding a third line. This only establishes clipping behavior for the freeform root fixtures, not frames configured to clip or exports.

## What ruled out a small wrapper-only change

OpenPencil's actual CanvasKit advance is **59** for `alignme`, **68** for `alignmen` and **73** for `alignment`. Picking the longest fitting prefix at W68 would therefore put `alignmen` on the second line, even though Pen puts `alignme` there. Replacing `<=` with `<` happens to fix that one prefix but still fits all of `alignment` at W74, where Pen demonstrably splits it. An isolated `CK.Font.setSubpixel(true)` on the same face returned the same three advances. Loading the identical bytes into a detached Chromium Canvas2D probe gave approximately 58.825, 68.200 and 73.406 px. That probe explains the W68 prefix boundary but still fits the whole word at W74. It was not used to paint or lay out OpenPencil text.

There is also a separate line-break rule to establish. A change that always pushes an overlong token to a fresh line would miss `X alignm` and the hyphen control. Removing the existing ordinary wrap tolerance would change the measured W92 `Studio notes` control and is outside this task. There is no basis to add a constant offset, switch to a fallback font, or call a three-line-height-only match correct.

The standalone Auto-width H22 observation is not a reliable padding target. The first text was created to trigger the font download. After the response, its Inspector still read **138 × 22** while the blue selection outline already measured **137 × 19**. The identical sentence authored again after the font was ready and the session was offline read **137 × 19** in both places. OpenPencil measured **138 × 19** on its matched-face Auto path. The remaining warm difference here is width, and the first Inspector's update behavior was not investigated further.

## Implementation seam

Establish the advance and break-opportunity behavior that reproduces the adjacent W68/69 and W74/75 transitions plus the short-prefix control. The same bytes and the current public paint metrics do not establish that contract yet. Once it is proven, feed that policy through the existing professional `CanvasTextWidth::Wrap` measurement and resolved paint/inline layout, both of which meet at `canvas_text_wrap.rs::wrap_lines_with_width`. Keep the authored width and automatic height, and gate the behavior on the same resolved, regular, single-style face and eligible freeform scene for measurement and paint. Use the exact same line slices and byte ranges for line count, drawing and native click-to-caret. Add byte-boundary cases for the first and last character of a split, and check real input on the candidate. Do not widen scope to rich runs, missing fonts, Preview/export, or the R105 intrinsic-width route. The existing OpenPencil ordinary-wrap controls are explicit candidate assertions. No caret or input behavior was changed here.

## Replay without building

Run from the worktree root with Node and Chrome. `OPENPENCIL_CHROME_BIN` can point to another installed Chromium. The Pen run creates its own anonymous draft, allows only public Inter requests for its first text insertion and goes offline before the matrix. The OpenPencil run starts a private daemon on an ephemeral port with a scratch `.op` and leaves the prebuilt package unchanged. The browser traces only observe draws and feed the captured public bytes through ordinary bundled-font registration.

```sh
out=$(mktemp -d)
node docs/testing/r108-long-word-wrap/pen.mjs "$out/pen"

OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/op-host-web-server \
  node docs/testing/r108-long-word-wrap/openpencil.mjs /absolute/path/to/baseline-package \
    "$out/pen/inter.ttf" "$out/baseline" --observe

node docs/testing/r108-long-word-wrap/compact.mjs \
  "$out/pen/pen.json" "$out/baseline/openpencil.json" > "$out/observed.json"
node --test docs/testing/r108-long-word-wrap/evidence.test.mjs

OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/op-host-web-server \
  node docs/testing/r108-long-word-wrap/openpencil.mjs /absolute/path/to/candidate-package \
    "$out/pen/inter.ttf" "$out/candidate"
```

The candidate mode requires exact painted line lists for the verified plain alphanumeric cases, ordinary-wrap controls preserved, and live H consistent with paint on every row. The hyphen lane remains diagnostic. The current baseline fails the expected line-list assertion in candidate mode. The four receipt tests, script syntax, rustfmt check of the untouched seam and diff checks passed. There was no code candidate, Rust/Wasm build, native verification, push, or live-daemon write in this dispatch.
