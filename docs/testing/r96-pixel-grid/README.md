# R96 high-zoom pixel grid

## What Pen showed

Fresh signed-out Chrome 158 profiles (1024 × 768) started with **Settings → General → Canvas → Show pixel grid** enabled. This setting is separate from snapping. A physical Tab reached the switch, Space enabled it, and an off value survived a same-origin reload. [Pen Web editor](https://app.pen.dev/)

At exactly **400%** (200% menu preset, then one Zoom In) the surface is still flat. Enabling wheel zoom and taking smaller trusted wheel steps gave no changed 8-bit pixels at the 401% sample and a one-channel-step grid at 402%. Fractional samples at 425%, 449%, 473%, 497%, 521%, 536%, 542% and 544% had peak increments of 6, 11, 17, 22, 28, 31, 33 and 33 respectively on `#18181B`. Together with the saturated samples, the evidence fits an opacity ramp beginning at 400%, gaining 0.10 per 100 percentage points and capped near 0.15 at 550%. The first visible 8-bit pixel is not a separate 402% gate.

At 1600%, Space-dragging by +19,+11 CSS pixels moved a 100 × 100 crop containing both shape and grid by exactly +19,+11. The grid repeats every 16 CSS pixels on both axes (one document pixel). At 800% and device scale 2, the repeat was 16 *device* pixels, with two affected pixels straddling each line. Intersections were not brighter than the line arms.

| Destination | Pen at integer line phase |
| --- | --- |
| Dark `#18181B` | `#29292C` |
| Light `#F6F6F6` | `#E4E4E4` |
| Shape `#000000` / `#FFFFFF` | `#131313` / `#ECECEC` |
| Shape `#808080` / `#CC3300` | `#767676` / `#D04213` |

Changing theme did not change the samples over the same shape. Turning the switch off removed the lines without altering the shape pixels or zoom. Pen chooses its tint based on the destination's luma, not just the theme.

## OpenPencil scope

- Settings → System contains the existing modal's **Show pixel grid** switch, on by default including legacy settings. Tab reaches the switch on System, Space or Enter toggles it once, and Escape closes settings without changing the value. The preference uses the native settings file and the browser's existing account partition, never the `.op` document or history.
- The overlay is painted after the scene and below editor chrome. It starts above 400%, keeps the previously measured default surfaces below that, follows the viewport pan at one document pixel per line and respects device scale. Authored page background paint and the SDK viewer, Studio/reader, Play and export paths do not change. The native pan bitmap cache does not rescale a visible one-device-pixel grid.
- This uses the shared Skia and CanvasKit **Difference** blend, which preserves visible contrast on dark/light mattes and black/white fills. It does not implement Pen's per-pixel black/white luminance decision. Mid-gray lines can be faint or absent and saturated fills can shift differently. The existing OpenPencil camera still caps at 800% versus the 3200% Pen reference capture. The System keyboard target is not a new screen-reader mirror or a full settings-tab focus order. Mobile platform input and separate compositor performance were not measured in this worker.

## Replaying

Use a fresh anonymous document, the same CSS viewport, and native-size PNGs. Pen's wheel control is under the same Canvas settings as the grid. Compare the same crop on and off before changing zoom or camera. For OpenPencil after integration, exercise below threshold, 800%, Space-drag, then Settings → System and Tab/Space. Reload the same private origin and re-enable with Tab/Enter. Repeat in light and check an authored background, a filled rectangle and Play. `verify_pixels.py` checks the named PNGs produced by the worker replays.

```sh
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r96-pixel-grid/replay.mjs target/web-package /new-output
python3 docs/testing/r96-pixel-grid/verify_pixels.py pen /path/to/pen-captures
python3 docs/testing/r96-pixel-grid/verify_pixels.py candidate /path/to/integrated-captures
python3 tools/export-i18n-catalogs.py --check
bash tools/check-file-line-cap.sh
git diff --check
```

These focused commands are for the integration worktree's fixed build target. They were not run in the worker:

```sh
cargo test --locked -p op-editor-ui --lib pixel_grid
cargo test --locked -p op-editor-host-core --features settings-io --lib pixel_grid
cargo test --locked -p op-host-web --features canvaskit --lib pixel_grid
cargo test --locked -p op-engine-ffi --features editor --lib professional_pixel_grid_raster
```

The parent ran the compiled CanvasKit candidate. Dark at 100% and 800% with the switch off had zero changed pixels. At 800% with the switch on, the crop had 14,336 grid pixels in both themes, with 8 px repeat at DPR 1 and 16 device px at DPR 2. A trusted Space-drag of +19,+11 translated the physical crop exactly. Tab/Space disabled it, reload kept it off, and Tab/Enter enabled it again. The document stayed unchanged. No Pen captures or assets are checked in. [Exact browser receipt](../r95-r96-release/grid.json)
