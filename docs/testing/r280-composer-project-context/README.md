# R280 · Composer project context

[Pen's AI agents guide](https://docs.pencil.dev/core-concepts/ai-agents#add-context) describes filtering **Open editors** and **Workspace files** from the draft, seeing the file's relative folder, and confirming a specific row. R280 uses the same interaction, but a confirmed file stages the actual selected bytes as a normal removable attachment. The existing `/` skills, Fonts, and native/browser file choosers remain available. [R279 captures and replay](../r279-chat-mentions/README.md)

## Desktop scope

- A saved `.op` or `.pen` binding grants the containing folder, not ancestors discovered by walking up the filesystem. **Choose project folder…** can explicitly grant a containing project folder. It keeps the draft and query and does not stage any file. Save untitled designs into a project before using this group.
- A single worker reads file metadata only when `@` opens. It visits at most 4,096 entries across eight nested levels and displays at most 512 attachable regular files. Long names, hidden entries, common generated trees, nested sibling repositories, external mounts, links and oversized files are omitted. The home directory, broad OS folders and internal app-state directories cannot become project roots.
- The window binds each snapshot to the mounted design epoch and saved path. Changing tabs or Save As invalidates old results. The broader folder choice is in-memory and scoped to that binding. Reopening `@` refreshes the list within that grant. Before reading from a chosen row, Desktop verifies the grant and the matching file identity and metadata with no-follow handles. It rejects replacements instead of attaching whatever currently lives at that path.
- Browser Web never gets the source or a daemon filesystem endpoint. It still offers the real browser file input and Fonts. No Browser font-storage code is touched. Existing attachment size/count, format and provider limitations remain in force. Only deliberate attachment selection reads file bytes and only a subsequent send forwards them.

## Synthetic verification

In the build-owning worktree, with its established Cargo target and without configuring a provider:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib composer_mentions
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib ai_chat_mention_picker
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop chat_project
```

The two Desktop test modules use synthetic project trees and mock completion. Tests cover parent versus explicit project scope, forbidden roots, hidden/oversized/generated entries, a stale root or file, link replacement, result bounds, stale tab/Save As identities, and the exact bytes staged with a pending turn. The core/widget tests cover path separators, case-insensitive path selection among duplicate names, IME, caret, chooser cancellation semantics, commands and accessibility identity.

The filesystem tests can also run without a Cargo build. On Unix, set `depdir` to an existing compatible native `target/debug/deps` and point the `rustix_rlib` and `tempfile_rlib` variables at the `rustix` 1.1.x (`fs` enabled) and `tempfile` `.rlib`s already in that directory. Use the same toolchain that produced those artifacts.

```sh
scratch=$(mktemp -d)
rustc --edition=2021 --test docs/testing/r280-composer-project-context/standalone.rs \
  -L "dependency=$depdir" --extern "rustix=$rustix_rlib" --extern "tempfile=$tempfile_rlib" \
  -o "$scratch/r280-project-files"
"$scratch/r280-project-files"
```
