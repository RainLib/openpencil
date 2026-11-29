# R257 native Pen shaders during routed Canvas Fade

macOS Canvas Play now binds the same Pen Fill and Effect ports as [settled Canvas Play](../r254-native-pen-play-canvas.md) during each active routed Fade scene paint. The new `PlayCanvasSceneTarget::paint_fade_scene_content` method is additive. Its default uses the bare backend even for an adapter that already implements the settled `paint_scene_content` method.

## Frame contract

| Pass | Placement and clip | Time and target |
| --- | --- | --- |
| Outgoing scene A | Current Play stage origin plus camera pan, with zero Fade offset and the current Play zoom. Clip to the stage, then to authored ancestors. | Previous routed scene snapshot with its frozen shader time. Paint on the backed Skia stage or the exact compatible color surface requested by the existing painter. Composite A's roots with their authored alpha times `1-p`. |
| Entering scene B | Same stage, pan, zoom and stage clip. The native host has already reconciled the route and recentered on B. | Live entering scene with runtime overlay and its own mounting clock. Paint on the same stage or its own compatible color capture, not A's capture. Composite B's roots over the result with their authored alpha times `p`. |

`p` is the existing eased route progress. For two overlapping opaque boards halfway through, the existing source-over gives `A/4 + B/2 + stage/4`. No new blend, snapshot, clock, offset or host-specific geometry is added. The existing painter may use a normal Skia save layer or a sampleable color surface when a descendant reads Backdrop. Compatible color children rebind, and detached Object/SDF replay still uses its own full transparent capture with no inherited stage or ancestor clip. Backdrop still uses the appropriate capture of the lower scene, never Object's scratch surface. Missing resources still fall back through the existing ordered renderer.

The stage background, switchers and controls remain outside the scopes. The active branch still returns before the settled focus caret. Route suspension and input handling are unchanged. Slide and Cut, unbacked/vector targets, Web, other native platforms, framed Phone/Desktop Play and deck Play remain on their previous paths. No still-export, Gallery or file-admission changes are part of R257.

## Fixed-target verification

Run in the integration checkout using its existing target. The macOS raster
regression and the three shared routed-clock tests passed. The host test uses
the visible button's authored location within the mounted board and does not
depend on a private preview-core test accessor. An OS-level window click
session remains separate from this deterministic raster verification.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_routed_fade -- --nocapture
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_play_canvas
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_effect_raster
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib backend::frame_generated_fill::tests::
bash scripts/cargo-local-verify.sh test --locked -p op-preview-core --lib routed_shader_clock
bash scripts/cargo-local-verify.sh test --locked -p op-preview-core --lib tests_transition
```

The new macOS test loads [route.pen](route.pen) and its GLSL siblings through the canonical loader and local source materializer. It presses and releases the real **Go to B** button through the native host. It then samples `WidgetHostNative::paint` on a backed Skia raster target before the tap and at Fade times 0, 400 and 800 ms. The camera recenters at the same `0.375` Play zoom (DPR 2), distinct from the editor camera. Both moving shaders require a `64 × 44` logical resolution and a `64 × 44` virtual Object extent from a real `82 × 44` padded capture. B's orange Backdrop witness additionally requires B's own lower scene, including while B paints on its compatible compositing target. The fixture exercises Effect pixels. Generated Fill is covered separately by the existing tests for the shared native binding.

| Authored sample | At 0 ms | At 400 ms | At 800 ms |
| --- | --- | --- | --- |
| `(6,92)` | A's magenta overflow | Frozen A plus cyan B, which reads its earlier cut from behind the board clip | B's board, no lingering A |
| `(21,92)` | A magenta | The same overlap, lost if A's clock advances | B cyan |
| `(36,92)`, `(44,92)` | A's board | B has reached only x=36 | B has reached both |
| `(-4,92)`, `(21,74)` | Stage outside the screen, board with no Object coverage inside | Stage and the ordinary vector Fade respectively | Stage and B's board |
| `(139,88)` | A's board | B's orange over A and the stage | B orange |

The same routed scene entry is also tested on an inset stage with its left scissor at authored x=15. The pixel at x=11 must keep a prefilled sentinel. At x=21, B samples the prior cut at x=13 outside that scissor. The test checks the blended ink and restored canvas clip/save state. A borrowed bare Canvas must retain both vector colors and the authored clip but cannot produce the guarded two-cut overlap. The shared clock test checks one callback per Fade layer and confirms settled-only and Slide paths stay bare.

## Disposable macOS window replay

Use the same fixed debug target and a fresh development profile. Open the synthetic document and its local shaders together. This path is for the integration owner, not a stable-preview switch.

```sh
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop --bin openpencil-desktop
r257_play_root=$(mktemp -d /tmp/op-r257-play.XXXXXX)
cp docs/testing/r257-native-pen-routed-fade/{route.pen,prepare.glsl,moving-a.glsl,moving-b.glsl,backdrop-b.glsl} "$r257_play_root/"
r257_play_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
OPENPENCIL_DEV_PROFILE_DIR="$r257_play_root/profile" OPENPENCIL_DEV_INSTANCE_PORT="$r257_play_port" \
  "${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}/debug/openpencil-desktop" "$r257_play_root/route.pen"
```

Enter Play, select **Canvas**, and keep full motion enabled. For the fixture's extent guard, use DPR 2 and a Play zoom in `[25%, 50%)`. Start a screen recording before clicking the button on A's board (the screen switcher is not that button). Look for magenta on A, cyan advancing right as A stays still during the Fade, and B's orange tile appearing on the right. Pixels to the left of the board must remain stage-colored. The deterministic raster test is the timing and color check, not the window recording.
