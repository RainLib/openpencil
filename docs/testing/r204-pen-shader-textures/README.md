# R204 · Loaded Pen Shader controls

The sampler accepted a local PNG in signed-out Pen and used it in the Shader effect while the request gate was offline. Import and **Show in folder** are different buttons. The color picker opens above its swatch and paints in front of the Shader card where they overlap.

## Scope and layout

The replay used `app.pen.dev` in disposable macOS Chrome, a fresh signed-out `untitled.pen`, dark theme, 100% canvas zoom, and DPR 2. One synthetic rectangle received **ASCII Echo — Shader only** through Goodies → Apply Shader Effect. The replay verified the original 15,049-byte GLSL response in memory against the [R196 asset ledger](../r196-pen-shader-card/verified-assets.json). Public boot GETs and this one exact shader GET were admitted. The chooser, preview, edits, and copy checks ran offline with zero HTTP responses. There is no shader program, browser profile, or raw clipboard payload in this folder.

Bounds below are `[x, y, width, height]` in logical px. The receipts retain Chrome accessibility roles and names, DOM attributes, trusted hit points, and the screenshot hashes.

| Control or state | 1298 × 900 | 820 × 760 |
| --- | --- | --- |
| Loaded Shader dialog | `[801, 148, 264, 742]` | `[323, 10, 264, 742]` |
| Shader path textbox | `[814, 210, 182, 24]` | `[336, 72, 182, 24]` |
| Shader **Show in folder** | `[1000, 210, 24, 24]` | `[522, 72, 24, 24]` |
| Image mode button | `[819, 334, 64.719, 22]` | `[341, 196, 64.719, 22]` |
| Image preview region | `[818, 361, 230, 92]` | `[340, 223, 230, 92]` |
| Image path textbox, empty | `[818, 457, 202, 24]` | `[340, 319, 202, 24]` |
| Image **Show in folder**, nonempty path only | `[996, 457, 24, 24]` | `[518, 319, 24, 24]` |
| Image file chooser button | `[1024, 457, 24, 24]` | `[546, 319, 24, 24]` |
| Ink swatch → color dialog | `[818, 741, 16, 16]` → `[713, 439, 226, 298]` | `[340, 603, 16, 16]` → `[235, 301, 226, 298]` |

## Source and image

- The source textbox shows `shaders/ascii-echo.glsl`. The folder-search button beside it has the **Show in folder** tooltip but an empty Chrome accessibility name. The import icon is a separate button, and the loaded filename also appears under **Used in this file**. The locate click left the card and copied effect unchanged. It did not open a chooser, window, or sidebar. At both sizes Chrome logged `Not allowed to load local resource` for the virtual `file:` reference.
- `u_backdrop` presents Image, Background, and Object as native buttons with `aria-pressed`, not ARIA tabs. Background is initially pressed. Image makes a textbox with the placeholder **Image path or URL** and an upload icon visible below the preview. **No image** has no button or link of its own. Clicking its center did not open a chooser. No separate sampler library picker was observed.
- Enter commits `images/r204-missing.png` and replaces **No image** with **Couldn't load image**. A nonempty path narrows the textbox to 174 px and adds a **Show in folder** button. On both the missing reference and the locally imported image, locate produced the same Chrome local-resource error as source locate, with no chooser or visible reveal. It is distinct from the upload icon, which opens a real browser single-file chooser backed by an `input[type=file]` with `accept="image/*"`.
- The intercepted chooser selected only the replay's authored 77-byte, 2 × 2 PNG. The displayed path became `images/r204-synthetic-2x2.png`. A `blob:` `<img>` in the 230 × 92 preview used `object-fit: cover` and decoded to the exact four authored pixels. After selection, 3,333 of 6,570 sampled interior canvas points changed in the wide view and 2,671 of 5,246 in the compact view, versus 2 and 1 during empty-Image animation. Clicking the loaded preview did not open a chooser. One Undo removed the image assignment, Redo returned the image, and explicitly returning to Background hid the Image controls.

The only clipboard observation was the browser's intercepted outgoing copy of the single synthetic rectangle. The root effect remains `type: "shader"` with `url: "file:///<scratch-doc>/shaders/ascii-echo.glsl"`. The `u_backdrop` override is absent for default and reselected Background, `""` for empty Image, and `file:///<scratch-doc>/images/…` for either a committed missing or imported PNG path. Undo restores the prior override. `<scratch-doc>` replaces the disposable document ID and is not a physical path.

## Color editor

Ink and Paper initially display `57F7FF` and `004A25` beside closed 16 × 16 swatch buttons. Ink opens a separate 226 × 298 dialog. It is horizontally centered on the swatch with a 4 px gap above it at both widths. The dialog overlaps the Shader card by 138 × 298 px. At the overlap, the color dialog takes the pointer hit and the Shader card is behind it. This is a foreground overlay, not a side-by-side card.

The dialog exposes a 200 × 178 color plane, a 200 × 16 hue rail, a pipette button, and a format combobox offering RGBA, HEX, CSS, and HSL. The default RGBA view has three visible text fields and no visible fourth channel field. Escape from the open format list closes the picker as well, leaving Shader open. Ink starts at `87 / 247 / 255`. Typing `30` in the first channel leaves the card swatch unchanged until Enter. Pen committed `1FF8FF` with channel readback `31 / 248 / 255` and copied `u_ink: "#1ff8ff"`. Escape hid the popover without reverting the commit, and one Undo restored `57F7FF` and the original `"#57f7ffff"` clipboard value. The Paper swatch opens and closes its own picker without changing the effect.

This verifies the signed-out browser preview and its virtual document resources. It does not establish native folder reveal, a signed-in library flow, external image URLs, or save and reopen across sessions. The OS picker UI itself was intercepted by Chrome. No unrelated file, mounted workspace, account, or agent flow was opened.

## Evidence and replay

[Wide receipt](wide-receipt.json) · [Compact receipt](compact-receipt.json)

[Source locate](wide-source-locate.png) · [Empty Image](wide-image-empty.png) · [Wide imported PNG](wide-image-file.png) · [Compact imported PNG](compact-image-file.png) · [Compact Ink overlap](compact-ink-overlap.png)

Run from the repository root with the same Chrome and Node setup as R196. This receipt used Node 26.13.0.

```sh
base=docs/testing/r196-pen-shader-card
out=$(mktemp -d)
node "$base/replay.mjs" "$PWD" "$out/wide" wide reviewed-static "$base/verified-assets.json" texture-controls
node "$base/replay.mjs" "$PWD" "$out/compact" compact reviewed-static "$base/verified-assets.json" texture-controls
```

The opt-in [probe](inspect-pen.mjs) writes `receipt.json` in each output directory along with that lane's screenshots. Animation and disposable document IDs are not replay invariants.
