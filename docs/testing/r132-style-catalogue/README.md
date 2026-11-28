# R132 · Lazy browser style guides

The browser editor's existing `canvaskit` build reads the 63 shipped style guides from `/pkg/assets/style-guides-v1.json` on first use. The staged archive is generated from the same Markdown the native editor, daemon and non-shell builds embed. The viewer SDK still uses the shared CanvasKit renderer and does not opt into the editor shell's runtime corpus.

- The archive is sorted in the same filename order as `include_dir`. It carries the exact UTF-8 source of each guide, including frontmatter and line endings. The decoder validates the entire archive before publishing it. The same Rust parser and card extractors still handle names, tags, platforms, summaries and palettes.
- Home, an open document and the default Goodies tab need no archive. Entering Styles or using a built-in pin starts one same-origin XHR. Repaints can neither duplicate that request nor retry a failure. The existing 20-second asset timeout applies. An explicit Styles action can retry. The runtime registry and caches do not publish an empty catalogue or memoize pre-load bare-name misses.
- Imports, their `user:` pins and their composer receipts work without the archive. Template metadata still points at the same style IDs. The daemon still owns prompt composition and uses its embedded guides.

## Checks done in the child worktree

Full staging into a disposable directory passed. An independent JSON reader compared all 63 entries with the source bytes and verified the exact sorted filenames. The archive is **742,347 bytes**, SHA-256 `f01183ea8cfff1b87d140c232f97ce1b1c78acf440ef398b07cc68d226b2f38b`. It compresses by itself to about 173 KB. That number is not the measured reduction in the formal wasm gate.

```sh
stage="$(mktemp -d)"
bash tools/stage-web-assets.sh "$stage"
python3 tools/export-style-guides.py --check "$stage/style-guides-v1.json"
python3 tools/export-style-guides.py "$stage/repeated.json"
cmp "$stage/style-guides-v1.json" "$stage/repeated.json"
```

The real replay uses disposable Chrome profiles and an isolated daemon on an ephemeral loopback port. Only the copied R122 specimen and a generated `DESIGN.md` are opened. The browser request guard permits loopback static GETs only. Screenshot and network receipts are written to the requested output directory.

The [embedded control](control.json) passed on the previous verified R122 package at 1100×760 DPR2. It exercises the normal gallery, search, import, built-in pin, automatic import pin and their composer palettes. Card details here mean the gallery's visible name, swatches and summary. The old dock did not expose a separate expanded palette after hover in this run. The same probe is recorded for the candidate without treating an absent tooltip as proof of expanded-details parity. The source and Rust tests cover the shared card extraction path.

## Coordinator integration

Use the existing fixed Cargo target, and stage the package outside any live preview. The package, profiles, optimization passes, gzip limit and env-import gate use the existing recipe. None of the compiled checks below were run in the child.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-ai-skills --features runtime-style-guides style_guide
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core web_assets
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --features runtime-style-guides style_
bash scripts/cargo-local-verify.sh check --locked -p op-web-sdk --target wasm32-unknown-unknown --features canvaskit

export OPENPENCIL_WASM_PKG_DIR="$(mktemp -d)"
bash tools/check-wasm-bundle.sh
python3 tools/export-style-guides.py --check "$OPENPENCIL_WASM_PKG_DIR/assets/style-guides-v1.json"
node docs/testing/r132-style-catalogue/replay.mjs "$OUT" "$OPENPENCIL_WASM_PKG_DIR" "$WEB_SERVER"
```

Keep the minimum acceptance on the default gate at **6,291,456 gzip bytes and zero `env.*` imports**. Record the measured candidate size. The browser first-use lane holds the request, verifies the editor and tabs still respond without another GET, releases the real archive, and checks the visible cards, search and pinned composer receipt. The failure lane imports a local guide with the request still held, returns HTTP 503, and checks that the local pin still paints with no automatic retries. A later Styles entry must recover with one GET and show both local and shipped guides. Successful response bytes are hashed through Chromium and compared against the staged archive.

The integrated release passed at **6,136,841** gzip bytes with zero `env.*`
imports. The first-use, failure and retry replays and the generated Web SDK
browser smoke passed. [Integrated results and machine receipts](../r128-r132-integration/README.md)
