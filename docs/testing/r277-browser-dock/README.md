# R277 · Desktop Browser controls and dock

Pen is the reference for the single-row toolbar and the Browser start page. The requested WeChat-style behavior is the separate right dock and the visible draggable divider. Opening the Browser must keep the design and the Browser usable as independent panels. Closing it must restore the original window width. The product does not borrow the reference's browsing history.

| Scenario | Acceptance |
| --- | --- |
| Right dock | At a window position with room to expand, measure the same window before and after clicking the globe. A 480-point Browser, 8-point divider gap and 8-point right gutter add 496 points while preserving the original editor band. Close through the dock button and check the original width again. |
| Resize | A visible centered rule separates the panels. Grab the divider near either edge and drag in both directions. Neither panel jumps when grabbed, the Browser is not laid over the canvas, and the web page remains the same instance. Double-click resets the split to its default width. |
| Expanded Browser | Use the toolbar expand control. The Browser fills the body below the application bar without changing the session, then returns to the previous split. Closing the Browser restores the original editor width whether or not it was expanded. |
| Toolbar | The selector, Back, Forward, Reload, URL and history pill, device, import, screenshot, expand, more and close controls appear in reference order. At the narrow reference width import is an icon. Test the real action and disabled state of each control. |
| Start page | The globe tile, URL action, three import explanations and recent or suggested addresses form one scrollable page. The start-page action focuses the same address field as the toolbar. Selecting an address actually navigates. |
| Navigation | Open the generated two-page site through `localhost` and again through a bare `port/path` address. Verify that Return commits the field, a rendered page and server receipt appear, the link and Back/Forward agree with the URL field, and Reload affects the same address. Verify an unavailable site has a retryable state. |
| Capture | Use the generated site's editable sample and distinct screenshot markers. Verify the selected-element and full-page editable imports, and the independent element, visible-area and full-page screenshot paths. The source design stays unchanged until the explicit import or insertion. |

## Replay with real macOS windows

Use the [shared loopback site](../r275-browser-parity/README.md#shared-session-fixture), the [isolated native profile](../r152-native-browser/README.md#isolated-production-window-smoke) and one fixed Cargo target. Use only generated URL history and a disposable design. `window.json` can seed a 1024 × 700 point ordinary window. Capture the native window and fixture `/events` rather than counting a successful standalone HTTP request as UI navigation.

1. With no design selection, click the globe and record the frame, both panels, toolbar and divider. Drag the divider 60 points left, verify a roughly 60-point change in both bands, then restore it. Verify the document and canvas zoom did not change.
2. Click **Enter a URL**, type the fixture's printed port followed by `/index.html`, and press Return. Wait for the desk title and a viewport pulse. Follow **Second address** and retain its mount identifier. Use Back, Forward and Reload and compare the address and the server receipts at each step.
3. Make a draft and increment the live count. Switch between split and expanded, then close and reopen. Verify the live draft and mount remain where applicable. Close while expanded and verify the original absolute window width. Repeat in a narrow or full-width window that cannot extend to the right.
4. With the page loaded, exercise the device, element-picker, editable import, screenshot and more-menu controls. Check that their actual results and the resulting canvas layers agree with the labels.

For the local HTML case, place a copy of `local-fixture` next to the disposable design file and enter `./local-fixture/index.html`. The title, green panel and count button verify the file, sibling stylesheet and sibling script respectively. Follow **Open local details** and verify the address field keeps the relative path, query and fragment. Back and Reload must still use the Browser. Repeat with a `../` path from a design in a subdirectory. [Pen's documented local-path behavior](https://docs.pen.dev/core-concepts/import-and-export#web-pages-desktop-app)

## Evidence before the toolbar merge

The [earlier native open/close replay](../r275-browser-parity/README.md#desktop-right-dock-behavior) measured 1024 → 1512 → 1024 points before the additional divider gap. The new split layout tests measure 1024 + 496 and keep the pointer's grab offset on drag. Expanded geometry leaves the application bar intact. The submitted-address tests cover HTTPS bare domains, localhost, IPv4/IPv6 loopback and `port/path`, with paths, queries and fragments retained. Known editor services and non-web schemes remain excluded from HTTP(S) browsing.

The targeted macOS adapter suite passed 19 tests. The revised divider was visible in a native candidate window. Controlled real-window drag, Return-to-load, the replacement toolbar, capture actions and local HTML file support are separate acceptance items. This evidence does not certify them.

## HTTPS crash investigation

The original debug editor aborted with exit 134 when a WebKit authentication challenge reached `Delegate::authenticate`. macOS saved three abort reports with that frame. The Objective-C bindings attempted to verify `protectionSpace` on WebKit's forwarded challenge class and panicked across a native callback. The Browser now submits a nil credential and uses WebKit's normal authentication handling while the session is active. It does not override certificate trust. [Apple's authentication dispositions](https://developer.apple.com/documentation/foundation/urlsession/authchallengedisposition)

In the real macOS editor, a synthetic authored layer opened its HTTPS address through **Open in sidebar**, and the same process stayed alive through a second layer with a deliberately untrusted HTTPS certificate. The latter produced **Page unavailable**. A subsequent item loaded the loopback HTML and executed its script, reporting a `480x648@compact` viewport. This is evidence through the same navigation delegate and authenticated WebKit session, not a controlled address-field Return replay. A separate native compositing defect left that successful Browser body blank in the first integration build.

## Address and loading stability in the foreground

An approved foreground replay used a separate disposable production editor window. Its width went from 1024 to 1520 points. Cmd-L focused the native address. Typing `port/index.html` issued no request and changed none of 305,730 sampled body pixels before Return. Return loaded and displayed the fixture. While a two-second provisional request was pending, 274,920 body pixels below the loading notice were identical to the last committed page. A new address then showed the second fixture page. A bare public HTTPS domain displayed in the same process, without an abort. The design file hash stayed unchanged throughout. These comparisons cover the sampled states, not a high-frame-rate capture of every animation.

The adapter keeps the Browser view's compositor layer attached, preserves the last committed page during provisional navigation, and ignores stale identified navigation callbacks. The address toolbar avoids rewriting an active draft, and Cmd-L works even when the design side had focus. The targeted desktop adapter suite passed 28 tests.

Before the foreground replay, a native drag widened the 480-point guest to 534 points, then **Expand Browser** changed the same guest to a 1504-point viewport. Both measurements came from the same document mount with no new page load. Import from that live fixture added a frame containing 16 Frames and 11 independent Text nodes. Camera screenshots are a separate command. Selected-element box-model feedback, complex import fidelity and direct HTML paths remain separate acceptance items.

## Web production package

Bundle `e7923ee26ee82b538fa7fd12235a929ba5ac88209385d4616bf7a56faa381f4a` passed the unchanged production gate at 6,257,166 gzipped editor Wasm bytes against a 6,291,456 limit and zero `env.*` imports. The built editor passed the independent sidebar and Browser-layer authoring and handoff replays in Chrome at 1298 × 900 and 760 × 760. Those results do not turn an opaque Web iframe into the same desktop import host. No change was made to the running preview packages.
