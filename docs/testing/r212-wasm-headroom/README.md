# R212 Web Wasm headroom

The candidate replaces only Jian Preview's Wasm action-slug lookup. It
generates a packed index from the same locked `deunicode` data used directly
by native. Identical transliterations share bytes. The row and string
offsets use separate low and high byte planes so gzip can compress each
pattern while lookup remains constant time. The 11,172 Hangul syllables are
represented by their three existing Jamo rows. The generator checks every
one against upstream before omitting the precomposed rows.

The table remains synchronous and embedded. There is no new runtime
dependency, decompressor, asset route, network request, or change to
the release gate. Action source priority, separator handling,
fallbacks, and hashing are unchanged for the same document and build
salt. The default Jian salt is revision-derived as before. Use the same
`JIAN_BUILD_SALT` in both builds when comparing full action names across
revisions. None of the Pen Shader gallery, clipboard, shared gestures,
document codecs, locale boot, Code export, or library UI is edited.

## What was measured

Baseline OpenPencil `561a7ed2e` uses Jian `4ab4047c4`. The R209
gate was **6,290,576 gzip bytes**, with **880 bytes** of room and zero
`env.*` imports. The baseline optimized Wasm read from the existing
preview has SHA-256
`3e175069456da908544c42c3ebca3103ff7661c97575045d1a7a0ffa51cdfda7`.
The preview was not changed.

| Evidence | Raw bytes | gzip bytes |
| --- | ---: | ---: |
| Old data in the `deunicode` Wasm object | 476,399 | 165,982 in isolation |
| Same old data in 54 optimized Wasm data fragments | 468,350 | Not a separate gzip stream |
| Packed data from the independent model | 314,011 | 106,493 in isolation |
| Whole optimized baseline with only attributed bytes swapped | Not executable | 6,232,334, down **58,218** |

The optimized file had 8,049 implicit zero bytes in the old data region.
The attribution reconstructs its linear-memory bytes and compares them
exactly to the locked 419,994-byte pointer array and 56,405-byte text
pool from the dependency object. The proxy preserves all other file bytes,
including the existing data-fragment headers. Python gzip omits the filename,
so its unchanged input is 6,290,552 bytes. The **56.85 KiB** proxy is a
size estimate, not a link or optimizer run. New code, data layout, LTO,
and compression across surrounding bytes can change the real delta.

The initial host archive had SHA-256
`db144e536904f89bd59af4ca41724eff5f223d5c570474af9a207e39d2286ed2`.
The VS Code document-parser body was 19,798 bytes (6,232 gzip on its
own) and the settings theme's typed map visitor 23,901 (7,092 gzip).
Following local relocations from the former attributed 105 functions
including its root, 229,683 code bytes in total (70,093 gzip). Those
are **not** counts of deletable bytes. The bridge consumes a parsed
DOM under an image-table scope, ordinary Open runs compatibility
and diagnostics, and Preserve mode can stream large input. Making these
readers share a different input or feature profile is not equivalent on
that evidence. The packed lookup has a directly witnessed data target
and needs no authored-data or error-path changes.

Read-only attribution and all-scalar data parity passed:

```sh
python3 docs/testing/r212-wasm-headroom/measure.py \
  "$R209_HOST_ARCHIVE" "$R209_DEUNICODE_ARCHIVE" \
  "$R209_OPTIMIZED_WASM" "$DEUNICODE_1_6_2_SRC"
```

The dependency archive used was
`release/deps/libdeunicode-3c97642409828baa.rlib` with SHA-256
`7ce8bdf8a31e7a4010b2ad6db1b5f742eacbe1cfe2aaad4ea845b9316b1d5f97`.
The script uses macOS `xcrun llvm-nm`. It can also check the actual Rust
build outputs byte-for-byte by adding
`--generated-dir "$JIAN_WASM_BUILD_OUT_DIR"` after the integration build.
It has no Cargo or network action.

## Integration handoff

The production code and parity tests are in Jian commit
`0e45dcba0f1edcfed3d81c1103e2daf74c31ef66`. Import that commit into the
existing submodule before advancing the OpenPencil gitlink. The local
bundle needs only the baseline Jian commit and does not require a push.

```sh
git -C vendor/jian fetch "$R212_JIAN_BUNDLE" \
  refs/heads/r212-compact-action-slugs:refs/heads/r212-compact-action-slugs
# Cherry-pick the OpenPencil R212 commit here, then select its gitlink.
git submodule update --init --no-fetch vendor/jian
```

Only the coordinator should run the following. Reuse its existing
`CARGO_TARGET_DIR` and private package staging path. Run builds serially
and keep the current limit and optimizer.

```sh
bash scripts/cargo-local-verify.sh test --locked \
  --manifest-path vendor/jian/Cargo.toml -p jian-core --lib action_surface
bash scripts/cargo-local-verify.sh test --locked -p op-preview-core --lib tests_bindings
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader \
  --no-default-features --lib payload::load_tests
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader \
  --no-default-features --test linked_pen
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib document_json::tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib codegen_bundle::tests
bash tools/check-wasm-bundle.sh
OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server" \
  node docs/testing/r209-web-wasm-headroom/replay.mjs "$OPENPENCIL_WASM_PKG_DIR"
```

For the real release, record the unchanged gate's gzip bytes, margin,
and import count before the gallery changes if possible. The Rust tests
compare all 1,112,064 Unicode scalars, including mapped empty strings and
missing scalars, against the upstream API. They also compare mixed-script
action slugs at spaces, combining marks, DEL, and C0 boundaries. If a
future upstream update breaks the Hangul identity or exceeds the packed
index bounds, generation fails instead of silently changing a name.

## Browser parity on the staged package

Use a disposable loopback editor, fresh Chrome profile, and copies of
the fixtures. Compare with the R209 baseline.

1. Cold-open [preview-slugs.op](preview-slugs.op) and enter Preview on its
   board. The binding shows `Count: 2`. Click the upper then lower
   switch and check for `Count: 3` then `Count: 13`. Exit and re-enter
   and check the original state. Do the Preview interaction with the
   network blocked after mount. There should be no new request for
   transliteration or change to the authored file.
2. Replay English and Chinese cold boot as in [R200](../r200-web-wasm-headroom.md#browser-replay-on-the-staged-bundle).
   English remains immediate without an English catalog request.
   Chinese still waits for its existing catalog and falls back to
   English if that request fails. A transient Japanese catalog
   failure still leaves the current locale usable and can be retried.
3. Exercise [R209's offline bridge backup, selected Code export,
   Components and linked-instance reopen](../r209-web-wasm-headroom/README.md#integration-replay).
   Back up the >2 MiB source offline, retaining the editor metadata.
   Compare selected raw and sanitized Code ZIP entries and the resolved
   component in the local HTML output. At both widths open Components
   and Libraries, insert a linked instance, save, and cold-reopen it.
   The linked source and instance survive, and a missing library reports
   its original diagnostic instead of discarding the authoring link.
   A malformed or unsupported-major document must still be rejected
   without replacing the current document.

No Cargo commands, release gate, or candidate browser replay ran in the
child. The checked worker evidence above is the read-only attribution, the
independent scalar parity model, JSON fixture syntax, and Rust formatting.
The cross-crate duplication check still rejects `over_topmost_panel` in
native and Web `widget_host/overlay_rects.rs`. Both files are byte-identical
to `561a7ed2e`. R212 leaves that unrelated baseline failure untouched.

## Integrated size and behavior

OpenPencil `da45167d2` with the locally imported Jian gitlink passed the
unmodified release gate at **6,232,457 gzip bytes**, saving **58,119 bytes**
and leaving **58,999 bytes** below the 6 MiB ceiling. The gate found zero
`env.*` imports. The optimized stage SHA-256 was
`607db1ad9bc5f82d64e73ca5af7dcaa8d1b6d5ba53eb2b22ee4409cf38d70853`.
The six targeted native suites above passed 132 tests. A browser backed
up 2,120,340 bytes through the actual offline VS Code bridge flow, with
editor metadata preserved, and passed both component/library insertion
and saved linked-instance reopen at 1298 × 900 and 820 × 760. Default,
English and Chinese cold startup passed on the same staged Wasm.

The additional offline [Preview replay](replay-preview-slugs.mjs) was run
against both the existing R209 package and the integrated R218 gallery
package that includes R212. Both painted `2 → 3 → 13 → 2` from trusted
switch clicks and Preview exit/re-entry. The fixture stayed byte-identical,
with no network response after disconnection. This tests the mixed-script
bindings, not pixel equivalence of the editor stage camera.

```sh
node docs/testing/r212-wasm-headroom/replay-preview-slugs.mjs "$R209_PKG" "$OUT/baseline"
node docs/testing/r212-wasm-headroom/replay-preview-slugs.mjs "$OPENPENCIL_WASM_PKG_DIR" "$OUT/candidate"
```

[Integration receipt](integration.json) · [Final gallery gate and browser results](../r218-catalog-release/README.md).
