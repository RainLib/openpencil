# R143 · Pen-style Linear placement in the SVG picker

**Primitives → Import Image or SVG…** on Web and desktop requests
`SvgLinearPlacement::PenEndpoints`. The shared importer maps the authored
endpoint delta into the baked Path box and uses its direction and length.
The normalized mapped midpoint and original stops use the existing Linear
encoding. `SvgAppearance` retains the inverse-transpose color field.
Both policies share the parser, supported local pad paint servers, shapes,
IDs, stacking, selection, and undo. There is no new renderer, picker option
or serialized policy.

| Entry | SVG placement |
| --- | --- |
| Web and desktop Primitives, including the existing keyboard and accessibility dispatch | Explicit `PenEndpoints` carried through the pending file action |
| Dashboard Image, which uses the same host picker | Explicit `SvgAppearance` |
| Web file drop and OS clipboard files, which use the same insertion helper | Explicit `SvgAppearance` |
| Desktop file drop | Remains on its existing drop routing, not the SVG picker |
| FFI shell action and byte import | Same shell ABI, still uses the default named importer |
| Existing programmatic, allocator and command APIs | Default `SvgAppearance` |
| Quiver/generator completion and the MCP `import_svg` tool | Still use `EditorCommand::ImportSvg` → allocator import, with no picker policy |
| Raster import, image fill/relink, and reopening a saved `.op` | Unchanged |

Tests use both exact SVGs measured in R140. The Rust cases compare both
policies to their geometry oracle and original stops, compare serialized
layout/IDs after stripping only angle and box geometry, cover the defaults,
and check one Undo, Redo, and the canonical JSON representation. Both modes
keep the existing solid or authored fallback for coincident/non-finite axes,
unsupported repeat, and external references. [R140 fixtures and receipts](../r140-affine-svg-reference/README.md)

## Verified without a build

- Nine Node checks passed. The unrounded endpoint model differed from the
  actual Pen colors by at most **one** RGB level in every path across all 42
  samples. The unchanged R140 checker still allows at most two levels
  and keeps its existing geometry tolerances. This is a model comparison,
  not a measurement of the new build's renderer.
- The real-chooser replay was exercised as a negative control using the
  pre-R143 Web package (Wasm SHA-256 `4dcb3bed58322c1b5182dc91338f9367a8eb40ba01f1ef2b6caef576101997b0`)
  at 760 CSS px and DPR 2. The exact R139 file used trusted chooser events,
  selected the new Frame, saved with HTTP 200, undid as one group, and
  reopened with the same saved frame and registered crop. The Pen checker
  then correctly rejected the old affine endpoints by **16.57770017 CSS
  px**. Its old affine pixels differ from Pen by **150** levels in both
  captures. The two untransformed controls differ by at most one.
  [Negative-control receipt](predecessor-760.json)
- Changed Rust files passed `rustfmt --check`. The widget boundary and
  `git diff --check` passed. The duplication audit requires the Jian
  submodule, which is not initialized here. No dependency was fetched.

## Coordinator verification

Run the Rust checks in the fixed integration target. No Rust or Wasm
builds were run in the worker checkout.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core svg_import
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core svg_generation_session
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui real_entries_delegate_to_local_actions_and_leave_before_an_import
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --test editor_menus rail_menus_run_real_skia_hit_and_key_paths_at_both_widths
bash scripts/cargo-local-verify.sh test --locked -p op-engine-ffi import_shell_action_consumes_the_file_request_exactly_once
```

Supply the integrated package and daemon to the replay. Each run launches
only disposable loopback instances on allocated ports with a scratch
config and a fresh Chrome profile. It verifies both exact fixtures via
the actual picker, bound Save, Undo and cold reopen before calling the
existing R140 checker on the registered crops. It retains the actual
saved files and screenshots even when the Pen oracle rejects them.

```sh
DIR=docs/testing/r143-svg-picker-placement
OUT="$(mktemp -d /tmp/op-r143-replay.XXXXXX)"
node --test "$DIR/ideal-endpoints.test.mjs" docs/testing/r140-affine-svg-reference/oracle.test.mjs
node "$DIR/replay.mjs" "$OUT/narrow" "$PACKAGE" "$WEB_SERVER" 760
node "$DIR/replay.mjs" "$OUT/wide" "$PACKAGE" "$WEB_SERVER" 1100
```

The older R139 standards-appearance replay targets the previous picker
policy. Its Chromium comparison is still the expected result for the
standards route, not for this picker on the affine cases. The new package
and the native desktop file dialog remain to verify in integration.
