# OpenPencil acceptance target · Goodies Apply Shader Effect

This is a candidate test, not a claim that R142 supports this tile action.
Use [witness.op](witness.op), a synthetic counterpart of the Pen scene with
no shader source or external assets. Open a fresh copy through the real
File picker on an explicitly supplied release pair and an OS-assigned
loopback port. Use dark mode at 100% canvas zoom and DPR 2, once at
1298 × 1029 and once at 760 × 760 CSS px. Use the witness's projected
canvas origin to register samples, not Pen's absolute screen coordinates.

1. Select only `r144-frame` through the canvas or Layers. Confirm its
   solid cream Fill and Drop Shadow, and register the visible black glyph
   interiors, gray vector and cream ground. Open **Goodies → Shaders**.
   Hover a filter-eligible **Shader only** preview. The action surface
   should sit inside the preview, not open a separate inspector form.
   Verify 4 px insets and inner padding, 2 px row gaps, with 20 px rows
   wide and 16 px at the measured compact size. Capture hidden, hover,
   row hover, pointer leave and keyboard focus. The third Pen action is
   **Apply Shader Effect**, after **Add Shader Fill**. Do not claim the
   other rows match if not implemented.
2. Reach the effect row by Tab with the pointer outside, then press
   Escape once. Goodies should close and leave the same Frame selected,
   with neither a document edit nor an Undo step. Reopen and click the
   effect row itself using trusted input. The click must not fall through
   to the preview's primary fill/example action. The gallery closes on
   success, the layer stays selected and the Inspector exposes the new
   editable entry under Effects above the existing shadow. There is no
   extra layer or copy. Match the scoped selected-layer canvas label
   and its edit/dismiss surface to the observed reference, not a generic
   source editor.
3. Read the actual scratch document, preferably through bound Save and
   cold open. Assert the only authored delta is one supported local Shader
   Effect on the existing Frame. The original shadow keeps its data,
   the Frame Fill stays unchanged and both children remain identical
   editable nodes. Select each child from Layers, check it still has its
   original Fill and no effect of its own, then reselect the Frame.
   From settled canvas screenshots, require changed interior pixels on
   the Frame paper, stencil of previously black glyph pixels, and gray
   vector, with no changes in an unobscured outside region. One
   Cmd/Ctrl+Z must restore the sampled paint and complete prior document
   with the Frame selected. A warm screenshot or glow alone is not proof.
4. In a separate restored scratch lane, run **Add Shader Fill** on the
   Frame. It should change the Frame's background while retaining the
   opaque glyph/vector sample cores and the original effect stack.
   Separately apply the effect to only the Text as a useful follow-up.
   Its effect belongs to the Text, not its Fill or parent. Pen changes
   pixels that were blank inside the Text bounds as well as the glyphs,
   so the R142 glyph-mask Fill test cannot stand in for this effect test.

## Smallest implementation seam

- `widgets/goodies_shaders.rs` currently exposes a primary
  `ShaderAction::{AddFill, UseExample}`. Keep that direct action. Give
  the preview an effect row with distinct hit geometry and action routing
  in `scene_template_hit.rs` / `scene_template_press_flow.rs`. Share the
  same layout and owner with `goodies_keyboard.rs` and
  `goodies_accessibility.rs`. A hidden row must not accept a pointer
  until the pointer or focus reveals it.
- The existing Properties route in `property_panel_dispatch.rs` calls
  `EditorState::add_selected_shader_effect("shader_ascii")` through
  `property_edit_mutators.rs`. It already guards the selected anchor,
  takes a single history snapshot and appends a real
  `PenEffect::Shader` in `command_node_attrs/state_ops.rs`. Reuse that
  path for this single-owner witness. Do not reuse the Fill batch for the
  effect or silently apply an anchor-only write to a multi-selection.
- The renderer already has local effect presets, including **ascii**
  in `op-pen-loader/src/shader_effects.rs`, and R142 already paints
  shader **fills** into glyphs. The current four Goodies fill presets
  are not proof of effect eligibility. Expose the action only where
  there is an appropriate real local filter and truthful preview.
  No Pen source, remote shader import, new renderer or generic SkSL form
  is needed for the acceptance witness. Match composition and authoring,
  not the reference shader's exact RGB, language or animation phase.
- Pen's observed serialized order is `[shadow, shader]`, while the
  Inspector displays `shader, Drop Shadow`. Keep storage and presentation
  separate. If presenting the newest entry first, keep actual effect row
  indices correct for editing, toggling and removal. Do not reverse
  effect execution or globally reorder unrelated widgets on this evidence.

[Pen measurement and bounds](README.md) · [R128 direct tile Fill](../goodies-shader-selection-r128.md) · [R142 glyph Fill](../r142-text-shader/README.md)
