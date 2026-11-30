# R273 · Native Pen variant files

[R285](../r285-native-pen-copy/README.md) subsequently added native desktop
Save As and verified that the copy can continue to Save after Undo. The
original R273 evidence below covers edits to existing on-disk variant data.

The [Pen 2.26 format](https://docs.pen.dev/for-developers/the-pen-format) defines a variant set as a styled container and its instances as refs to the set. A missing instance axis uses the first authored value. A missing member axis matches any value. The **first** matching member wins, even if a later rule is more specific. The fixture follows that format and deliberately includes an earlier wildcard and a later exact member. It is a synthetic fixture, not a user's document or a Pen desktop export.

OpenPencil now loads the set as an editable container and resolves each native ref to its actual source for rendering. The file's property and rule order are preserved. Descendant overrides remain under their authored IDs, so a different source with different IDs is not given the first source's override by name. Existing `.op` sets retain their more-specific-match policy.

Standalone file-backed native `.pen` documents can save existing instance choices, position and name, existing axis and member rules, and plain source text. The writer patches original byte ranges and checks that opening the result would recover the edits. It does not replace the document with canonical JSON. Structural additions and unsupported drafts are not written. This does not implement creation of new Pen variant sets or instances on disk, native Save As, linked-library variants, or registration of an unbound browser upload for native Save.

## Reproduce

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --lib payload
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib linked_pen
node docs/testing/r273-pen-variant-files/pen-reference.mjs
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r273-pen-variant-files/web-replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r273-release
```

The browser uses a disposable profile and a scratch copy of `variants.pen`. The file-backed tests assert exact native bytes, preserving unrelated fields and trivia, and use the original bytes on Undo when the draft returns to its opening state. The Pen Web menu was checked in an anonymous disposable profile. It did not offer a native save. Independent reopening in the installed Pen desktop while this work was running could not be verified because the Mac screen was locked.

## Verification

The managed Web replay changes the selected instance from the 202 px green wildcard to the 148 px blue default, adds an axis through the Inspector, and returns to the green member after a cold reopen at 820 × 760. All three actual Save requests returned HTTP 200. Pixel probes confirm the correct member painted on the canvas before and after switching. The dormant text override is visible again in the Inspector after returning. [Wildcard](evidence/openpencil-any.png) · [Default](evidence/openpencil-small.png) · [Narrow reopen](evidence/openpencil-reopened.png) · [Saved native copy](evidence/saved-variants.pen)

Ninety-five loader tests, six existing component-variant tests, 19 native-file and linked-route tests, and two Web-host binding tests passed. The desktop and Wasm build checks also passed. The same optimized bundle passed the existing `.op` variant replay, cross-page previews, and the external library Save, reopen, Add and Locate flows. The editor Wasm is 6,290,467 bytes gzip, leaving 989 bytes under the unchanged 6 MiB ceiling. Both Wasm modules have zero `env.*` imports. [Release receipt](evidence/release.json)

## Canvas reference for the next stage

The Pen Web scratch group was measured at 1298 × 1029, DPR 2 and 100% canvas zoom. Its two 137 × 72 frames, 20 px gap and 20 px padding produce a 334 × 112 group. The Inspector reported a 5 px radius, a one-pixel `#D480FF` stroke, and dash and gap values of 4 and 2 px. The unselected group still renders the violet dashes. Along its top edge the sampled runs repeat every 12 raster pixels, which is six CSS pixels at DPR 2. The selected group shows a solid outline and an add button. This is a separate visual reference, not evidence of native save interoperability. [Selected](evidence/pen-selected-group.png) · [Unselected](evidence/pen-unselected-group.png) · [Inspector values](evidence/reference.json)
