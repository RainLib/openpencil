# R207 · Shader Effect color editor handoff

R207 uses the two [R204 Chrome receipts](../r204-pen-shader-textures/README.md)
and the compact overlap image as the reference. The fixture is the synthetic
ASCII Echo rectangle. No service, asset account, or real file is needed for
this replay. Use a temporary local document with the verified shader embedded,
a sibling effect on the same rectangle, and a second independent layer.

## Expected hit geometry

Logical viewport dimensions and bounds are in CSS px. All rectangles use
`[x, y, width, height]`.

| Control | 1298 × 900 | 820 × 760 |
| --- | --- | --- |
| Shader dialog, always present during editing | `[801,148,264,742]` | `[323,10,264,742]` |
| Ink swatch | `[818,741,16,16]` | `[340,603,16,16]` |
| Foreground dialog | `[713,439,226,298]` | `[235,301,226,298]` |
| Color plane | `[726,452,200,178]` | `[248,314,200,178]` |
| Hue rail | `[726,636,200,16]` | `[248,498,200,16]` |
| Pipette | `[726,664,24,24]` | `[248,526,24,24]` |
| RGBA combobox | `[756,664,60,24]` | `[278,526,60,24]` |
| Red field | `[726,700,≈62.67,24]` | `[248,562,≈62.67,24]` |
| Paper swatch | `[818,793,16,16]` | `[340,655,16,16]` |

The swatch stays distinct from the hex input. The foreground dialog
is centered over the swatch with a 4 px gap and clamped to viewport
bounds. Widths smaller than the dialog, and cramped viewport heights,
use the same geometry scaled to stay within the safe bounds.

## Replay

1. Open the Shader card on the synthetic effect. Check Ink shows
   `57F7FF` and Paper `004A25`. Pointer-click the Ink swatch, not the
   hex field. Verify both dialogs remain present and the color picker is
   over the Shader where they overlap. Initial AX focus is Eyedropper,
   with editable Red / Green / Blue values `87 / 247 / 255` and no
   fourth RGBA field. An AX **Focus** on the closed Ink swatch should
   not itself open or edit it. Enter or AX **Click** should open it.
2. Click the format trigger or Tab from the pipette and press Enter.
   Check the options are `RGBA`, `HEX`, `CSS`, `HSL`. Escape with
   the list open closes the color picker in one keypress and leaves
   the Shader card open. No effects or history should change.
3. Reopen Ink and click the center of Red or AX Focus it. Select all,
   type `30` using ordinary text or IME insertion, and wait for paint.
   Red should show the draft `30`, with the card and authored document
   still at `#57f7ffff`. Escape now must discard the draft and close
   only the picker.
4. Repeat the edit and use Enter. The dialog stays open, Red / Green /
   Blue read `31 / 248 / 255` and the resting Ink hex is `1FF8FF`.
   Compare the document with the original, allowing only the active
   effect's `u_ink` to become `"#1ff8ff"`. Escape closes the picker
   and does not revert the commit. Undo once restores the complete
   prior document, including `"#57f7ffff"`, with Shader still open.
   Whole-degree/whole-percent HSV normalization fits the captured
   RGB readback. It is an inference from this sample, not independently
   measured Pen internals or a claim about every RGB triplet.
5. Reopen Ink. Down in the overlap portion of the color plane
   (wide `[877,540]`, compact `[399,402]`), move several times while
   held, and release. The popup owns the press and previews the sampled
   color without starting a Shader number gesture or focusing a covered
   text field. Release yields one undoable color write, not one per
   move. Repeat on the hue rail as a separate gesture. For CDP use
   `b.move(point,{button:'left',buttons:1})` on each held move.
6. Toggle Paper open and closed using its swatch. It should read
   `0 / 74 / 37` when opened. No write should result from the toggle.
   Closing a picker by switching selections should discard a held
   provisional edit. A stale AX field or an action targeting the wrong
   reflected parameter must not change focus or author a color.

The menus and fields use the existing shared RGB/HSL/CSS/hex engine.
The alternate formats are implemented and covered by new shared Rust
cases but were not compared end-to-end with Pen. Their submenu geometry
is not in the reference. The shared hosts render a focusable pipette
affordance with an unavailable description, but do not implement screen
sampling. The semantic controls have descriptive names where the
reference Chrome controls have blank names. Touch clamping is covered by
the shared geometry case. Native and Web product replay, physical touch,
and the unchanged Wasm size gate are for integration verification.

To independently check the reference material and the inferred typed
readback without opening a browser, run

```sh
node docs/testing/r207-shader-color/verify-reference.mjs docs/testing/r204-pen-shader-textures
```

## Integrated release result

At both reference sizes, the real CanvasKit editor matched the Ink, dialog,
plane and hue bounds above. It exposed the hue interval as a semantic
slider. The color format list contained RGBA, HEX, CSS and HSL in that
order. Typing 30 then pressing Enter displayed 31 / 248 / 255, and a
separate Escape case left the previous value. Real held plane and hue
gestures left the authored document unchanged until release. Each commit
was independently undoable. Paper remained independent of Ink. The
existing numeric range, source and loaded-card checks also ran in both
lanes.

The exact same bundle passed Save 200 and a fresh compact cold open of the
saved embedded shader, without a source request. The cold CanvasKit and
offline Skia render both measured the restored Paper at RGB `[0,74,37]`.
That is a same-file render comparison, not native color-picker interaction.
Screen pipette, physical touch and equivalent RGB readback for every
format remain outside the observed behavior.

[Wide color picker](wide-color.png) · [Compact color edit](compact-color.png) ·
[Release receipt](release-receipt.json). The candidate and local preview
package are documented in [R209](../r209-web-wasm-headroom/README.md#integrated-release-result).
