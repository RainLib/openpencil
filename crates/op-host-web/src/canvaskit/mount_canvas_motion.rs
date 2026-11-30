//! Canvas drag motion, retained tool cursors and window-focus cancellation.
use super::{inner::CkInner, node_drag_pointer::NodeDragPointer};
use crate::listener::{add_listener, now_ms_perf, now_unix_secs, Listener};
use op_editor_ui::widgets::property_panel_inner_shadow as effects;
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::{Event, EventTarget, MouseEvent, PointerEvent};

pub(super) fn install(
    inner: &Rc<RefCell<CkInner>>,
    canvas_target: &EventTarget,
    win_target: &EventTarget,
    node_drag_pointer: &Rc<NodeDragPointer>,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    // mousemove → cursor move / drag
    {
        let inner = Rc::clone(inner);
        let node_drag_pointer = Rc::clone(node_drag_pointer);
        let tooltip_wake = crate::tooltip_pump::Wake::default();
        add_listener::<MouseEvent, _, _>(canvas_target, "mousemove", listeners, move |evt| {
            {
                let Ok(mut b) = inner.try_borrow_mut() else {
                    return;
                };
                b.host.set_modifier_shift(evt.shift_key());
                b.host.set_modifier_alt(evt.alt_key());
                b.host.set_modifier_direct_select(
                    (evt.meta_key() || evt.ctrl_key()) && !evt.alt_key(),
                );
                b.host.set_clocks(now_ms_perf(), now_unix_secs());
                let offset = [evt.offset_x(), evt.offset_y()];
                let (x, y) = b.event_offset_to_logical(offset[0] as f32, offset[1] as f32);
                if evt.buttons() & 1 == 0 && effects::finish_shader_gesture(&mut b.host) {
                    crate::repaint_coalescer::request();
                }
                if evt.buttons() & 1 == 0 && b.host.cancel_component_placement() {
                    crate::repaint_coalescer::request();
                }
                if evt.buttons() & 1 == 0 && b.host.lose_prototype_link_capture() {
                    crate::repaint_coalescer::request();
                }
                let link = b.host.prototype_link_captured();
                let (drag, hover) = if evt.buttons() == 0 {
                    (
                        None,
                        node_drag_pointer.gradient_hover(evt.time_stamp(), offset),
                    )
                } else {
                    (
                        node_drag_pointer.move_point(evt.time_stamp(), offset, evt.buttons(), link),
                        None,
                    )
                };
                let drag = drag.map(|(px, py)| b.event_offset_to_logical(px, py));
                let hover = hover.map(|(px, py)| b.event_offset_to_logical(px, py));
                let (x, y) = if link { drag.unwrap_or((x, y)) } else { (x, y) };
                let moved = b.host.apply_cursor_move_with_drag_point(x, y, drag, hover);
                if moved {
                    crate::repaint_coalescer::request();
                }
                let cursor = if b.host.prototype_link_captured() {
                    b.host.selection_transform_cursor_css(x, y, hover)
                } else if b.host.component_placement_captured() {
                    "default"
                } else {
                    let cursor = b.host.motion_timeline_cursor_css(x, y);
                    if cursor.is_empty() {
                        b.host.selection_transform_cursor_css(x, y, hover)
                    } else {
                        cursor
                    }
                };
                let style = b.canvas.style();
                if style.get_property_value("cursor").ok().as_deref() != Some(cursor) {
                    let _ = style.set_property("cursor", cursor);
                }
            }
            // Landing on a top-bar button owes a repaint once its
            // tooltip's dwell expires, and no further DOM event is
            // coming to carry it. Arm the deadline after the borrow
            // is released so it can read the host it just updated.
            tooltip_wake.ensure(&inner);
        })?;
    }
    {
        let inner = Rc::clone(inner);
        let signal = Rc::clone(node_drag_pointer);
        add_listener::<PointerEvent, _, _>(
            canvas_target,
            "lostpointercapture",
            listeners,
            move |e| {
                if signal.pointer_id() == Some(e.pointer_id()) {
                    if let Ok(mut b) = inner.try_borrow_mut() {
                        // A regular pointer-up also drops browser capture.
                        // Leave its compatibility mouseup to use the final point.
                        if e.buttons() & 1 != 0
                            && (b.host.lose_prototype_link_capture()
                                | b.host.cancel_scale_gesture()
                                | b.host.finish_rotation_drag())
                        {
                            crate::repaint_coalescer::request();
                        }
                        if effects::finish_shader_gesture(&mut b.host) {
                            crate::repaint_coalescer::request();
                        }
                    }
                }
            },
        )?;
    }
    {
        let inner = Rc::clone(inner);
        add_listener::<MouseEvent, _, _>(canvas_target, "mouseleave", listeners, move |_| {
            if let Ok(mut b) = inner.try_borrow_mut() {
                if b.host.clear_canvas_gradient_hover() | b.host.cancel_component_placement() {
                    crate::repaint_coalescer::request();
                }
            }
        })?;
    }
    // Scale and rotation capture end on a lifecycle cancellation.
    // The established Move and gradient paths still end on blur.
    let inner = Rc::clone(inner);
    let closure: Closure<dyn FnMut(JsValue)> = Closure::new(move |raw: JsValue| {
        let Ok(mut b) = inner.try_borrow_mut() else {
            return;
        };
        let mut repaint = b.host.lose_prototype_link_capture()
            | b.host.cancel_component_placement()
            | b.host.cancel_scale_gesture()
            | b.host.finish_rotation_drag()
            | b.host.finish_svg_path_control_drag()
            | effects::cancel_shader_gesture(&mut b.host);
        if raw
            .dyn_ref::<Event>()
            .is_some_and(|event| event.type_() == "blur")
        {
            repaint |= b.host.cancel_canvas_gradient_interaction() | b.host.cancel_move_selection();
        }
        if repaint {
            crate::repaint_coalescer::request();
        }
    });
    let callback = closure.as_ref().unchecked_ref();
    for event in ["blur", "pointercancel", "pagehide"] {
        win_target.add_event_listener_with_callback(event, callback)?;
    }
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.add_event_listener_with_callback("visibilitychange", callback)?;
    }
    listeners.push(Listener { closure });
    Ok(())
}
