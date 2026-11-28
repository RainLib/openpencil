# FX-06 · Opt-in isolated desktop CPU MP4 (R55)

This is a source-built Apple Silicon macOS candidate, not a new default
or a packaged app feature. `openpencil-desktop --export-isolated-mp4`
uses the same native render, frame clock and encoding library as File
→ Export → MP4. It runs the CPU MP4 render in a one-shot companion with
the two validated R51 Skia objects. The ordinary File menu, PNG, editor,
Preview, R15 Play, Web offline export and the explicit R23 daemon route
do not load or call the companion. The ordinary independent Web/native
gate stays strict and is still red. The candidate file pair passes that
same gate on the unchanged R16 draft.

## Build both binaries

Use the repository lockfile and Apple Silicon macOS. The companion build
uses two translation units from the public m148 Skia revision
`3f465e408337f13a543849ec70c767b2c5e6eeb3`. Use the verified Skia source
directory from [R47](skia-restore-control.md), such as the populated
`skia-bindings-0.97.2/skia` Cargo cache. An unpopulated cache does not
contain that source tree. The exact source can also be obtained from the
[pinned upstream tarball](https://codeload.github.com/rust-skia/skia/tar.gz/3f465e408337f13a543849ec70c767b2c5e6eeb3).
Point the build at that unpacked directory. There is no private SDK,
binary patch, or full Skia rebuild needed. The desktop and vendored
Web CanvasKit are built normally.

```sh
r55="$PWD/target/r55-native-mp4-helper-receipts"
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
python3 scripts/render-parity/build-native-mp4-worker.py "$skia_source" "$r55/build"
cargo build --locked --offline -p op-host-desktop
```

The script verifies the compiler's complete non-system Skia dependency
set for those two objects, checks the linked native release archive by
SHA-256 and checks the link map. Its flags apply to the companion bin
target only. The companion must call both object markers before it can
answer the protocol. A plain Cargo build with `native-mp4-worker` does
not make a usable worker and fails explicitly if invoked. A local
optimized build can use `--release` on both commands and `release` rather
than `debug` in the path below. Only the local dev build was exercised
for R55, not signing, notarization or installation.
See [the local release-pair check](native-mp4-release-check.md) for the
same-host release procedure and the verification boundaries.

## Run one export

```sh
mkdir -p "$r55"
cat > "$r55/plan.json" <<'JSON'
{"rootId":"effect-board","format":"mp4","trigger":{"kind":"mount"},"fps":12,
 "scale":1,"durationMs":null,"repeat":true,"background":"white","reducedMotion":false}
JSON
"$CARGO_TARGET_DIR/debug/openpencil-desktop" --export-isolated-mp4 \
  "$r55/build/openpencil-mp4-worker" \
  "$PWD/crates/op-render-export/tests/fixtures/pen-dev-mask-export.op" \
  "$r55/plan.json" "$r55/isolated.mp4"
```

The optional `--page INDEX` selects the zero-based page. Otherwise use
the saved active page. The root id must exist on that page. The document
selection grants only its own directory. `--project-root PATH` is an
explicit local grant for a containing project directory. It uses the
existing canonical root checks, path traversal checks and symlink-safe
reader; a filename, asset key, or saved document field cannot offer a
grant. Each invocation reloads fresh authorized images and freezes the
same document, active page, render settings and typed motion plan. The
versioned stdin message carries render bytes, not project paths or user
state. It is not saved to `.op`, a settings file or live sync. No browser
frame is ever sent to the native renderer.

The companion is a trusted locally built executable specified by absolute
path, not a sandbox for a user-supplied program. The desktop waits for the
versioned startup handshake before sending the snapshot, starts it with
no inherited environment or stdin authority beyond that payload, and
does not call a server. The worker rejects unresolved/remote images in
the selected render root, corrupt bitmaps, video, and unmuted soundtracks
for the selected trigger. Raster sources use PNG/JPEG/WebP/GIF data URLs
from the document or its already loaded local binding. Embedded SVG
images are not admitted by this slice. The worker registers repository
design fonts and uses the OS font resolver, not the app's imported-font
store. More fonts, scenes, and other targets were not verified. The
snapshot limit is 64 MiB and the normal renderer limits still apply.

The parent replaces the chosen output only after a successful exit and
an MP4 reply. Missing/incompatible helpers, ungranted or missing assets,
invalid plans and rendering failures are errors. None fall through to a
normal export, the daemon, or a placeholder clip. Removing or not using
the command requires no settings migration, and the browser continues
to work offline without this binary.

## Replay strict and neighboring controls

Run the real command on the original and on a second, two-page synthetic
fixture with a percent-escaped Chinese PNG referenced by both an ordinary
fill and a Shader effect. The proof also tests a fresh, replaced image,
no grant, a wrong root/page, a stale or corrupt binding, out-of-root and
symlink paths, a remote URL, a missing worker and a non-MP4 plan. All
failure arms must preserve the existing destination bytes.

```sh
python3 scripts/render-parity/native-mp4-worker-proof.py "$r55/proof" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" "$r55/build/openpencil-mp4-worker"
OP_R55_WORKER_PROOF="$r55/proof" cargo test --locked --offline -p op-render-export \
  --features op-host-native/gl-host --test motion_playback_parity \
  capture_r55_relative_image_pixels -- --ignored --nocapture
```

Use the [R51 offline browser staging](mp4-shadow.md#export-the-original-on-both-paths)
and the real **File → Export → MP4 → Export** with the R16 fixture. Keep
the unobserved, unmodified download under `web/product/web-mount.mp4`.
Never use a daemon button, same-input encoding control or copied frames
as one of the two real inputs. `OP_DAEMON_MP4` is the original strict
test's argument name, not the transport in this case.

```sh
cmp "$r55/web/product/web-mount.mp4" "$r55/proof/original-0.mp4"
export OP_BROWSER_MP4="$r55/web/product/web-mount.mp4"
export OP_DAEMON_MP4="$r55/proof/original-0.mp4"
cargo test --locked --offline -p op-render-export --features op-host-native/gl-host \
  --test motion_playback_parity browser_and_daemon_mp4_are_frame_and_timestamp_identical \
  -- --ignored --nocapture
cargo test --locked --offline -p op-render-export -p op-preview-core -p op-motion-export \
  --features op-host-native/gl-host
node --test crates/op-host-web/tests/op_ck_texture_pipeline.test.mjs \
  crates/op-host-web/tests/op_ck_bridge_shader.test.mjs
```

Keep a separate unchanged native control, for example a stock
`capture_r51_native_shadow` build without any replacement objects. Test
that MP4 with the same Web download. R15 `routed_shader_clock` checks
normal timeline, framed Preview and PNG sequence at the existing route
sample times including 800 ms. The browser GPU design evidence and
normal CPU exports are separate from both MP4 paths.
