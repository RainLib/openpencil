# R241 · Native geometry-fill field

The existing Skia frame backend now accepts the shared `FillSdfPlan`.
Analytic shapes use the validated geometry kernel. Other shapes use the
`NativeFrameBackend` paint operations directly on a transparent compatible
surface, with the plan's exact realized per-axis matrix. The surface does
not inherit the destination's clip, transform, color pixels or node opacity.
The resulting alpha becomes the existing context-owned signed F16 field.
The pre-effect content path keeps its separate coordinate plan.

The raster and macOS Ganesh checks use an even-odd SVG ring with two
same-winding contours and fractional logical size 64.25 × 48.5. At 1× and
2× the tile is 65 × 49 and 129 × 97 pixels. Both sides of the ring have
distances greater than 3, the hole is less than −8, and samples on the two
sides of its fractional edge have opposite signs. The raster case also
checks an analytic rectangle through the same adapter, verifies the
destination remains magenta, and retains its matrix and scissor. The
Ganesh case requires the F16 output texture to remain GPU-backed and read
back in the active context. The run used the Apple M5 Pro OpenGL renderer.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --lib backend::frame_pen_sdf
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --lib pen_fill_plan_coverage_is_texture_backed_in_offscreen_ganesh_gl \
  -- --ignored --nocapture
```

The first suite passed eight tests with two hardware checks ignored. The
explicit Ganesh command passed its one new test. This exercises real Skia
vector coverage and materialization, not the editor's authored Fill
dispatch or native/web product parity. No package or preview changed.
