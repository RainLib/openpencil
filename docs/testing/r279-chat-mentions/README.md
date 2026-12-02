# R279 · Composer skills and context

Pen documents a single composer field for choosing skills with `/` and filtering open and workspace files with `@`. Skill instructions travel with the request. In a fresh anonymous Pen Web profile at 1280 × 1029, `/` in a synthetic draft attempted to update skills, the offline update failed, and the draft and caret remained editable. A separately typed `@` and query also stayed as editable text without a list. Desktop catalog behavior was not inferred from Web. The existing R103 evidence is the reference for the compact upward picker and neutral highlighted row. [Pen docs on context and skills](https://docs.pen.dev/core-concepts/ai-agents) · [R103 measured geometry](../r103-add-to-context/README.md)

## OpenPencil behavior

- `/`, or **Add to context → Pick a skill**, opens an in-draft filter. Enter or a pointer picks a real skill. The typed trigger and filter are replaced by a removable chip. Desktop reads built-in registry metadata and installed `SKILL.md` metadata from supported user skill roots. Web obtains only built-in names and descriptions from its daemon, not skill bodies or server-local files. The selected skill is recorded on the user turn and its actual instructions reach the selected runtime. An unavailable skill fails the turn honestly instead of sending a label as a prompt.
- `@` offers an actual file chooser and font families from the editor's imported, bundled, and host-enumerated lists. Desktop additionally offers saved **Open editors** with live host-owned file bindings. The picker attaches that saved snapshot, not unsaved edits. Web uses the browser chooser, exposes no server-local files, and says local document lists are desktop-only. Neither host invents a workspace file index. Desktop opens multiple selections through the existing native dialog. The browser chooser still selects one file at a time.
- Files retain bytes in the attachment send path. Fonts carry their exact family names as reference context. No font bytes are read or transferred by a font mention. Existing local agent transports and binary/media limits still apply. Ordinary built-in HTTP turns can read UTF-8 file contents up to 32 KiB of text per file. Unsupported binary documents produce an error instead of a local path presented as remote content. Existing image and hosted-provider restrictions were not widened.
- Arrows move within suggestions, Enter picks the focused item, and another deliberate Enter sends under the normal composer rules. Escape dismisses the picker without deleting author text or blurring the input. The field retains the caret and suppresses suggestions during IME preedit. Accepted matches remove only the trigger span, retaining the rest of the draft and the existing inline layer tokens. Attachment and reference chips can be removed before sending. The catalog and new picker are scoped to Desktop and daemon-backed Web.

## Verification

Run these in the build-owning worktree using its existing target. These fixture tests do not require a real provider or user document.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib composer_mentions
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib ai_chat_mention_picker
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib chat_turn_context
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib r279_web_standard
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop chat_mentions
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop stages_the_chosen_saved_document_bytes
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --no-default-features --features canvaskit --lib r279_standard_carries
```

The Chromium replay opens the real skill catalog and suggestions, issues native browser input, exercises the file chooser with generated Markdown, and intercepts the exact Standard request. It uses its own daemon and fixture, not an active preview. No model, CLI agent, or provider connection is allowed. The anonymous Pen probe never submits a turn.

```sh
scratch=$(mktemp -d)
node docs/testing/r279-chat-mentions/pen-reference.mjs "$scratch/pen"
export OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/rebuilt/op-host-web-server
node docs/testing/r279-chat-mentions/replay.mjs /absolute/path/to/web-package "$scratch/wide" wide
node docs/testing/r279-chat-mentions/replay.mjs /absolute/path/to/web-package "$scratch/narrow" narrow
```

## Integrated result

The fixed Cargo target passed 345 chat UI tests and the focused core, daemon, desktop and Web request tests above. With the resulting daemon and the optimized Wasm `0f983005d4151635ff1b5d5b29507a7c593d9988e578fd7524484ef8ca378aa6`, Chromium exercised the **Chat** sidebar at 1280 × 1029 and 820 × 900. It chose `/dashboard`, selected `Archivo` by name, attached the real fixture through the browser file picker, dismissed a second `@` with Escape and committed `文` via IME. No choice sent prematurely. One deliberate Enter sent the selected skill, exact family and original Markdown bytes to the intercepted Standard route. The document was unchanged and no provider was contacted. The daemon test separately resolves the skill to instructions at the runtime boundary. [Wide receipt](receipt-wide.json) · [Narrow receipt](receipt-narrow.json)

The compact captures show the [skill query](skills.png), [font query](font-context.png) and [staged draft](draft.png). They use the synthetic model name `R279 Mock`. Desktop's actual imported Browser family also appears in the native accessibility tree and reaches the pending turn when selected. [Native font and composer verification](../r279-browser-fonts/README.md#integrated-result)

The same optimized bundle passed the 6 MiB gzip gate at 6,277,163 bytes and both Wasm modules have zero `env.*` imports. The Web Browser sidebar and canvas interaction replays passed at both widths. Existing preview instances were not replaced. The two settled R279 worktrees were clean, merged and removed without deleting their branches.
