# R80 · Floating canvas tools

The integrated release passed the two-width dark CanvasKit replay. Use `verify-scale` instead of the default `verify` for a candidate that includes R82. It checks the real disclosure and active Scale in place of the legacy empty-slot negative. [Release captures and receipts](../r79-r80-release/README.md)

This slice changes the professional tool rail, not the shared dock or camera. The rail keeps its three bands and a `36 × 404` CSS px footprint. Tools, actions, paint, and accessible controls use the same slot geometry. The R8 main primitive and its independent disclosure still do different things.

## What Pen actually does

One disposable Chrome tab was resized from `1298 × 1029` to `820 × 900` at DPR 2. It loaded the public anonymous Pen editor, then went offline before any editor input. No sign-in, existing document, or system clipboard was used. The initial point of comparison is the root R77 `integrated/{c-away,pen-c-away}.png` pair. The live R80 captures independently reproduce its rail layout and sampled dark colors.

| CSS pixels | Pen wide, closed | Pen narrow, closed |
| --- | --- | --- |
| Rail bands | `(8,312.5,36,36)` · `(8,356.5,36,316)` · `(8,680.5,36,36)` | `(8,248,36,36)` · `(8,292,36,316)` · `(8,616,36,36)` |
| Move body | `(12,360.5,28,28)` | `(12,296,28,28)` |
| Move Tools trigger and popup | `(12,388.5,28,12)` → `(50,388.5,128,66)` | `(12,324,28,12)` → `(50,324,128,66)` |
| Rectangle body / Primitives trigger | `(12,404.5,28,28)` / `(12,432.5,28,12)` | `(12,340,28,28)` / `(12,368,28,12)` |

Opening Sidebar adds 386 px to the x coordinates without moving these y positions. Pen's **Move Tools** contains only **Move V** and **Scale K**. Escape returns focus to the disclosure. Clicking Scale actually changes the rail's main label and active glyph to Scale, and `V` returns to Move. This is not a place for an existing OpenPencil resize command. The OpenPencil tool enum and native/web keyboard routers have Move and selection handles, but no persistent Scale tool. The 12 px area after Move remains non-actionable and no `K` binding or disabled placeholder was added.

The measured dark pixels are `#27272a` for the rail, `#37393f` for its 1 px inset edge, `#2e2e32` for the selected Move interior, `#3f3f46` for its inset edge, and `#37373a` for the hovered Frame wash. The rail now uses those local colors, thinner 16 px glyphs, a centered 12 px Primitives glyph, a square-corner Rectangle, a diamond-grid Variables icon, and smaller Text and Frame glyph details. No shared icon, panel theme, or document token changes.

The CanvasKit and native accessibility trees now expose the actual Move, Pen, Text, Frame, Hand, Comment mode, and Variables slots. Activation uses the existing tool/toggle dispatchers. The existing Primitives, Sidebar, Find and Command palette controls stay live. The dark hover and selected/open feedback are separately painted, and Primitives retains its original hosted menu motion and Escape focus return.

## Evidence and replay

[Pixel samples, all control rectangles, trusted input and hashes](evidence/reference.json) · [Pen expanded wide](evidence/pen-wide-expanded.png) · [Pen closed narrow](evidence/pen-narrow-rail.png) · [Pen narrow Move Tools](evidence/pen-narrow-move-tools.png) · [Pen narrow Frame hover](evidence/pen-narrow-hover.png) · [OpenPencil baseline narrow](evidence/baseline-narrow-expanded.png)

Both Pen layouts also passed a real Primitives click and Escape with focus return, followed by an Ellipse row click, a `58 × 44` canvas drag, and one Undo. The edit changed the sample at the ellipse center from `(24,24,27)` to `(204,204,204)` and Undo restored `(24,24,27)` in both viewports. [Narrow edit](evidence/pen-narrow-ellipse.png) · [Narrow Undo](evidence/pen-narrow-ellipse-undo.png)

From the integration worktree, use its final, already staged bundle and daemon. This command does not build or copy either of them.

```sh
proof=$(mktemp -d)
OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server" \
  node docs/testing/r80-canvas-tool-rail/replay.mjs "$PWD/target/web-package" "$proof/r80"
```

The Chrome replay tests both sizes at DPR 2. It checks paint samples and semantic bounds against the measured slot offsets, compares unchanged artwork pixels across the real Sidebar toggle, and clicks the Frame body and the unoccupied Move gap. It tests pointer-open Primitives, keyboard Escape focus return, two real Shift+Tabs to Move and Enter to switch tools. It then exercises Comments, Variables, and Find, uses the Primitives keyboard menu to arm Ellipse, drags it on the actual canvas, and checks the daemon's document before a single Undo and after it. The scratch file, browser profile and daemon are isolated. `OPENPENCIL_CHROME_BIN` can point to a specific installed Chrome.

Optional fresh public reference capture from a blank anonymous tab:

```sh
node docs/testing/r80-canvas-tool-rail/pen-reference.mjs "$(mktemp -d)/pen"
```

The checked-in baseline is the root-provided pre-change CanvasKit package, identified by its recorded Wasm hash. The release worker did not build or run the R80 candidate package. Shared Rust regression tests `r80_shared_rail_slots_expose_only_real_controls_and_paint_their_states` and `r80_rail_focus_uses_existing_tool_and_toggle_effects`, and the candidate Chrome replay above, are for the integration owner to run on the single shared target. The reference screenshot does not prove whole-window parity, operating system screen reader behavior, or light-theme parity.

Remaining differences include Pen's Move Tools and Scale K, Sticky Note instead of OpenPencil Comment mode, and Primitives' Script and Import Figma actions. OpenPencil keeps its real Line, Pen, Icon, image/SVG and available generator actions. This slice does not move OpenPencil's existing Figma import route into Primitives or treat its generators as Pen Scripts.
