# R271 · Component cards and variant placement

## What Pen actually showed

In a disposable signed-out document at 1298 × 1029, DPR 2, Create Variants turned a 142 × 67 frame into two sources and selected the new source. Its `variant` field showed `Frame 1-2`. The Components rail offered one `Variants` card, not two cards. The preview was a single 173 × 173 tile at CSS `(20, 243)`, filled with the default member. The original frame and the new source remained in their group.

Clicking the tile created one new root `Frame 1` to the right, without changing the selected source member. Selecting the new root separately exposed **Go to component**, **Detach Instance**, and the `variant` value `Frame 1`. The pointer drag probe on this anonymous variant tile did not create an additional root. This does not contradict the general documented drag feature for Components, and is not used to claim exact Pen drag parity. [Pen Components and instances](https://docs.pen.dev/design-systems/components#variants)

## OpenPencil behavior

- Create Variants from one source focuses the new member, starts with the visible `variant` property and keeps the original source and existing references. The generated member also has a unique layer name in OpenPencil.
- The Components rail now gives authored components a grid, real live previews for sources on the active canvas, a direct Create Component button and shared hit/keyboard/accessibility bounds. A variant set contributes one card with its default member's preview and no duplicate cards for its members.
- Card taps use the default member and keep the existing selection. The insertion is one ordinary editable `Ref`. Pointer drops use the true canvas position rather than the rail or a synthetic copy. The instance remains linked after changing variant and reopening the `.op` file.

Ordinary and linked-library insertion paths remain separate. Inactive-page sources remain insertable but do not yet paint their off-page preview. This change neither implements native `type: variants` in `.pen` nor verifies exact native system mouse/keyboard behavior or the full Pen canvas styling for a variant wrapper.

The initial build exceeded the existing editor Wasm cap by 4,956 bytes. The CanvasKit package now imports a fixed-name ES module containing the unchanged built-in shadcn kit JSON and standalone HTML prototype runtime. The module provides strings synchronously and does not evaluate the exported script. The generated HTML still carries its entire runtime inline, with no new network dependency after export. Native and non-editor SDK builds continue to embed the same sources.

## Reproduce

```sh
node docs/testing/r271-variant-placement/pen-reference.mjs \
  target/pen-alignment-workspace/r271-reference
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r271-variant-placement/replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r271-release
node docs/testing/r271-variant-placement/check-staged-text.mjs target/web-package-build
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r271-variant-placement/runtime-replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r271-runtime
```

Both replays operate on disposable documents. The Web replay inspects the actual CanvasKit render, presses the UI with mouse and keyboard, and verifies the authored document and the cold file after Save.

## Verified in the optimized candidate

| What ran | Result |
| --- | --- |
| Rail geometry at 1298 × 1029, DPR 2 | Search `(20, 159, 354, 32)`, Create `(20, 199, 354, 32)`, first square `(20, 243, 173, 173)`. These match the sampled Pen geometry. The real preview contains the source fill and label. |
| CanvasKit pointer and keyboard | Created the real component, created the set, kept focus on the new member after the card tap, dragged a default Ref under the pointer, undid and redid it, and switched the dropped instance. |
| Disk and 820 × 760 cold open | HTTP Save 200. A fresh browser and daemon retained the switched instance and inserted a new default Ref from the same set card. |
| Same-package regressions | R270 wildcard and override replay passed. The bundled 40% library kept its empty review layout, persisted local comments, and could insert a real Ref from its downloaded editable copy. The Code inspector generated and downloaded HTML with the original runtime bytes, and its counter reached `Clicks 1` offline. |

The editor Wasm is **6,283,536 bytes gzip**, with **7,920 bytes** of room under the original 6 MiB limit. Both Wasm modules have zero `env.*` imports. The separately staged text module is 9,576 bytes gzip in isolation. Shifting those bytes out of Wasm is not a claim of reduced total network transfer. The build reused `target/` and `target/web-package-build`, without new worktrees or changing previews 4329 and 4336.

[Pen card](evidence/pen-card.png) · [Pen linked instance](evidence/pen-instance.png) · [OpenPencil component grid](evidence/openpencil-components.png) · [Cold reopen at 820 × 760](evidence/openpencil-cold-narrow.png) · [40% library and review](evidence/openpencil-library-review.png)

[Reference measurements](evidence/reference.json) · [Web interaction receipt](evidence/product.json) · [Editable specimen](evidence/example.op) · [Offline HTML receipt](evidence/runtime.json) · [Release checks](evidence/release.json)
