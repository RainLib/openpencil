# R200 Web Wasm headroom

The gate measured baseline `915f02adb` at 6,286,044 optimized gzip bytes under
the unchanged 6,291,456-byte limit. The margin was 5,412 bytes.

## What changes in the production bundle

- The `op-host-web` CanvasKit build enables `op-i18n/runtime-locale-catalog`
  and targets `wasm32`. That build now uses a sorted immutable English index
  instead of compiling the four string `match` shards as executable lookup
  code. The build script uses the same Rust literals as the desktop lookup,
  with no extra dependency or checked-in generated catalog. All 2,352 keys,
  values (including newlines and placeholders), and exact-match semantics are
  retained. The final integration includes 2,373 keys across all 15 catalogs.
  Lookup borrows from the static text without allocating or waiting.
- In the R197 bindgen artifact, a 79,406-byte function body (27,022 bytes in
  isolation with gzip level 6) referenced the bulk of the English table's
  value literals across all four shards. The four source files total 181,479
  bytes (45,953 bytes gzipped together). Recreating the new format from the
  canonical literals yields an 11,768-byte index and 134,033-byte text pool,
  totaling 145,801 bytes and 49,612 bytes gzipped together. These are component
  measurements, not arithmetic for the final bundle delta. The old code and
  the table share bytes with editor call sites and gzip operates across Wasm.
- Web font family lookup only needs the sfnt directory, `head`, `hhea`,
  `maxp` and `name`. It still validates the three required tables with
  `ttf-parser`, then uses the same name decoding/precedence. The full
  `ttf_parser::Face::parse` call and its optional glyph/layout parser paths are
  no longer needed in production Web. CanvasKit still receives the same font
  bytes. The full parser remains the parity oracle in tests, not product code.

The large previews, scene templates, Style Guides, icon catalogs, fonts, and
non-English Web locale catalogs were already runtime assets. The remaining
embedded shadcn kit is 28,326 bytes raw and 3,803 bytes gzipped, below even
the original margin by itself. This change leaves the essential English
fallback synchronous. There is no new request, renderer behavior, staged
asset, JavaScript snippet, cache key, or deployment requirement. Existing
zh-CN startup handling and deferred locale/asset requests are unchanged.

## Verification

Offline checks passed for the 15-catalog exporter, its 8 tests, fresh staging,
and exact equality of every English literal with the baseline. The build and
browser replay below are integration checks, not results from the worker.

On the integration checkout, reuse the existing fixed `CARGO_TARGET_DIR`
and bundle output selected by the coordinator, with the same toolchain as
R197. Do not override the gzip limit.

```sh
python3 tools/export-i18n-catalogs.py --check
python3 -m unittest discover -s tools -p test_export_i18n_catalogs.py
bash scripts/cargo-local-verify.sh test --locked -p op-i18n --features runtime-zh-cn-catalog
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib font_meta::tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib bundled_fonts_web::tests
bash tools/check-wasm-bundle.sh
```

The English unit test checks every compiled value against the original
native lookup, plus misses. The font parity test includes real static and
variable faces, unsorted table directories and malformed duplicate records.
The last command measures the real converged production Wasm and checks the
existing JS import/asset packaging. Record the new gzip and margin from that
output, not the stand-alone measurements above.

| Converged production candidate | Wasm gzip bytes | Margin to the same gate | `env.*` imports |
| --- | ---: | ---: | ---: |
| R197 baseline | 6,286,044 | 5,412 | 0 |
| R199 source authoring and R200 together | 6,274,343 | 17,113 | 0 |
| R201 controls and shared host integration | 6,285,894 | 5,562 | 0 |

The measured release with all the new authoring controls is 150 bytes
smaller than R197. The R199/R200 row is an integrated figure, not a claim
that either optimization saved that amount alone. Native and packed English
lookup, optional font tables, the full catalog checker, and the 8 exporter
tests passed. In three actual Chrome boots on the final package, English
showed Components and Libraries without a catalog request. Explicit
and default Chinese loaded one catalog each before first exposing 组件 and
组件库. All three actually opened Components and delivered no outbound traffic.
The R145 Inter regular and bold editor flow also passed at both widths
with real Save 200, cold reopen and the same 2.79% Skia ink-coverage delta.
[Locale trace](r200-locale-release.json) · [Font trace](r200-font-release.json) ·
[Font replay reference](r145-web-font-weight/README.md).

### Browser replay on the staged bundle

Use a fresh browser context and the integration-only site. In the Network
panel or replay trace, assert the following.

1. Cold open with saved `en-US`. The normal chrome paints and File/Inspector
   labels and a count placeholder work without an `en-US` asset request.
   Open a design using Outfit and Instrument Serif. After the existing font
   mount requests, the expected families remain in the picker and their text
   renders without a missing-font prompt. Import a separate local OFL font
   and confirm the picker records the font's family name.
2. Cold open signed out without a saved locale. The existing zh-CN request
   completes before the Chinese first paint. Choose Japanese in Settings.
   `/pkg/assets/i18n/ja.json` starts on that action and its completion
   switches the labels. Switching back to English remains immediate and
   request-free. Style Guides and previews still request their assets only
   on opening the relevant surface.
3. In a fresh context, block `/pkg/assets/i18n/zh-CN.json` and verify that the
   existing bounded startup failure falls back to complete English chrome.
   In an English mount, return one 503 for `ja.json`, confirm the previous
   locale still responds, then select Japanese again with the route restored
   and verify successful translation. Choosing a malformed local font
   continues to reject it without adding a family.
