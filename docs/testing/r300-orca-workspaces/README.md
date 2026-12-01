# R300 · Orca Workspaces and vector icons

Orca's Workspaces panel mounts when its display enters the viewport and
unmounts once it leaves. Before this change the sweep observed it and then
restored the scroll position before the only tree walk. The saved desktop
and mobile docs had the panel frame, but not its workspace rows, controls
or conversation. The scroll pass now captures newly mounted children of
originally empty anchors while in view. The final walk reuses that result
only for the same, still-empty anchor with matching dimensions. Live
replacements take precedence. The original scroll and inline styles are
restored. An unmounted subtree whose anchor changed size is not placed over
unrelated content. The selected-element and screenshot actions do not sweep.

In a hidden WKWebView, a running short `visibility: hidden` → `visible`
transition can stay at its initial tick. The whole-page reader measures it
synchronously inside its active interval and restores its previous time.
Authored hidden children remain hidden, including folded inline text.
The regression verifies that this sampling doesn't fire `transitionend`.

The Claude and Codex icons also use compact SVG arc flags such as `01`.
The regular path importer now uses the same single-digit tokenization as the
strict path reader. The published icons remain editable paths in the saved
`.op`, not an embedded bitmap. `verify.py` checks saved SVG boxes against the
captured coordinates and verifies both brand paths after conversion.

The native font path now stores each loaded, permitted variable WOFF2 once
per document and builds true weight instances for supported runs. A cold
editor measures the original face at 400, 430 and 700 in the fixture, and the
actual Orca page embeds Inter, Geist and JetBrains Mono. Unsupported feature
settings, other variation axes, ambiguity between Unicode subsets, and
resources the guest is not permitted to re-read still use the available
fallback or report a partial capture. This is a static editable import, not
a replay of the site's autoplay or arbitrary application JavaScript.

## Reproduce

Serve `docs/testing` over loopback. Use the established R299 baselines in
`target/pen-alignment-workspace/r299-orca-import` for the before column.

```sh
python3 -m http.server 18390 --bind 127.0.0.1 --directory docs/testing
```

```sh
out="$PWD/target/pen-alignment-workspace/r300-orca-fidelity"
mkdir -p "$out/fixture" "$out/final-desktop" "$out/final-mobile"
swiftc docs/testing/r289-rainlib-browser/verify_live.swift -o "$out/webkit-capture"
OP_BROWSER_WITNESS_WIDTH=900 OP_BROWSER_WITNESS_HEIGHT=640 OP_BROWSER_WITNESS_SCROLL=100 \
  "$out/webkit-capture" http://127.0.0.1:18390/r300-orca-workspaces/fixture.html \
  "$out/fixture" --single --tree --transient
OP_BROWSER_WITNESS_WIDTH=1280 OP_BROWSER_WITNESS_HEIGHT=900 \
  "$out/webkit-capture" https://orca.dev/ "$out/final-desktop" --single
"$out/webkit-capture" https://orca.dev/ "$out/final-mobile" --single
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core -p op-html svg
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop browser_presentation
for lane in desktop mobile; do
  dir="$out/final-$lane"
  OP_BROWSER_CAPTURE_REPLAY_WIRE="$dir/host.wire" OP_BROWSER_CAPTURE_REPLAY_OP="$dir/orca-imported.op" \
    bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop \
    replay_live_browser_witness_into_saved_design
done
python3 docs/testing/r300-orca-workspaces/verify.py "$out/../r299-orca-import" "$out"
```

The R290 finite lazy-mount and growing-feed fixtures should also pass.
The checked-in variable font is an original WOFF2 with two test glyphs and a
space. `make_variable.py` regenerates it using FontTools 4.61.1 and Brotli
1.1.0. Neither is needed at runtime or to run the native tests.
