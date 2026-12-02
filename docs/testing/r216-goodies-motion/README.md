# R216 · Pen Shader catalogue motion and breakpoint reference

The previous capture retained the first media element (the lazy WebP poster).
The public gallery also mounts a separate video over that poster. In fresh
signed-out Chromium profiles at 1,298 × 900 and 820 × 760 (dark, 2×), ASCII
Echo played while the pointer was still in the dialog header. Hover revealed
actions without pausing the movie. The first frame painted over the still.
The measured AV1/WebM responses were HTTP 206. Playback was muted, looping,
inline and hidden from accessibility.

| Input | Observed result |
| --- | --- |
| Enter a visible area with motion enabled | Video loads and advances without a hover or click. |
| Wheel to offset 1,170 | Neither initial ASCII Echo tile retains a video element. |
| Wheel back to zero | Both reload, and the hero clock is near 0.06–0.08 seconds when first observed playing again. |
| Start with reduced motion at 820 × 760 | No gallery videos mount and no reviewed media request is admitted. |
| Enable reduced motion while open at either width | All mounted videos are removed and the loaded still remains. |
| Close the playing compact gallery with Escape | The dialog and its media nodes disappear. |

Two captured frames changed real visible interior pixels, independently
of the video clock and player statistics. See [wide frame A](wide-motion-a.png),
[wide frame B](wide-motion-b.png) and [compact reduced motion](compact-reduced.png).
The exact count is recorded rather than compared across asynchronous clip
phases. The reviewed two movies are not bundled or checked into the
repository. Only the two matching poster/movie paths and the public static
boot were admitted. No service or user data endpoints were delivered.

## Responsive layout

All transitions below were read during live viewport resize of one gallery
while it remained open. The container measurements are CSS px. Responsive
controls follow the tile's width, not the entire viewport.

| Browser width before → after | Container condition | Before → after |
| --- | --- | --- |
| 737 → 738 | Family crosses 640 px | Hero above variants → hero beside variants |
| 1,047 → 1,048 | Detail crosses 220 px | 16 → 20 px action height |
| 1,193 → 1,194 | Hero crosses 520 px | 1 → 2 action columns |
| 1,259 → 1,260 | Padded scroller content crosses 1,200 px | 1 → 2 family columns |
| 3,544 → 3,545 | Hero crosses 800 px | 2 → 4 action columns |

These are corroborated by the R208 public asset provenance and the
Chrome [receipts](receipt.jsonl), not extrapolated from the two anchor
sizes. The Rust geometry now applies the measured thresholds, the
bounded padding/gap rules and proportional variant gaps. The existing
R144/R208 more detailed geometry stays pinned at those viewports. On the
expanded set there can be a one-grid-unit allocation difference
(1/64 CSS px). Caption measure is a reserved one-line block, not a
measurement of text wrapping or a claim about the accessibility tree.

The 375-entry index now preserves the gallery's hero caption/credit
and codec hints without bundling media. There are 223 uses of a clip,
covering 213 unique clip URLs and two AV1 level hints. The original 375
recipes, paths and order did not change. The Web UI still needs to
consume these values, use the layout in paint/hit tests, and connect the
real renderer. Native playback, unsupported-codec fallback and physical
desktop pickers are not established by this replay.

## Replay

```sh
node docs/testing/r216-goodies-motion/probe-pen.mjs "$WIDE_OUT" wide
node docs/testing/r216-goodies-motion/probe-pen.mjs "$COMPACT_OUT" compact
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib goodies_pen_catalog_layout
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib pen_shader_catalog
```
