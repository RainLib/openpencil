# R288 · Live Browser SVG capture

This is a narrow macOS Desktop Browser milestone. The old capture could turn
valid inline SVG into black placeholders. A page is still one editable board.
Supported SVG paint becomes editable children. Only unsupported artwork is
reproduced from the same view as a layer named `SVG (raster capture)`.

| Tested artwork | Saved layers after an independent reopen |
| --- | --- |
| Flat two-color SVG | Rectangle and ellipse |
| Inherited `currentColor` stroke | Path with its 7 px stroke and round cap and join |
| Two-stop inline linear gradient | Rectangle with an editable linear gradient |
| `symbol` and `use`, mask and transform, SMIL animation | Individual WebKit crops. The animation is a single sampled frame. |
| Linked SVG in `img` | Image from the regular image path, not yet editable |
| Inherited CSS fill | Path with its browser-resolved fill |

The replay loads a live same-origin test site in the system WebKit, runs the
production capture and picker JavaScript in an isolated content world, and uses
WebKit's document-rectangle PDF capture for the three complex SVG samples.
It imports through the compiled Desktop MCP mapper, saves separate documents,
and reopens each in a fresh native Skia process. The seven non-animated artwork
boxes had a mean maximum per-channel error below 0.45 out of 255 in this test.
All three raster crops match their reopened design pixels exactly. The picked
stroke remains a path, and a pick inside the mask keeps its original viewport
and hole. The same captured payload also runs through the native sidebar's
conversion and insertion code. Repeated imports leave a 96 px gap, undo removes
only the second board, and a stroke width change from 7 to 11 survives save
and reopen.

- [Live test page](browser.png)
- [Reopened design](reopened.png)
- [Editable OpenPencil sample](browser-svg-example.op)
- [Layer and pixel receipt](receipt.json)

This does not verify every site, the native toolbar's progress timing, or
the Web sidebar. Crop fallback can include its backdrop and does not preserve
animation or editable mask/symbol internals. The real RainLib page is a separate
acceptance case for full-page coverage, text flow, and a shader background.
The replay follows current code. Linked SVG art becomes a rectangle and
ellipse, and tested local references, clips, and masks are editable in
[R292](../r292-browser-svg-reference/README.md). The checked-in R288 receipt
and example remain evidence of the original milestone.

## Replay

From the repository root on macOS, using the existing Cargo target:

```sh
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop
uv run --with pillow python docs/testing/r288-browser-svg-fidelity/verify.py \
  --output target/pen-alignment-workspace/r288-browser-svg-fidelity
```
