# Browser parity acceptance

The Browser is a P0 behavior in the editor. It is not the component browser, a URL that opens a system tab, a screenshot, or a request to render HTML once. The two entry points are an independent desktop sidebar and a Browser layer placed in the design.

## Reference and baseline

- The desktop globe opens the built-in browser without needing a selected layer. Pen documents a URL field, localhost and document-relative local pages, element picking, editable import, device and zoom preview, and image capture for a selected element, the visible area, or the full page. [Desktop Browser](https://docs.pen.dev/core-concepts/import-and-export#web-pages-desktop-app)
- The Browser tool places a live layer and opens its URL prompt. The layer exposes URL, Device and Zoom. It can be activated in place, opened in the sidebar for import or capture, or sent into its own browser presentation. [Live layers](https://docs.pen.dev/core-concepts/import-and-export#live-browser-layers-desktop-app) · [Browser presentation](https://docs.pen.dev/core-concepts/presentations#present-a-browser-layer)
- Pen's release notes distinguish click-to-activate from double-click-to-present. They also describe resizing the available document-tab band when the full-height sidebar opens, choosing a device size, restoring completed form fields and scrolling, and routing pinch and modifier-wheel input on the browser to canvas zoom. These are stated behaviors, not newly measured timings. [Pen release notes](https://www.pen.dev/changelog)
- Pen 1.2.27 on the test Mac exposed Browser controls and Import Web via Browser in its accessibility tree. Its existing window was off-screen, so this observation does not establish sidebar pixels, animation timings, or the result of click/typing. Its open document was not edited.
- [The packaged 1.2.27 reference](reference-static.md) records the 480 px default width, inset transition, toolbar breakpoints, device values, and live guest handoff. It is static evidence, not window acceptance.
- OpenPencil baseline `9be3e6888` has working Web inline browsing and presentation for pages that allow embedding, and a native macOS presenter. The globe is tied to presenting a selected Browser, the R13 dock is an example, and the Pen importer maps a native Browser to a frame. These are existing pieces, not sidebar or native on-canvas parity. [Web regression](../r151-browser-presentation/README.md) · [Native presenter](../r152-native-browser/README.md) · [R13 dock](../../../tools/r13-browser-host/README.md)

## Required visible flows

Use the same generated site at both editors and start in fresh readable documents with no user credentials. Record matching window dimensions, DPR, theme, canvas zoom, and available content band. Treat keyboard controls, the first pointer interaction and the page load as distinct events.

| Flow | Evidence required |
| --- | --- |
| Globe with no selection | A full-height Browser dock in the existing desktop window with its own right column. When there is room, opening extends the window without compressing the editor, and closing restores its exact pre-open width. On a narrow or fullscreen display, check a real in-window split with no canvas overlay. Record empty, active, loading and failure states, width, gutter, toolbar and editor hit isolation. |
| Sidebar navigation and device preview | Use URL, Back, Forward and Reload on a two-page site. Verify the actual resulting address and network receipt. Switch supported laptop, phone and tablet sizes and browser zoom, check the site's viewport and media-query results, and distinguish page zoom from canvas zoom. |
| Element pick, import, capture | Pick an element on a loaded page after changing the site's own state. Import it as editable nodes and separately capture an image. Do the same for the visible area and full page. Edit a resulting text layer, Undo once, Save, and verify in a fresh editor. An independent re-fetch of the original HTML does not prove that the loaded state was captured. |
| Create and edit the Browser layer | Start from the real drawing tool, place an empty Browser, submit an address, edit URL/device/zoom and save/reopen. Check an existing native `.pen` Browser with URL, device, zoom and scroll metadata. Don't count loading a bare fallback frame as passing. |
| Interact inside the canvas | Click the live page, type with keyboard and IME, scroll, submit the generated form and navigate back. Check the current page, its form and scroll position when the design regains focus. With and without the activation camera setting, verify the unobscured view and the 100% ceiling. Check pinch and modifier-wheel behavior separately. |
| Canvas → sidebar → Present | Bring the current page to the sidebar without replacing its loaded state with the authored URL. Use Present and Exit, check both address/control focus and design selection, and prove unrelated document bytes are unchanged. Check document-switch and close while loading. |

For desktop, an AppKit/WebKit test or Rust unit test alone does not satisfy an actual window interaction. On Web, compare real iframe behavior and state on supported pages. Site restrictions on embedding and cross-origin state observation must be surfaced, not bypassed. A native, isolated WebKit view is not evidence that an ordinary Web tab offers the same capabilities. Document which behavior works on each host and leave the rest unchecked.

### Desktop right-dock behavior

The requested WeChat-style window behavior is a deliberate difference from the Pen version used as the visual reference. Start with an ordinary, non-fullscreen editor whose position and width allow a 480-point Browser and 8-point gutter. Record the absolute editor window frame and the usable editor band before opening, while the native Browser is visible, and after close. The overall frame gains 488 points when possible, the canvas and Inspector use the original editor width, and close restores that width. If the app shifts left automatically to fit the screen, close reverses that shift. If the user moves the window or changes its height while the dock is open, close retains the manual position and height. Repeat at a screen edge, with a narrow display, and in maximized or fullscreen mode. Open a temporary editor modal and verify it does not toggle the dock geometry. Quitting with the dock expanded must not save the temporary width as the next-launch geometry.

The actual native editor passed the ordinary-window open/close replay. With no selection, a background press on the globe changed the same window from 1024 × 700 to 1512 × 700 points. A pointer click on the native Browser's × restored 1024 × 700. Position was (130, 80) throughout. The 576 × 565 canvas witness was pixel-identical, and the scratch design bytes were unchanged. The address field, guest navigation and next-launch geometry are separate acceptance cases. [Before](desktop-dock-evidence/before.png) · [Open](desktop-dock-evidence/open.png) · [Restored](desktop-dock-evidence/restored.png) · [Receipt](desktop-dock-evidence/receipt.json)

## Shared session fixture

Run `python3 docs/testing/r275-browser-parity/session-fixture.py` and use the printed loopback URL. The server chooses a free port and only generates synthetic test content. Use a fresh process for each replay to keep the receipts unambiguous.

1. Open the fixture in a Browser layer, follow **Second address**, type a disposable draft, increment the count, and scroll. Record the current address, document mount, and load count from `/events`.
2. Open the layer in the sidebar. The current address, mount, draft, count and scroll should remain. Close and reopen or present the live layer as appropriate and recheck the mount. A fresh mount or load identifies a replacement page even if address and pixels match.
3. Submit **Open receipt**. Confirm the displayed draft and count and match the receipt's `source` mount in `/events`. Use **Editable sample** for element import and the separate colored markers for visible-area and full-page screenshots.
4. Device switching reports CSS viewport dimensions and media-query state on the page and, where permitted, in the `/events` feed. Use `/slow.html` for close-while-loading and `/blocked.html` for a controlled embedding denial. Server receipts count HTTP loads, not whether a host actually displayed them.

Before integration, the generated fixture passed direct HTTP checks and a Chrome DPR 2 replay at 390 × 844. The replay navigated to a second mount, typed a draft, incremented twice, and verified the originating mount and count on submission. The existing R151 Browser presentation also passed both viewport lanes against the R274 Web package (SHA-256 `e486cb2a8aa44d4164297b7630bec5abd55bca31ed2bbda613f4a8395dc42b2a`). These are fixture and regression baselines, not sidebar implementation acceptance.

The independent sidebar replay opens a fresh design with no selection, navigates the fixture using the real sidebar toolbar, and checks focus return and unchanged design bytes. Its `before` mode confirmed the independent globe was absent in the R274 package at both 1298 × 900 and 760 × 760, DPR 2.

```sh
node docs/testing/r275-browser-parity/web-sidebar-replay.mjs \
  "$OUT" "$WEB_PACKAGE" "$WEB_SERVER" candidate
```

## Web session carry before integration

The real Chrome overlay replay passed at 1298 × 900 and 760 × 760, DPR 2, using a snapshot of the Browser worker's JavaScript. Its test host sent the Rust-to-JavaScript view messages without compiling the editor. It checked the same opaque iframe, the 390 × 844 layout viewport, the second document mount, the draft, two clicks, and the scroll position through canvas, sidebar and Present. There were two total page loads before the intentional form submission, and the receipt came from the second mount.

The site had navigated to `/detail.html`, but the sidebar input still showed `/index.html`, the last app-owned address. This is a real Web capability difference from Pen's native guest, not a failed page handoff. This replay does not establish the compiled editor's entry points, layout, persistence, or desktop behavior. [Overlay replay receipt](overlay-contract-receipt.json)

```sh
node docs/testing/r275-browser-parity/web-overlay-carry-replay.mjs "$OUT" "$OVERLAY_JS"
```

## Integration

The native sidebar and shared/Web Browser work were integrated in `671222414`. The desktop dock window behavior landed in `160d32fcc`. Both clean child worktrees and their settled terminals were reclaimed after their commits were verified as reachable and the candidate passed initial native and Web integration tests. The coordinator uses the same fixed Cargo target and Wasm staging. Existing R9, R148, R151 and R152 checks remain regression inputs. See `docs/pen-dev-alignment-todo.md` for the live progress.
