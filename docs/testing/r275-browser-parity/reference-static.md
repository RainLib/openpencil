# Pen desktop Browser reference

These measurements are from the locally installed Pen 1.2.27 desktop distribution. They describe its declared layout and control flow, not a pixel comparison or a completed window replay. Public feature descriptions are in [the Browser import guide](https://docs.pen.dev/core-concepts/import-and-export#web-pages-desktop-app) and [the presentation guide](https://docs.pen.dev/core-concepts/presentations#present-a-browser-layer).

## Sidebar layout

| Surface | Packaged values and behavior |
| --- | --- |
| Island | Right-aligned, full editor height with a 20 px island radius and 8 px right/bottom gutters. Default content width is 480 px, excluding the right gutter. Drag from the left edge to resize, normally clamped to 360–1200 px and further limited by the opposing sidebar. Width persists. |
| Transition | Open and close animate width over 250 ms with ease-out. Dragging and reduced motion skip the width transition. The desktop shell is told the browser inset, so the document tab band reflows separately from the Browser contents. |
| Top row | A 36 px toolbar includes element picking, Back/Forward/Reload, the address/history, device cycling, editable import, screenshot, more actions, a coding-mode toggle and close. The URL and picker controls are 28 px tall. The panel narrows actions below 560 px and hides the dedicated navigation buttons below 400 px. |
| Empty state | An editable-web-import introduction, an Enter a URL action that focuses the address field, three import options, and recent history or suggested sites. An empty sidebar is usable without a selected Browser layer. |
| Page area | Responsive mode takes the available viewport. A fixed device uses a scaled viewport inside a scrollable area with 8 px padding. A bottom drag handle clips capture/import height, with a 240 px minimum subject to space, and double-click resets to full page. |
| Device and page zoom | `responsive` takes the available width, `phone` is 390 × 844, and `tablet-landscape` is 1180 × 820. The page zoom range is 25–150% responsive and 10–150% fixed. The sidebar and the authored layer expose separate choices. Neither is the design camera zoom. |

## Handoff and content

- The desktop edit rail exposes Browser as a dedicated tool between Sticky Note and Hand. It is not part of the Primitives menu. The packaged tool definition is gated on the desktop Electron host. [Pen's host-specific import modes](https://docs.pen.dev/core-concepts/import-and-export)
- The layer properties use Browser, URL, Device and Zoom, with an Open in sidebar icon in the section heading. The canvas caption and Shift+Enter on a Browser selection also reach sidebar handoff. Present remains a separate action.
- With a live layer guest, the handoff branch refreshes the still image and reads scroll, then adopts the existing browser guest into the sidebar. The panel does not issue another load on that path. Without a live guest it loads the authored URL with the stored device, zoom and scroll. The sidebar clears the canvas selection when the handoff succeeds.
- The native serializer writes a Browser's `url`, `deviceId`, non-default `zoom`, nonzero `scrollX`/`scrollY`, and `cornerRadius`. The runtime uses a field named `pageZoom`, but the document field is `zoom`.
- In the sidebar, the element picker works against the active guest. Screenshot without a selection opens a Full Page / Visible Area menu. With a selected element it captures that element. Editable import and screenshot are separate actions.
- The packaged desktop host distinguishes interactive browser guests, parked guests, still frames, and zoom input delegated back to the design canvas. The existence of these paths is not a timing, input routing, or cross-host rendering measurement.

## Source locations

The bundle is `Pen.app/Contents/Resources/app.asar` with SHA-256 `bd2358de18503aeced02246c3e586f4162c692de0861938ee923748c4d14189f`. Used members were hashed independently against their packed ASAR entries. The broader archive analysis recorded unrelated unpacked-helper integrity mismatches, so those files are not used as evidence. Offsets are zero-based bytes within each member.

| Member | SHA-256 and locations |
| --- | --- |
| `out/editor/assets/index.js` | `78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`. Devices and zoom at 35,900–36,350, selection keyboard action at 5,516,800–5,517,000, caption at 5,618,450–5,618,700, live-guest adoption at 5,800,100–5,801,850, handoff at 5,807,380–5,807,990, serialization at 5,837,572–5,838,020, properties at 8,552,110–8,554,210, edit rail at 10,218,000–10,219,300, sizing and controls at 10,373,200–10,410,900, skip-load branch at 10,906,470–10,906,700. |
| `out/editor/assets/index-oMsH8rF2.css` | `94d45ad749d08d9e8355c2f2deff85af3bc1cf16352e90ffd4629df6d261fb49`. Radius at 12,048, responsive container rules at 193,330–196,100, width transition at 249,979–250,265. |
| `out/browser-node-ipc.js` | `166b594fa995cbcd6f04788803f5bfec77504d014ed60594228add0f17c921eb`. Park/refresh at 8,352–14,210, scroll at 14,811–18,570, zoom ownership at 26,318–26,858. |

No shipped code or user document was copied into the worktree.
