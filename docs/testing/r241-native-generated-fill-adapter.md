# Native adapter for the R240 generated Fill port

The desktop frame borrows the current `Surface` from `SharedSkiaContext`.
A fill port holds a safe Skia reference to that same surface for its
synchronous paint scope. The editor enters the scope for the editable
canvas, including its compatible pan captures. A nested color layer
gets its own port and ordinary color captures. GPU targets must match
by Skia DirectContext ID. A bare Canvas, unrelated child, independent
mask target, thumbnail, export, and the Play paint do not opt in.

The port calls the R241 `materialize_pen_fill` on an ordinary Native
frame for the detached AA replay. It prepares a single signed F16
field and raw, linearly sampled child for every generated slot. It
resolves PreviousFill through the nested surface, Backdrop through
that surface's recorded parent snapshot and origin, and the bitmap
through the existing native image cache. PreviousFill or Backdrop
without its owned capture fail rather than sampling a fallback root.

The reflected child order, types, provided field extents and declared
extent uniform layout are checked before the final shader is built.
Authored sample extents use the original logical shader rectangle in
device pixels for PreviousFill and Backdrop, and actual dimensions for
a bitmap. The final opacity/blend draw uses the current canvas state
and the shared output clip. Preparation never clears, draws into, or
modifies the destination's matrix or clip. The Native backend's authored
program cache and the six fixed R241 programs are retained per renderer.
No field, source snapshot, or borrowed plan is retained between draws.
The existing effect path still owns its separate content capture and
does not use the new Fill port.

## Integration checks for the build owner

From the integration worktree and its fixed Cargo target:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --lib backend::frame_generated_fill
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --lib backend::frame_pen_sdf
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --lib native_generated_fill_port_paints_the_editor_ring_in_offscreen_ganesh_gl \
  -- --ignored --nocapture
bash scripts/cargo-local-verify.sh check --locked -p op-host-desktop
```

The raster fixtures use the shared scene paint entry and actual Skia.
A same-winding even-odd compound path uses the real AA coverage at a
fractional logical size, with two generated slots and their 129×97
extents. The probes distinguish a real green fill at half opacity from
an unbound or clamped field, inspect the hole and root scissor, and
verify the compile count over repaints. A mixed stage samples distinct
PreviousFill, Backdrop and bitmap colors at a nonzero capture origin.
When the last authored child is missing, the full raster must equal
the control with just the lower and upper layers. Direct negative
fixtures cover wrong extent and reordered slots with intact pixels,
clip and matrix. The opt-in macOS test uses that same shared ring paint
on Ganesh GL and reads the resulting texture-backed pixels. A separate
scope fixture paints an unrelated surface under an entered root and
checks that neither destination receives a generated draw.

The worker ran Rustfmt and Git diff checks plus a standalone typed-scope
lifetime probe with stub backend and canvas types. No Cargo command,
packaging, preview, Gallery gate or native runtime was run. The new
raster and Ganesh fixtures and desktop type-check were then run on the
integration commit `f0d58cfe5`. Four actual Skia raster tests passed for
the port, and eight tests passed for the earlier SDF regression group
(three opt-in). The separate opt-in generated Fill suite passed one test
on Apple M5 Pro Ganesh GL. The desktop Cargo check passed. All commands
used the existing `target/`.

The existing R241 report covers the earlier detached field materializer
only. These tests do not exercise a saved `.pen` document, the gallery,
regular export, Play, or cross-platform desktop delivery.
