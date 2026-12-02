# R205 · Tube Shader Effect

## Reference and implementation

The signed-out Pen application opened the Shader Gallery from an existing
Shader row on a disposable rectangle. The action was **Apply Shader Effect**
on **Tube — Real usage scene**, at 1298 × 900 and 820 × 760 CSS px, both DPR 2.
Both runs showed `shaders/tube.glsl`, a white key color, and the same 17
numeric controls. Controls were observed at their displayed precision,
not decoded from the clipboard. For example Loop Duration is 7.3 in
the gallery variant and 10 in the original fragment's defaults.

The official fragment was retrieved by one credentialless GET to the
public gallery source, with no redirect. It is 9,975 bytes and its SHA-256
is `1dfb0cd0022670a6b8051ff56bb10f87b187e24b3169c40ab315484d92fe484c`.
It has 22 numeric object-like defines. They now expand in declaration order
in the shared adapter before Skia compilation. They do not become editable
uniforms. Source bytes are preserved in saved documents. Includes,
conditionals, and function-like macros are still unsupported.

In OpenPencil, go to **Effects + → Shader → Shader Gallery… → Motion**,
scroll to Tube and use **Apply Shader Effect**. The action targets that
row only. The tile JPEG is a locally rendered 576 × 324 scene with the
same parameters, a 2.125-second fixed time and an editable text layer
used in the render. It is not Pen's downloaded poster. Web requests the
JPEG lazily from its own daemon, while the product only downloads the
original shader once the user applies it. The editable effect runs on the
canvas clock. The original fragment is not checked into this repository.

[Independent local preview](http://127.0.0.1:4336/?locale=zh-CN) opens a
throwaway file with the verified effect applied to `Tube witness`.
The initial package passed the complete Tube replay. The same fixture is
now served on the [verified R209 release package](../r209-web-wasm-headroom/README.md#integrated-release-result),
which adds the image and color inspectors without changing the saved sample.

## Verified results

The production Web replay applied, undid and redid the effect at both
reference viewport sizes without touching the preceding shadow or the
other layer. Its authored values match the 18 Pen display readbacks and
the embedded source has the original hash. The gallery indicator is
visible before any external source request. Apply produces one source
GET, and the change restores the Shader card when the gallery closes.

The wide Web replay received Save HTTP 200. A new compact daemon and
browser reopened that saved file without a source request. The shader
changed 5,804 of 6,004 sampled interior pixels across two cold-open
frames, with zero of 250 sampled exterior pixels changed. Desktop Skia
rendered the same saved file in a network-denied sandbox. Compared with
the flat original, all 6,004 interior samples changed and no exterior
sample did. This shader-only render is not native UI automation.

The unchanged production gate passed at 6,290,388 optimized gzip bytes,
1,068 below the ceiling, with zero `env.*` imports. The reference, hashed
production artifact, save and per-lane pixel counts are in the
[receipt](receipt.json).

[Pen wide](pen-wide.png) · [OpenPencil gallery](openpencil-gallery.png) ·
[OpenPencil compact applied](openpencil-compact.png) ·
[OpenPencil cold-open](openpencil-cold.png) · [Desktop Skia](native.png)

## Reproduce

Use the fixed local Cargo target and an approved production web bundle.
The reference replay allows only the reviewed public source on a separate
scratch browser. The product replay uses temporary daemons and documents.

```sh
node docs/testing/r196-pen-shader-card/replay.mjs "$PWD" \
  target/pen-tube-wide wide reviewed-static \
  docs/testing/r196-pen-shader-card/verified-assets.json catalog Tube
node docs/testing/r196-pen-shader-card/replay.mjs "$PWD" \
  target/pen-tube-compact compact reviewed-static \
  docs/testing/r196-pen-shader-card/verified-assets.json catalog Tube
node docs/testing/r205-pen-tube/replay.mjs \
  target/op-tube target/web-package-build target/debug/op-host-web-server \
  target/debug/openpencil-desktop target/pen-tube-wide/receipt.json \
  target/pen-tube-compact/receipt.json
```

This is one gallery variant and one existing Shader Effect. It does not
claim the full gallery, pixel equality across asynchronous animation
phases, or native desktop window interactions.
