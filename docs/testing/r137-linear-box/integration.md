# R137 · Placed Linear gradients in the shared renderer

R135 measured Pen's Linear fill on a non-square Path before and after
independent endpoint drags. The ordinary document-pixel interpolation
between the two visible grips was wrong by as much as 66 channel levels.
The normalized-box model fit that sample within one level.
[Reference and the original samples](../r135-gradient-handles/source-audit.md)

R137 adds optional `boxGeometry: {center: [x, y], length}` to the existing
`linear_gradient`. It keeps a single canonical direction in `angle` at
double precision. Numeric Pen Linear paints use the documented defaults
for missing components and retain valid outside-box centers and spans.
The Pen rotation sign is converted on ingress, not on `.op` reopen.
Existing angle-only `.op` fills still use their bounding ellipse, even
when their geometry happens to look like a normalized fill.
[Pen file format](https://docs.pen.dev/for-developers/the-pen-format)

Both hosts receive a projected shader line, not the physical grip
points. Given the unit direction `d` in box space, width `w`, height `h`
and authored length `L`, the document-space projection covector is
`q = (d.x/w, d.y/h)`. The shader line starts at the box-space start mapped
through the node bounds and has displacement
`L*q/dot(q,q)`. Bounds, layer order, stop alpha, composition and shape
clips remain owned by the shared scene painter. There is no stop
resampling and no replacement rendering engine.

SVG export uses those projected coordinates. Structured HTML maps the
direction and authored stop offsets to the CSS gradient line at that
resolved size, including offsets outside 0–100%. The PPTX writer embeds
these nodes through its existing raster fallback and leaves siblings
editable. These checks do not claim editable PPTX gradients, reflowing
HTML parity, new gradient text/stroke editing or codegen parity.

The placement model is separate from the canvas gesture work. R136 owns
color stops, and R138 must let either white grip move while the opposite
grip, the node and its stops stay fixed. Variable geometry, non-Linear
fills, nested transforms and window-level desktop gestures are separate
acceptance cases.

## Reproduce the Jian revision

The parent repository pins Jian `72d9ec028f54d39278a8465e1c609fd6845f882d`.
The [local bundle](jian.bundle) contains the required unpushed commits from
the existing upstream ancestor `b379d02a695ed64e1f1e490ad2d717614ffe70ba`,
including the earlier SVG contour and adaptive grid changes. Apply it to
a clean submodule checkout that already contains the ancestor.

```sh
proof="$PWD/docs/testing/r137-linear-box/jian.bundle"
git -C vendor/jian bundle verify "$proof"
git -C vendor/jian fetch --no-tags "$proof" HEAD
git -C vendor/jian switch --detach 72d9ec028f54d39278a8465e1c609fd6845f882d
```

All Rust verification shares the root `target` directory. Browser and
native validation use the existing names `op_host_web_bg.wasm`,
`op-host-web-server` and `openpencil-desktop`.
