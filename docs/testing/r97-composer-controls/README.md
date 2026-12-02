# R97 · Floating composer controls

Pen’s floating chevron opens a **searchable model and provider picker**, not the conversation sidebar. That is the highest-priority behavior mismatch left after R94’s dock geometry work.

Both lanes used trusted Chrome input in fresh dark-mode profiles at 820×900 and 1298×1029 CSS px, DPR 2. The public editor (`page-de931e5f62c3b46b.js`) was loaded anonymously and put offline before any interaction with the blank scratch document. OpenPencil ran a copy of the R82 fixture on an ephemeral daemon with a fresh config, using the parent’s R94-enabled bundle read-only. The served Wasm SHA-256 was `82e4bab7147a5a01475c47b7bd7e64651bba68b850089c3632fa0982a921a9ce` in both lanes. The existing R94 geometry and input verifier also passed on that digest.

| Control | Anonymous Pen, repeated at both sizes | OpenPencil, same sizes |
| --- | --- | --- |
| Chevron just left of Send | Pointer in blank, selected and drafted states opens the same `dialog` with focus in `Search models…`. The floating input stays in place and does not open the left sidebar. Search text stays separate from the draft. Escape closes the picker and restores the draft caret. | All three clicks open the left **Agent** sidebar instead. The Move toolbar shifts from x=12 to x=398 and there is no model popup. Clicking the empty model pill in the Agent sidebar focuses the prompt, not a picker. |
| Add to context | The named `+` opens a focused `menu` with **Add image or file**, **Add from workspace**, **Choose a style**, **Pick a skill**, in that order in all three states. ArrowDown then Enter in the open blank menu opens the native multi-file chooser. Clicking the workspace row opens **Attach from workspace** and shows “No session credentials available” with **Attach** disabled. | In blank and selected states `+` opens the native single-file chooser directly, with no intervening menu. |
| Selected-layer chip | A selection inserts an inline, non-editable chip (`Rectangle` for one layer, `2 nodes` in the multiselect probe). Chrome exposes a generic node, not a separate focusable button. Clicking either chip body does not remove it or change canvas selection. With the caret immediately after the single chip, Backspace removes only the draft token. The same rectangle stays selected with the same Inspector values. | Both chip bodies focus the prompt’s IME without changing the selection IDs. Backspace from the empty prompt leaves the single selection label painted and the rectangle still selected. The fixture document is unchanged. |

**Chevron keyboard and AX.** Tab from the composer reaches **Run settings (1 agent, 0 variations)** and then the chevron. The chevron has no accessible name or title but is a focusable AX `button` with `hasPopup=dialog`. It exposes `expanded=false` at rest and `expanded=true` with a dialog control relation when open. Space produced a trusted keyboard click (`detail=0`) in all three states. Blank Enter was prevented and produced no click or popup in both runs. Enter was not used on a drafted composer. OpenPencil’s floating chevron and `+` were not separate buttons in the tested web accessibility overlay.

**Measured popup.** The Pen chevron is 18×16 and the picker is 240×170, right-aligned to the trigger and 4 px above it. The blank → selected/drafted popup origins were `(450.5, 684)` → `(292, 684)` at 820 px and `(689.5, 813)` → `(575, 813)` at 1298 px. The main list said **No models found**. Clicking the **Image model** and **SVG provider** rows actually opened secondary option lists, with **Nano Banana Lite** and **pen.dev core** shown as the respective current values. **Add more providers** was visible but not activated.

The only demonstrated gate is workspace attachment in this offline anonymous session. The chooser was intercepted without selecting a file. Provider choices, style and skill outcomes, signed-in catalogs and submission were not tested. No login or send action was taken.

## Priority slice

Route just the floating chevron to the shared `AIChatHit::ToggleModelPicker` flow. Keep the R94 draft and trigger rectangle stable when the picker opens (`floating_draft()` currently excludes `model_picker.open`) and anchor the popup above that rect. The empty-config picker must open without provider discovery or a sidebar transition. Expose a named **Choose model** button with expanded state and dialog semantics, supporting both Enter and Space, and return focus to the unchanged draft on Escape. Keep Run Settings and the existing sidebar entry independent. Leave provider-setting changes, the Plus menu and chip editing for separate work.

## Reproduce

From the worker root, point `parent` at the worktree that owns the existing package and daemon. These commands do not build or write to preview port 4310.

```sh
proof=$(mktemp -d)
parent='../feat-对齐pen.dev'
export OPENPENCIL_REPLAY_DAEMON="$parent/target/release/op-host-web-server"
node docs/testing/r97-composer-controls/pen-reference.mjs "$proof/pen" narrow
node docs/testing/r97-composer-controls/pen-reference.mjs "$proof/pen" wide
node docs/testing/r97-composer-controls/local-replay.mjs "$parent/target/web-package" "$proof/local"
node "$parent/docs/testing/r94-bottom-dock/replay.mjs" "$parent/target/web-package" "$proof/r94" verify
```

Each lane emits PNGs and JSON with the trusted event receipt. Start with the Pen `draft-chevron`, `draft-chevron-escape`, `blank-add`, `workspace-add` and `chip-backspace` snapshots. Compare with local `draft-chevron`, `blank-add`, `sidebar-model` and `selected-chip-backspace`. In a manual Pen replay, draw one rectangle with R and a drag after going offline, type a harmless unsent draft, then click the chevron. To test chip removal, use the empty selected draft, click just to the right of the chip and press Backspace with the caret visible.
