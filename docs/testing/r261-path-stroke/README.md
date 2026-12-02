# R261 · Inline Stroke Inspector for an open Path

This patch starts from `11d2e9e14df3ac6f0b055b144c5333d0f7b4089d` and
uses its existing patterned stroke renderer. The reference is the R259
and R261 Pen guest receipts under the integration worktree's
`target/pen-alignment-workspace/`. Reuse the [unchanged SVG](../r258-svg-complex/complex-paint.svg).

## Browser replay

Import through the real SVG chooser, select the orange `inherited-dash`
Path and scroll to Stroke. The fixture's open Path is the bent orange
line, not the closed purple-outlined `css-color` Path.

| Control | AccessKit ID or label | Initial on the open Path |
| --- | --- | --- |
| Stroke color / Stroke opacity | 2041 / 2042 | `F24919` / `100` |
| Stroke color swatch / visibility / remove | 2060 / 2047 / 2048 | `Hide stroke` while visible |
| Position | 2050, choices 2052–2054 | Center |
| Weight | 2043 | 8 |
| Join | 2020, choices 2022–2024 | Bevel |
| Cap | 2025, choices 2027–2029 | Round |
| Style | 2055, choices 2057–2059 | Dashed |
| Dash / Gap | 2044 / 2045 | 12 / 10 |
| Dashes and gaps | 2046, only in Custom | `32, 16, 8, 16` on entry at Weight 8 |
| Effects add | `Effects +` | Existing selection-scoped ID |

Click Dash and type 18, then Enter. Click Gap and type 14, then Tab.
Effects plus takes focus. Shift+Tab returns to Gap with all of `14`
selected. Escape cancels an uncommitted replacement. Two document Undos
restore 18/10 and then 12/10. From Weight, verify Join → Cap → Style →
Dash → Gap → Effects plus. The rows are 24 px high with a 6 px column
gap and 46 px pitch in the ordinary density.

Choose Solid and check the pattern row is gone. Undo restores the
previous full array and phase. Explicitly returning from Solid to Dashed
at Weight 8 seeds 32/16. Choose Custom, enter `18,11,7,14`, then Enter.
Check the normalized field, the changed stroke pixels, and one Undo
restoring the default array. With a Custom array already authored,
selecting or reselecting it does not shorten it.

Position changes the stored value with Undo. R261's open Pen specimen
measured identical pixels for Center, Inside, and Outside. Its closed
control did shift, but closed Paths and other selections stay on their
previous Inspector. This patch adds no alignment renderer or phase edit.
Check color, opacity, hide/show and remove separately. The eye uses the
existing opaque/transparent color-alpha lane on a single literal solid
paint so it preserves independent opacity and reopens without a new
schema field. Partial color alpha, variables, and multi-paint strokes
cannot be toggled through that lane. Style reads the stored array, so a
two-entry Custom input is shown as Dashed after commit.

## Verification

```sh
git diff --check HEAD^ HEAD
git diff --name-only -z HEAD^ HEAD -- '*.rs' |
  xargs -0 rustfmt --edition 2021 --config skip_children=true --check
bash tools/check-widget-boundary.sh
```

Formatting, whitespace, and the 800-line cap passed. The boundary script
reports the same pre-existing Web F3/F4 findings on the candidate and
on an archive of the exact integration base. No new findings were added.

Run Rust regressions in the integration worktree's fixed Cargo target:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core path_stroke
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui property_panel
```

## Integrated Web and desktop checks

The exact optimized Web package from `d0f3885cf` was exercised in
**1100 × 760 and 1440 × 960**, both at DPR 2, using the actual document
saved by the R260 file-picker replay. The attached controls reproduce
the measured 90/48 px paint row, 78.5 px columns, 6 px gap, 24 px row
height, and 46 px pitch. The full-window vertical scroll and other
Inspector sections are not a pixel-perfect recreation.

[Web Stroke at 1100](web-1100-stroke.png) · [Web Custom at 1440](web-1440-custom.png) ·
[Pen Stroke reference](../r259-svg-stroke/pen-stroke-inspector.png) ·
[Exact release receipt](web-receipt.json)

The browser exercised the real inputs, including the full Tab route
from Weight to Effects plus and the reverse full-value replacement.
Dash and Gap edits have separate Undo steps. Enter, Escape of a field
draft, paint color, opacity, eye, remove/Undo, weight, Position, cap,
join, and Solid/Dashed/Custom were covered. The tested open-Path Inside
position changed the saved field without moving the stroke. Butt bands
matched Pen, the Miter bend had 592 painted pixels in both, and Bevel
had 537 in OpenPencil versus 533 in Pen. The edited Custom pattern saved
with HTTP 200 and painted the same first four bands on a cold reopen.

One menu behavior differed in that release. Escape dismissed the open
Style menu but left the selection; Pen dismissed both. `b03f54f5e`
corrects that scoped path behavior in the source. Its regression and
the legacy-selection control passed in the 331 shared panel tests.
The optimized receipt predates that correction. Use
`OPENPENCIL_REQUIRE_STROKE_ESCAPE_CLEAR=1` for the next browser replay.

The 4 core stroke tests and the final 80 native host property tests
passed. Two native account focus fixtures had stale TopBar coordinates
for Home and passed using the production menu anchor. The desktop
binary built; the Mac returned `screen_locked`, so actual native window
input was not verified. No two-user live collaboration was exercised.

The optimized editor was **6,275,999 gzip bytes**, 15,457 under the
unchanged 6 MiB limit. Both Wasm modules had zero `env.*` imports. The
same package also passed the SVG paint/cold-reopen replay at DPR 1 and 2,
the independent component library, and both Canvas Play density lanes.
4329 and 4336 were not switched.

```sh
node docs/testing/r261-path-stroke/replay.mjs target/web-package-build \
  target/debug/op-host-web-server target/pen-alignment-workspace/r260-web/saved-2x.op \
  target/pen-alignment-workspace/r261-replay 1100x760
```

Use `1440x960` as the last argument for the wider viewport. The third
argument is the saved output of the R260 browser import, not a hand-edited
replacement. The replay scopes all changes to disposable copies.
