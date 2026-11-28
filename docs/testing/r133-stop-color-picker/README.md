# R133 · The nested gradient stop color picker

Trusted pointer and keyboard input in fresh signed-out Pen documents at
**1100 × 760** and **760 × 760**, both DPR 2. The two documents imported the
same authored [R122 SVG](../r122-svg-import-reference/r122-editable-import.svg).
No account, external provider API, or existing design file was used.
[Machine receipt](reference.json) · [Format list at 1100](pen-format-list.png) ·
[CSS field at 760](pen-css-narrow.png)

| Control | Observed in Pen | Current OpenPencil |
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
