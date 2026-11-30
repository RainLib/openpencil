# Desktop tabs use the actual open documents

[R282](../r282-desktop-tab-strip/README.md) replaces the earlier overflow
paging with a clipped scroll strip and drag ordering. The evidence below
describes the original document ownership and routing.

New, Open, Recent and a dropped or forwarded `.op` / `.pen` now enter the
desktop window's document strip. Reopening the same bound path selects its
existing tab. Tabs with equal file names can have different paths. A stable
ID, not the visible label or the recent list, identifies each tab. Overflow
retains the active tab and gives other open IDs a reachable page.

Only the mounted document has a canvas renderer. The old tab's editor state
and path are parked in memory. Selection, Undo, unsaved edits, camera and
the Chat draft survive the round trip. A stale pointer release cannot move
the newly mounted file. Save targets the current tab's actual path. Save
As cannot overwrite a document parked in a different tab. Closing an
edited tab asks about that document. The last tab returns to Home.

## Verified scope

- 2,266 shared widget tests passed, including measured non-overlap,
  overflow, narrow widths, dirty dots and full accessible names.
- Five targeted Skia host tests exercised real tab geometry, including
  native `AccessKit` actions. The desktop binary's five owning tests
  exercised actual pointer and semantic tab activation, two distinct
  `board.op` files, background Save, preserved draft / selection / Undo,
  inactive close cancel and Save As, last close, and a coalesced pointer
  gesture at the tab boundary. Another 44 persistence tests passed.
- A disposable macOS window used native `AXPress`
  to open Components, create an untitled tab, return to the gallery and
  close the inactive tab. Each action was confirmed from the resulting
  OS accessibility tree, in the background. The Components panel and
  its real group of origins survived the switch. The sample checksum was
  unchanged. The initially idle click exposed a missing event-loop wake.
  The fixed adapter wakes after enqueueing the first request in each
  batch and passed six accessibility tests. The background window was
  exposed as a thumbnail, so this verifies the OS action path, not
  full-size native pixel geometry. [macOS receipt](desktop-tabs-native-receipt.json).
- The runnable binary is `target/debug/openpencil-desktop`, built in the
  coordinator's existing target. No copy of the Rust binary is required.
- The integrated Web gate passed independently at 6,288,099 gzip bytes
  with zero `env.*` imports. Components drop and Comments each passed
  their two-width Save and cold-open tests on that exact build.
  [Integrated Web placement receipt](desktop-tabs-web-regression.json).

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib document_tabs
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop document_tabs -- --test-threads=1
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop persistence -- --test-threads=1
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop a11y -- --test-threads=1
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop --bin openpencil-desktop
```

The native window replay did not drive the actual system picker or a
dirty-window confirmation dialog. Tabs are desktop-only. They do not
restore a project after quitting. Running
jobs still scoped only to the mounted desktop document must finish or stop
before it is moved to another tab. Collaboration replacement retains its
existing gate. Pen's [desktop navigation](https://docs.pen.dev/core-concepts/pencil-interface#home-and-document-tabs-desktop)
is the interface reference, not evidence that the current file strip is
pixel-identical.
