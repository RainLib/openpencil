# R129 implementation and handoff

The Layers context keeps every existing operation. Settings is the new
last row in the same group as Layer actions, so the ordinary one-layer
root grows from 454 to 482 CSS px. **End → Up → Right → Enter** still
opens the real R8 Rename editor. The blank professional canvas gets a
Settings-only context root. This change does not add Pen's separate
“Paste here” command or replace the selected-canvas and page menus.

Both roots use the same 160.40625 × 129 child, a 4 px gutter, 28 px rows
and the 9 px separator before Open settings. Each checkbox keeps both
menus visible, updates its checked state and takes focus. Esc closes the
child, then returns to the originating layer or canvas. Open settings
uses the actual Settings modal's System tab. Its three canvas controls
and the existing Web-only wheel control are reachable by Tab/Shift+Tab.

The three flags are user preferences, not .op properties or history
records. Both snap settings default on, and the Show pixel grid switch
does not affect snapping. The desktop settings file and Web account
partition share the same wire shape. The two hosts capture the resolved
scene once before a move or resize, and evaluate every new pointer
position against that unsnapped origin. The original host performs its
existing mutation, scene update, drop and history handling.

## Evidence and boundaries

The [reference](README.md) establishes the ±4.75/±5 CSS px boundary at
100%. The implementation uses a 5 CSS px exclusive threshold with a
small floating-point tolerance. Exact Pen behavior at other zooms was
not measured.

An additional disposable Pen guest at 1298 × 1029, DPR 2, 100% held the
reference Y at 80.93. With only object snapping, aiming for 77.43 landed
at 80.93. With both on it landed at 80, while aiming for 84.43 landed
at 81. With pixel snap alone the same two aims landed at 77 and 84.
A bottom-right resize from height 47 by 4 aligned to height 53.25 with
objects only, and 53 with both on, without changing its origin. These
results fit pixel rounding before the alignment search and integer
corrections toward the guide when both are on. The held object-resize
screenshot sampled a 1 CSS px orange guide (RGB 242,69,24). The shared
renderer uses that color and stroke but does not reproduce Pen's
endpoint marks.

The new snaps apply to one visible, editable, untransformed active-page
root with finite resolved bounds in the professional canvas. There are
no new snap semantics for nested/flow children, selections of several
nodes, Scale or rotation tools, Option-drag clones, or transient
modifier overrides. Hidden, fully transparent, locked, pinned, masked,
rotated, flipped and dynamically enabled nodes do not participate.
Object candidates are capped at 1,000 roots as in the previous native
guard. There is no new spacing-distribution guide or reparent policy.

## Repository verification

The worker used rustfmt, static diff and script validation, the widget
boundary and cross-crate duplication checks. No Cargo command or app
build ran in the child. The isolated historical CanvasKit replay
uses the frozen R123 package and a random loopback port per viewport.
It demonstrates that the old package has no Settings disclosure, moves
fractionally, and always resizes this witness from its rounded layout box.
The positive replay and the new Rust
regressions need the R129-integrated build from the coordinator's
existing target.

```sh
# Use the coordinator's one existing CARGO_TARGET_DIR.
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui canvas_snapping_tests
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui system_tab
bash scripts/cargo-local-verify.sh test --locked -p op-editor-host-core snapping_preferences
bash scripts/cargo-local-verify.sh test --locked -p op-host-web snapping_preferences
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --test editor_menus context_settings
bash scripts/cargo-local-verify.sh test --locked -p op-host-native node_drag_snap

OPENPENCIL_REPLAY_DAEMON="$R129_SERVER" node docs/testing/r129-context-settings/replay.mjs "$R129_PACKAGE" /tmp/openpencil-r129-replay
OPENPENCIL_REPLAY_DAEMON="$R123_SERVER" node docs/testing/r129-context-settings/replay.mjs "$R123_FROZEN_PACKAGE" /tmp/openpencil-r129-baseline baseline
```

The positive browser replay uses the checked-in fixture on both widths,
trusted input, actual CanvasKit paint, and the managed document readback.
It covers R8 Rename, both menu paths, keyboard and two-Esc focus,
independent switches across reload, actual movement and resize, an
ongoing pointer leaving a guide, and one-entry Undo/Redo. The fixture
shifts the reference test's Y values by 260 so the full pointer path is
in view at 100% on both widths.

Three new keys are present in all 15 locales:

- `settings.system.snapToPixelGrid`
- `settings.system.snapToObjects`
- `layerMenu.openSettings`

After the parent's complete Add Flex locale patch, the shared catalogs
have **2308** keys. Update the hard-coded 2305 in
`tools/export-i18n-catalogs.py` and
`crates/op-i18n/src/i18n/catalog_integrity_tests.rs` at integration. A
temporary catalog check with the parent's Flex entries verified all 15
key sets at 2308 without editing the parent checkout.

## Integrated build and actual browser result

`4274ee6dc`, `ad7e4c10c`, `e20c172d7` and `db8d004b6` were verified on the
same fixed Rust target. The release editor Wasm was 6,146,359 gzip bytes and
zero `env.*` imports under the unchanged 6,291,456 limit. All 15 catalogs
contain the same 2308 keys. **93 focused Rust test executions** passed across
the shared code and hosts, including the real Skia menu tests and the
`settings-io` round-trip test. No native desktop window was operated.

At **1298 × 1029** and **820 × 760**, Chrome verified the real Layers Settings
and empty-canvas menus, checked values, right/left flip, keyboard and two-Esc
focus, in-place toggles, persisted reload, and actual System tab actions.
At 100% zoom the object snaps landed at Y178 for ±4.75 px and not for ±5 px.
Without pixel snapping the resize was 41.25 × 55.25. With it enabled the same
gesture authored 41 × 55 while leaving (148.11, 287.68) intact. The real
orange guide disappeared after the held pointer left its range. One Undo
restored each gesture and preference changes did not write the `.op` file.
The two existing R8 menu lanes and 22 R114 held-Move/Escape cases passed.

This product menu still uses the existing Layer actions row and a 482 px
root. The 160.40625 × 129 Settings child matches the measured size, not the
entire parent menu or its animation details. Pen's Paste here, snapping
on nested or rotated content, and full guide endpoints remain outside
this slice. This package is later than the preserved 4317 Shader preview.

[Trusted browser receipts](integrated-receipt.json) ·
[Compact empty-canvas Settings](openpencil-narrow-settings.png) ·
[Live alignment guide](openpencil-live-guide.png)
