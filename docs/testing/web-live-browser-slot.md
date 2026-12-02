# R9 · Web Browser slot replay

This is the first Web implementation of [WEB-01](web-browser-parity.md), using
its unchanged Interaction desk and Receipt pages. It is a Design-mode DOM
view over the existing CanvasKit editor, not a new renderer, a prototype
route, or a browser tab presented as a canvas layer.

## Use

1. Select a single visible, unlocked, top-level rectangle on the Design
   canvas. It needs numeric dimensions from 80 to 8192 document pixels,
   no rotation, and a plain, freeform shape. A new slot starts without
   unrelated children, masks, corner radius, blend, opacity or effects.
2. Choose **Add Browser…**, fill **Source URL**, and choose **Save source**.
   Use an absolute HTTP(S) address without URL credentials, a query or a
   fragment. A configured slot reopens as a static placeholder. Choose
   **Browse** explicitly to load the site.
3. The site uses its own links and form actions inside the same frame. Use
   **Exit to design** to give keyboard and pointer input back to the editor.
   **Resume browsing** keeps the same transient page. **End session**
   destroys it. Selection, page or document changes can end the session
   as well. The outside canvas can still be used to pan or zoom, while
   wheel input within the embedded site belongs to that site.
4. A blank or refused view links to the source as an explicitly separate
   tab and can always return to the placeholder. The host does not call an
   iframe load event proof of a successful embed. There is no generic
   cross-origin host history/DOM inspector or guaranteed Escape shortcut
   from inside the foreign frame.

The rectangle remains an ordinary document node. Its versioned text child
retains the authored URL in the existing schema's `explain` field and paints
a labeled static placeholder for older readers, desktop and exports. Changes
are undoable. Navigation, form draft, cookies and browser history are never
sourced from the iframe or written to the document. Desktop has no WebView
here. Present, review/embed/share viewers, touch chrome and collaboration
sessions do not activate the iframe. This is one selected slot at a time, not
interactive layer compositing or live export.

The overlay requires a secure context and native credentialless iframe
support. It uses an opaque sandbox with scripts and forms only, no referrer
and denied sensitive permissions. It does not weaken browser-enforced CSP,
XFO, mixed-content or cross-origin restrictions and it never falls back to
a credentialed iframe. A website that needs presence in the normal Chrome
cookie jar, third-party APIs with unavailable CORS, top-level navigation or
storage access may not work. No new page proxy, authentication or extraction
permission is provided. [HTML iframe sandbox](https://html.spec.whatwg.org/multipage/iframe-embed-object.html#attr-iframe-sandbox) ·
[Credentialless iframe](https://wicg.github.io/anonymous-iframe/) ·
[CSP frame-ancestors](https://www.w3.org/TR/CSP/#directive-frame-ancestors)

For editable static content, use the existing, explicitly authorized site
capture flow in [WEB-01](web-browser-parity.md#openpencil-的快照与保存).
The opaque live frame cannot be read by the editor. A snapshot taken in an
authorized separate page or by the capture extension is independent of the
iframe session, not a same-instance freeze.

## Run a bounded replay

In one terminal, serve only the checked-in test pages and a controlled page
with both CSP and XFO denial.

```sh
python3 docs/testing/fixtures/web-browser-parity/serve.py
```

In another, copy the empty Browser slot fixture to a disposable file. The
replay uses the editor File > Save menu and will modify that copy.

```sh
r9_dir=$(mktemp -d)
cp docs/testing/fixtures/web-browser-parity/live-browser-slot.op "$r9_dir/replay.op"
OPENPENCIL_SERVE_HOST=127.0.0.1 OPENPENCIL_SERVE_PORT=18947 \
  bash scripts/start-web-rust.sh "$r9_dir/replay.op"
```

Start a separate Chrome instance with a fresh temporary profile using the
script below. Set `r9_dir` to the same scratch directory and `CHROME_BIN` to
your Chrome executable. It makes no request to Pen and uses no login.

```sh
CHROME_BIN='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' \
  node tools/check-live-browser.mjs \
  'http://127.0.0.1:18947/?locale=en-US&theme=dark' \
  "$r9_dir/replay.op" "$r9_dir/replay-evidence"
```

The runner supplies real browser pointer and text input. It checks that
Count click and `WEB01-42` produce `/receipt.html?label=WEB01-42&taps=1`,
the site's Back link returns within the same frame, camera movement preserves
its input context, the editor gets focus on exit, and an explicit end removes
the view. It checks that Run Settings and Primitives hide the Browser overlay
without losing the transient iframe, followed by save/reload and browser
refusal on the controlled page.
It saves PNGs, a replay log and the saved editable `.op`. For an independent
native static check, render that saved file with `openpencil-desktop
--render-shots <file> <output-dir> 1 --full-content`. This is a static Skia
probe, not a desktop Browser test.
