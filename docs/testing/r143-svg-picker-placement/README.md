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

## Reference and negative controls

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
- The first integrated R143 build passed the editable endpoint check but
  rendered the R139 transformed path three levels from Pen. Its seven
  actual pixels exactly match the model with integer `[56, 77, 104, 53]`
  instead of the authored `[56.25, 77.15, 103.75, 53.1]` Path box. Both
  controls still matched. This isolated a layout issue, not a need to
  loosen the color or geometry thresholds. [First integrated crop](rounded-pre-fix.png)
- R146 reads unrounded solved Taffy bounds for fixed-size SVG `d` paths
  positioned absolutely, at root or in a stack. This covers the picker
  wrapper, which omits the `layout` field but gives each Path a position.
  Flex-flow children, token-sized paths, and unrelated layer types keep
  the existing layout policy. The Path silhouette and its box-relative
  paint share the same fractional bounds. No additional wire fields are
  written into existing `.op` files.

## Integrated release

| Verified route | Reference and measured result |
| --- | --- |
| Web Primitives picker, 760 and 1100 CSS px at DPR 2 | The 42 samples across both SVGs are within **one RGB level** of Pen at each width, both mounted and cold. The worst editable endpoint error is **0.010818 CSS px**. All original stop fractions and colors are preserved. |
| Desktop Skia raster of all four exact Web-saved files | The same Pen oracle passes, again within **one RGB level** at all samples. The release did not automate the desktop operating-system file dialog. |
| Actual Web file drop at both widths | The standards route instead matches independent Chromium SVG within **one RGB level**, mounted and cold. Desktop Skia matches the Web sampled RGB exactly. |

Each picker run exercised trusted file input, initial selection, bound Save
200, single Undo and a cold open in a fresh Chrome/daemon pair. The scoped
native menu, Dashboard, FFI drain and SVG generation checks also passed. The
loader had 287 passing tests (two pre-existing skips), and the two Node
oracle files had 10 passing tests. These results do not generalize to
unmeasured SVG paint servers or clipping variants.

[760 receipt](verified-760.json) · [1100 receipt](verified-1100.json) ·
[Skia receipt](verified-skia.json) · [Standards drop receipt](verified-drop.json) ·
[Linear artwork crop](linear-canvas.png) · [Affine artwork crop](affine-canvas.png)

The integrated Wasm `ecbbe6d68a9df01b4d51606eb61bbcb6fa320f0e5c8c8839074dd2bb1812823e`
passes the bundle gate at **6,217,822 gzip bytes** with zero `env.*` imports.
The [local preview on port 4321](http://127.0.0.1:4321/) uses a disposable
four-board sample for both SVG inputs, Inter Bold and the existing glyph
shader animation. It leaves ports 4319 and 4320 unchanged. [Live Chrome receipt](preview.json)

## Coordinator verification

Run the Rust checks in the fixed integration target. No Rust or Wasm
builds were run in the worker checkout.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core svg_import
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core svg_generation_session
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui real_entries_delegate_to_local_actions_and_leave_before_an_import
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --test editor_menus rail_menus_run_real_skia_hit_and_key_paths_at_both_widths
bash scripts/cargo-local-verify.sh test --locked -p op-engine-ffi --features editor --lib import_shell_action_consumes_the_file_request_exactly_once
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
node "$DIR/native.mjs" "$OUT/skia" "$DESKTOP" "$OUT/narrow" "$OUT/wide"
node docs/testing/r139-svg-linear-import/replay.mjs "$OUT/standards" "$PACKAGE" "$WEB_SERVER" candidate drop
```

The explicit `drop` route keeps the R139 Chromium SVG comparison and
tests the same file through a trusted browser drop, Save and cold open.
Its older default picker argument is for a historical pre-R143 build.
The native Skia replay renders exact Web-saved bytes, not an OS file-picker
automation.

The [Jian bundle](jian.bundle) reconciles the local branch without a push.
It includes the required commits from the upstream ancestor
`b379d02a695ed64e1f1e490ad2d717614ffe70ba`. Use a clean Jian checkout that
already has that ancestor:

```sh
proof="$PWD/docs/testing/r143-svg-picker-placement/jian.bundle"
git -C vendor/jian bundle verify "$proof"
git -C vendor/jian fetch --no-tags "$proof" HEAD
git -C vendor/jian switch --detach c0ac409d815b6d8bb7daf5621d8bd73ec2d2d252
```
