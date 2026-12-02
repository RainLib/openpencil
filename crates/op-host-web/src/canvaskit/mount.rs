//! Build the `CkInner` shell and attach the DOM listeners for the wasm entry point.

use wasm_bindgen::prelude::*;

use super::backend::init_backend;
use super::inner::{dispatch_a11y_dom_event, CkInner};
use crate::bundled_library::{self, Mode};

pub(super) async fn mount_ck(canvas_id: String) -> Result<(), JsValue> {
    use crate::listener::{add_listener, now_ms_perf, now_unix_secs, Listener};
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsCast;
    use web_sys::{MouseEvent, WheelEvent};

    console_error_panic_hook::set_once();

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("mount_ck: no window"))?;
    let mode = bundled_library::page_mode(&window)?;
    // dsh-openpencil #2: the host starts sending `op-bridge/init` the moment
    // this iframe is created and retries only ~20x over ~10 s, while
    // `init_backend` below downloads + instantiates ~24 MB of wasm
    // (op_host_web_bg + CanvasKit) and paints the first frame. `postMessage`
    // to a window without a listener is silently DROPPED — never queued — so
    // install the bridge's receive-and-buffer phase NOW: it announces
    // `op-bridge/listening` (the host responds by resending init) and buffers
    // inbound messages until the full `install` replays them once this shell
    // exists.
    if !mode.library() {
        crate::vscode_bridge::install_early();
    }
    let document = window
        .document()
        .ok_or_else(|| JsValue::from_str("mount_ck: no document"))?;
    let canvas: web_sys::HtmlCanvasElement = document
        .get_element_by_id(&canvas_id)
        .ok_or_else(|| JsValue::from_str("mount_ck: canvas not found"))?
        .dyn_into()
        .map_err(|_| JsValue::from_str("mount_ck: element is not a <canvas>"))?;

    // Device backing store vs CSS size → device-pixel-ratio.
    let dev_w = canvas.width().max(1) as f32;
    let dev_h = canvas.height().max(1) as f32;
    let css_w = (canvas.client_width().max(1)) as f32;
    let dpr = (dev_w / css_w).max(1.0);
    let logical_w = (dev_w / dpr).round().max(1.0) as u32;
    let logical_h = (dev_h / dpr).round().max(1.0) as u32;

    let mut host = crate::widget_host::WidgetHost::new();
    let credential_load = match mode {
        Mode::Library { locale } => {
            // Await trusted archive and never mount on a bad response. No
            // settings partition, credentials or daemon state are loaded.
            host.replace_editor_state(bundled_library::load(locale).await?);
            None
        }
        Mode::Standard { .. } => Some(super::mount_daemon::prepare(&window, &mut host)),
    };
    host.editor_state_mut().editor_ui.browser_library_menu = mode.menu();
    // Start loading the chosen locale before CanvasKit initialization. The
    // asset registry is not normally drained until the first repaint.
    let initial_locale = host.editor_state().editor_ui.effective_locale();
    let initial_catalog = crate::web_asset_fetch::prefetch_initial_catalog(initial_locale);
    let backend = init_backend(&canvas_id, dpr, logical_w, logical_h).await?;
    // Open on Studio Home like the desktop app does when started without a
    // file, per the persisted entry-surface preference. An embedding host
    // (the VS Code plugin) and a daemon serving an opened file (`--file`)
    // open on the canvas. Still ahead of the first paint.
    if !mode.library() {
        crate::studio_web::apply_entry_surface(host.editor_state_mut());
    }
    if let Some(catalog) = initial_catalog {
        // The XHR itself owns the three-second timeout. Success installs the
        // target catalog; failure leaves the stored locale in place so its first
        // paint uses the synchronous English fallback without blocking mount.
        let _ = catalog.await;
    }
    if let Mode::Library { locale } = mode {
        let title = op_i18n::translate(locale, "bundledLibrary.title");
        document.set_title(title);
        host.editor_state_mut().editor_ui.file_name_display = Some(title.to_owned());
    }
    // Set the OpCk for preview text measurement before any paint.
    host.set_op_ck(backend.op_ck());
    let measure_ck = backend.op_ck().clone();
    let line_ck = measure_ck.clone();
    let wrap_ck = measure_ck.clone();
    host.set_canvas_text_advance(
        move |run, family, size, weight, italic| {
            measure_ck.measure_text_family_styled(run, family, size, i32::from(weight), italic)
        },
        move |text, family, size| {
            super::measure::editor_canvas_line_box(&line_ck, text, family, size)
        },
        move |text, family, size, width| {
            let flat = wrap_ck
                .measure_canvas_emergency_ranges(text, family, size, width)
                .to_vec();
            if flat.is_empty() || flat.len() % 2 != 0 {
                return None;
            }
            Some(
                flat.chunks_exact(2)
                    .map(|pair| pair[0] as usize..pair[1] as usize)
                    .collect(),
            )
        },
    );
    host.mark_editor_state_dirty();
    let settings_fingerprint = credential_load
        .as_ref()
        .and_then(|load| load.initial_settings_fingerprint(host.editor_state()));
    let credential_fingerprint = credential_load
        .as_ref()
        .map(|load| load.initial_fingerprint(host.editor_state()));
    let initial_credential_json = credential_load
        .filter(|load| load.loaded)
        .and_then(|_| crate::web_settings::server_credentials_json(host.editor_state()));
    // Hidden ARIA DOM mirror (#57) — created next to the canvas, refreshed
    // after every paint so screen readers can read the opaque GPU surface.
    let a11y = crate::a11y_dom::A11yDomMirror::create(&canvas);
    // Hidden IME-capture input (#54) — composition is wired to `apply_ime`
    // below; focus is driven from `input_active()` in `repaint`.
    let ime = crate::ime_input::ImeInput::create(&canvas);
    let video_overlay = crate::video_overlay::VideoOverlayLayer::create(&canvas)
        .ok_or_else(|| JsValue::from_str("mount_ck: document unavailable for video preview"))?;
    let inner = Rc::new(RefCell::new(CkInner {
        #[cfg(target_arch = "wasm32")]
        goodies_video: super::goodies_video::GoodiesVideo::new(backend.op_ck()),
        backend,
        host,
        settings_fingerprint,
        credential_fingerprint,
        canvas: canvas.clone(),
        mac_shortcuts: window
            .navigator()
            .platform()
            .is_ok_and(|p| p.starts_with("Mac")),
        a11y,
        ime,
        video_overlay,
        live_browser: None,
        mode,
        bundled_comments: mode
            .library()
            .then(crate::bundled_library::comments::Binding::default),
    }));
    {
        let owner = Rc::downgrade(&inner);
        inner.borrow_mut().host.layer_copy_receipt = Some(Rc::new(move |epoch, format| {
            let Some(inner) = owner.upgrade() else {
                return;
            };
            let mut inner = inner.borrow_mut();
            if inner.host.document_epoch() == epoch {
                let ui = &mut inner.host.editor_state_mut().editor_ui;
                ui.editor_menus
                    .copy_feedback
                    .confirm(format, now_ms_perf(), ui.reduced_motion);
                crate::repaint_coalescer::request();
            }
        }));
    }
    if !mode.library() {
        super::mount_daemon::attach_before_repaint(&inner, &canvas);
    }
    {
        let mut b = inner.borrow_mut();
        let _ = b.resize_to_window(&window)?;
        if mode.library() {
            let (w, h) = b.backend.logical_size();
            if let Some(viewport) = op_editor_ui::widgets::bundled_catalog::opening_viewport(
                b.host.editor_state(),
                w,
                h,
            ) {
                b.host.editor_state_mut().viewport = viewport;
            } else {
                b.host.fit_content_to_viewport(w, h);
            }
        } else {
            super::mount_daemon::enable_standard_controls(&mut b.host);
        }
        // First frame paints synchronously so the shell is visible immediately
        // (no one-frame blank). Subsequent input-driven repaints coalesce
        // through the rAF installed below.
        b.repaint();
    }
    super::mount_frame::install(&inner);
    if mode.library() {
        super::mount_frame::pump_bundled_comments(&inner);
    }
    if op_editor_ui::image_runtime::has_pending_decodes() {
        crate::repaint_coalescer::request();
    }
    // Arm the bundled-font gate BEFORE the first drain: the system-font query
    // below routinely completes before the network fetch, and detection is a
    // one-shot modal that would otherwise report every bundled family missing.
    if let Ok(mut b) = inner.try_borrow_mut() {
        b.host.begin_bundled_font_loading();
    }
    if !mode.library() {
        crate::web_fonts::drain_font_requests(&inner);
    }
    crate::web_fonts::drain_missing_fonts_detection(&inner);
    // Fetch the app-shipped design fonts the wasm bundle omits (async; releases
    // the gate above and repaints once every request has settled).
    crate::bundled_fonts_web::load_bundled_fonts_at_mount(&inner);
    // Re-register any user-imported fonts persisted in IndexedDB (async; repaints
    // when the read lands so their text re-shapes with the imported typeface).
    if !mode.library() {
        crate::web_fonts::load_imported_fonts_at_mount(&inner);
    }

    if !mode.library() {
        super::mount_daemon::start(&inner, &window, initial_credential_json).await;
    }

    let mut listeners: Vec<Listener> = Vec::new();
    let canvas_target: web_sys::EventTarget = canvas.clone().into();
    let win_target: web_sys::EventTarget = window.clone().into();

    // Accessibility DOM mirror (#57): delegated `focus` / `click` on the
    // hidden mirror container map a focused/activated mirror node back to a
    // host action (focus chat input, blur it on canvas/panel focus, …) then
    // repaint so the canvas reflects the screen-reader-driven change.
    let mirror_target = inner.try_borrow().ok().and_then(|b| {
        b.a11y
            .as_ref()
            .map(|m| -> web_sys::EventTarget { m.container().clone().into() })
    });
    if let Some(mirror_target) = mirror_target {
        // `focusin` bubbles (unlike `focus`), so a single delegated listener
        // on the container catches focus landing on any descendant node.
        {
            let inner = inner.clone();
            add_listener::<web_sys::FocusEvent, _, _>(
                &mirror_target,
                "focusin",
                &mut listeners,
                move |evt| {
                    dispatch_a11y_dom_event(&inner, evt.target(), true);
                },
            )?;
        }
        {
            let inner = inner.clone();
            add_listener::<MouseEvent, _, _>(
                &mirror_target,
                "click",
                &mut listeners,
                move |evt| {
                    dispatch_a11y_dom_event(&inner, evt.target(), false);
                },
            )?;
        }
    }

    let node_drag_pointer = super::node_drag_pointer::NodeDragPointer::install(
        &canvas_target,
        &win_target,
        &mut listeners,
    )?;
    // mousedown → press / right-press
    {
        let inner = inner.clone();
        let node_drag_pointer = node_drag_pointer.clone();
        add_listener::<MouseEvent, _, _>(
            &canvas_target,
            "mousedown",
            &mut listeners,
            move |evt| {
                use crate::event::pointer::{classify_mouse_press_button, MousePressAction};

                let action = classify_mouse_press_button(evt.button());
                if matches!(action, MousePressAction::Ignore) {
                    return;
                }
                if matches!(action, MousePressAction::MiddlePan) {
                    evt.prevent_default();
                }
                let Ok(mut b) = inner.try_borrow_mut() else {
                    return;
                };
                if (b.host.component_placement_captured() || b.host.prototype_link_captured())
                    && !matches!(action, MousePressAction::PrimaryPress)
                {
                    return;
                }
                if matches!(action, MousePressAction::MiddlePan)
                    && (b.host.gradient_endpoint_drag_captured()
                        || b.host.editor_state().svg_path_control_drag_active()
                        || op_editor_core::inner_shadow::shader_control_dragging(
                            b.host.editor_state(),
                        ))
                {
                    return;
                }
                b.host.set_modifier_shift(evt.shift_key());
                b.host.set_modifier_alt(evt.alt_key());
                b.host.set_modifier_direct_select(
                    (evt.meta_key() || evt.ctrl_key()) && !evt.alt_key(),
                );
                b.host.set_clocks(now_ms_perf(), now_unix_secs());
                let (w, h) = b.backend.logical_size();
                let offset = [evt.offset_x(), evt.offset_y()];
                node_drag_pointer.press(
                    evt.time_stamp(),
                    offset,
                    matches!(action, MousePressAction::PrimaryPress)
                        && evt.buttons() == 1
                        && !b.host.is_preview_active(),
                );
                let (x, y) = b.event_offset_to_logical(offset[0] as f32, offset[1] as f32);
                let gradient_point = node_drag_pointer
                    .gradient_press()
                    .map(|(px, py)| b.event_offset_to_logical(px, py));
                let run_settings_active = |ui: &op_editor_core::editor_ui_state::EditorUiState| {
                    ui.run_settings.visible(ui.parallel_agents_picker_open)
                };
                let run_settings_was_active = run_settings_active(&b.host.editor_state().editor_ui);
                let rail_menu_was_active = b.host.editor_rail_menu_active();
                let consumed = match action {
                    MousePressAction::PrimaryPress => {
                        b.host
                            .apply_press_with_gradient_point(x, y, w, h, gradient_point)
                    }
                    MousePressAction::MiddlePan => {
                        let started = b.host.apply_pan_press(x, y, w, h);
                        b.host.set_space_pan(started);
                        started
                    }
                    MousePressAction::ContextPress => b.host.apply_right_press(x, y, w, h),
                    MousePressAction::Ignore => false,
                };
                let canvas_control_pressed = b.host.prototype_link_captured()
                    || (matches!(action, MousePressAction::PrimaryPress)
                        && (b.host.editor_state().svg_path_control_drag_active()
                            || op_editor_core::inner_shadow::shader_control_dragging(
                                b.host.editor_state(),
                            )));
                if canvas_control_pressed {
                    if let Some(id) = node_drag_pointer.pointer_id() {
                        let _ = b.canvas.set_pointer_capture(id);
                    }
                }
                // Modal controls own focus, including an ignored press on a
                // disabled row. Canvas' default mousedown would blur the
                // semantic option or the search IME without a state change.
                let run_settings_owns_press = matches!(action, MousePressAction::PrimaryPress)
                    && (run_settings_was_active
                        || run_settings_active(&b.host.editor_state().editor_ui));
                let rail_menu_owns_press = matches!(
                    action,
                    MousePressAction::PrimaryPress | MousePressAction::ContextPress
                ) && (rail_menu_was_active
                    || b.host.editor_rail_menu_active());
                if run_settings_owns_press || rail_menu_owns_press || canvas_control_pressed {
                    evt.prevent_default();
                }
                if consumed {
                    crate::repaint_coalescer::request();
                }
                #[cfg(target_arch = "wasm32")]
                if b.daemon_bound() {
                    crate::web_shader_catalog::submit_copy(&inner, b.host.editor_state_mut());
                }
                // Release the borrow before draining: a Send / Stop / New Chat
                // button press raised a chat flag; an icon-picker Load-more
                // press queued a remote search. Both drains re-borrow `inner`
                // (mirrors the skia mount's post-press drain points).
                let daemon_bound = b.daemon_bound();
                drop(b);
                super::mount_daemon::drain_pointer(&inner);
                if daemon_bound {
                    crate::web_fonts::drain_font_requests(&inner);
                }
                crate::web_fonts::drain_missing_fonts_detection(&inner);
            },
        )?;
    }
    // Suppress browser's native context menu over the canvas so right-click
    // stays reserved for editor context menus.
    {
        add_listener::<MouseEvent, _, _>(
            &canvas_target,
            "contextmenu",
            &mut listeners,
            move |evt| {
                evt.prevent_default();
            },
        )?;
    }
    super::mount_canvas_motion::install(
        &inner,
        &canvas_target,
        &win_target,
        &node_drag_pointer,
        &mut listeners,
    )?;
    add_listener::<web_sys::Event, _, _>(&win_target, "fullscreenchange", &mut listeners, |_| {
        crate::repaint_coalescer::request();
    })?;
    // Window-level mouseup ends captured gestures even outside the canvas.
    {
        let inner = inner.clone();
        add_listener::<MouseEvent, _, _>(&win_target, "mouseup", &mut listeners, move |evt| {
            if evt.button() != 0 && evt.button() != 1 {
                return;
            }
            if evt.button() == 1 {
                evt.prevent_default();
            }
            let Ok(mut b) = inner.try_borrow_mut() else {
                if evt.button() == 0 {
                    node_drag_pointer.release();
                }
                return;
            };
            b.host.set_modifier_shift(evt.shift_key());
            b.host.set_modifier_alt(evt.alt_key());
            b.host.set_clocks(now_ms_perf(), now_unix_secs());
            let (w, h) = b.backend.logical_size();
            let white_drag = b.host.gradient_endpoint_drag_captured();
            let link = b.host.prototype_link_captured();
            let clear_move_cursor =
                evt.button() == 0 && (b.host.has_escaped_move_resize() || white_drag || link);
            if evt.button() == 0 {
                let bounds = b.canvas.get_bounding_client_rect();
                let client = [evt.client_x(), evt.client_y()];
                let origin = [bounds.left(), bounds.top()];
                let precise =
                    node_drag_pointer.release_sample(evt.time_stamp(), client, origin, link);
                node_drag_pointer.release();
                let (x, y) = b.event_offset_to_logical(
                    client[0] as f32 - origin[0] as f32,
                    client[1] as f32 - origin[1] as f32,
                );
                let (sx, sy) = precise.map_or((x, y), |(px, py)| b.event_offset_to_logical(px, py));
                if link {
                    b.host.update_prototype_link(sx, sy);
                } else if b.host.is_preview_active() {
                    b.host.preview_slideshow_release_point(x, y, w, h);
                } else {
                    if b.host.update_canvas_gradient_drag(sx, sy).is_none()
                        && !b.host.update_move_selection(sx, sy)
                        && !b.host.update_scale_gesture(sx, sy)
                        && !b.host.update_svg_path_control_drag(sx, sy)
                    {
                        b.host.update_rotation_drag(sx, sy);
                    }
                    b.host.update_slides_release_point(x, y, w, h);
                }
            } else if b.host.is_preview_active()
                || white_drag
                || link
                || b.host.editor_state().svg_path_control_drag_active()
                || b.host.component_placement_captured()
                || op_editor_core::inner_shadow::shader_control_dragging(b.host.editor_state())
            {
                return; // middle-button release does not end a captured primary gesture
            }
            let was_middle = evt.button() == 1;
            use op_editor_core::SlidesPanelTarget::{ExportAllSlides, ExportSelectedSlides};
            let slides_pdf = !was_middle
                && matches!(
                    b.host.editor_state().editor_ui.slides_panel.pressed,
                    Some(ExportAllSlides | ExportSelectedSlides),
                );
            if b.host.apply_release_with_viewport(w, h) {
                crate::repaint_coalescer::request();
            }
            if clear_move_cursor {
                let _ = b.canvas.style().remove_property("cursor");
            }
            if was_middle {
                b.host.set_space_pan(false);
            }
            let kit_io = b.daemon_bound()
                && b.host
                    .editor_state()
                    .editor_ui
                    .component_browser_kit_request
                    .is_some();
            let pen_pick = b.daemon_bound() && b.host.has_pending_web_pen_pick();
            if slides_pdf || kit_io || pen_pick {
                // The rail queues PDF on release, after the press drain.
                drop(b);
                if slides_pdf {
                    crate::dom_io::drain_pending_file_action(&inner);
                }
                if kit_io {
                    crate::dom_io::drain_pending_kit_io(&inner);
                }
                if pen_pick {
                    crate::dom_io::drain_pending_web_pen_pick(&inner);
                }
            }
        })?;
    }
    // wheel → pan / zoom
    {
        let inner = inner.clone();
        add_listener::<WheelEvent, _, _>(&canvas_target, "wheel", &mut listeners, move |evt| {
            evt.prevent_default();
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            let (w, h) = b.backend.logical_size();
            let (x, y) = b.event_offset_to_logical(evt.offset_x() as f32, evt.offset_y() as f32);
            let mut modifiers = op_editor_ui::Modifiers::empty();
            modifiers.set(op_editor_ui::Modifiers::SHIFT, evt.shift_key());
            modifiers.set(op_editor_ui::Modifiers::CTRL, evt.ctrl_key());
            modifiers.set(op_editor_ui::Modifiers::CMD, evt.meta_key());
            modifiers.set(op_editor_ui::Modifiers::ALT, evt.alt_key());
            let consumed = b.host.apply_browser_wheel(
                op_editor_ui::Point2D::new(x, y),
                op_editor_ui::Point2D::new(evt.delta_x() as f32, evt.delta_y() as f32),
                (w, h),
                evt.delta_mode(),
                modifiers,
            );
            if consumed {
                crate::repaint_coalescer::request();
            }
        })?;
    }
    // compositionstart/end → IME (#54). The hidden `ime` input captures the
    // composition (a `<canvas>` can't); on commit, `apply_ime` routes the
    // string through `apply_text` into whichever field owns the keyboard.
    // `compositionstart` clears the throwaway buffer so it never accumulates;
    // the commit is read from the event's `data`, never the input value.
    if let Some(ime_target) = inner.try_borrow().ok().and_then(|b| {
        b.ime
            .as_ref()
            .map(|i| -> web_sys::EventTarget { i.input().clone().into() })
    }) {
        {
            let inner = inner.clone();
            add_listener::<web_sys::CompositionEvent, _, _>(
                &ime_target,
                "compositionstart",
                &mut listeners,
                move |_evt| {
                    if let Ok(b) = inner.try_borrow() {
                        if let Some(ime) = b.ime.as_ref() {
                            ime.begin_composition();
                        }
                    }
                },
            )?;
        }
        {
            let inner = inner.clone();
            add_listener::<web_sys::CompositionEvent, _, _>(
                &ime_target,
                "compositionend",
                &mut listeners,
                move |evt| {
                    let Ok(mut b) = inner.try_borrow_mut() else {
                        return;
                    };
                    b.host.set_clocks(now_ms_perf(), now_unix_secs());
                    let search_commit = b
                        .ime
                        .as_ref()
                        .and_then(|ime| ime.finish_editor_search_composition());
                    if search_commit == Some(false) {
                        return;
                    }
                    let committed = evt.data().unwrap_or_default();
                    let ime_evt = crate::event::ime::composition_end(committed);
                    let consumed = b.host.apply_ime(&ime_evt);
                    if search_commit.is_none() {
                        if let Some(ime) = b.ime.as_ref() {
                            ime.clear();
                        }
                    }
                    if consumed {
                        crate::repaint_coalescer::request();
                    }
                },
            )?;
        }
        // beforeinput → the text that never opens a composition. CJK
        // punctuation (《 》 【 】 —— ……) is resolved by the IME the instant
        // the key is pressed, so `compositionend` never fires for it and the
        // raw `keydown` carries the untransformed key, not what the IME
        // produced. This is the only path that sees the real character; the
        // `keydown` handler yields its text branch while this input owns
        // focus so the two never both type.
        {
            let inner = inner.clone();
            add_listener::<web_sys::InputEvent, _, _>(
                &ime_target,
                "beforeinput",
                &mut listeners,
                move |evt| {
                    let Some(text) = crate::event::ime::beforeinput_text(
                        &evt.input_type(),
                        evt.data().as_deref(),
                        evt.is_composing(),
                    ) else {
                        return;
                    };
                    let Ok(mut b) = inner.try_borrow_mut() else {
                        return;
                    };
                    b.host.set_clocks(now_ms_perf(), now_unix_secs());
                    let consumed = b.host.apply_paste_text(&text);
                    // The buffer is a throwaway: never read, always cleared,
                    // so it cannot accumulate across keystrokes.
                    if let Some(ime) = b.ime.as_ref() {
                        if ime.is_editor_search() {
                            evt.prevent_default();
                        } else {
                            ime.clear();
                        }
                    }
                    if consumed {
                        crate::repaint_coalescer::request();
                    }
                    // Enter is not an `insertText`, but a send can still be
                    // queued by a field reacting to the inserted text.
                    drop(b);
                    super::mount_daemon::drain_text(&inner);
                },
            )?;
        }
    }
    super::mount_keyboard::register_keyboard_listeners(&inner, &win_target, &mut listeners)?;

    {
        let inner = inner.clone();
        let window_for_resize = window.clone();
        add_listener::<web_sys::Event, _, _>(&win_target, "resize", &mut listeners, move |_evt| {
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            match b.resize_to_window(&window_for_resize) {
                Ok(true) => crate::repaint_coalescer::request(),
                Ok(false) => {}
                Err(err) => web_sys::console::error_1(&err),
            }
        })?;
    }

    crate::dom_io::register_io_listeners(&inner, &canvas, &win_target, &mut listeners)?;
    if mode.library() {
        let teardown = inner.clone();
        add_listener::<web_sys::Event, _, _>(
            &win_target,
            "beforeunload",
            &mut listeners,
            move |evt| {
                if teardown.try_borrow().is_ok_and(|b| {
                    b.host
                        .editor_state()
                        .bundled_comment_status()
                        .is_some_and(|status| status.has_unsaved_edits())
                }) {
                    evt.prevent_default();
                }
            },
        )?;
        let inner = inner.clone();
        add_listener::<web_sys::Event, _, _>(&win_target, "focus", &mut listeners, move |_| {
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            let state = b.host.editor_state_mut();
            if !state
                .bundled_comment_status()
                .is_some_and(|status| status.has_unsaved_edits())
            {
                state.request_bundled_comment_refresh();
                crate::repaint_coalescer::request();
            }
        })?;
    }

    // Retain the shell + its listeners for the page lifetime. (A future
    // WebShell-style handle can own these for explicit teardown; leaking keeps
    // the CanvasKit surface + DOM closures alive for now.)
    std::mem::forget(inner);
    std::mem::forget(listeners);
    Ok(())
}
