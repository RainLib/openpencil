# R160 linked Pen loader fixture

These are original, asset-free test files. They use the same separation as the official example. The consumer stores aliases, qualified refs, namespaced theme selections and overrides. Each library owns its unqualified component IDs, theme axes and tokens. No Pencil archive or source artwork is included. [Pencil design system example](https://docs.pen.dev/design-systems/build-a-design-system) · [Native Pen file format](https://docs.pen.dev/for-developers/the-pen-format)

The two libraries both define `card`, `caption`, `Theme`, `surface` and `ink`. The consumer has its own `card`, `Theme`, `surface` and `ink`. The integration tests exercise the standard scene adapter with the linked projection and verify distinct fills, qualified theme inheritance, and a retained text and paint override. Editing only the in-memory bytes for `v.lib.pen` changes the inherited fill and font size after reopening the byte-identical consumer. No source page, component definition, or variable is added to the consumer.

R163 also moves and renames the authored `v-night` instance and edits the consumer's own `local-note` text. The `future*` fields are opaque preservation sentinels. The saved fixture differs only in the requested value spans and the inserted name. Both aliases and the descendant overrides persist, and reopening with a changed `v` source updates just that library's inheritance.

## Reuse and verification

Run in the integration worktree with its existing `CARGO_TARGET_DIR`.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --no-default-features --test linked_pen
```

The loader entry point is `op_pen_loader::payload::linked_pen::LinkedPenDocument::parse(consumer_bytes)`. Inspect `imports().declarations()` for exact `(alias, relative_uri)` pairs. Pass only already acquired source bytes as a `BTreeMap<&str, &[u8]>` keyed by **alias** to `project_for_canvas`, along with any transient theme choices. Read `diagnostics` for bad source bindings or unresolved refs and pass `paint_document()` to the existing layout/scene adapter. The paint document has already applied linked theme choices. Do not pass qualified library axes into the normal local variable resolver. Refresh links by supplying updated source bytes and rebuilding the paint projection for that document session.

Choose the geometry mode explicitly in the native host. The regular scene adapter resolves flow and intrinsic sizes and rounds through Taffy. In this fixture it places the moved instance at `(55, 18)` even though the saved consumer has `(54.5, 18.25)`. When a projection already has the required numeric geometry, `pen_document_to_layout_scene_with_geometry_mode(projection.paint_document(), &local_theme, page_index, true)` preserves subpixel placement. That mode bypasses layout for the whole scene, so keep the regular mode if linked or local layers still need flow or intrinsic sizes. Neither scene supplies positions for Save.

URI handling is lexical only. Plain downward relative paths and an optional leading `./` are accepted and retained verbatim. Absolute paths, schemes, traversal, backslashes, query/fragment syntax and percent escapes are outside this slice. The core does not join, canonicalize, authorize, read, or fetch anything. The host owns a consumer-relative base, user grants and symlink checks when it chooses how to supply bytes. The working set is capped at 4 MiB per input, 32 declarations, 16 MiB of bound sources and a 32 MiB projection work budget. A linked instance is charged the full size of its source plus generated ID and resolved string bytes. JSON depth is limited by the regular serde parser.

This slice projects one library edge with static reusable source subtrees, direct instance props and partial overrides on qualified descendant IDs. Nested source refs, transitive imports, variants, slot/children replacements, links in local refs' descendant override payloads, source-relative assets and scripts are outside this slice. Unavailable refs in the projected child tree are omitted from paint and reported by instance and target. They are unchanged in the authored bytes. Stale or wrong-alias override keys are reported rather than applied to a same-ID child from another source.

## Authored editing and desktop routing

The canonical importer (`load_canonical_with_compatibility`) diagnoses known external refs as `ExternalComponentNotLoaded` and keeps their typed targets and override keys, but the ordinary renderer has no source lookup. The underlying `PenDocument` does not store `imports`, and its `RefNode` cannot retain native direct props such as `width`. This is why the desktop session keeps a separate native byte stream for Save.

Start from the current native consumer bytes with `LinkedPenDocument::parse`. `authored_reference_target(id)` looks up a real instance and validates its declared alias without opening the source. Translate the supported actions to `LinkedPenEdit::UpdateReference` (parent-local `x`/`y` and/or name, guarded by the exact target) and `LinkedPenEdit::SetLocalText` (plain text). `apply_authored_edits` validates an entire batch of at most one edit per layer and returns bytes for the next authored revision. It borrows the original for an empty or unchanged batch. It does not traverse a ref's inline children or override payloads for editable targets. Save the resulting authored bytes and reparse them to rebuild the separate paint projection with session-scoped sources.

R167 wires this into desktop document tabs. Open captures the native bytes, binds only declared downward `.lib.pen` paths within the consumer directory, and reports missing, invalid and unresolved sources. The live canvas receives detached projection roots and keeps its normal geometry policy. Save checks the entire editor document against the open-time baseline after accounting for permitted edits, then compares the actual file bytes against the last Save before the atomic replacement. Tab activation keeps its own source snapshot. Closing and opening again, or a tracked-file reload, reads changed sources.

There is no general `PenDocument`-to-native reconciliation. The desktop saves original consumer instance position within its existing parent, instance name, plain local text, and the narrow root insertion below. Unsupported edits remain dirty and the canvas shows the last saved linked revision while the draft is unsupported. Save As and canonical writes to libraries are blocked. The desktop Pen probe uses the 4 MiB consumer input cap and leaves ordinary `.op` loading unchanged. Relinking, watching, descendant edits, Preview, export, collaboration, and web/CLI editing of linked consumers are not wired by this slice. Local kit merge remains a separate, copying operation.

Run the desktop router tests with the integration worktree's existing target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop document_tabs::linked_pen_tests
```

## Library catalogue and insertion

R171 exposes `op_host_services::doc_io::linked_pen::LinkedPenSession::library_catalogue`. It returns the opening session's exact alias and relative file spelling plus source availability and reusable component metadata. For this fixture `alt:card` is 124×42 and `v:card` is 112×42. Neither row contains a template. A known alias with an unavailable source remains visible without components. Size keywords and missing extents contribute zero to the placement calculation, not new geometry to the file. Reopen to refresh catalogue and paint together. [Pencil design libraries](https://docs.pen.dev/design-systems/design-libraries)

The editor inserts a plain `RefNode` with a new standalone `n…` ID, the catalogue target and original name, and explicit finite `x` and `y`. `LinkedPenDocument::apply_authored_changes` adds only native `ref` tokens and commas to the opening bytes. It maps first-on-top editor order to last-on-top native order in existing root, explicit page, and lifted page-node child lists. Synthetic loose-layer pages and absent authored arrays fail explicitly. The same path also accepts the fixture's unique document-backed reusable `card`, but not ordinary layers or kit copies. Undo and redo can remove and restore refs minted in the current session across Save. Original rows remain protected, including insertions already present when a file is reopened. Structural edits to original rows and overrides of new refs are not supported. This does not create imports or load undeclared libraries.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --no-default-features --test linked_pen
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib doc_io::linked_pen::tests
```
