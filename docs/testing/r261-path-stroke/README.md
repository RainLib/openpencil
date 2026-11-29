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
| Stroke color / Stroke opacity | 2041 / 2042 | `#F24919` / `100` |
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

The worker does not run Cargo or a product browser. Actual browser
layout, pointer and keyboard behavior, canvas pixels, collaboration
round trips, and saved/reopened state remain integration checks.
