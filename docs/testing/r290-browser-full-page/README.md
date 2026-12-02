# R290 · Whole-page Browser import

Pen 1.2.27's desktop Browser uses a bounded scroll sweep before crawling.
Its shipped `node_modules/@ha/browser-inject/src/page-pre-scroll.ts`,
lines 1–21 and 89–167, describes scroll pauses, restoration, and a cap on
growing feeds. The checked member SHA-256 is
`799b8c7d909f0ce0c88189f3c81372ee6d14d5a69ee5d8de655dfb70575388e4`.
No packaged code is included here.

The Desktop whole-page action now visits off-screen viewports in the current
guest before extracting the DOM. The guest's original scroll offsets and
inline declarations are restored before extraction. A selected element never
sweeps. A continuously growing document is clipped at its original height
and reported as partial, including successive imports of the same feed.

## Evidence

The loopback fixture uses live DOM intersection observers, delayed element
creation, actual SVG requests, an authored sticky header, and inline scroll
styles. The test uses a new nonpersistent WebKit view and the production
capture scripts.

| Sample | Recorded outcome |
| --- | --- |
| Finite document | At the original scroll position the capture omits all three delayed sections without a sweep. The whole-page action gets all three off-screen titles, three editable SVG frames, and the footer at 3920 px. Selected-element capture does not materialize any of them. |
| Growing feed | WebKit appends a batch and grows from 1594 px to 4212 px. Both imports keep a clipped 1594 px frame, retain the authored end and omit the below-bound batch. |
| Restoration | Both tests begin at a nonzero scroll position and compare the scroll coordinates and exact inline declarations after capture. |

A bounded visit cannot guarantee that arbitrary application logic or very
slow remote resources have finished. This does not add a page sweep to the
Chrome extension, and it does not make a page's own scroll callbacks editable.

## Reproduce

From the root, serve the fixture on a free local port:

```sh
python3 -m http.server 18390 --bind 127.0.0.1 --directory docs/testing/r290-browser-full-page
```

In another terminal:

```sh
out="$PWD/target/pen-alignment-workspace/r290-browser-full-page"
mkdir -p "$out/finite" "$out/feed"
swift docs/testing/r289-rainlib-browser/verify_live.swift \
  http://127.0.0.1:18390/fixture.html "$out/finite" --sweep
swift docs/testing/r289-rainlib-browser/verify_live.swift \
  'http://127.0.0.1:18390/fixture.html?feed=1' "$out/feed" --sweep --feed
```

Each run also writes a combined `host.wire` for the native save replay
documented in [R289](../r289-rainlib-browser/README.md).
