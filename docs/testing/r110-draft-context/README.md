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

The candidate replay also commits a trusted Chromium IME composition. It
intercepts the Web Standard POST at the browser request stage and fulfills it
locally. The receipt compares the author text, the empty `selectedIds` array
and the request's unchanged document against the live selection and original
author bytes. No AI request reaches the daemon or a model provider. The safe
Rust serialization and native planning tests exercise the corresponding
requests without starting any transport.

Use only the build-owning checkout, its existing fixed Cargo target and a
fresh output directory for the candidate package and replay receipts.

```sh
proof=$(mktemp -d)
export OPENPENCIL_WASM_PKG_DIR="$proof/pkg"
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core draft_layers
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui composer_inline_draft
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host r110_native_backspace
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --no-default-features --features canvaskit r110_standard_serializes
bash scripts/cargo-local-verify.sh test --locked -p op-host-services r110_selection_targets
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop r110_native_modify
bash tools/check-wasm-bundle.sh
cargo build --locked -p op-host-web-server --release
export OPENPENCIL_REPLAY_DAEMON="${CARGO_TARGET_DIR:-$PWD/target}/release/op-host-web-server"
for lane in narrow wide; do
  for theme in dark light; do
    node docs/testing/r110-draft-context/candidate-replay.mjs "$proof/pkg" "$proof/r110" "$lane" "$theme"
  done
done
node docs/testing/r94-bottom-dock/replay.mjs "$proof/pkg" "$proof/r94" verify
node docs/testing/r99-composer-model/replay.mjs "$proof/pkg" "$proof/r99"
node docs/testing/r103-add-to-context/replay.mjs "$proof/pkg" "$proof/r103" verify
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
