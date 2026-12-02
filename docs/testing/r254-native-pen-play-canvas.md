# Native Pen shader playback on the Canvas stage

Native Play now enters the existing [Skia Fill and Effect scopes](r248-native-pen-effect.md) for the ordinary Canvas scene. Preview selects the scene and camera, establishes its clip, and then calls the native scene target with the actual zoom. The same native target is used for the callback, with its device DPR. Preview keeps the existing stage-origin-plus-pan mapping, stroke projection, shader clock and runtime overlay. Stage chrome, focus caret, switchers and window controls are outside the scope. Compatible color children continue to rebind under the existing native implementation, including detached Object replay and the unchanged missing-resource fallback.

Deck and framed Phone/Desktop Play, device merge, and active routed transitions (including crossfades) keep their prior paint paths. A settled routed scene on the ordinary Canvas uses the same scene entry, but the authored witness below is an unrouted Canvas. The Web host, still export, document admission and Gallery are unchanged.

## Fixed-target tests

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_play_canvas -- --nocapture
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_effect_raster
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib backend::frame_generated_fill::tests::
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib preview_slideshow_tests
bash scripts/cargo-local-verify.sh test --locked -p op-preview-core --lib tests_transition
```

The first macOS raster case drives the real `WidgetHostNative::paint` entry in the editor and in Canvas Play. It uses the original [Pen 2.26 file and its two GLSL siblings](pen-effect-web/authored-cut/reference.pen) and the normal source materializer with a fixture-only reader. It checks document points `(90,122)` outside the logical receiver, `(109,122)` inside it, and `(74,122)` and `(108,105)` with no Object coverage. The expected colors are the prior [macOS editor receipt](pen-effect-web/authored-cut/native-receipt.json). Outside the board, the dark Play stage remains visible.

The second case adds a shader guard in memory. It requires the logical `64 × 44` resolution and the `64 × 44` virtual Object extent for Play zoom `0.375` at DPR 2. Accidentally using editor zoom `0.625` yields a `128 × 88` extent and must not pass. It drives the full native Play branch and the same scene entry with an inset stage at `(52,43)`, clipping the overflow at document x = 94. The remaining padded pixels and original board background must survive, the clipped pixels must retain a prefilled sentinel, and clip/save state must restore. A borrowed bare-Canvas control must not show the guarded color. The opened fixture witnesses Effect. The existing native generated Fill tests remain a separate check of the same paired scope.

## Disposable macOS window replay

From the integration worktree, use the existing fixed debug target and a fresh development profile. Do not launch a release binary with this profile override.

```sh
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop --bin openpencil-desktop
r254_play_root=$(mktemp -d /tmp/op-r254-play.XXXXXX)
cp docs/testing/pen-effect-web/authored-cut/{reference.pen,prepare.glsl,read-cut.glsl} "$r254_play_root/"
r254_play_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
OPENPENCIL_DEV_PROFILE_DIR="$r254_play_root/profile" OPENPENCIL_DEV_INSTANCE_PORT="$r254_play_port" \
  "${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}/debug/openpencil-desktop" "$r254_play_root/reference.pen"
```

Capture the opened editor, enter Play and select **Canvas** if a device is inferred. Pan or zoom so both colored landmarks and the padded ink are visible. In both captures the padded and inside probes should be pink (`255/50/191` within rounding in sRGB), the two empty probes should show the board (`16/21/35`), and the area outside the board in Play should show the stage background. The authored landmarks can be used to recover each window camera, as in [the existing measurement helper](pen-effect-web/authored-cut/measure.mjs). Then exit Play and verify the editor restores its camera.

Rustfmt, Git whitespace and file-length checks passed. The fixture coordinates, density and expected sRGB samples were checked against the authored files and existing receipt. The worker did not build or run the new tests or open a macOS window.

## Integrated macOS evidence

After integrating `e2afd859f`, both `native_pen_play_canvas` cases passed
through Cargo in the fixed target and the actual desktop binary built.
A disposable 1280 × 1130, DPR-2 macOS window opened the original `.pen`
and its neighboring GLSL files. The real Preview action first inferred
Phone. Selecting **Canvas** switched to the ordinary stage. At matching
design coordinates, the editor and Canvas Play had identical sRGB
probes. Padded and inside were 255/50/191. Both empty points were 16/21/35.
After clicking Exit preview, the first authored landmark centroid was
unchanged at (1285.5, 941.5) device pixels. The file hash was unchanged.
This raster does not verify a framed device or an active route transition.
[Canvas stage capture](native-pen-play-canvas/native-canvas.png) ·
[Both decoded receipts](native-pen-play-canvas/pixels.json).
