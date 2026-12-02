# R151 · Present a Browser layer

Pen's documented desktop flow uses the selected Browser layer and the
**Present browser** command from Cmd/Ctrl+P. Return to editing keeps that
layer selected. OpenPencil's previous Web release had no such command.
[Pen presentations](https://docs.pen.dev/core-concepts/presentations#present-a-browser-layer)

The command is now available in the capable Web editor for the existing
configured Browser slot. It opens a dedicated browser presentation that
fills the full editor viewport below its address toolbar. An inline
browsing session is moved into the stage without removing, replacing, or
reloading its iframe. The site gets a responsive viewport matching the
stage rather than a scaled screenshot. Exit restores editor focus and
the same design view, with the iframe retained but inert until resumed.
It also works when zoom or pan hides the inline overlay. It does not
start the normal Slides preview or edit the document.

The toolbar's Go, Back, Forward, and Reload operate on its own entered
HTTP(S) addresses. They do not report internal links or redirects as
toolbar history. Browser policy does not expose an opaque iframe's History
to its parent. The explicit **Exit to design** button always belongs to
the editor. Escape works while the toolbar owns focus, not while the
independent page handles its own keyboard. The existing sandbox and
credentialless policy remain in place. There is no proxy or fallback that
privileges the page. Authored source rules are unchanged. A web address
visited in the presentation is not written to the `.op`.
[HTML cross-origin access](https://html.spec.whatwg.org/multipage/nav-history-apis.html#crossoriginproperties-(-o-))
· [Chromium credentialless contexts](https://developer.chrome.com/blog/iframe-credentialless)

Pen's native WebView navigation, arbitrary-site behavior, OS fullscreen,
and exact native chrome measurements are separate from this Web adapter.
The desktop host is handled independently under R152.

## Reproduce the actual interaction

```sh
base=docs/testing/r151-browser-presentation
out=$(mktemp -d)
node --test crates/op-host-web/tests/live_browser_presentation.test.mjs
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core browser_layer
node "$base/replay.mjs" "$out/before" "$R147_PACKAGE" "$WEB_SERVER" before
node "$base/replay.mjs" "$out/candidate" "$WEB_PACKAGE" "$WEB_SERVER" candidate
```

The replay uses disposable browser profiles, OS-assigned loopback ports,
and a separate actual form site, with no user designs or credentials.
It checks real palette keyboard and pointer activation, the two
viewport sizes, existing inline state at entry, a real form response,
rejection of the editor address, address visits and fresh HTTP requests,
and focus/selection/camera restoration through both visible and keyboard
exit. The original bound file bytes must be unchanged.

## First integrated browser result

Both 1298 × 900 and 760 × 780 viewport lanes entered from the real
palette, used the same inline iframe and submitted its typed form
through actual loopback HTTP. Address entry, Back, Forward and Reload
sent the expected network requests. Reload also sent a fresh request
for an address ending in a fragment and restored the fragment afterward.
Escape from the toolbar restored the canvas with its Browser selected
and its camera unchanged. Pointer exit from the low-zoom entry path
also preserved the previous design view. The original file digest stayed
unchanged.

The record uses the checked staged WASM and byte-identical updated
browser module after the fragment-reload correction. The existing
inline browser suite also passed on that module. This is the Web
browser behavior, not a native window or exact Pen toolbar verification.

[Older bundle](before.json) · [Integrated receipt](release.json)
· [Narrow presentation](narrow-stage.png) · [Site response](narrow-receipt.png)
· [Returned to design](narrow-returned.png).

The final combined Web package also passed both lanes from the normal
staging pipeline, with the expanded Paste here and ASCII Motion source
changes installed. [Combined package receipt](combined-release.json).
