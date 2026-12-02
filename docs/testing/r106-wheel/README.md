# R106 professional Web canvas wheel

The standalone professional editor pans on a pixel wheel by default. **Use scroll wheel to zoom** is off on a fresh profile and uses the existing Web settings partition. Ctrl and Meta still zoom with the setting off. Pan and zoom use the delivered DOM deltas, not the raw CDP packet or a DPR-adjusted product value.

The [combined Web report](../r103-r106-release/README.md) records the mounted candidate verification against the R102 model and the previous bundle.

R102 measured 254 matched DPR pairs in the offline anonymous Pen editor. Its best-fit pan model was `-(dx,dy) * min(1.5, 120 / hypot(dx,dy))`. Its per-packet zoom model was `current * (1 - .012 * clamp(dy, -cap, cap))` at the pointer, with cap 30 or 15 when Meta was present, even with Ctrl. Zoom ignores X. Shift does not remap delivered XY, and neither Shift nor Alt enters zoom on its own. These are trusted Chromium observations, not claims about physical device gestures, native applications or signed-in Pen settings.

The model runs at the canvas after the existing owner checks. Layers, Inspector, text, chat and modal panels see their old unaccelerated routes. Line/page inputs, Play, Home, Studio, touch layouts, VS Code and the native wheel path do not use the new model. R100's `ZoomRange`, exact menu/button stops and working-band preset anchor are unchanged. The switch is a Web System row, localized in all 15 catalogs, with a default for stored settings that predate it. It is not a document field.

## Run the mounted browser checks

From the checkout with the built candidate, use Node and disposable Chrome. `OPENPENCIL_REPLAY_DAEMON` points to the prebuilt executable. The replay serves the supplied package as-is on private ephemeral ports and writes only disposable fixtures and the requested evidence directory. It records the actual browser response hashes for the JS and Wasm and checks that the package stays stable across both DPR runs.

```sh
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r106.XXXXXX")
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server"
pkg="$PWD/target/web-package"
node docs/testing/r106-wheel/replay.mjs "$pkg" "$proof/wheel" verify
node docs/testing/r100-zoom/replay.mjs "$pkg" "$proof/r100" verify
node docs/testing/r101-adaptive-pixel-grid/replay.mjs "$pkg" "$proof/r101" verify

r69=docs/testing/r69-slides-framing
r81=docs/testing/r81-canvas-wheel-pose
mkdir "$proof/r81"
tar -xzf "$r81/evidence/baseline-traces.tar.gz" -C "$proof/r81"
for size in wide narrow; do
  node "$r69/product-replay.mjs" "$pkg" "$proof/r81/after-$size" "$size" original after --r81
done
node "$r81/analyze.mjs" "$proof/r81" --strict > "$proof/r81/comparison.json"
```

The wheel runner checks 100% and 400% at DPR 1 and 2. It requires trusted, matched, pixel-mode DOM XY, modifiers and pointer coordinates while comparing two optical witnesses and the real zoom label with the R102 model. It checks positive/negative, fractional, capped, diagonal, pure X, Shift/Ctrl/Meta/Alt, the second pointer anchor and a four-packet zoom. A trusted Settings keyboard action toggles the actual switch. Two complete browser reloads must each mount the app afresh and restore the corresponding bare-wheel action. Layers must still scroll but not move the camera in either setting. It checks both the managed file bytes and the daemon document. The combined machine-readable result is `wheel/receipt.json`.

Use `baseline` instead of `verify` when running the wheel verifier specifically against the previous exponential package. It still checks and records trusted input, pixels, Layers ownership and the unchanged scratch document, but has no new switch or reload claims. Use `verify legacy` for R101 **only** on that previous package. Current R101 uses the measured inverse to set the same fractional scales, with unchanged color assertions.

## Existing wheel assumptions

- R81 uses bare diagonal and horizontal pan. The default R106 pan is the same. The strict gate compares framing, starting slide and return, not only pan.
- R100 already uses Ctrl and proves the side of an adjacent stop, not the exact wheel gain. R72/R73/R77 use Ctrl to seed a changed pose, R82 uses it to check that Scale still allows zoom, and R11 uses it for a minimum zoom change. Changing the gain can move their initial poses. Archived traces remain release-specific.
- R43/R48's older pose generators used a small nonzero X to get vertical pan under the old router. Their historical samples are left intact. R101's exact-pose exponential input is explicitly selectable for old receipts. `tools/check-live-browser.mjs` used a bare vertical packet solely to request scale, so it now sends Ctrl, with its original scale and retained-frame assertions unchanged.
- Inspector, menu and rail scroll replays intentionally use bare wheel over their own controls. Those actions are unchanged.

## Source checks

```sh
python3 tools/export-i18n-catalogs.py --check
tools/check-file-line-cap.sh
python3 tools/check-duplication.py
git diff --check
```

The coordinator can run these focused Rust tests in the fixed target. The browser/daemon replays themselves do not need a build once the candidate is supplied.

```sh
export CARGO_BUILD_JOBS=2
bash scripts/cargo-local-verify.sh test --locked --offline --release \
  -p op-host-web --no-default-features --features canvaskit --lib pan_tests
bash scripts/cargo-local-verify.sh test --locked --offline --release \
  -p op-host-web --no-default-features --features canvaskit --lib scroll_wheel_zoom
bash scripts/cargo-local-verify.sh test --locked --offline --release \
  -p op-host-web --no-default-features --features canvaskit --lib system_switch_keys
bash scripts/cargo-local-verify.sh test --locked --offline --release \
  -p op-editor-ui --lib agent_settings_panel_tests::system_tab
bash scripts/cargo-local-verify.sh test --locked --offline --release \
  -p op-i18n --lib every_locale_has_exactly_the_english_key_set
```
