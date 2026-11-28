# Check a local Apple Silicon MP4 release pair

This procedure checks the opt-in `--export-isolated-mp4` command on macOS
arm64. It is not an installer or a change to File → Export, the normal
native renderer, independent Web export, or the explicit R23 daemon option.
It does not sign, notarize or publish anything.

## Build and place both files

Use the R59 typed-error checkout (`33bd1f659`) or later and the
[verified m148 Skia inputs](native-mp4-worker.md#build-both-binaries). Set
`SKIA_BINARIES_URL` to the existing verified local archive if the release
cache needs the pinned Skia binary. `CARGO_TARGET_DIR` can point at the
partially built local release target to reuse completed dependencies.
The output directory holds both executables under their original names.

```sh
pair="$PWD/target/local-mp4-release-pair"
mkdir -p "$pair"
export CARGO_TARGET_DIR="$PWD/target/r59-native-mp4-receipts/release-target"
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=6
export SKIA_BINARIES_URL="file://$PWD/target/r47-skia-composite-control-receipts/aarch64-apple-darwin.tar.gz"
python3 scripts/render-parity/build-native-mp4-worker.py "$skia_source" "$pair" --release
cargo build --locked --offline --release -p op-host-desktop --features pinned-skia-binaries
cp -p "$CARGO_TARGET_DIR/release/openpencil-desktop" "$pair/openpencil-desktop"
file "$pair/openpencil-desktop" "$pair/openpencil-mp4-worker"
shasum -a 256 "$pair/openpencil-desktop" "$pair/openpencil-mp4-worker"
```

`$skia_source` is the existing pinned source tree, not the binary archive.
Check that `file` reports Mach-O arm64 for both executables. The companion
build receipt describes the archive and the two linked replacement objects.
Hash the binaries for the evidence record, not as a substitute for code
signing, package authentication, or a sandbox.

## Validate the real CLI output

Run the unchanged proof script with the paired release binaries. It uses
both the unchanged R16 and the editable two-page R55 derivative. The R55
selected page samples the same percent-escaped PNG through a regular
image fill and a Shader effect. An explicit containing-folder grant
enables it. The proof changes, restores, deletes and damages its own copy
of the PNG. It also expects missing and wrong helpers, unauthorized paths
and other failing inputs to return a nonzero status without touching an
existing destination.

```sh
proof="$PWD/target/local-mp4-release-proof"
python3 scripts/render-parity/native-mp4-worker-proof.py "$proof" \
  "$pair/openpencil-desktop" "$pair/openpencil-mp4-worker"

# Existing product bytes saved from the independent offline R55 browser test.
web="$PWD/target/r59-native-mp4-receipts/web-reference/web-mount.mp4"
cmp "$web" "$proof/original-0.mp4"

# Use the already built test target for decoding. The inputs remain the
# original files emitted by the browser and by the release companion.
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
OP_BROWSER_MP4="$web" OP_DAEMON_MP4="$proof/original-0.mp4" \
  cargo test --locked --offline -p op-render-export --features op-host-native/gl-host \
  --test motion_playback_parity browser_and_daemon_mp4_are_frame_and_timestamp_identical \
  -- --ignored --nocapture
OP_R55_WORKER_PROOF="$proof" cargo test --locked --offline -p op-render-export \
  --features op-host-native/gl-host --test motion_playback_parity \
  capture_r55_relative_image_pixels -- --ignored --nocapture
```

The legacy `OP_DAEMON_MP4` name is just the strict test's file argument. Do
not run R23 or start a browser to reproduce the comparison with the retained
offline original. Leave the separate normal native file and independent
Web strict gate unchanged. For an isolated timing sample, run the same CLI
directly under `/usr/bin/time -lp -o "$proof/command-time.txt"`. Keep the
first sample of each input separate from subsequent fresh processes. The
CLI reports helper handshake, helper round-trip, and elapsed work inside
the command. Record the external wall clock and the reported maximum RSS
separately. A first launch from a new directory is not a cold OS boot.

## Choose a known pair or return to ordinary export

Pass the companion by explicit absolute path to the intended desktop
binary. A build date alone does not establish incompatibility. Use the
real two-fixture check before trusting an unfamiliar combination that uses
the same wire version. A failed handshake or malformed response does not
automatically retry another candidate. The handshake is a protocol check,
not identity verification, and successful framing is not a pixel test.

To back out, stop using the isolated command or select an older locally
verified pair explicitly. Ordinary File export is still available as a
separate choice. It does not inherit the isolated pair's evidence, and this
procedure does not replace anything in the installed application.
