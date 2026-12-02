# OpenPencil follow-up · typed ASCII inputs

The visual target is the selected layer's shader pane, not an editable
program. The R144 local branch (`7474d5fe4`) implements a genuine
object-sampling ASCII preview and action. Its fixed 8-unit stencil and
single implicit Object input have no Rows or time parameter. Its badge
reveals the existing Effects row. Keep old `ascii` documents and
preview/export behavior valid. An independent, locally authored preset
with a distinct stable identifier is a clean migration path.

## An original SkSL approach

Start with the existing texture-backed **replace** stage. Draw the
layer's real composited content there, including children and any prior
effects in authored order. Keep render input and the selectable sampler
separate. For example, an independently designed program may declare a
mandatory content sampler and an optional/reference sampler. Do not
assume Pen has this same architecture. With **Object**, both references
can resolve to the composed layer. **Background** resolves the optional
sample to paint behind the layer, and **Image** resolves it from the
existing document asset path. For a **Fill**, use previous-fill input
where appropriate and never sample child paint as the current object.

One portable kernel would divide the logical effect bounds into
`rows` vertical cells, derive a square-cell pitch from bounds divided
by Rows, and evaluate the chosen sampler at cell centres. Quantize a
locally chosen luminance ramp into a small handwritten set of dot or
stroke masks. Blend Ink/Paper with sampled colour only where that
parameter is genuinely implemented, and respect premultiplied alpha
and the clip. Use an independent deterministic cell hash and the
existing host phase for any shimmer, stars or echo. Treat Speed as a
rate control for a component of motion. The observed Pen Speed 0 did
not pause everything. This is a proposed visualization, not an inferred
Pen program. The exact masks, drift law, clipping, secondary numeric
ranges and tone/alpha transfer functions cannot be reconstructed from
these screenshots. No Pen GLSL, poster or image contents are inputs.

Use a small shared typed preset descriptor for renderer bindings and
user fields. Start with Rows as a finite Float bounded to **16…140**
and formatted without decimals. Do not round its underlying value on
display, focus or unchanged blur. Add the verified sampler enum, actual
hex colours, and Speed backed by the existing transient shader clock.
Key, Gain, Shimmer, Stars, Echo, Use paper colour and Source colour are
observed numeric fields. Give each a real local role before exposing it.
Two displayed decimals do not imply a fixed stored quantization rule.
Do not serialize host-provided resolution or time. Represent default
sources in local schema, not as special Pen-only filenames or tokens.
The published format separates explicit uniform overrides from runtime
inputs and distinguishes Object from Background. [The .pen format](https://docs.pen.dev/for-developers/the-pen-format#typescript-schema)

## Concrete local seams

| Layer | Current seam and next change |
| --- | --- |
| Preset projection | `crates/op-pen-loader/src/shader_effects.rs` owns `effect_program`, the existing `ASCII` preset and `project`. It already builds typed defaults, merges authored overrides and binds named children via `texture_bindings`. Extend that shared path with the local preset descriptor. `style_payload.rs::shader_payload` is the existing Fill projection seam. Keep a distinct valid Fill stage if offering Add Shader Fill. |
| Actual pixels | `op-editor-ui/src/widgets/canvas_viewport_paint/node_layers.rs` captures real content before applying ordered effects. `texture_paint.rs::paint_shader` supports Object only for effects, PreviousFill only for fills, and existing Backdrop and Image inputs. It already binds `size`, `resolution`, `zoom` and `time`. `shader_clock.rs` decides whether a visible stage wakes live painting and supports deterministic preview/export sampling. The existing project-image traversal in `op-editor-core/src/project_images.rs` visits shader effect textures. |
| Typed pane | `property_panel_shader_model.rs::effect_parameters` returns no fields for built-in ASCII/dispersion/glass and only parses textures for custom effects. Generalize the existing `ShaderParameter` draft and parsing path to real effect scalar, colour and sampler rows. `property_panel_shader_body.rs` already has shared paint and input geometry. `property_panel_commit.rs` and `op-editor-core/src/ui_draft.rs::PropertyFocus` now route effect text as `ShaderEffectTexture(index, row)`. Add typed effect focus/commits there and keep node/slot identity while reordering. |
| History and canvas entry | `property_edit_mutators.rs::edit_selected_effect` and `op-editor-core/src/fills/edits.rs::set_selected_effect_texture` are the guarded, indexed writes. Generalize the latter to a typed key edit. Reuse R144's `ascii_effect_badge.rs` and shared `NavigationHost` for the same selected-layer entry and scoped Escape. Keep live scrub preview separate from committed history. Record one purposeful local edit on pointer release, even though the reference scrub did not show that Undo behavior. |
| Four real actions | In R144 `goodies_shader_effect.rs::ROWS` only has Example and Effect. `scene_template_hit.rs`, `scene_template_press_flow.rs`, `goodies_keyboard.rs` and `goodies_accessibility.rs` share its geometry and command routes. Add distinct Fill and Copy actions in the measured order only for an actually supported local Fill transfer. `goodies_shaders.rs::add_fill` already batches editable Fill writes on existing shapes and Text. Do not call it from Effect or Copy. |
| Copy Fill | R144 has no style clipboard variant. Use a separate local, versioned Fill payload and a host-owned copy request, with no document or Undo change. Reuse the existing web write boundary `op-host-web/src/web_clipboard.rs::copy_text` and desktop clipboard handoff under `op-host-desktop/src/clipboard.rs`. The ordinary `op-editor-core/src/clipboard.rs::copy_selected` carries full nodes, so routing a Fill Copy there would be a different action. Pen's exact Copy Fill payload was not measured. |

## Candidate acceptance

On the synthetic R144 Frame at **1298 × 1029 and 760 × 760 at DPR 2**,
apply the effect via the actual hover row and retain the Frame selection.
Click the visible shader badge to enter the scoped parameter pane.
Verify Rows selection-on-click, typed **24** via Enter, **112** via Tab
to Key, canceled **39** via Escape, then pane dismissal on the second
Escape. No-op focus/blur must preserve the original **68.08**. Clamp
typed extremes at commit and demonstrate real edited paint, not a
changing label alone. Two commands should undo the two discrete commits
with no change to the prior shadow, editable children or Fill.

Exercise Background, Object and a real scratch image with the same
composed witness. Assert changes to the actual bound sampler and
unoccluded in-layer pixels, with an unchanged outside region and one
Undo per committed binding. Verify local Speed changes an advancing
signal without storing a clock time. Keep angle, mask/transform,
animation/export coefficients and perfect Pen colour matching out of
the first parity claim. For the full menu, separately prove Add Shader
Fill preserves child paint, Apply Shader Effect filters it, and Copy
Fill does not author a change.
