# R133 · The nested gradient stop color picker

Trusted pointer and keyboard input in fresh signed-out Pen documents at
**1100 × 760** and **760 × 760**, both DPR 2. The two documents imported the
same authored [R122 SVG](../r122-svg-import-reference/r122-editable-import.svg).
No account, external provider API, or existing design file was used.
[Machine receipt](reference.json) · [Format list at 1100](pen-format-list.png) ·
[CSS field at 760](pen-css-narrow.png)

| Control | Observed in Pen | OpenPencil before R133b |
| --- | --- | --- |
| Format picker | A 60 × 24 combobox in the 226 × 298 nested picker. It opens a 126 × 120 menu with four 118 × 28 options in order RGBA, HEX, CSS, HSL. | The RGBA label is static. The existing four values can be edited. |
| Fields | RGBA and HSL use four 45.5 × 24 fields, HEX uses one 80 × 24 field, and CSS one 168 × 24 field. Switching format does not modify the two authored stop rows. Reopening the same stop retained HSL. | Only RGBA entry is implemented. |
| Escape with the menu open | One Escape dismisses the menu **and** nested picker, returns focus to the swatch, and leaves the gradient editor open. | The nested picker already closes back to the swatch. There is no format menu. |
| Eyedropper | The actual 24 × 24 pipette button calls `EyeDropper.open()` while browser user activation is active. A controlled `#ff8426` result from the temporary guest-page harness changed only the first stop. | No functioning eyedropper in the nested gradient editor. |

The eyedropper probe substitutes only the browser API return on the scratch
page. It does **not** test platform sampling or claim native desktop parity.
The unchanged first stop displays `08BB68` in the gradient list and the nested
conversion shows `07BA67` or `rgba(7, 186, 103, 1)` in Pen. The HSL fields show
`152 / 93 / 38 / 1`. This is the observed display on this specimen. It is not
evidence that a format toggle rewrites the serialized color or that OpenPencil
should change an authored RGB byte to match it.

For the product change, keep the selected format as UI state, not a document
edit or history entry. Commit only intentional field changes to the selected
stop. Match the format and Escape interactions first. Only expose a pipette as
actionable in a host that can perform a real sample and discard late results
when the selection, document, or active stop has changed. No new picker behavior
has shipped in this evidence step.

```sh
node docs/testing/r133-stop-color-picker/pen.mjs target/pen-alignment-r133/pen
```

## R133b format editing

The [follow-up edits](edit-reference.json) were measured in new signed-out Pen
profiles at both reference widths. Drafts did not alter the stop rows.
Enter applied the field and released its text focus. Tab applied the edited
red or hue and moved to the next component. HSL remained selected when
opening another stop in the same gradient editor, and Escape closed the list
and nested picker together and returned focus to that stop's swatch.

| Measured edit | Result |
| --- | --- |
| RGBA red `64` then alpha `0.5` | RGB changed first. The alpha edit left those RGB values alone and set opacity to 50. |
| HEX `FF8426` then `11223340` | Six digits kept 50% opacity. Eight digits set the new RGB and an independent alpha byte, displayed as 25%. Invalid text restored the previous field. |
| CSS `rgba(32, 96, 224, 0.25)` | Applied the new color with 25% opacity. `rgb(200, 60, 50)` and `rebeccapurple` then changed RGB without replacing alpha. Invalid CSS changed neither. |
| HSL hue `180` then alpha `0.625` | Tab applied hue and focused saturation. The subsequent alpha edit left RGB intact and displayed 62% on the stop row. |

OpenPencil uses the same canonical authored bytes across all formats. For
example, the first stop starts at `08BB68`, RGBA reads `8 / 187 / 104 / 1`,
and HSL derives `152 / 92 / 38 / 1` from those bytes. It does not reproduce
Pen's off-by-one RGB projection or re-quantize unedited channels. HEX with
no alpha and CSS with no authored alpha keep the old alpha. Explicit opaque
CSS can set it to 100%. The shared CSS parser still uses opaque defaults for
ordinary HTML imports. HEX and CSS retain the existing separate alpha
slider. No eyedropper was added or emulated.

The selected format is UI state for the open gradient editor. Pointer
selection or keyboard arrows and Enter change representation without a
history entry. Tab visits the active format's real text drafts and the
selector. Escape discards an unfinished draft even with the list open.
Switching representation directly does not submit an unfinished field.

```sh
node docs/testing/r133-stop-color-picker/pen-edits.mjs "$REFERENCE_OUT"

# Coordinator only, with the established fixed Cargo target and package.
bash scripts/cargo-local-verify.sh test --locked -p op-util css_color
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core primary_gradient
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui primary_gradient
node docs/testing/r133-stop-color-picker/openpencil.mjs "$OUT" "$PACKAGE" "$WEB_SERVER"
OPENPENCIL_R131_ISOLATED=1 node docs/testing/r127-primary-gradient-inspector/replay.mjs \
  "$R127_OUT" "$PACKAGE" "$WEB_SERVER"
```

The new replay uses the same copied R122 artwork, both viewport widths,
trusted browser inputs, static-only loopback traffic, pixel probes and
screenshots. It checks menu geometry, actual swatch focus, all four fields,
opacity preservation, invalid drafts and single Undo. The Rust cases
also check serialized color after cold load. The Pen reference passed at
both widths. Rust execution, candidate browser results and the existing
bundle gate remain for fixed-target integration.
