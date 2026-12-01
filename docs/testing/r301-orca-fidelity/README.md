# Website media and pan witness

The macOS Browser import saves its editable snapshot, not a flattened page.
This witness covers clipped CSS sprites, already-displayed CORS images,
isolated gradient strokes, and in-flow scroll reveal cards in a background
WKWebView. Closed controls remain hidden. An enforced `connect-src` policy
and a cross-origin response without CORS both keep their original fallback.

Build the same Swift witness used for Browser media and fonts:

```sh
export witness="$PWD/target/pen-alignment-workspace/r301-orca-fidelity"
mkdir -p "$witness/fixture-allow" "$witness/fixture-block" "$witness/live-desktop"
swiftc docs/testing/r289-rainlib-browser/verify_live.swift -o "$witness/webkit-capture"
python3 -u docs/testing/r301-orca-fidelity/media_fixture.py
```

In a second shell, set `witness` again and `port` to the server's printed port:

```sh
"$witness/webkit-capture" "http://127.0.0.1:$port/fixture" "$witness/fixture-allow" --single
"$witness/webkit-capture" "http://127.0.0.1:$port/fixture?block" "$witness/fixture-block" --single
uv run --script docs/testing/r301-orca-fidelity/check_media.py fixture "$witness/fixture-allow/host.wire"
uv run --script docs/testing/r301-orca-fidelity/check_media.py csp "$witness/fixture-block/host.wire"
OP_BROWSER_WITNESS_WIDTH=1280 OP_BROWSER_WITNESS_HEIGHT=900 \
  "$witness/webkit-capture" https://orca.dev/ "$witness/live-desktop" --single
uv run --script docs/testing/r301-orca-fidelity/check_media.py desktop "$witness/live-desktop/host.wire"
```

The live assertions are scoped to the witnessed revision of the public page.
Run the same command with the witness's default 480×848 viewport and the
`mobile` checker for the narrow layout. A bounded sweep can still report a
partial import on a tall page even though the named sections passed.

To save and reopen a real document and replay panning through the native host:

```sh
OP_BROWSER_CAPTURE_REPLAY_WIRE="$witness/live-desktop/host.wire" \
OP_BROWSER_CAPTURE_REPLAY_OP="$witness/live-desktop/orca-imported.op" \
  bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop replay_live_browser_witness_into_saved_design
OP_BROWSER_PAN_DOCUMENT="$witness/live-desktop/orca-imported.op" \
  bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --test browser_import_pan_replay -- --ignored --nocapture
```

The pan replay times 120 input-and-paint ticks at 2× scale on one and three
copies of the same real board. It measures the native host on a CPU Skia
surface, not operating-system presentation or comparative Pen.dev FPS.
