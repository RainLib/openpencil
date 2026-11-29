# R213 · Pen Shader catalogue action seam

Contract source is the [R210 browser receipt](../r210-pen-gallery-actions/README.md).
The authored scratch fixture is a 232 × 200 Rectangle at (-215, -220) with
`#CCCCCC` fill and the measured Drop Shadow where applicable. The model
and desktop tests use synthetic fragments and a generated seven-child
example, not checked-in Pen code or the official example JSON.

## Integration

`op_editor_core::pen_shader_catalog::activate(state, flat_index, action, viewport)`
takes a **zero-based flat catalogue ordinal**, `CatalogAction::{UseExample,
AddFill, ApplyEffect, CopyFill}`, and an optional **document-space canvas
centre** (`Option<Point2D>`). Map the tile body to `UseExample`. The geometry
caller supplies its existing pre-selection viewport centre, such as
`goodies_shaders::example_center(state, viewport)`. The centre is required only
when inserting. A true return value means the intent is queued. Keep the
gallery open until the host commits a valid result. Copy never closes it.

| Context | Use Example or tile body | Add Fill | Apply Effect |
| --- | --- | --- | --- |
| No selection | Fetch GLSL and the matching JSON, then insert the selected editable variant. | Fetch only GLSL and insert a simple frame with the Shader fill. | Fetch only GLSL and insert a simple white frame with the Shader effect. |
| Rectangle selected | Append one authored fill, displayed first. | Same. | Append one authored effect, displayed first. |
| Empty Shader row open | Append a fill and keep the row intact. | Same. | Replace the same effect slot and return to the loaded card. This also applies to ordinary Goodies with the same live row. |

For ASCII Echo tile 1 the measured insertion is 512 × 288 at (-63, -144)
when the document-space centre is (193, 0). All successful authoring has
one Undo. Selection stays where it was for selected authoring. The Pen
loader translates the example's last-on-top child order into OpenPencil's
first-on-top child order without flattening the tree. The original fill
and shadow retain their authored slots. Rendering and Inspector hit
geometry project the new Shader above them.

The brokers request only the checked tile's official source name and, where
needed, its exact example name. Requests are bounded HTTPS GETs without
credentials or redirects. Both measured ASCII resources responded with
HTTP 200 and wildcard CORS to an unauthenticated cross-origin GET. No fetched
bytes are checked in. OpenPencil saves the original GLSL offline in
`PenShaderSource` for effects and in archival comments on the translated
SkSL for fills. The existing Pen control binder, Skia, and CanvasKit render it.

Copy sends one `text/html` item containing a Pen property span with base64
JSON. The JSON contains one `fills` object, exact typed overrides and a
virtual per-document file URI. No raw source, plain text, SVG, or node
payload is sent. A successful write gets the toast only after the transport
reports success. OpenPencil's system paste path recognizes the virtual URI
in the same running document and uses the same validated fill transaction.

## Proof and boundaries

- `node --test docs/testing/r213-catalog-actions/transport.test.mjs` passed
  both mocked browser tests. They use no system clipboard and make no
  network requests.
- The committed R210 receipt matched the three copy contexts, the
  ordinary-open targeted replacement and all four screenshot SHA-256s.
- Rust model tests live in `pen_shader_catalog_actions_tests.rs`. Desktop
  tests prefixed `r213_desktop_` cover the real Pen loader, Skia validation,
  saved/reopened scene projection and an injected clipboard sink. No Cargo
  build or test ran in this child. These are for the fixed integration target.

The matching Shader-only witness needs no external assets. Examples with
unreviewed extra image/program dependencies, unsupported GLSL or unsupported
inputs fail without replacing the user's existing layers or source. This is
not execution coverage for all 375 recipes. The old layer-menu Paste path,
cross-document or cross-application property paste, SVG parity, and platform
clipboard / live UI runs are not established by this proof.
