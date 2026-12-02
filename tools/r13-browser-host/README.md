# R13 · macOS Browser host experiment

This is an opt-in winit/AppKit example, not a production menu command or
release requirement. It uses the normal native Skia editor host in the left
portion of one winit window. A separately built Swift shim borrows that
window's existing AppKit `NSView` on the main thread. The native Browser dock
is its right-hand child, not a second window, external tab, or screenshot.

The dock reserves 480 pt. The actual shared Inspector is 221 pt with its
existing 8 pt right inset for the example's synthetic selection and tested
window widths. The editor paints and receives pointer input only in the
left viewport. The Browser panel clips its children and fills the window's
content height including its own close control. These are the lab dimensions
and layout checks, not measurements of a running Pen WebView or its animation.
The production desktop binary and other platforms still paint the existing
Browser placeholder. R9 Web does not use this shim.

The included [browser.op](browser.op) is the authored R9 WEB-01 document.
The example reads its source via the shared `BrowserSource` and versioned Text
marker. It accepts only the known loopback fixture, never an arbitrary URL.
Before the user presses **B** no page or WebKit session is created. The stock
HTTP sample bodies are unchanged and the R13 loopback server adds restrictive
test headers. The WebKit content rules are compiled before load. Main-frame
navigation and responses are checked again, with foreign origins, subframes,
credential challenges, files, attachment downloads, new windows, media capture,
and explicit embedding restriction headers refused. A new nonpersistent data
store is configured on each open. There is no user-content message handler,
privileged scheme, JS injection, account lookup, or URL proxy. This policy was
designed to run one known site, not to make arbitrary WebKit navigation safe.
[WebKit navigation delegate](https://developer.apple.com/documentation/webkit/wknavigationdelegate)
· [WebKit data stores](https://developer.apple.com/documentation/webkit/wkwebsitedatastore)
· [Content rules](https://developer.apple.com/documentation/webkit/wkcontentrulelist)

## Build without opening a window

From the repository root on macOS, using the installed Apple SDK and cached
Cargo dependencies:

```sh
lab_dir="$PWD/target/r13-browser-host"
bash tools/r13-browser-host/build.sh "$lab_dir"
cargo test --locked --offline -p op-host-desktop --example r13-browser-host
```

The Swift check compiles the restrictive rules with the system WebKit and
checks the same configuration used by the dock. It does not open a WebView,
fetch a page, or establish an AppKit window. The Rust tests cover the fixture
and shared geometry/source and save contracts. Neither check is a substitute
for the UI walkthrough.

## Actual window walkthrough

Use an unlocked, available macOS GUI. Start the controlled server in its own
terminal and leave the test port free of other services.

```sh
python3 -B tools/r13-browser-host/serve.py
```

Then run the isolated example, not a normal editor instance. Set `lab_dir`
to the same build directory and use a fresh output path.

```sh
save_dir=$(mktemp -d)
cargo run --locked --offline -p op-host-desktop --example r13-browser-host -- \
  "$lab_dir/libOpR13BrowserDock.dylib" \
  "$PWD/tools/r13-browser-host/browser.op" "$save_dir/saved.op"
```

1. Confirm the placeholder and the synthetic selection are visible and there
   is no request for the page. Press the lab's **B** key on that selection.
   Verify the editor and Browser are in the same OS window.
2. Click **Count click**, focus the page's **Test label**, type `WEB01-42`,
   and click **Open receipt**. The receipt must display the label and count
   1, with a server request for `/receipt.html?label=WEB01-42&taps=1`.
   Click the site's **Back to interaction desk** and verify a navigation
   back inside the same WebView. Do not count a browser tab as a pass.
3. In the dock and after an actual resize, check that the page neither
   draws nor receives hits over the Inspector or editor menu. Open the
   editor File menu to check the latter. With a web text control focused,
   invoke **⌘S** to save the test copy and confirm the page remains open.
   The lab only writes a new output path and never overwrites the fixture
   or invokes the production recent-files store.
4. With page focus, press **Esc**. Confirm the dock is removed, the
   original design selection remains, and **ArrowRight** reaches the
   selection again. Test the separate **Exit to design** button as well.
   Use a new output pathname when saving another run. Reopen a saved copy
   and confirm the URL and rect persist, while the next browse session
   starts fresh. The lab shortcuts are not claimed to be Pen shortcuts.
5. Stop the test server and reopen a browsing session. Confirm a clear
   failure status and exit without a loaded page. The controlled
   `/blocked.html` is excluded by the URL allowlist, and declared embed
   restrictions are tested by the Swift response policy without loading it.

For evidence, record the real window before/after, the filled and receipt
screens, the file bytes and the fixture request log separately. If macOS is
locked, record that instead of substituting an offscreen render, the R9 Web
replay, or an authorized static snapshot. The example has no access to the
R9 static capture and does not implement live-instance editable extraction.
