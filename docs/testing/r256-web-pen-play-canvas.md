# Pen shaders on the Web Canvas Play stage

The mounted CanvasKit host now identifies its root for ordinary Canvas Play. `WebPlayCanvasTarget` binds the existing Fill and Effect ports only during `PreviewSession::paint_editor_canvas_scene`'s content callback. The session owns the stage clip, camera, time sample, paint order and caret. The adapter uses the callback's actual Play zoom and the mounted backend's DPR. Previous cuts still replay to compatible detached surfaces through the existing Effect port. They do not read from the visible destination.

An unmounted or mismatched painter still takes the bare draw path. The editor, deck, framed Phone/Desktop Play, active screen transition, device merge and openerless library keep their prior policy and paint paths. There is no new saved-file or Gallery admission for generated SDF.

## GPU Wasm fixtures on the existing fixed target

```sh
filter=pen_play_canvas_shader_cuts_on_canvas_kit
NO_HEADLESS=1 WASM_BINDGEN_TEST_ADDRESS=127.0.0.1:0 \
  CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
  bash scripts/cargo-local-verify.sh test --locked \
  --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit --lib "$filter" -- --nocapture
```

In a second terminal, set `runner_url` to the printed loopback URL and run `node docs/testing/pen-sdf-web-fill/replay-wasm.mjs "$runner_url" pen_play_canvas_shader_cuts_on_canvas_kit`. Repeat with `pen_generated_fill_editor_painter_on_canvas_kit` in both commands.

`pen_play_canvas_shader_cuts_on_canvas_kit` enters the actual browser `WidgetHost` Play route and paints through the same mounted frame dispatcher as `CkInner`. It requires a real CanvasKit GPU surface in both DPR lanes. The input is the original [Pen 2.26 project and its GLSL siblings](pen-effect-web/authored-cut/reference.pen), with an in-memory condition on the second sampler's logical `64 × 44` domain and virtual Object extent. At Play zoom `0.375` the extent must be `32 × 22` at DPR 1 and `64 × 44` at DPR 2. The distinct editor zoom `0.625` would use twice those extents and fail.

- Padded `(90,122)` and inside `(109,122)` must show `255/51/191/255` (±2). Both cuts are needed since the final shader reads green from the earlier cut. Empty `(74,122)` and `(108,105)` must retain `16/21/35/255` as in the [editor receipt](pen-effect-web/authored-cut/web-receipt.json).
- The fixture then paints a `610 × 390` stage into a `640 × 420` backing viewport. Its right clip passes through the ink at document x=110. A padded sample and an inside sample remain pink, `(114,122)` keeps the black outside-stage sentinel, and a subsequent white draw beyond the stage verifies clip restoration. With no mounted binding, the same GPU host must retain ink and board but must not produce the guarded pink. The old ordered fallback can still shade the ink using its own bounds. The editor viewport must not change.
- `pen_generated_fill_editor_painter_on_canvas_kit` retains its existing editor checks and also drives a paint-only analytic SDF Fill through the Web Play target at zoom `0.75`, requiring green inside and black across the stage clip in both DPR lanes. This is a target-level Fill probe, not an admitted Play document containing `@sdf`.

Adjacent regression filters are `pen_effect_editor_painter_on_canvas_kit` and `standalone_wheel_and_web_play_match_every_browser_frame` for Wasm, `presentation_input_tests`, `preview_frame_tests`, and `bundled_library` for the Web host, and `tests_transition` for `op-preview-core`. Use the existing optimized Web package gate for the production artifact.

## Real file-bound browser replay

Once the integrated Web bundle and server are built on the existing targets, run
the following from the integration worktree. The runner uses a copy of the three
authored files, an ephemeral daemon address and a disposable Chrome profile.
Its guarded GLSL records the real virtual Object extent as a color rather than
only checking that the two cuts remain pink. It presses Ctrl+Enter, selects
Canvas, wheels below 48%, then exits and checks the editor zoom is restored.
On both 1× and 2× displays, the mounted 2× painter floor produces a
`128 × 88` virtual extent in the editor and `64 × 44` below 48% in Play.
The earlier-cut pixels under and outside the Object bounds are checked in
both states. The deterministic stage clip and bare negative are in the Wasm
fixture above.

```sh
out=$(mktemp -d /tmp/openpencil-r256.XXXXXX)
node docs/testing/pen-effect-web/authored-cut/replay.mjs \
  target/web-package-build target/debug/op-host-web-server "$out" --canvas-play
```

## Worker verification

Rustfmt and whitespace, line-cap and JS module/syntax checks passed. The Node bridge and texture suite passed 24 tests with one pre-existing skip. `node docs/testing/r225-web-sdf/check.mjs --pen-effect` passed on vendored CanvasKit in Chrome WebGL 2 via Apple M5 Pro Metal at DPR 1 and 2. Both lanes preserved padded `[136,80,119,255]`, shifted `[136,80,119,255]`, and clipped `[64,128,191,255]` probes, checked both signed derivative directions and passed context-loss rejection. That is direct evidence for the reused Web ports, not execution of the new Rust Play binding. No Rust/Wasm build or mounted product replay was run in the child worktree.

## Integration

The new Rust Play regression passed in Chrome 158 on Apple Metal WebGL 2.
It verified both raw painter densities, the inset stage, clip restoration
and the bare negative. The guarded file-bound product replay also passed on
both display DPRs. Slide, routed Web Fade, deck and framed device Play are
not part of this result. The optimized same-package replay measured Play
at 41.05% and 45.79%, both below the 50% density breakpoint with a 2×
mounted painter. [Guarded product receipts](r258-svg-complex/web-receipt.json)
