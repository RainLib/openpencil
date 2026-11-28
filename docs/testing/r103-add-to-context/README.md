# R103 · Floating Add to context

The compact floating Plus now opens a menu instead of immediately opening a file chooser. It leaves the R94 dock, R99 Choose model, Run Settings, sidebar composer, and selected-layer chips in their existing slots and routes. The menu shares one geometry and action table for painting, hit testing, keyboard, and AX. Its labels and unavailable descriptions use the editor's 15 locale catalogs.

The [combined Web report](../r103-r106-release/README.md) records the build-owning worktree's candidate replays and screenshots.

## Measured anonymous Pen reference

Replayed `https://app.pen.dev/` asset `page-de931e5f62c3b46b.js` in fresh Chrome profiles at 820×900 and 1298×1029, DPR 2, dark and light. After load, Chrome went offline before any scratch editing or settings interaction. Each of the four runs recorded 58 trusted physical inputs. No sign-in, networked edits, file selection, or submission.

| Viewport | Blank menu | One selected layer | Selected with two draft lines |
| --- | --- | --- | --- |
| 820×900 | `[97.5,701,210,149]` | `[27,701,210,149]` | `[27,702.5,210,149]` |
| 1298×1029 | `[336.5,830,210,149]` | `[222,830,210,149]` | `[222,831.5,210,149]` |

Coordinates are CSS `[x,y,width,height]`. The Plus hit is 24×24 with a 16×16 glyph. The card shares its left edge and ends 4 px above it. Menu border 1 px, radius 8 px, content inset 5 px total. The uppercase heading is 200×27, offset `[5,5]`, with 6×8 padding and 10 px Rubik medium text. Four 200×28 items start at `[5,32]`, with 6 px radius, 6×8 padding, a 16 px icon, 8 px icon gap, and 12 px label. Dark surface/border/active are `#27272a/#202020/#3f3f46`. Light is `#fff/#e4e4e7/#f4f4f5`. Pen uses two low-opacity offset shadows.

Trusted pointer opening focuses the menu, with no active row. From the draft Shift+Tab reaches the named Plus, Space opens on row one, Tab stays there, and Down advances. Escape and the first outside press returned focus to the same draft and caret, with the selected rectangle and Inspector values retained. In the blank probe, Enter on the focused trigger did not open Pen's menu. OpenPencil also accepts Enter on the trigger as standard button activation. Pen's Chrome AX exposes a named Plus and ordered menu items, but its observed menu container was unnamed. OpenPencil names both the trigger and menu.

| Order | Actual anonymous Pen | OpenPencil route |
| --- | --- | --- |
| Add image or file | A genuine intercepted Chromium `selectMultiple` picker. No personal file was chosen. | Reuses the existing image attach workflow. Web remains `selectSingle` with its supported image extensions and existing limits. Desktop keeps its existing multi-image picker. |
| Add from workspace | Opens a cloud workspace picker. Offline anonymous Chrome displayed “No session credentials available”. R97 observed Attach disabled. | Unavailable. There is no existing safe workspace attachment picker. |
| Choose a style | Opens its style gallery with Featured, Styles, Design Systems, Scripts, and Shaders. | Opens the existing Goodies **Styles** tab with its local style-guide catalog and existing pin actions. The modal has its own focus and is not a clone of Pen's gallery. Opening it neither pins a style nor changes the draft. |
| Pick a skill | Inserted ` /` in the draft. Anonymous offline Pen showed a skills-update failure and no usable skill list. | Unavailable. There is no equivalent composer skill picker. No slash or draft mutation is simulated. |

Unavailable items remain in order, are visibly disabled, and expose an AX reason. Keyboard arrows skip them. Styling uses the shared system font and CanvasKit/Skia instead of Pen's Rubik and browser CSS, so typography (including 0.25 px heading tracking) and edges may differ. Once an attachment is staged, the existing expanded attachment UI takes over rather than adding this compact surface to it. No authenticated Pen flows or non-reference platforms were inferred.

## Verified before integration

The worker ran R103 baseline and R94 verify against the read-only coordinator bundle SHA-256 `7ac2a104be4262b2c618aca41dd8ecb369571a2d1eadf083e7ed562b9ac76fea`, separate managed daemons and copies of `r82-scale-tool/fixture.op`. In all four baseline lanes the same Plus coordinates opened the browser picker directly in blank, selected, and multiline states with no menu or named AX trigger. There were 21 trusted events and three chooser opens per lane. All four runs staged a generated local 12×12 SVG and confirmed the selection and authored document stayed unchanged, with zero AI-route attempts. The draft dock changed from 95.5 px high to the existing staged attachment UI at about 200.9 px. Both R94 baseline geometry replays passed in verify mode.

The worker also checked both replay files with `node --check`, direct Rust formatting, `git diff --check`, the widget boundary and duplication ratchets, and `python3 tools/export-i18n-catalogs.py --check` (15 catalogs, 2,302 keys each).

Reproduce the Pen and baseline browser checks from this worktree. Scripts write receipts and PNGs under the provided scratch output, not into a build or preview.

```sh
proof=$(mktemp -d)
parent='../feat-对齐pen.dev'
export OPENPENCIL_REPLAY_DAEMON="$parent/target/release/op-host-web-server"
for lane in narrow wide; do
  for theme in dark light; do
    node docs/testing/r103-add-to-context/pen-reference.mjs "$proof/pen" "$lane" "$theme"
  done
done
node docs/testing/r103-add-to-context/replay.mjs "$parent/target/web-package" "$proof/before" baseline
node docs/testing/r94-bottom-dock/replay.mjs "$parent/target/web-package" "$proof/r94-before" verify
```

## Required on the coordinator-built candidate

Use the supplied candidate package on the same disposable daemon. This does not touch port 4310.

```sh
node docs/testing/r103-add-to-context/replay.mjs "$candidate" "$proof/after" verify
node docs/testing/r94-bottom-dock/replay.mjs "$candidate" "$proof/r94" verify
node docs/testing/r99-composer-model/replay.mjs "$candidate" "$proof/r99"
```

R103 verifies both themes and sizes, actual Chrome button/menu/item AX and focus, menu raster surface/outline/highlight at DPR 2, correct row order and hit boxes, inert unavailable rows, dismissal with outside press and Escape, keyboard Styles activation, and untouched draft pixels, IME caret, and design selection. Real pointer and keyboard activation must respectively cancel and stage the scratch attachment via Chromium's intercepted picker. No account, saved credentials, or send is used. R99 separately covers the configured model case with its established local fixture.

Run the following Rust commands **only** in the build-owning worktree with its existing fixed target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui composer_context_menu
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --features canvaskit composer_context
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host chat_send_tests
bash scripts/cargo-local-verify.sh test --locked -p op-i18n
bash scripts/cargo-local-verify.sh check --locked -p op-host-desktop --bin openpencil-desktop
```

Desktop also needs a window smoke for pointer/keyboard attachment and Escape. The worker did not compile Cargo or Wasm or claim candidate runtime results.
