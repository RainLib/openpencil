//! `impl Widget for AIChatPlaceholder` — the panel's full composition
//! pass (collapsed pill, header, transcript, empty-state examples,
//! input block, bottom toolbar, overlays) plus its accessibility node.
//! Carved off `ai_chat_panel.rs` to keep every file under the 800-line
//! cap; layout + geometry stay on the spine.

use super::*;

impl AIChatPlaceholder<'_> {
    pub(in crate::widgets) fn header_height(&self) -> f32 {
        if self.editor_column && self.pinned_header.expanded {
            0.0
        } else if self.editor_column {
            crate::widgets::ai_chat_workspace_header::HEIGHT
        } else {
            HEADER_HEIGHT
        }
    }
}

impl<'a> Widget for AIChatPlaceholder<'a> {
    fn id(&self) -> WidgetId {
        self.id
    }

    fn layout(&self, _cx: &LayoutCx) -> LayoutBox {
        LayoutBox {
            rect: Rect {
                origin: Point2D::new(0.0, 0.0),
                size: Point2D::new(self.state.panel_width, self.state.panel_height),
            },
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        if self.workbench && !self.editor_column {
            self.paint_professional_composer(cx, rect);
            return;
        }
        // Minimized: the compact input bar replaces the whole panel.
        // Composer-only outranks it: that card IS the chat's resting
        // state on desktop now, so a stale `minimized` flag from an
        // earlier session must not swap it for the old bar.
        if self.is_minimized_panel() && !self.composer_only {
            crate::widgets::ai_chat_panel_minimized::paint_minimized_bar(
                cx,
                &self.theme,
                self,
                rect,
            );
            return;
        }

        // A pinned chat sits ON the rail, so it must not paint a floating
        // card under itself: the rounded border ran off the rail's right
        // edge and read as a broken box around the session row. The rail
        // is the ground; fill it flat and leave the edges to the rail.
        if self.editor_column {
            let (fill, _) = self.theme.editor_panel_colors();
            let body_end = self.composer_start_y(rect);
            let radius = crate::widgets::editor_workspace::PANEL_RADIUS;
            let body = Rect::xywh(
                rect.origin.x,
                rect.origin.y,
                rect.size.x,
                (body_end - rect.origin.y).max(0.0),
            );
            if !self.pinned_header.expanded {
                cx.backend.fill_round_rect(body, radius, fill);
            }
        } else if self.column_pinned {
            cx.backend.fill_rect(rect, self.theme.card);
        } else {
            paint_panel_surface(cx, &self.theme, rect);
        }
        let can_use_model = !self.state.available_models.is_empty();
        let input_h = self.input_height_for_rect(rect);
        let sep_y = rect.origin.y + rect.size.y - input_h;
        // The body chrome is the header hairline, the transcript wash and
        // the divider above the composer. A composer-only card has none
        // of those above it — painting them drew a rule across an empty
        // card.
        // The professional dock paints its own header divider and a
        // detached composer. The composer-only card has no transcript.
        if !self.composer_only && !self.column_pinned {
            paint_panel_body_chrome(cx, &self.theme, rect, sep_y);
        } else if self.column_pinned && !self.editor_column {
            // The divider ABOVE the composer stays: it is the one edge
            // that keeps a long transcript from running into the input.
            crate::widgets::ai_chat_panel_paint::paint_composer_divider(
                cx,
                &self.theme,
                rect,
                sep_y,
            );
        }

        // Composer-only: the rail is showing another tab, so the card
        // over the canvas is the input box and nothing else. Unfocused
        // it is the box alone; once the input has focus it grows the
        // slim header carrying the session name and the two ways into
        // the Agent tab. No transcript, no examples: the conversation
        // has one home and this is not it.
        if self.composer_only {
            if self.state.focused {
                crate::widgets::ai_chat_panel_header::paint_composer_header(
                    cx,
                    &self.theme,
                    rect,
                    &self.state.title,
                    self.header_hover,
                    self.header_pressed,
                );
            }
        } else if self.editor_column {
            super::super::ai_chat_workspace_header::paint(self, cx, rect);
        } else {
            // Expanded header (MT.2 tab-row restyle):
            //   [session selector] … [maximize (floating only)] [new-chat ⊕]
            use op_editor_core::ChatHeaderButton;
            // Vertical center of all header icons (18px icons in 36px header).
            let header_icon_y = rect.origin.y + (HEADER_HEIGHT - 18.0) / 2.0;
            let right_edge = rect.origin.x + rect.size.x - PAD;
            let chevron_x = rect.origin.x + PAD;
            let tokens = crate::widgets::button::tokens_from_theme(&self.theme);

            // The collapse chevron survives only on the touch sheet, which
            // still collapses to its header. On desktop the conversation's
            // one home is the rail's Agent tab, so there is no header-only
            // middle state to toggle into, and a control that toggles
            // nothing is what made the header read as a floating window's
            // title bar.
            if self.touch_sheet {
                jian_widgets::components::icon_button::IconButton {
                    icon_paths: Icon::ChevronDown.paths(),
                    hovered: self.header_hover == Some(ChatHeaderButton::ToggleCollapse),
                    pressed: self.header_pressed == Some(ChatHeaderButton::ToggleCollapse),
                    active: false,
                    enabled: true,
                    icon_size: 18.0,
                    stroke_width: 1.4,
                }
                .paint(
                    cx.backend,
                    Rect {
                        origin: Point2D::new(chevron_x, header_icon_y),
                        size: Point2D::new(18.0, 18.0),
                    },
                    &tokens,
                );
            }
            // --- New-chat "+" circular button (far right, 28px circle) ---
            const NEW_CHAT_R: f32 = NEW_CHAT_D / 2.0;
            let new_chat_rect = Rect {
                origin: Point2D::new(
                    right_edge - NEW_CHAT_D,
                    rect.origin.y + (HEADER_HEIGHT - NEW_CHAT_D) / 2.0,
                ),
                size: Point2D::new(NEW_CHAT_D, NEW_CHAT_D),
            };
            let new_chat_hovered = self.header_hover == Some(ChatHeaderButton::NewChat);
            let new_chat_pressed = self.header_pressed == Some(ChatHeaderButton::NewChat);
            let new_chat_fill = if new_chat_pressed {
                chat_neutral_feedback_color(&self.theme, true)
            } else if new_chat_hovered {
                chat_neutral_feedback_color(&self.theme, false)
            } else {
                self.theme.secondary
            };
            cx.backend
                .fill_round_rect(new_chat_rect, NEW_CHAT_R, new_chat_fill);
            cx.backend
                .stroke_round_rect(new_chat_rect, NEW_CHAT_R, self.theme.border, 1.0);
            draw_icon(
                cx.backend,
                Icon::Plus,
                Point2D::new(
                    new_chat_rect.origin.x + (NEW_CHAT_D - 14.0) / 2.0,
                    new_chat_rect.origin.y + (NEW_CHAT_D - 14.0) / 2.0,
                ),
                14.0,
                self.theme.muted_foreground,
                1.4,
            );
            // --- Maximize / minimize icon (just left of new-chat) ---
            // Pinned into a column there is no window to maximize, and a
            // control that cannot do anything is exactly the kind of thing
            // that makes the conversation read as a floating panel parked in
            // the rail rather than the rail's own Agent tab.
            let maximize_x = right_edge - NEW_CHAT_D - MAXIMIZE_GAP - MAXIMIZE_W;
            if !self.column_pinned {
                jian_widgets::components::icon_button::IconButton {
                    icon_paths: self.maximize_icon().paths(),
                    hovered: self.header_hover == Some(ChatHeaderButton::ToggleMaximize),
                    pressed: self.header_pressed == Some(ChatHeaderButton::ToggleMaximize),
                    active: false,
                    enabled: true,
                    icon_size: MAXIMIZE_W,
                    stroke_width: 1.4,
                }
                .paint(
                    cx.backend,
                    Rect {
                        origin: Point2D::new(maximize_x, header_icon_y),
                        size: Point2D::new(MAXIMIZE_W, MAXIMIZE_W),
                    },
                    &tokens,
                );
            }

            // --- Tab row (between chevron and maximize) ---
            // Replaces the single active-chat pill from 5.3.
            let is_running = self.state.agents_running.0 > 0;
            paint_header_tabs(
                cx,
                &self.theme,
                rect,
                &self.tabs_snapshot,
                self.active_tab_index,
                self.tab_hover,
                is_running,
                self.now_ms,
                self.column_pinned,
            );
        }
        if !self.composer_only
            && !super::super::ai_chat_workspace_header::paint_history(self, cx, rect)
        {
            if self.state.messages.is_empty() {
                // The empty-state stack is laid out from the top while the
                // composer block is bottom-anchored; on a keyboard-shrunk
                // compact sheet the two can meet. Clip to the region between
                // them and hand the painter its bottom so pills / tips that
                // don't fit are dropped instead of overlapping the composer.
                let region = self.empty_state_region(rect);
                cx.backend.save();
                cx.backend.clip_rect(region);
                let welcome =
                    super::super::ai_chat_workspace_welcome::Welcome::for_panel(self, rect);
                if let Some(welcome) = &welcome {
                    super::super::ai_chat_workspace_welcome::paint(self, cx, welcome);
                } else {
                    paint_examples(
                        cx,
                        &self.theme,
                        rect,
                        &self.label_start_with_ai,
                        &self.label_tip_select_elements,
                        &self.examples,
                        // Examples stay enabled without a connected model (#43) — clicking
                        // one fills the input; only streaming disables them.
                        self.is_streaming(),
                        self.example_hover,
                        self.example_pressed,
                        region.origin.y + region.size.y,
                    );
                }
                cx.backend.restore();
            } else {
                let (body, team_shortcut) = self.transcript_rects(rect);
                // Fingerprint + resolve the transcript ONCE for the whole paint
                // pass, then thread the build into both the scroll clamp and the
                // painter so neither re-hashes.
                let canonical =
                    crate::widgets::ai_chat_transcript_cache::cached_canonical_transcript_owned(
                        self.owner,
                        self.state.transcript_messages(),
                        body,
                        self.locale,
                    );
                let scroll_offset = crate::widgets::ai_chat_transcript::effective_offset_of(
                    &canonical,
                    body,
                    self.state.transcript_scroll.offset,
                    self.state.transcript_pinned,
                );
                crate::widgets::ai_chat_transcript::paint_transcript_with_selection(
                    cx,
                    &self.theme,
                    body,
                    self.state.transcript_messages(),
                    &canonical,
                    self.now_ms,
                    self.design_hover,
                    self.state.transcript_selection,
                    scroll_offset,
                );
                if let Some(shortcut) = team_shortcut {
                    super::super::ai_chat_team_navigation::paint(
                        self,
                        cx,
                        body,
                        shortcut,
                        &canonical,
                        scroll_offset,
                    );
                }
            }
        }
        if self.editor_column {
            self.paint_professional_composer(cx, rect);
            return;
        }
        let input_block_rect = self.input_rect(rect);
        // Above even the chips: a turn that cannot start at all outranks
        // anything describing what the turn would do.
        let notice_h = self.mcp_notice_row_h();
        if let (Some(row), Some(label)) = (self.mcp_notice_row(rect), self.mcp_notice.as_deref()) {
            crate::widgets::ai_chat_mcp_notice::paint_mcp_notice(cx, row, self.theme, label);
        }
        let rows_rect = Rect {
            origin: Point2D::new(
                input_block_rect.origin.x,
                input_block_rect.origin.y + notice_h,
            ),
            size: Point2D::new(
                input_block_rect.size.x,
                (input_block_rect.size.y - notice_h).max(0.0),
            ),
        };
        // Above everything else in the input block: the chips describe the
        // next turn and what it is aimed at, not the turn's content.
        crate::widgets::ai_chat_chip_row::paint_chip_row(cx, &self.theme, self, rows_rect);
        let input_rect = self.input_text_rect(rect);
        let input_area_h = input_rect.size.y;

        if self.state.has_inline_layer_context() {
            use crate::widgets::composer_inline_draft as inline;
            inline::paint(
                self,
                cx,
                inline::sidebar_input(input_rect),
                self.state.focused,
            );
        } else {
            crate::widgets::ai_chat_input_text::paint_input_text_area(
                cx,
                &self.theme,
                self.state,
                input_rect,
                input_area_h,
                self.state.focused.then_some(self.now_ms),
                &self.label_input_placeholder,
            );
        }

        // Legacy docks keep their staged attachments below the draft.
        let attach_h = self.post_draft_context_h();
        let file_row_h = attach_h - self.mention_row_h();
        if file_row_h > 0.0 {
            let attach_rect = Rect {
                origin: Point2D::new(
                    input_block_rect.origin.x,
                    input_rect.origin.y + input_area_h,
                ),
                size: Point2D::new(input_block_rect.size.x, file_row_h),
            };
            paint_attachment_row(cx, &self.theme, attach_rect, self.state, false);
        }
        if let Some(row) = self.mention_row_bounds(rect) {
            self.paint_mention_chips(cx, row);
        }

        // Bottom toolbar (#27) — single row:
        //   model pill | ⚡ speed chip | 📎 attach | [gap] | ◻ stop | ↑ send
        let toolbar_y = input_rect.origin.y + input_area_h + attach_h;
        let toolbar_center_y = toolbar_y + INPUT_TOOLBAR_HEIGHT / 2.0;
        let footer = self.footer_layout(rect, self.input_rect(rect), toolbar_y);
        let streaming = self.is_streaming();
        let send_active = can_use_model
            && (!self.state.input.effective_text().trim().is_empty()
                || !self.state.pending_attachments.is_empty());
        paint_bottom_toolbar(cx, self, &footer, toolbar_center_y, streaming, send_active);

        // Model-picker dropdown paints above other panel content.
        self.paint_model_picker_overlay(cx, rect);

        let team_tooltip = match self.footer_hover {
            Some(op_editor_core::ChatFooterButton::SpeedChip)
                if !self.parallel_agents_picker_open =>
            {
                Some((footer.speed, "ai.team.runSettings"))
            }
            Some(op_editor_core::ChatFooterButton::Stop) if streaming => {
                Some((footer.stop, "ai.team.stopAll"))
            }
            _ => None,
        };
        if let Some((anchor, label)) = team_tooltip {
            crate::widgets::tooltip::paint_tooltip(
                cx,
                &self.theme,
                anchor,
                op_i18n::translate(self.locale, label),
                None,
                crate::widgets::tooltip::TooltipPlacement::Above,
                Some((rect.origin.x + 4.0, rect.origin.x + rect.size.x - 4.0)),
            );
        }

        // "New Chat Cmd+T" tooltip paints after transcript and overlays so it
        // cannot be covered by message bubbles below the header. The
        // composer-only card has no such button to describe.
        if !self.composer_only
            && !self.editor_column
            && self.header_hover == Some(op_editor_core::ChatHeaderButton::NewChat)
        {
            paint_new_chat_tooltip(cx, &self.theme, rect);
        }

        // Thinking-toggle tooltip — the button is a bare glyph with three
        // states, so the tooltip is where "what does this do, and what is it
        // set to right now" is actually answered. Painted last, above the
        // input block it hangs over, and clamped to the panel so a narrow
        // panel doesn't push the label off its own edge.
        if !self.editor_column
            && self.footer_hover == Some(op_editor_core::ChatFooterButton::ThinkingMode)
            && footer.thinking.size.x > 0.0
        {
            let label = op_i18n::translate(
                self.locale,
                crate::widgets::ai_chat_thinking_toggle::thinking_tooltip_key(
                    self.state.thinking_mode,
                ),
            );
            crate::widgets::tooltip::paint_tooltip(
                cx,
                &self.theme,
                footer.thinking,
                label,
                None,
                crate::widgets::tooltip::TooltipPlacement::Above,
                Some((rect.origin.x + 4.0, rect.origin.x + rect.size.x - 4.0)),
            );
        }

        // Image-gen toggle tooltip — same contract as the thinking toggle's:
        // a bare glyph whose meaning the tooltip spells out. Unconfigured
        // points at setup; configured names the control.
        if !self.editor_column
            && self.footer_hover == Some(op_editor_core::ChatFooterButton::ImageGen)
            && footer.image_gen.size.x > 0.0
        {
            let key = if self.image_gen_available {
                "collab.chat.imageGenName"
            } else {
                "collab.chat.imageGenConfigure"
            };
            let label = op_i18n::translate(self.locale, key);
            crate::widgets::tooltip::paint_tooltip(
                cx,
                &self.theme,
                footer.image_gen,
                label,
                None,
                crate::widgets::tooltip::TooltipPlacement::Above,
                Some((rect.origin.x + 4.0, rect.origin.x + rect.size.x - 4.0)),
            );
        }

        // Pinned-style detail card — last of all, so it hangs over the input
        // block, and anchored ABOVE its chip so the ✕ on that row stays both
        // visible and clickable. Present only once the dwell has elapsed; the
        // resolve that builds it is gated on the same clock.
        if let Some(card) = self.style_card.as_ref() {
            if let Some(chip) = self.chip_row(input_block_rect).style {
                crate::widgets::ai_chat_style_card::paint_style_card(
                    cx,
                    &self.theme,
                    card,
                    chip,
                    rect,
                    self.locale,
                );
            }
        }
    }

    fn access_node(&self) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Group);
        node.set_label(op_i18n::translate(self.locale, "a11y.aiChat"));
        if self.state.input.effective_text().is_empty() {
            if let Some([hint, ..]) = pinned::empty_draft_hint(self) {
                node.set_description(hint);
            }
        }
        node
    }
}

impl AIChatPlaceholder<'_> {
    fn paint_professional_composer(&self, cx: &mut PaintCx<'_>, dock: Rect) {
        use crate::widgets::{
            ai_chat_style_card, ai_chat_workspace_header, composer_context_menu,
            editor_composer_card,
            tooltip::{paint_tooltip, TooltipPlacement},
        };
        use op_editor_core::ChatFooterButton as Button;

        editor_composer_card::paint(self, cx, dock);
        if self.editor_column {
            ai_chat_workspace_header::paint_overlay(self, cx, dock);
        }
        composer_context_menu::paint(self, cx, dock);
        self.paint_model_picker_overlay(cx, dock);
        if self.model_picker.open
            || self.composer_context_focus.open()
            || self.parallel_agents_picker_open
        {
            return;
        }
        if let Some(row) = pinned::footer(self, dock) {
            let hint = match self.footer_hover {
                Some(Button::ModelPicker) => {
                    let model = self.state.selected_model_entry();
                    let label = model.map_or(self.label_no_models.as_str(), |entry| {
                        entry.display_name.as_str()
                    });
                    Some((row.model, label))
                }
                Some(Button::SpeedChip) => Some((
                    row.run,
                    op_i18n::translate(self.locale, "ai.team.runSettings"),
                )),
                Some(Button::Stop) => Some((
                    row.action,
                    op_i18n::translate(self.locale, "ai.team.stopAll"),
                )),
                _ => None,
            };
            if let Some((anchor, label)) = hint {
                paint_tooltip(
                    cx,
                    &self.theme,
                    anchor,
                    label,
                    None,
                    TooltipPlacement::Above,
                    Some((dock.origin.x + 4.0, dock.origin.x + dock.size.x - 4.0)),
                );
            }
        }
        if let (Some(card), Some(chip)) = (self.style_card.as_ref(), self.style_chip_rect(dock)) {
            ai_chat_style_card::paint_style_card(cx, &self.theme, card, chip, dock, self.locale);
        }
    }

    fn paint_model_picker_overlay(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        if let Some(picker) = self.model_picker_bounds(rect) {
            crate::widgets::ai_chat_model_picker::composer::paint(self, cx, picker);
        }
    }
}
