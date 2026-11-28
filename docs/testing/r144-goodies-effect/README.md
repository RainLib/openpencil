# R144 · Apply a whole-layer effect from Goodies

Goodies → Shaders → Textures now includes a **Shader only** preview of
the local **ASCII** effect. It draws a synthetic scene through the same
effect stack as the document. The preview opens its inset actions on
hover or keyboard focus. **Use Shader Example** inserts that editable
scene. **Apply Shader Effect** adds the existing ASCII preset to a single
editable Frame or Text, then closes Goodies without changing the selection.
The original four fill previews still use their original direct actions.
[Measured Pen comparison](../r144-goodies-effect-reference/README.md)

## Matched behavior and known differences

| Surface | Implemented target |
| --- | --- |
| Preview and stack | Shader-only thumbnail is 16:9 and measures 277.5 px wide at 1298 × 1029 or 154.203 px at 760 × 760. The inset stack uses a 6 px radius, 80% black, 4 px outer inset and inner padding, 2 px row gaps, and 20/16 px rows. Its two rows give 50/42 px stack heights. Exact gallery position differs because the local catalog differs. |
| Pointer and keyboard | Hover reveals the stack and highlights the actual row. Pointer leave hides it unless the preview owns focus. While hidden, its row hits and semantic actions cannot activate. Tab visits the preview, Example and Effect when supported. Escape closes Goodies without writing. Enter and Space route through the same shared action as a press. |
| Support | The local ASCII preset takes a composed Object texture. It does not have an equivalent supported Fill or Copy Fill, so those rows are absent on this card. Bare preview activation reveals the stack instead of implicitly applying an effect. Mixed, hidden, locked, unsupported, or unresolved layers and unsupported collaboration modes do not receive an effect. |
| Ownership and order | Scope is a single real Frame or Text. The existing effect mutator appends the preset in one normal Undo group. On the Frame the authored render order is `[shadow, shader]`, with the ASCII row shown above the shadow. Edit targets and move arrows retain authored indices. An ASCII-containing stack presents newest first. Other stacks retain their previous order. |
| Canvas label | An untransformed eligible selection with a visible ASCII effect has a blue **ASCII shader** label. Activating it reveals and highlights the actual Effects row. Escape dismisses that focus without deselecting. Opening this control may disclose the folded Inspector. It intentionally omits Pen's filename, success toast and uniform pane. The local preset has a fixed Object input and no editable Echo uniforms. |

The local ASCII pattern is static and is not Pen's animated
`ascii-echo.glsl`. No Pen asset or source is used. These checks compare
composition and edit ownership, not exact output color, glyph pattern,
alpha edges or parity for rotated, clipped or mirrored badge placement.

## Evidence status

| Step | Evidence |
| --- | --- |
| Idle → hover → row hover → leave → Tab → Escape | Live Pen screenshots and trusted input at both sizes. Candidate canvas pixel changes, bounds and untouched document/history are asserted in `replay.mjs`. Rust widget cases cover hidden hit/semantic routing and Tab/Escape. |
| Frame Effect → badge → child selection | Live Pen rich Copy and registered pixels. Candidate replay checks the whole saved page and detects changes to paper, originally black glyphs and the vector core, while an outside region remains exact. It requires the actual Inspector focus and independently selected Text child. |
| Undo → Redo → Save → cold File Open | Rust state cases assert the full document for Undo/Redo and shader projection with Object input. Candidate replay requires one Undo/Redo, same selection, Save HTTP 200, a fresh isolated browser and trusted File picker loading those exact bytes, repeated composed pixel checks, and exact page readback via File Save As. |
| Direct Fill and Text / mixed-selection controls | Candidate replay runs the old Iridescent Glass direct Fill on the Frame and the mixed Text/vector selection, verifies the unrelated stack stays intact, and separately runs ASCII Effect on Text. The standalone Text sample need not match Pen's solid rectangular band. |

Build-free validation covers changed Rust source parsing with rustfmt,
Node syntax and three replay-oracle tests. The duplication ratchet
could not start because this worktree has no `vendor/jian/crates`.
Those tests aren't app runtime evidence. The candidate Chrome lanes and
Rust tests are prepared for the coordinator's fixed target. No Cargo,
native, or Wasm build ran in this worktree, and no shared preview or
user document was accessed. The optional frozen R142 control was not
run from this worktree.

## Run against an explicitly supplied release pair

The warm lane loads a managed scratch copy of the existing synthetic
[witness](../r144-goodies-effect-reference/witness.op). Only two tiny
top-level registration markers are added to that copy. The cold lane
starts from an unrelated blank witness and uses the actual picker.
The replay starts both daemons on OS-assigned loopback ports and
launches new Chrome profiles. It reads local selection and documents
but drives writes through actual widgets and File Save.

```sh
base=docs/testing/r144-goodies-effect
out=$(mktemp -d)
node --test "$base/model.test.mjs"
node "$base/replay.mjs" "$out/candidate" "$WEB_PACKAGE" "$WEB_SERVER" both
```

The optional `both r142` suffix requires the exact immutable R142 Wasm
and server pair recorded in the R142 receipt. It asserts that the ASCII
action is absent and still verifies the real Frame Fill control.

Fixed-target integration can run the shared Goodies and existing raster
effect regressions without allocating another target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib goodies
bash scripts/cargo-local-verify.sh test --locked -p op-render-export --lib shader_effects
```
