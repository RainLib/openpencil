# R275 · macOS Browser sidebar

The desktop editor reserves a right-hand column in its existing window before
AppKit mounts the Browser. Its Inspector and tabs draw and hit-test in the
remaining width. The globe opens a blank or current Browser without targeting
the selection. **Open in sidebar** on a layer uses the same dock. **Present
Browser** remains fullscreen. Its **Open in sidebar** moves the same WKWebView,
including the DOM, back/forward list and currently loaded page, into the dock.

## Evidence and scope

- The [Pen import documentation](https://docs.pen.dev/core-concepts/import-and-export#web-pages-desktop-app)
  specifies the globe, localhost, element picking, preview settings, editable
  import and element/visible/full-page capture. The [changelog](https://www.pen.dev/changelog)
  specifies the full-height panel, document-tab reflow and navigation shortcuts.
- The installed Pen 1.2.27 window was directly observed closed at 1280 × 1130
  logical points, with the globe at far right. It was on another Space and
  the background pointer could not open it. No open-state GUI dimensions were
  measured by this worker.
- The coordinator's separate Pen bundle inspection established 480 pt
  default width, an 8 pt right/bottom gutter, 20 pt corner radius, narrow
  variants, and a same guest/no-reload handoff. It identified responsive,
  390 × 844 phone and 1180 × 820 landscape tablet sizes. Those are static
  source observations, not a GUI receipt. [R13](../../../tools/r13-browser-host/README.md)
  is the layout lab and [R152](../r152-native-browser/README.md) supplies the
  production WebKit configuration and navigation policy.
- The macOS canvas still paints a Browser placeholder. If no matching native
  live session exists, the dock opens the layer's authored URL and seeds its
  authored device, zoom and initial scroll when present. A parked presenter
  or sidebar session for that layer is reused. Caches are bounded and destroyed
  with the app. Verify mount token, typed draft and HTTP log for same guest.
- Editable reproduction uses the shared snapshot pipeline over the loaded DOM.
  Picking and import are main-frame only. JavaScript behavior does not
  transfer. Remote fallback images and unsupported SVGs are not re-fetched by
  the editor. Visible Area uses WebKit's bitmap snapshot. Full Page and
  Selected Element rasterize WebKit's region PDF. Composited web media can
  differ from the interactive viewport. Oversized captures fail explicitly.
- This is not full Pen 1:1. There is no start-page history/suggestions,
  ad/cookie-banner preference, bottom clipping handle, transition animation,
  or granted local file path support. The native controls do not reproduce
  every narrow appearance. Devices change viewport size, not UA, DPR or touch
  emulation. Native screenshot output is added as an image layer.

This worker did not run Cargo, sign or deploy, or perform native window
acceptance. Use the coordinator's integrated debug binary from the fixed
target. The fixture itself needs no submodule or Cargo build.

## Isolated production-window recipe

Use a scratch document and profile. Leave previews and normal OpenPencil
instances alone. Confirm ports 18745, 18746 and 47954 are free. The protected
port serves only a sentinel, never project files.

~~~sh
replay_dir="$(mktemp -d /tmp/openpencil-r275.XXXXXX)"
mkdir -p "$replay_dir/profile" "$replay_dir/evidence"
sed 's/:8741/:18745/g' tools/r13-browser-host/browser.op > "$replay_dir/browser.op"
shasum -a 256 "$replay_dir/browser.op" > "$replay_dir/evidence/before.sha256"
python3 -B docs/testing/r275-browser-sidebar/serve.py 2>&1 | tee "$replay_dir/evidence/http.log"
~~~

In a second terminal, reuse the scratch path and your existing debug binary:

~~~sh
replay_dir=/tmp/openpencil-r275.REPLACE
desktop=/absolute/path/to/fixed-target/debug/openpencil-desktop
OPENPENCIL_DEV_PROFILE_DIR="$replay_dir/profile" \
OPENPENCIL_DEV_INSTANCE_PORT=47954 \
OPENPENCIL_SERVE_HOST=127.0.0.1 OPENPENCIL_SERVE_PORT=18746 \
  "$desktop" "$replay_dir/browser.op"
~~~

1. With no selection, open the globe. Confirm one OS window, a blank Browser,
   reflowed tabs and Inspector, and no request for the desk. Enter
   `http://127.0.0.1:18745/index.html` and press Return. Count once, type
   `sidebar-42`, and click **Open receipt**. The page should show
   `sidebar-42 · Count 1`. Test Back, Forward and Reload against the rendered
   page and request log. Try ⌘L, ⌘[, ⌘] and ⌘R with native Browser focus.
2. Close and reopen via the globe. Verify the current page stayed loaded.
   Create a second scratch tab, switch back, and check the design selection
   and camera after close. Open Settings while browsing. The native dock
   should hide during the modal and return without reloading.
3. Close the dock, select **Web preview slot**, and run **Present Browser**.
   Count twice and type `handoff-42` without submitting. Record the mount
   token, draft, count and number of GETs to `/index.html`. Click **Open in
   sidebar** in Present. Require the same values and no new initial GET.
   Close the dock and choose **Open in sidebar** in the layer's properties.
   Verify reuse again, then return to Present from the layer. The authored URL
   should not change.
4. Switch Desktop → Phone → Tablet and back, then set 125% and 100%. Compare
   the actual viewport and its CSS branch. Require an unchanged mount token.
   Drag the left edge to resize and double-click the edge to reset. Resize the
   OS window and make sure browser pixels do not overlap the editor chrome.
5. Type `r275-editable-live` without submitting. Choose **Select an element**
   (⌖) and click the witness card's padding. Click **Reproduce** and
   verify the new editable text says `LIVE DOM / r275-editable-live`. This
   text does not exist in the original response. Confirm there was no HTTP
   refetch. Clear the pick and repeat for the whole page. Test separate Undos.
   Take a Selected Element, Visible Area, and Full Page screenshot. Require
   the full-page PNG to include `R275 FULL PAGE FOOTER` with the desk top
   visible in the live Browser, while the visible PNG excludes the footer.
6. Follow **Protected redirect** and **Protected image**. Try submitting the
   sentinel port, a file URL, and a JavaScript URL. Require no
   `UNEXPECTED PROTECTED HIT` in the log. Popup, Attachment, and File
   chooser must not open a window, download, or grant access. Focus the page,
   press Esc, and verify editor keyboard focus by nudging and undoing a
   selected design layer. With the picker active, the first Esc cancels it.

Retain before/after screenshots, the same-guest pair, modal and preview
witnesses, captured layers, scratch file, and HTTP log. Restart the scratch
app to test a clean session. Closing a dock intentionally preserves the
current browser until service policy changes, cache eviction, or app quit.
