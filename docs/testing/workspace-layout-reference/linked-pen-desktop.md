# Desktop opens external Pen components without flattening the consumer

Native Open recognizes the declared local imports in a consumer `.pen`.
Each tab binds its own library files. It builds a resolved scene for paint
and hit-testing while keeping the original references, source aliases and
bytes separately for authoring and Save. The canvas projection is never
serialized back as the consumer. Reopening the file explicitly sees the
latest inherited library values. An already-mounted tab keeps its sources
stable.

The local fixture has two libraries with a master named `card`. The native
scene displays their different colors and text sizes in the same document.
The instance name and position can be edited, and ordinary local text can
be edited. Save writes those authored fields back to the original `.pen`.
The test compares the resulting bytes, including fractional positions,
unknown fields, the consumer's label override and both source libraries.
Opening a second copy in a separate tab keeps its own source, and Undo can
restore the exact bytes, including an omitted name field.

The first integration rejected valid saves because a mutable tree lookup
silently added `children: []` to unrelated nodes. The lookup now descends
only into a child list that exists. The full-document write gate still
rejects changes outside the supported fields rather than losing them.

Desktop router tests cover Open, Save, Reopen, source refresh, tab and Home
switching, and source or consumer paths that cannot safely be written.
The seven linked cases and five existing document tab cases passed. The
actual executable also opened the consumer by command-line argument into
one macOS document tab, without changing any of the three `.pen` files.
[Native startup receipt](linked-pen-native-receipt.json).

This verifies the native host and its actual layout scene, not a full-size
macOS screenshot comparison. The library source is local and
consumer-relative. The current support does not include Save As, relinking
or file watching, library browsing across files, Web authoring of those
consumers, or faithful Preview/export/share of the linked scene.

To try it with a spare copy, copy the entire
`crates/op-pen-loader/fixtures/linked-pen/` directory and open its
`consumer.pen` through File → Open in the desktop app. Keep both `.lib.pen`
files in their original relative locations. Use the Components tab in the
editable Web gallery for same-document sources and linked instances.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop document_tabs::linked_pen_tests -- --test-threads=1
```
