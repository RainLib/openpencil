# R280 · Composer project context

[Pen's AI agents guide](https://docs.pen.dev/core-concepts/ai-agents#add-context) describes filtering **Open editors** and **Workspace files** from the draft, seeing the file's relative folder, and confirming a specific row. R280 uses the same interaction, but a confirmed file stages the actual selected bytes as a normal removable attachment. The existing `/` skills, Fonts, and native/browser file choosers remain available. [R279 captures and replay](../r279-chat-mentions/README.md)

## Desktop scope

- A saved `.op` or `.pen` binding grants the containing folder, not ancestors discovered by walking up the filesystem. **Choose project folder…** can explicitly grant a containing project folder. It keeps the draft and query and does not stage any file. Save untitled designs into a project before using this group.
- A single worker reads file metadata only when `@` opens. It visits at most 4,096 entries across eight nested levels and displays at most 512 attachable regular files. Long names, hidden entries, common generated trees, nested sibling repositories, external mounts, links and oversized files are omitted. The home directory, broad OS folders and internal app-state directories cannot become project roots.
- The window binds each snapshot to the mounted design epoch and saved path. Changing tabs or Save As invalidates old results. The broader folder choice is in-memory and scoped to that binding. Reopening `@` refreshes the list within that grant. Before reading from a chosen row, Desktop verifies the grant and the matching file identity and metadata with no-follow handles. It rejects replacements instead of attaching whatever currently lives at that path.
- Browser Web never gets the source or a daemon filesystem endpoint. It still offers the real browser file input and Fonts. No Browser font-storage code is touched. Existing attachment size/count, format and provider limitations remain in force. Only deliberate attachment selection reads file bytes and only a subsequent send forwards them.

## Pinned layout

The empty draft advertises only the available `@` and `/` sources. Narrow docks switch to the short hint instead of cutting off the commands. The former file and skill/font strips now use one shared, wrapping strip above the draft. Files, skills and fonts remain thumbnail-free and individually removable. The editable draft, IME caret and Add/Run/Model/Send footer retain their anchors. Floating and touch composer layouts keep their existing placement.

## Synthetic verification

In the build-owning worktree, with its established Cargo target and without configuring a provider:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib composer_mentions
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib ai_chat_mention_picker
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib pinned_composer
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop chat_project
```

The two Desktop test modules use synthetic project trees and mock completion. Tests cover parent versus explicit project scope, forbidden roots, hidden/oversized/generated entries, a stale root or file, link replacement, result bounds, stale tab/Save As identities, and the exact bytes staged with a pending turn. The core/widget tests cover path separators, case-insensitive path selection among duplicate names, IME, caret, chooser cancellation semantics, commands and accessibility identity. The pinned geometry tests check a single strip for mixed context, all eight chips and their removal targets at 122 px, and unchanged draft/caret/footer bounds.

The filesystem tests can also run without a Cargo build. On Unix, set `depdir` to an existing compatible native `target/debug/deps` and point the `rustix_rlib` and `tempfile_rlib` variables at the `rustix` 1.1.x (`fs` enabled) and `tempfile` `.rlib`s already in that directory. Use the same toolchain that produced those artifacts.

```sh
scratch=$(mktemp -d)
rustc --edition=2021 --test docs/testing/r280-composer-project-context/standalone.rs \
  -L "dependency=$depdir" --extern "rustix=$rustix_rlib" --extern "tempfile=$tempfile_rlib" \
  -o "$scratch/r280-project-files"
"$scratch/r280-project-files"
```

The five filesystem tests passed on macOS with the pre-existing dependency artifacts. Targeted formatting and `git diff --check` passed. The widget-boundary script reports unchanged baseline Web offenders. The duplication ratchet could not run in this worker checkout because `vendor/jian/crates` is not populated. The dispatch did not run Cargo compilation, a new candidate UI or a Windows executable.

For a Desktop candidate smoke test, save synthetic designs in two different temporary project directories. Create `refs/Brief.md` and `src/Brief.md` beside the first design, then type `@src/bri`. Confirm the filtered result by keyboard. Verify the attachment chip is above the text, Enter only confirmed the row and the remaining text/caret did not move. Remove the attachment, switch to the other saved design, reopen `@` and verify the first project's paths are gone. Verify the same-folder grant through **Choose project folder…**, using an ancestor that contains the active design. Do not configure or call a provider.

For the Web candidate, run the [R279 browser replay](../r279-chat-mentions/README.md#verification) at both viewport widths in its disposable daemon, passing `pinned` as the final argument. It checks real `@` Fonts and browser chooser, `/` skill selection, IME commit, and the intercepted Standard payload. On the staged screenshot, the Markdown, skill and font chips should share the strip above the draft. It also checks the announced shortcut hint. The replay's preview ports are independent of 4329 and 4336.

## Integrated result

The six native project tests passed in the fixed build target, including attaching the original selected bytes and refusing the old binding after a different tab or Save As. The focused editor tests and all 348 chat widget tests passed. The actual macOS project-folder dialog and Windows execution were not part of this replay.

Chromium at 1280 × 1029 and 820 × 900 loaded the exact optimized candidate `939b1973ffc5136946eb6a4c64a4a2506e1fa95e01fea085e1161449860d3650`. All three removable chips ended 36 CSS pixels above the draft caret in both layouts. The empty field advertised both commands, the real upload returned the original file bytes, and no provider was called. [Pinned layout](context-above-draft.png) · [Empty hint](empty-hint.png) · [Wide receipt](receipt-wide.json) · [Narrow receipt](receipt-narrow.json)

That candidate passed the 6 MiB Wasm gate at 6,280,541 gzip bytes with zero `env.*` imports. Browser sidebar and Live Browser canvas regressions passed at both widths. Existing 4329 and 4336 previews were not replaced.
