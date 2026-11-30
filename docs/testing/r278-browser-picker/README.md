# R278 native Browser element inspector

Hovering previews the element's margin, border, padding and content in separate colors. Clicking pins the live element and stops the site click. The canvas badge gives its selector and measured border-box size. The strip shows computed dimensions, position, layout and edges in CSS pixels. The ancestry rail can select a parent and return to the original descendant without starting another pick. Escape clears the inspector before or after selection.

## Repeatable macOS check

Run from the repository with the macOS Command Line Tools. The optional argument writes synthetic screenshots to a new scratch directory.

```sh
docs/testing/r278-browser-picker/verify.swift
docs/testing/r278-browser-picker/verify.swift "$(mktemp -d /tmp/r278-picker.XXXXXX)"
```

The harness loads only `fixture.html` into a new nonpersistent system WKWebView. It never shows or activates its AppKit window, posts no global events and uses no server or browser profile. It feeds trusted mouse and Escape events directly to that view. A test-only timer runs the real rendering callbacks because WebKit pauses animation frames in a never-shown window. The same private world as production loads the unmodified picker and CSS. The harness reads the closed shadow root there for geometry assertions.

The fixture verifies these behaviors on system WebKit.

- The 480-point pane shows four distinct, non-overlapping bands, all 12 positive spacing labels and a `264 × 152` badge for the article. The computed width and height are `208px × 104px`, with `relative` positioning and `flex · column` layout. The site's bounds and scroll extents do not move, even with a conflicting root-level `div` rule and strict CSP.
- A scripted click cannot select. A trusted click pins the actual element and does not reach its site handler. Clicking a breadcrumb switches the live root to that ancestor, and clicking the original crumb returns to the article. Scrolling moves the outline while the existing extractor still captures the article at document coordinates `(74, 342)` without its sibling.
- With the inspector detached for capture, the native `264 × 152` PDF raster is pixel-identical to the baseline. Selecting `<html>` demonstrates why the detachment is required for editable capture too. The unguarded extractor includes the host as an extra box. Overlapping holds keep the host detached until the last hold ends.
- At 320 points the strip, active breadcrumb and edge values stay on screen without horizontal page overflow. A live DOM mutation updates the badge, and a removed node fails capture without falling back to the whole page. Escape and generation replacement remove the old host. A new document cannot see the previous pick.

The optional `hover-480.png`, `selected-480.png`, `selected-320.png` and `capture-264x152.png` files are synthetic. Viewport screenshots may be at Retina scale. The harness does not build or drive the OpenPencil desktop binary.

## Production capture integration

`macos/capture.rs::start` invokes `picker::hide_for_capture(delegate, &web, ready)` **before starting a selected editable or raster capture**. The helper validates the page epoch and pick generation before it hands back a `CaptureOverlay` guard. The guard removes only the inspector, leaving the same document, box-model selection and crop geometry.

- `ready(None)` must finish with `CaptureError::NoContent`. Do not fall through to the idle/full-page branch.
- `ready(Some(guard))` can run the existing capture with `selection = true`. Put the guard in the wrapped `Done` callback, and drop it in that callback before forwarding the result. Keep it across both the crop rectangle query and the final WebKit raster completion. Dropping it after just the rectangle query can reintroduce the inspector before WebKit reads pixels.
- No hook is needed in the idle capture branches. The existing UI rejects capture while waiting for the first click.

One option is to pull the current `match kind` into a private `dispatch(delegate, web, kind, epoch, selection, done)` helper. After the existing `start` validation and status messages, use the wrapper below. The existing dispatch should call `done` on every path.

```rust
if selection {
    let owner = Weak::new(delegate);
    let guest = web.clone();
    picker::hide_for_capture(delegate, &web, move |guard| {
        let (Some(guard), Some(delegate)) = (guard, owner.load()) else {
            done(Err(CaptureError::NoContent));
            return;
        };
        let guard = std::cell::RefCell::new(Some(guard));
        dispatch(&delegate, &guest, kind, epoch, true, Rc::new(move |result| {
            drop(guard.borrow_mut().take());
            done(result);
        }));
    });
} else {
    dispatch(delegate, &web, kind, epoch, false, done);
}
Some(epoch)
```

Once wired, use a fresh desktop window and a blank design for the final Import smoke. Serve just this fixture directory with `python3 -m http.server 18783 --bind 127.0.0.1 --directory docs/testing/r278-browser-picker` and open `http://127.0.0.1:18783/fixture.html` in the Browser at 480 points and 100% zoom. Scroll to the card, pick its border, then click Import. The result should contain the card and its two text strings, but not the sibling button or any inspector UI. Repeat with a breadcrumb and with the selected-element screenshot. The inspector should return when capture finishes, and Escape should clear it.

The picker is main-frame only. Bands use axis-aligned client bounds, so fragmented inline boxes and rotated elements are approximated. Negative margins and positive labels that do not fit on the guest remain visible in the style strip. The closed host is out of page flow and does not enter `body`, but a site can still observe that one host on the shared document root.
