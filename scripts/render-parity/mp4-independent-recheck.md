# FX-06 · Fresh independent MP4 gate recheck (R46)

These diagnostics do not change the product gate, document, renderer, encoder,
clock, or R23 explicit local-daemon option. They dump the three I420 planes
from each original product download and, separately, the integer conversion
of each captured encoder RGBA sequence. Neither dump is ever fed back into a
product.

## Produce two independent files

Follow the staging and loopback-native export steps in
[MP4 attribution](mp4-attribution.md#capture) using a fresh receipt directory
and the **unchanged** `pen-dev-mask-export.op`. Set
`OP_MP4_ATTRIBUTION_DIR` to that directory. Use matching wasm-bindgen and the
repo's pinned CanvasKit. The native `export` command collects the standalone
daemon MP4, page PNG and selection PNG. Stop that daemon before using the
offline browser. The offline site's `POST /api/export/motion` must give 404,
and the page must make zero requests to that route. Keep native download
`daemon-mount.mp4` unaltered.

```sh
cargo test --locked --offline -p op-render-export --lib capture_native_mp4_ -- --ignored --nocapture
node scripts/render-parity/mp4-clip-probe.mjs
```

In the mounted Web editor, select **Mask Export Board** and use
**File → Export Image → MP4**. Select Mount, auto 1.00 s, 12 fps, 1×, white,
no reduced motion. Click the ordinary **Export** button. Do not arm the tap
for this download. Save its original bytes as `product/web-mount.mp4` in
the receipt directory. Do not choose R23's **Export via Local Daemon**.

Perform a second UI export after arming `fx06.prepare()` as in the linked
attribution recipe. The observer saves `web-mount.mp4` and both full RGBA
streams while returning every original readback unchanged. The observed
MP4 must be byte-identical to the ordinary browser download. Only the next
export, after `fx06.prepare(true)`, cross-feeds native RGBA into the Web
encoder and saves a separate control file. Do not pass the control to the
strict test.

```sh
dir="$OP_MP4_ATTRIBUTION_DIR"
cmp "$dir/product/web-mount.mp4" "$dir/web-mount.mp4"
export OP_BROWSER_MP4="$dir/product/web-mount.mp4"
export OP_DAEMON_MP4="$dir/daemon-mount.mp4"
cargo test --locked --offline -p op-render-export --test motion_playback_parity \
  mp4_controlled_frame_inputs_isolate_raster_from_encoder -- --ignored --nocapture
cargo test --locked --offline -p op-motion-export --lib capture_r46_i420_encoder_inputs -- --ignored --nocapture
cargo test --locked --offline -p op-render-export --test motion_playback_parity \
  capture_r46_decoded_i420 -- --ignored --nocapture
python3 scripts/render-parity/mp4-i420-receipt.py "$dir"
cargo test --locked --offline -p op-render-export --test motion_playback_parity \
  browser_and_daemon_mp4_are_frame_and_timestamp_identical -- --ignored --nocapture
```

The raw `*-decoded.i420` files are the original product MP4s decoded by
the existing Rust decoder and are independent of FFmpeg. Each frame packs
384×240 bytes of Y, then 192×120 of Cb, then 192×120 of Cr, with no stride
padding or headers. `i420-decode.json` records sample timing and dimensions.
The `*-encoder-input.i420` control files use the real private
`convert_to_i420` routine, called in an ignored test with the saved opaque
RGBA frames. They are that conversion replayed, not an extra in-process
encoder tap. `i420-comparison.json` distinguishes the first RGBA-origin
I420 input change from the first change visible after decoding. It counts
decoded samples whose own input value was equal and records larger decoded
deltas without inferring which codec operation caused them.

## Observed from integrated `edbfd227a`

The newly exported MP4s and both sets of 13 RGBA frames each match their
respective R16 artifacts. The unchanged strict gate still exits 101.
The pre-encode RGBA first differs at frame 0 `(327,26)` by 1 in blue.
The converted I420 first differs at that same luma position, 50 versus 49,
and has a maximum delta of 1. After decode the first luma difference is
`(324,22)`, 40 versus 41, where both inputs had Y=41 and the same RGBA.
The first decoded maximum of 4 is Cb `(172,64)` in frame 0, 131 versus
127, where both converted Cb values were 128. Across all planes and frames
there are 572 differing converted samples and 4,927 differing decoded
samples, of which 4,823 had equal converted inputs at the same positions.
The equal-RGBA stream still gives byte-identical browser and native
encoding. These observations put the growth after conversion, but do
not isolate one H.264 operation or imply different encoders.

## Keep adjacent controls separate

For fresh stage-zero buffers, use the two-painter
[R16 stage capture and restore instructions](raster-tail.md). The staged Web
copy must reproduce the ordinary download and all browser readbacks. Replay
the isolated SrcOver and DstIn using the original captured inputs. Keep the
integer no-clip, hard-clip, AA-clip and opaque coverage replays separate.
Use the plain-effect-free rotated clip and 60% composite probe from the
command above as the neighboring equal-input control. None of this takes
the place of either product file.

## Decision boundary

A one-byte bias or rounding of the final video would change independently
painted data and hide a pre-encode discrepancy. Do not use the R20 private
native precision flag as a production fix. It only addressed the isolated
AA cases, and the unclipped 1×1 remained unequal. The next independent
control is a verified matching Skia source revision across native and
wasm32 CPU builds, with the target, flags, both binaries and sample bytes
recorded. Require the 1×1 and both AA restores to agree before treating a
candidate as suitable for a full independent product recheck. If the goal
is the same delivered file rather than two equal independent rasters, use
the separately verified [explicit R23 local-daemon mode](unified-mp4.md).
Keep the stand-alone browser export available offline.
