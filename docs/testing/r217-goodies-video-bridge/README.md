# R217 · CanvasKit Shader catalogue video painter

The [Pen browser reference](../r216-goodies-motion/README.md) plays visible
cards without hover, leaves a poster until a frame is ready, and drops
videos on scroll-out, close and reduced motion. The new browser painter
implements that resource lifecycle for supplied visible card placements.
It does not make a separate DOM surface above the application or claim any
keyboard or pointer input.

The player takes the flat card ordinal, a validated catalogue movie URL,
its codec hint and the destination rectangle. Different cards sharing a
URL get independent playback instances. Video is browser decoded and
uploaded from the media element directly to a reusable Skia texture. The
still and foreground actions can be painted before and after it on the
same clipped CanvasKit canvas. There is no encoded-image conversion for
each frame. Browser frame callbacks wake the repaint seam through the
provided `invalidate` callback. The player stays idle with no active
video. It accepts only the exact catalogue WebM origin and path pattern.

## Integration contract

- Call `beginFrame()` before gallery painting. Paint the still, clip
  with the existing layout, then call `draw(id, url, mime, x, y, w, h)`
  on intersecting tiles before their menu or keyboard overlay.
- Call `endFrame()` after the canvas flush. This stops and unloads
  unreconciled players. `close()` also resets per-card failures, and
  `dispose()` removes the media-preference listener on mount teardown.
  Before recreating the CanvasKit surface, call `resetTextures()` to
  keep in-view playback clocks but recreate their textures.
- The renderer uses `Tile::video_url` and `Tile::video_mime_type`
  from the validated R216 manifest. Reduced motion or a failed codec,
  download, texture or CORS check leaves the still underneath it.

## Tested browser witness

The isolated loopback harness uses the editor's actual vendored CanvasKit
surface and the exact public ASCII Echo clip, received as HTTP 206
`video/webm` with anonymous cross-origin media. It admits no other external
response. Across two decoded frames, 154 of 798 sampled interior points
changed. The foreground sample remained RGB `[0,255,173]` in both, and
the clipped-out sample stayed `[18,23,37]`. With reduced motion the
poster returned to `[179,43,110]`.

The replay also recreated the GPU surface without creating a duplicate
player, left the viewport and observed no idle repaint, then reentered
and loaded the video again. A withheld clip left the still and did not
retry every repaint. A URL with a query did not start a request. Two
cards sharing the same clip played independently, and exit released both.

[Frame A](motion-a.png) · [Frame B](motion-b.png) · [Still](still.png) ·
[Receipt](receipt.json).

```sh
node docs/testing/r217-goodies-video-bridge/replay.mjs "$OUT"
```

This tests the media adapter, not the complete gallery. R218 integrated it
into the CanvasKit paint path and replayed the actual staged product with
both Chrome viewports. Native video is still represented by the poster.
[Integrated release evidence](../r218-catalog-release/README.md).
