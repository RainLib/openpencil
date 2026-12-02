# R110 · Draft layer labels are inline context, not the canvas selection

Pen gives the selected layer its own position in the draft. The current OpenPencil floating card always paints the canvas selection at the beginning of the input and does not let the draft edit that label. Its Web Standard request also reads the live selection directly.

## Live reference and baseline

Four anonymous Chrome lanes at `820 × 900` and `1298 × 1029` CSS px, DPR 2, with the actual dark and light themes. Pen loaded public `page-de931e5f62c3b46b.js`, went offline before any scratch gestures, and never requested a turn. Each lane had 74 trusted input events after theme setup. The production OpenPencil comparison used Wasm `037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0`, the R82 demo copy and a disposable daemon. Its startup GET for models was blocked, and no turn was requested.

| Witness | Pen in all four lanes | Current OpenPencil or source boundary |
| --- | --- | --- |
| Selection with no previous text | Single inline, non-tab-stop `Rectangle` token, 77.06 × 16 CSS px with a glyph. A multi-selection uses `2 nodes`, 68.05 × 16, not `2 selected`. The floating card's body layout is not the selected Inspector. | Renders a bordered label derived from `selection_count` and selected node name. Token has no draft representation. |
| Empty draft, caret immediately after the token | Delete (forward) leaves it. Backspace removes it and the original X/Y/W/H and draft focus remain unchanged. Repeated Backspace and another click of the same selected node do not reinsert it. Clear then reselect reattaches it. | All four mounted baseline lanes retained the same selection, IME position and chip pixels (zero changed physical pixels in the chip witness). |
| Text before a newly selected token | Adds the live token **after** the existing text. Clicking a genuine text caret and pressing Backspace edits the letter, not the token. Deselecting removes this still-live trailing token. | The selection label stays at the left of the whole editable text strip. |
| Remove in the middle of a draft | Backspace immediately after the multi-token removes only it, and Cmd+Z restores it without changing the canvas. Clicking a token's body selects the object rather than removing it; Backspace then deletes it. Select all + Backspace removes both the draft text and its token without deleting the canvas shape. | Focus routes protect the canvas, but the draft cannot edit or restore a token. |
| Type after a token, then change canvas selection | The old token remains before the new text. Deselecting does not drop it. A new selection adds another live token after the text. Removing the first leaves the latter and the text intact. | There is no pinned prior draft token. The caption follows only the current canvas selection. |

These are scratch UI observations, not a Pen request payload or signed-in chat audit. A genuine implementation must distinguish live selection context, the staged draft context and the document selection. The existing design document can still be the normal request document. The acceptance is that removed IDs do not continue to act as explicitly selected AI targets, without changing the canvas selection.

[Pen input and DOM geometry](pen-receipts.json) · [OpenPencil mounted baseline](baseline-receipts.json) · [Pen after removing the empty token](pen-removed.png) · [Pen previous and new tokens](pen-pinned-and-live.png) · [OpenPencil after Backspace](openpencil-after.png)

## Reproduce

```sh
proof=$(mktemp -d)
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server"
for width in narrow wide; do
  for theme in dark light; do
    node docs/testing/r110-draft-context/pen-reference.mjs "$proof/pen" "$width" "$theme"
    node docs/testing/r110-draft-context/baseline-replay.mjs \
      target/web-package "$proof/local" "$width" "$theme"
  done
done
```

Use the previously mounted package for the baseline-only label-persistence assertion. Neither replay uses the real preview document, alters settings outside its private profile, or sends an AI request.

## Candidate replay and build handoff

`candidate-replay.mjs` uses the committed receipts as the witness and two
named rectangles in its own disposable document. It checks the 16 px
inline accessibility/readback boxes, the painted glyph, first and trailing
positions, the selected range, and the hidden IME anchor. Tokens are static
references in the accessibility tree, not buttons or extra tab stops.
Trusted pointer and key events exercise ordinary text Backspace, same-selection
suppression, real re-selection, forward Delete at the end, single-atom removal,
select-all removal, draft undo, and both pinned/live objects in draft order.
The clipboard's browser sink is captured in memory in the disposable tab.

The candidate replay also exercises Chromium IME composition via CDP. It
intercepts the Web Standard POST at the browser request stage and fulfills it
locally. The empty-target lane checks the author text, empty `selectedIds` and
unchanged document even when the canvas still has a selection. The pinned
lane checks two targets in draft order even when only the second is selected
on canvas. The test selects a structured mock catalog entry through the live
composer. No AI request reaches the daemon or a model provider. The Rust
serialization and native planning tests exercise the corresponding requests
without starting any transport.

Use the build-owning checkout, the existing fixed Cargo target and staging
slot, and private replay receipts. Neither host replays against an active
preview document.

```sh
proof="$PWD/target/pen-alignment-r110/replay"
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
export OPENPENCIL_WASM_PKG_DIR="$CARGO_TARGET_DIR/web-package-next"
bash scripts/cargo-local-verify.sh test --locked --release -p op-editor-core --lib draft_layers
bash scripts/cargo-local-verify.sh test --locked --release -p op-editor-ui --lib composer_inline_draft
bash scripts/cargo-local-verify.sh test --locked --release -p op-host-native --features gl-host --lib r110_native_
bash scripts/cargo-local-verify.sh test --locked --release -p op-host-web --no-default-features --features canvaskit --lib r110_standard_serializes
bash scripts/cargo-local-verify.sh test --locked --release -p op-host-services --lib r110_selection_targets
bash scripts/cargo-local-verify.sh test --locked --release -p op-host-desktop --bin openpencil-desktop r110_native_modify
bash tools/check-wasm-bundle.sh
cargo build --locked -p op-host-web-server --release
export OPENPENCIL_REPLAY_DAEMON="${CARGO_TARGET_DIR:-$PWD/target}/release/op-host-web-server"
for lane in narrow wide; do
  for theme in dark light; do
    node docs/testing/r110-draft-context/candidate-replay.mjs "$OPENPENCIL_WASM_PKG_DIR" "$proof/r110" "$lane" "$theme"
  done
done
node docs/testing/r110-draft-context/candidate-replay.mjs "$OPENPENCIL_WASM_PKG_DIR" "$proof/r110" narrow dark pinned
node docs/testing/r110-draft-context/candidate-replay.mjs "$OPENPENCIL_WASM_PKG_DIR" "$proof/r110" wide light pinned
node docs/testing/r94-bottom-dock/replay.mjs "$OPENPENCIL_WASM_PKG_DIR" "$proof/r94" verify
node docs/testing/r99-composer-model/replay.mjs "$OPENPENCIL_WASM_PKG_DIR" "$proof/r99"
node docs/testing/r103-add-to-context/replay.mjs "$OPENPENCIL_WASM_PKG_DIR" "$proof/r103" verify
```

The constant compact/stacked dock formulas and tool hit regions are unchanged.
The draft keeps a layer context if it moves to the sidebar or adds an
attachment. Never-opted-in legacy drafts retain canvas selection fallback.
The underlying document continues to be the normal turn document. Removing
an atom omits its ID from the explicitly selected targets, not from the
document itself.

The worker reran the verified baseline in all four lanes. Backspace changed
zero pixels in the selection-label witness in every lane. The candidate
replay also rejected that package at its first inline-reference assertion.
The isolated Rust draft-model and layout probes used source with lightweight
host and painter boundaries. They passed without a Cargo/Wasm build and do
not replace the compiled crate tests or candidate browser lanes above.

## Integrated verification and live review

The integration includes `d98e5a570` for inline draft state and Standard
targets, and `865275c08` for first-click canvas routing. The first built
candidate could delete and undo a draft token, but a blank press after
select-all deletion only blurred the input and left both canvas layers
selected. Fresh narrow and wide Pen replays each used one trusted blank click
to clear both the draft focus and the canvas selection. Both hosts now blur
the floating draft without swallowing the canvas press. The author document
stays unchanged. [Before and after receipts](candidate-receipts.json) · [Pen first-click witness](pen-canvas-first-clear.png)

The final package is `4755667f34806cafc1bea183e8319d6da9488374069fbdf0aedbd4b8fb2ce68e`.
It has 0 `env.*` imports and 6,271,996 bytes gzip against the 6,291,456-byte
ceiling. Four light/dark, narrow/wide captures exercise editing, one-click
blur and clear, retained context, single-item and full-range deletion, undo,
and a CDP composition. Their captured Standard bodies contain the exact text
`only author 文` and no selected IDs, although the second layer is still
selected. The composition initiates with trusted input. Chrome also emits
one derived, untrusted composition-end event per lane. This is not a system
IME test. Two additional captures send by Enter and contain both layer IDs
in draft order, again with only the second selected on the canvas. All six
requests are intercepted before reaching the daemon. [Removed token](candidate-removed.png) · [Retained and live tokens](candidate-pinned.png) · [Browser receipts](candidate-receipts.json)

Twelve focused compiled Rust tests cover the model, layout, native input,
Web serialization, daemon isolation and desktop planning. Both native input
tests were rerun with the focus change. R94 Dock, R99 model chooser and R103
context and attachment regression replays passed on the same final Web bytes.
This does not cover a signed-in provider or a native desktop-window visual
replay.

The verified Web build and rebuilt Standard daemon run on the independent
`http://127.0.0.1:4311/` review. Close the left sidebar and click the pink
rectangle to see its inline token. Enter text after the token, click blank
canvas and select the green rectangle to see the retained and live tokens
together. The earlier 4310 session was actively changing during verification
and was left running with its own bound file and package. The test uses the
existing Rust `target` and a single fixed review package slot. [Live browser and build receipt](preview.json)
