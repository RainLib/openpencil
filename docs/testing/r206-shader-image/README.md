# R206 · Shader Effect Image sampler

The loaded Image sampler has the [R204](../r204-pen-shader-textures/README.md) 230 × 92 cover preview and a separately hittable 24 × 24 image chooser. The path field stays 202 px wide when empty and 174 px wide when a nonempty reference adds the disabled **Show in folder** affordance. Neither the preview nor **Show in folder** opens the chooser.

The chooser accepts PNG, JPEG, GIF, and WebP through the existing raster pipeline. Both hosts validate the chosen bytes before authoring one typed Image texture in the active Shader **Effect**. A data URL preserves the bytes and the display basename when saved. The editable field shows `images/<filename>` instead of the encoded data. Typing a path or URL still commits a reference and uses existing project bindings and image availability. **No image**, **Couldn't load image**, and a failed file replacement are distinct. A failed replacement retains the working texture.

The importer checks the live card owner, revision, effect, parameter, Image mode, and chooser ticket before writing. Cancellation and stale completions do not write history. Undo and Redo operate on the one authored effect edit. Background and Object, Fill, shader source fetching, native reveal, and the color picker are not part of this change.

## Verification

Use the integration worktree's existing `CARGO_TARGET_DIR` for the Rust checks and the staged browser bundle. The replay starts only a disposable local daemon and Chrome profile. It does not build anything or use the original Pen site.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib shader_image
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib shader_image
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop shader_sampler_selection
bash scripts/cargo-local-verify.sh check --locked --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
node --test crates/op-host-web/tests/shader_image_authoring.test.mjs
node docs/testing/r206-shader-image/replay.mjs "$OUTPUT" "$EXISTING_WEB_BUNDLE" "$EXISTING_WEB_SERVER"
```

The browser replay drives both R204 viewports at DPR 2. It checks the real single-file browser input, missing path, inert preview and locate, chooser cancellation, a delayed stale decode, failed replacement, Undo/Redo, and Save followed by a fresh profile and loopback-only cold reopen. The PNG and fragment are authored fixtures. The replay compares the loaded card and canvas pixels without staging the picked file beside the cold-opened document.

The Node adapter tests passed, and the local decoder accepted the tiny fixture and rejected its truncated header in disposable Chrome. Rust tests and the full editor replay were not run in the evidence worktree. Native chooser UI, non-PNG platform rendering, external URL loading, and native reveal were not exercised.

## Integrated release replay

The unchanged CanvasKit release gate passed at 6,290,576 gzip bytes and
zero `env.*` imports. Both 1298 × 900 and 820 × 760 browsers exercised the
single-file picker, held decoder, stale completion, failure, Undo and Redo.
Save returned HTTP 200. A fresh 820 × 760 profile opened the saved document
with no outbound requests and no copy of the source file beside it. The
CanvasKit wide, compact and cold pixel and the network-denied desktop Skia
render of the same file all measured RGB `[128, 128, 64]` at the registered
witness. This does not exercise the native chooser window.

[Wide after picking](wide-image-import.png) · [Compact cold open](compact-cold-open.png) ·
[Desktop Skia](desktop-skia.png) · [Release receipt](release-receipt.json).
