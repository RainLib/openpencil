# R280 Browser font portability

On the macOS Desktop editor, **Browser → Editable Import** stages available faces in the active design. Text and styled runs can use those faces immediately, even before the design has a file. **Save** or **Save As** to `.op`, then copy or rename the `.op` itself. The font bundle is inside that file. Opening the copy in a clean profile uses its embedded faces without revisiting the website, reading another document, or installing a profile or system font. The normal font picker’s manual imports are unchanged. Existing R279 profile-only imports are not migrated automatically.

Pen documents custom fonts as document-local assets. OpenPencil’s native `.op` representation is separate and does not promise interoperability with Pen. [Pen’s text and fonts documentation](https://docs.pen.dev/core-concepts/drawing-and-editing#text-and-fonts)

## Placement and limits

- The canonical `.op` has an optional top-level `browserFontAssets` object with `version: 1` and an `assets` map from a lowercase SHA-256 digest to the original, standard-base64 font bytes. The existing atomic `.op` writer publishes the design and bundle together. No sidecar, cache path, URL, or file lookup is used for fonts.
- A captured plain text node or styled segment starts its `fontFamily` stack with `op-browser-font-v1-<digest>`. The embedded family and the original CSS stack follow it. Typography displays the human-readable family. If the table, version, or an individual face is unavailable or invalid, the editor still opens and uses the fallback stack. The open warning makes the downgrade explicit even if a generic or same-named fallback is installed. It keeps the reference, so a missing table remains detectable on subsequent opens.
- At most 16 faces per design, 4 MiB of original bytes per face, and 12 MiB across the design before base64. The base64 JSON table is bounded to 16 MiB plus 8 KiB for keys, padding, and framing. TTF and OTF must be single-face SFNTs. WOFF and WOFF2 also pass expanded container checks (16 MiB per face) and must be accepted natively by Skia on that macOS version. Capture requires the real face's weight and slant to match the run and rejects non-normal widths. Reopen checks digests, limits, container format, and native parse again. Unused entries do not load, and ordinary Save writes each digest once, only if an authored text node or styled segment references it.
- The pending set is bounded across captures and stays with its tab through undo, redo, and Save As. Deleting or undoing text can omit its bytes from a save without dropping them from the live tab. Distinct assets never overwrite a same-named profile face. Assets are available to the capture’s text, not registered as global font picker choices or copied to another document by clipboard.
- The active design's loaded families can also be referenced from Chat’s `@` Fonts results. This uses the actual embedded faces of that document, not persistent installation into the app or operating-system font registry.
- Scope is standalone `.op` Save, Save As, and Open in the macOS Desktop editor. Save of valid Browser assets to a non-`.op` target is rejected. Linked `.pen`, collaboration transport, daemon and MCP loading, export fidelity, Preview, and Web/SDK font portability are outside this slice. Existing capture CORS, TLS, CSP, and native navigation/file gates are unchanged.

## Build-owner replay

These use the original synthetic R279 WebKit recordings and do not require Browser login, a live site, AppKit dialogs, or a visible window. Use the existing verification target in the integration worktree.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop browser_font -- --nocapture
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib browser_font
```

The Desktop test stages regular and bold faces, compares native renderer measurement against the original glyph advances, checks same-process isolation, runs the background Save and clean-bound Save As routes, then copies and renames the `.op` and deletes the originals. A child of the test executable opens each copy through Desktop Open with a new scratch config root. It checks both faces, partial and whole-table loss, visible warnings, fallback rendering, editability, and that the cold profile gained no font files. The full-page case covers WOFF/WOFF2 scope and pending undo/redo. The services test covers container and manifest bounds. At staging, source/fixture checks do not substitute for the build owner running these native tests.

## Integrated result

The first real native render exposed a null-family crash in Skia: a `TypefaceFontProvider` at the front of the ordered manager received the anonymous default-face query. `d4043d47b` puts the system manager first for this query while still resolving the document's reserved digest aliases. The same reproduction then passed. The fixed target passed all 42 Browser presentation tests, including cold opens in separate profiles, the actual 400 and 700 glyph advances, missing-font fallback and the document-local font's `@` choice. The three format and manifest tests also passed. No system or profile font installation was performed, and the clean font worker's worktree was removed after integration.

The [editable `.op` fixture](portable-browser-fonts.op) is the actual Save As copy verified by the cold-open child. It includes two small synthetic font assets. Open it in the macOS Desktop candidate to inspect the plain and styled text. To reproduce that output, set `OP_R280_SAMPLE_OP` to a scratch `.op` path and run the Desktop test filtered to `browser_font_portability_saves_copies`.
