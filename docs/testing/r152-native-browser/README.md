# R152 · Native Browser presentation

On macOS, select a configured Browser layer and run **Present browser** in
the command palette (⌘P). One nonpersistent WebKit view fills the existing
desktop window's content area beneath native Back, Forward, Reload, address
and Exit controls. Use Return in the address field, ⌘L to focus it, or Esc
and **Exit to design** to return to the editor. Browser actions do not edit
the source, camera, selection, or history of the design. This follows the
[Pen Browser presentation flow](https://docs.pen.dev/core-concepts/presentations#present-a-browser-layer).

The entry point takes a shared, authored `BrowserSource` for one eligible
existing top-level Browser slot. There is no native on-canvas Browser
compositing or change to the static placeholder/export path. A disabled host
never manufactures a presentation or falls back to an external tab. The
production adapter publishes no capability on Windows or Linux.

Live HTTP(S) addresses can include queries and fragments and can leave the
authored origin. They exist in the WebKit session only. The address bar and
navigation delegate reject local files, URL credentials, unsupported schemes,
and known OpenPencil service addresses. The service boundary includes the
default and selected single-instance ports, the default, configured, forced,
and actually bound live MCP ports, and an explicitly configured
`OPENPENCIL_SERVE_HOST` / `OPENPENCIL_SERVE_PORT` daemon if supplied to the app.
WebKit's own content rule list gives those known addresses a request-stage
block for redirect and subresource paths too. It is not a firewall for every
local service, and the editor's existing service admission checks stay in place.
No popup, external URL launcher, download destination, or page file chooser
is provided. WebKit continues to apply its normal TLS, CSP, cross-origin
and embedded-frame policies. The presentation itself is a top-level WebKit
document. No injected script, privileged bridge, shared credentials, proxy,
or browsing history is written into the document or preferences.

## Build and integration

R152 links the system `WebKit.framework` through the macOS-only
`objc2-web-kit` 0.2 bindings, aligned with the desktop's existing objc2,
Foundation and AppKit ABI. It adds no Swift build, dylib, helper app, bundle
exception, or release script change. On Intel's older deployment baseline
the command remains disabled if the required WebKit rule store or macOS
10.15 HTTP header API is missing. Download detection added in 11.3 is
checked for presence before use. No Windows/Linux target links WebKit.

The integrated desktop enables the shared palette capability after the native
window exists. Its normal event loop drains the selection-scoped one-shot
request. The native host also clears a pending request when it installs a
different imported document. The five adapter/policy tests and an ordinary
macOS debug build passed with the fixed workspace target.

A scratch window opened the test source without issuing a page request.
The Browser rectangle selected through the background pointer. The assistant
could open the palette but could not complete background entry and later
the scratch window moved to another Space. There is no OS navigation,
focus-return, or full native workflow receipt yet.

The integration build owner can use the normal fixed target once, with the
workspace submodules initialized. There is no need for a second Cargo target
or to build the R13 example.

~~~sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop browser_presentation
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop --bin openpencil-desktop
~~~

## Isolated production-window smoke

Use a separate scratch document and profile. The debug profile override
redirects OpenPencil settings, window geometry, UI kits, theme presets and CLI
integration paths. The scratch ports are independent of the normal
single-instance guard. Use the **debug binary from the integration build**.
Release binaries ignore the development profile and instance-port overrides.
Make sure nothing is listening on the scratch instance port (47952) before
launch so the fixture cannot forward to a different debug instance.

In a test terminal at the integrated repo root, run the loopback fixture
server and leave it running. It serves generated pages only.

~~~sh
replay_dir="$(mktemp -d /tmp/openpencil-r152.XXXXXX)"
mkdir -p "$replay_dir/profile" "$replay_dir/evidence"
cp tools/r13-browser-host/browser.op "$replay_dir/browser.op"
shasum -a 256 "$replay_dir/browser.op" > "$replay_dir/evidence/before.sha256"
python3 -B docs/testing/r152-native-browser/serve.py 2>&1 | tee "$replay_dir/evidence/http.log"
~~~

In a second test terminal use the same scratch path and the existing build
owner's absolute binary path.

~~~sh
replay_dir=/tmp/openpencil-r152.REPLACE
desktop=/absolute/path/to/fixed-target/debug/openpencil-desktop
OPENPENCIL_DEV_PROFILE_DIR="$replay_dir/profile" \
OPENPENCIL_DEV_INSTANCE_PORT=47952 \
OPENPENCIL_SERVE_HOST=127.0.0.1 OPENPENCIL_SERVE_PORT=18743 \
  "$desktop" "$replay_dir/browser.op"
~~~

1. Select the **Web preview slot** rectangle on the normal canvas and capture
   the selection, Inspector bounds and zoom. The fixture server must not have
   seen a page request just from opening the document or selecting the slot.
   Unselected and otherwise ineligible layers must not start a presentation.
2. Run **Present browser**. Confirm the original OS window is still the only
   OpenPencil window and the WebKit viewport fills its content area beneath the
   controls. Resize the window and verify the fixture's viewport measurements
   track the available area. Confirm a click inside the page mutates the page
   counter, not the underlying design.
3. Count once, enter `R152-42` and open the receipt. Verify the address bar
   shows the query and the receipt says `R152-42 · Count: 1`. Back returns to
   the desk, Forward returns to the receipt, and Reload makes a new receipt
   request. Type `http://127.0.0.1:8742/other.html?typed=1#top` into the address
   field and press Return. Verify the second origin, and repeat using the
   normal link, the allowed redirect and an in-page fragment link.
4. In the address field try `file:///tmp/openpencil-r152-fixture-only.html`,
   `javascript:alert(1)`, `https://user:fake@example.invalid/` and
   `http://localhost:18743/direct`. Each should leave the allowed page
   unchanged with a refusal. Test the protected direct link, protected redirect
   and blocked subresource. The log must contain no `UNEXPECTED PROTECTED HIT`.
   The popup and scripted popup controls, external app link, file chooser,
   page close, and attachment must not open a window/app/file chooser, download
   anything, or exit to the editor. Try dropping a disposable scratch file
   onto the page too. Never grant permissions or use real credentials.
5. Write the fixture cookie and localStorage entry in **Check session
   storage**. Press Esc with the page focused. Verify the Browser is gone and
   Inspector, selection and design zoom still match the baseline (compare at
   the same window size). A selection nudge followed by Undo on the scratch
   copy checks that the design regained keyboard focus. Reopen and verify
   Back is disabled and the storage check is false. Test Esc with the address
   field editing and **Exit to design** as distinct close paths.
6. Save only the scratch copy. Verify the original marker URL and layer
   geometry remain unchanged and no receipt/address/history was written to
   it. To exercise dirty-document handling, rename the slot on the scratch
   copy, present it again, request OS window close, and Cancel the prompt.
   The presentation should stay open. Confirm Close on a second request.
   Stop the fixture server and relaunch the scratch editor. Try the Browser
   again and exit the load failure via toolbar and Esc. No viewport or queued
   exit should carry into a later presentation.

Retain screenshots of the scratch window before, during navigation and after
exit, the scratch `.op` before/after, and the fixture log. Headless policy
tests, a downloaded HTML page, or a static editor export are not native UI
evidence.
