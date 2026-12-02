# R231 · Browser-local Figma companion

The editor no longer links `op-figma` or exports `FigmaTempWriter`. Its
existing `pkg/` also contains `op_web_figma_codec.js` and
`op_web_figma_codec_bg.wasm`, with no separate target directory, daemon
conversion request, or document format changes. The new crate builds under
the original workspace release profile. The editor's 6,291,456-byte gzip
gate and zero `env.*` import guard are unchanged. The companion also
requires zero `env.*` imports.

## Preparation and offline boundary

The first editor paint and ordinary Open do not await Figma. The adapter
starts a nonblocking preparation after mount. Preparation imports the glue
and holds matched Wasm bytes in the live tab, without compiling or
instantiating the codec. The staged editor entry pins a versioned import of
its Figma adapter. That adapter checks its own pin, the companion glue's
build ID and the Wasm's length and version footer before advertising
`<html data-op-figma-codec="ready">`. Staging validates the full SHA-256
of the glue and Wasm input and the generated Worker source. The runtime
footer is a package-version check, not a signature or a trust boundary.

After readiness, the normal Worker uses the prepared standalone glue and a
copy of its bytes. It makes no asset request and retains the existing
IndexedDB pending/committed lease, pages, skeleton, image tables, receipt,
cleanup, and termination order. If Worker creation or storage fails, the
same prepared module runs on the main thread. That lane accepts zero page
records as the old direct converter did, restores image tables through the
existing canonical loader, and reports the original conversion warnings.
The editor Wasm never receives raw `.fig` bytes in either path.

Figma paste still claims recognized markup only after preview/text and
Shader paste routing. Malformed Figma markup is swallowed. Valid pastes
are installed individually in order, using the existing canvas paste
transaction. Deferred results are dropped when ownership is lost to a
document replacement, page change, preview or text focus.

The offline promise starts at **ready for an already mounted tab**, even
if that tab has never imported or pasted Figma. A disconnect before
preparation completes or a fully offline reload is not claimed. Covering
the earlier instant would require delaying initial readiness or installing
an offline app package with the editor and companion already present.
There is no first-use-only fetch disguised as offline support. If boot
preparation fails, Figma can retry the same pinned release on explicit
use, with ordinary Open still available.

## Build-owner handoff

Use the same original-profile baseline, required tool versions, existing
single Cargo target and fixed staging location for both measurements.
Deploy or copy the whole staged package, not a file from each run. Do not
override the gzip ceiling.

```sh
CARGO_TARGET_DIR="$FIXED_TARGET" OPENPENCIL_WASM_PKG_DIR="$EXISTING_PKG" \
  bash tools/check-wasm-bundle.sh
node tools/figma-codec-package.mjs verify "$EXISTING_PKG"

bash scripts/cargo-local-verify.sh test --locked -p op-web-figma-codec
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --test figma_temp_worker_contract
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib figma
OPENPENCIL_FIGMA_TEST_FIXTURE_OUT="$EXISTING_EVIDENCE_DIR" \
  bash scripts/cargo-local-verify.sh test --locked -p op-figma --lib \
  browser_codec_fixture_matches_the_direct_preserve_converter
```

The optional fixture test emits new synthetic `fixture.fig`,
`fixture-zipped.fig`, `fixture-clipboard.html`, `fixture-expected.op`
and `fixture-warnings.json` into the existing evidence directory. It
refuses to overwrite files. The expected document is from the direct
Preserve converter, not the new browser transport.

The gate logs editor gzip and the additional companion JS and Wasm gzip
sizes. Record the editor delta and its margin separately from the
prepared total and measured network transfer. Preparation does add
download/memory cost compared with an editor that never prepares an
importer. It does not prove the Figma user downloads fewer bytes in total.
The size attribution model is not a measurement of the optimized candidate.

## Original-profile coordinator build

The R234 candidate ran from the existing `target/` and
`target/web-package-build`, with Binaryen 123 and the unmodified
6,291,456-byte editor limit. The optimized editor Wasm was 6,194,683 gzip
bytes, leaving 96,773 bytes. The earlier R233 candidate was 6,375,438 gzip
bytes. R234 also includes the R232 scene projection, so the difference
between these two candidates is not a controlled Figma-only measurement.

The same gate measured 382,785 gzip bytes for the companion Wasm and
5,143 for the glue. The three measured files total 6,582,611 gzip bytes.
This is additional background preparation, not actual transfer or a
smaller total download. Both Wasm modules have zero `env.*` imports.
The editor SHA-256 is
`254c383f47343ac9083e62d0c2a84a88ba4921a98f195931ddaaefdcb273c1e0`
and the companion SHA-256 is
`271a2f34055d53fba5e2ebc4c6052af5060bdf192aea5e3bd4ce5ba740d97cc7`.
The independent `verify` command accepted that matched staged package.
These measurements alone do not authorize replacing the stable preview.

The same pair passed the 40% [editable workspace](r228-workspace-fidelity/README.md),
two-width [linked-library](r220-linked-web/README.md) and two-width
[prototype](r221-prototype-link/README.md) replays. Native tests passed for
the direct converter fixture, companion, isolated Worker contract and Web
editor Figma adapters (1, 6, 7 and 11 tests respectively).

A disposable Chrome probe held the companion Wasm request open. The
editor mounted at 1100 × 760 before the response. After release, preparation
reported 1,119,427 bytes and zero main-thread or Worker instances before
first use. This checks the boot dependency, not first-paint latency or
conversion success. [Same-pair receipt](r234-figma-candidate.json).

```sh
node docs/testing/figma-companion-boot.mjs "$EXISTING_PKG" "$WEB_SERVER" "$EXISTING_EVIDENCE_DIR"
```

## Disposable browser checks

For repeatable tests of the real picker, drop, offline Worker and
fallback, ordered paste, stale result, ordinary Open, and Save as/cold
open, see the [trusted Chromium replay](r231-figma-codec/README.md).

Use a new loopback instance/profile and only the fixture or a disposable
copy. In Network, note the editor and two versioned companion responses.
To read the adapter's diagnostics without loading another module instance,
use the exact loaded resource URL.

```js
const driver = performance.getEntriesByType('resource')
  .find(r => new URL(r.name).pathname.endsWith('/figma_temp_worker.js')).name
const status = (await import(driver)).opFigmaCodecStatus
status()
```

1. Open a fresh editor. Wait for the ready marker without using Figma and
   require `preparedWasmBytes > 0` and both instance counts zero. Also
   force companion preparation to fail in a separate run and verify File
   → Open of an ordinary `.op` remains functional.
2. In separate fresh profiles, use the actual Figma picker and an actual
   file drop. Check the exact Preserve document (including page order,
   Box at (10, 20) with 100 × 50 dimensions, and warning parity) using
   `fixture-expected.op`. Verify one Worker instance, no main instance,
   the completed archive receipt and deleted session. Repeat with the
   ZIP-wrapped fixture and check real Save and cold reopen.
3. After the ready marker, block all network before the first Figma
   operation. Import the fixture and require successful Worker
   conversion with no new asset fetch. In another profile block just the
   `openpencil-figma-import` Worker constructor. Preparation must still
   finish and the offline fallback should create one main codec instance.
4. Force a real IndexedDB failure by creating
   `openpencil-figma-temp` at version 2 in a fresh profile before the first
   import (the current Worker opens version 1). Verify fallback and file
   parity, then discard the profile. Delay a conversion and open a
   different file. The old result must neither install nor start a
   stale fallback.
5. Paste real fixture HTML twice with the editor canvas owning paste.
   The nodes must be editable with fresh IDs, and one Undo must remove
   just the second paste. Verify malformed Figma HTML inserts nothing,
   text focus claims plain text, and ordinary rich HTML paste still works.
   Repeat the valid paste offline after readiness. In a hosted/static
   profile deny all daemon API routes and verify Figma file and paste
   still work locally. No Figma payload should appear in an HTTP request.
6. Record first paint and pan/drag timings against the same original-profile
   baseline. Run the existing R220 and R221 Chrome replays on the same
   candidate. Those checks are independent of the codec and size gate.

## Exact-pair browser verification and local preview

R239 passed all eight replay lanes after correcting the harness to click
the actual File menu labels. The replays exercised the picker, Save As
and cold open, offline drop, both fallbacks, ordered paste with one Undo,
stale-result discard, and ordinary Open with preparation blocked. These
lanes used only synthetic sources and the exact Wasm and daemon in the
build receipt. No daemon conversion or document upload was observed.

The whole matched package then replaced the local 4336 preview under its
existing path. Fresh Chrome mounted the editor and prepared the exact
companion. The Tube file hash and mounted page/node identities were
unchanged. The former package was exchanged into the existing staging
path, not copied into another numbered build directory.
[Browser and local preview receipt](r231-figma-codec/candidate-replay.json).
