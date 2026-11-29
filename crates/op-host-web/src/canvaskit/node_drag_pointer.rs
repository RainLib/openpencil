//! Pair a mouse PointerEvent with its compatibility MouseEvent.
//! Pointer moves carry fractions on high-DPI displays. The compatibility
//! events still own selection and dispatch, so no gesture runs twice.

use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{EventTarget, PointerEvent};

use crate::listener::{add_listener, Listener};

// web-sys inherits the legacy integer offset getters from MouseEvent.
// A real PointerEvent exposes fractional offsets in browsers supporting them.
#[wasm_bindgen]
extern "C" {
    type PointerOffsets;
    #[wasm_bindgen(method, getter, structural, js_name = offsetX)]
    fn fractional_x(this: &PointerOffsets) -> f64;
    #[wasm_bindgen(method, getter, structural, js_name = offsetY)]
    fn fractional_y(this: &PointerOffsets) -> f64;
    #[wasm_bindgen(method, getter, structural, js_name = clientX)]
    fn client_x(this: &PointerOffsets) -> f64;
    #[wasm_bindgen(method, getter, structural, js_name = clientY)]
    fn client_y(this: &PointerOffsets) -> f64;
}

#[derive(Clone, Copy)]
struct Sample {
    time: f64,
    pointer: i32,
    offset: [f64; 2],
}

impl Sample {
    fn from_event(event: &PointerEvent, client: bool) -> Option<Self> {
        if !event.is_trusted() || !event.is_primary() || event.pointer_type() != "mouse" {
            return None;
        }
        let exact = event.unchecked_ref::<PointerOffsets>();
        Some(Self {
            time: event.time_stamp(),
            pointer: event.pointer_id(),
            offset: if client {
                [exact.client_x(), exact.client_y()]
            } else {
                [exact.fractional_x(), exact.fractional_y()]
            },
        })
    }

    fn matches(self, time: f64, legacy: [i32; 2]) -> bool {
        self.time == time
            && self
                .offset
                .into_iter()
                .zip(legacy)
                .all(|(px, int)| (px - f64::from(int)).abs() <= 1.0)
    }
}

#[derive(Default)]
pub(super) struct NodeDragPointer {
    down: Cell<Option<Sample>>,
    step: Cell<Option<Sample>>,
    up: Cell<Option<Sample>>,
    origin: Cell<Option<(Sample, [i32; 2])>>,
}

impl NodeDragPointer {
    pub(super) fn install(
        target: &EventTarget,
        window: &EventTarget,
        listeners: &mut Vec<Listener>,
    ) -> Result<Rc<Self>, JsValue> {
        let signal = Rc::new(Self::default());
        let press = signal.clone();
        add_listener::<PointerEvent, _, _>(target, "pointerdown", listeners, move |e| {
            if e.button() == 0 && e.buttons() == 1 {
                press.down.set(Sample::from_event(&e, false));
            }
        })?;
        let motion = signal.clone();
        add_listener::<PointerEvent, _, _>(target, "pointermove", listeners, move |e| {
            if e.buttons() == 0 || (motion.origin.get().is_some() && e.buttons() == 1) {
                motion.step.set(Sample::from_event(&e, false));
            }
        })?;
        let release = signal.clone();
        add_listener::<PointerEvent, _, _>(window, "pointerup", listeners, move |e| {
            if e.button() == 0 && release.origin.get().is_some() {
                release.up.set(Sample::from_event(&e, true));
            }
        })?;
        Ok(signal)
    }

    /// Raw hit for the gradient only. Existing Move/Scale capture still
    /// starts at the compatibility offset and follows precise relative travel.
    pub(super) fn gradient_press(&self) -> Option<(f32, f32)> {
        let [x, y] = self.origin.get()?.0.offset;
        Some((x as f32, y as f32))
    }

    pub(super) fn pointer_id(&self) -> Option<i32> {
        self.origin.get().map(|(sample, _)| sample.pointer)
    }

    pub(super) fn gradient_hover(&self, time: f64, legacy: [i32; 2]) -> Option<(f32, f32)> {
        let sample = self
            .step
            .take()
            .filter(|sample| sample.matches(time, legacy))?;
        Some((sample.offset[0] as f32, sample.offset[1] as f32))
    }

    pub(super) fn press(&self, time: f64, legacy: [i32; 2], primary_editor_press: bool) {
        let down = self.down.take();
        self.step.set(None);
        self.up.set(None);
        self.origin.set(
            down.filter(|p| primary_editor_press && p.matches(time, legacy))
                .map(|p| (p, legacy)),
        );
    }

    #[cfg(test)]
    fn moved(&self, time: f64, legacy: [i32; 2], buttons: u16) -> Option<(f32, f32)> {
        self.move_point(time, legacy, buttons, false)
    }

    pub(super) fn move_point(
        &self,
        time: f64,
        legacy: [i32; 2],
        buttons: u16,
        absolute: bool,
    ) -> Option<(f32, f32)> {
        let next = self.step.take()?;
        let (start, anchor) = self.origin.get()?;
        if buttons != 1 || next.pointer != start.pointer || !next.matches(time, legacy) {
            return None;
        }
        Some(if absolute {
            (next.offset[0] as f32, next.offset[1] as f32)
        } else {
            relative_to_press(anchor, start.offset, next.offset)
        })
    }

    #[cfg(test)]
    fn release_point(
        &self,
        time: f64,
        legacy_client: [i32; 2],
        canvas_origin: [f64; 2],
    ) -> Option<(f32, f32)> {
        self.release_sample(time, legacy_client, canvas_origin, false)
    }

    /// Prototype drop targets use absolute paint coordinates. Move, Scale
    /// and Gradient keep the existing press-relative fractional travel.
    pub(super) fn release_sample(
        &self,
        time: f64,
        legacy_client: [i32; 2],
        canvas_origin: [f64; 2],
        absolute: bool,
    ) -> Option<(f32, f32)> {
        let end = self.up.take()?;
        let (start, anchor) = self.origin.get()?;
        if end.pointer != start.pointer || !end.matches(time, legacy_client) {
            return None;
        }
        let local = [
            end.offset[0] - canvas_origin[0],
            end.offset[1] - canvas_origin[1],
        ];
        Some(if absolute {
            (local[0] as f32, local[1] as f32)
        } else {
            relative_to_press(anchor, start.offset, local)
        })
    }

    pub(super) fn release(&self) {
        self.step.set(None);
        self.up.set(None);
        self.origin.set(None);
    }
}

fn relative_to_press(anchor: [i32; 2], start: [f64; 2], local: [f64; 2]) -> (f32, f32) {
    // Keep the original legacy hit-test point. Moves and releases from the
    // same position must use the same fractional displacement from that press.
    let project = |i: usize| (f64::from(anchor[i]) + local[i] - start[i]) as f32;
    (project(0), project(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(time: f64, id: i32, offset: [f64; 2]) -> Sample {
        Sample {
            time,
            pointer: id,
            offset,
        }
    }

    #[test]
    fn retains_motion_between_identical_legacy_offsets_without_rebasing_press() {
        let cursor = NodeDragPointer::default();
        cursor.down.set(Some(sample(5.0, 1, [819.25, 640.5])));
        cursor.press(5.0, [819, 641], true);
        cursor.step.set(Some(sample(6.0, 1, [823.5, 640.5])));
        assert_eq!(cursor.moved(6.0, [824, 641], 1), Some((823.25, 641.0)));
        cursor.step.set(Some(sample(7.0, 1, [824.25, 640.5])));
        assert_eq!(cursor.moved(7.0, [824, 641], 1), Some((824.0, 641.0)));
    }

    #[test]
    fn gradient_samples_are_absolute_but_shared_drag_travel_is_still_relative() {
        let cursor = NodeDragPointer::default();
        cursor.step.set(Some(sample(1.0, 1, [503.5, 410.25])));
        assert_eq!(
            cursor.gradient_hover(1.0, [504, 410]),
            Some((503.5, 410.25))
        );
        cursor.down.set(Some(sample(2.0, 1, [503.5, 410.25])));
        cursor.press(2.0, [504, 410], true);
        assert_eq!(cursor.gradient_press(), Some((503.5, 410.25)));
        cursor.step.set(Some(sample(3.0, 1, [516.5, 415.0])));
        assert_eq!(cursor.moved(3.0, [517, 415], 1), Some((517.0, 414.75)));
        cursor.up.set(Some(sample(4.0, 1, [526.5, 435.0])));
        assert_eq!(
            cursor.release_point(4.0, [527, 435], [10.0, 20.0]),
            Some((517.0, 414.75))
        );
        cursor.release();
        assert_eq!(cursor.gradient_press(), None);
    }

    #[test]
    fn stale_mixed_pointer_and_non_editor_inputs_use_legacy_path() {
        let cursor = NodeDragPointer::default();
        cursor.down.set(Some(sample(2.0, 1, [4.0, 8.0])));
        cursor.press(2.0, [4, 8], true);
        cursor.step.set(Some(sample(3.0, 1, [5.5, 8.0])));
        assert_eq!(cursor.moved(4.0, [6, 8], 1), None);
        cursor.step.set(Some(sample(5.0, 2, [7.5, 8.0])));
        assert_eq!(cursor.moved(5.0, [8, 8], 1), None);
        cursor.step.set(Some(sample(6.0, 1, [8.5, 8.0])));
        assert_eq!(cursor.moved(6.0, [9, 8], 3), None);
        cursor.release();
        cursor.step.set(Some(sample(7.0, 1, [9.5, 8.0])));
        assert_eq!(cursor.moved(7.0, [10, 8], 1), None);
        cursor.down.set(Some(sample(8.0, 1, [4.0, 8.0])));
        cursor.press(8.0, [4, 8], false);
        assert!(cursor.origin.get().is_none());
    }

    #[test]
    fn scaled_drag_release_matches_precise_hold_and_accepts_outside_canvas() {
        let cursor = NodeDragPointer::default();
        cursor.down.set(Some(sample(2.0, 1, [10.25, 30.75])));
        cursor.press(2.0, [10, 31], true);
        cursor.step.set(Some(sample(3.0, 1, [68.5, 31.5])));
        let held = cursor.moved(3.0, [69, 32], 1);
        assert_eq!(held, Some((68.25, 31.75)));
        cursor.up.set(Some(sample(4.0, 1, [108.5, 83.5])));
        assert_eq!(cursor.release_point(4.0, [108, 83], [40.0, 52.0]), held);
        cursor.up.set(Some(sample(5.0, 1, [-19.25, 102.25])));
        assert_eq!(
            cursor.release_point(5.0, [-19, 102], [40.0, 52.0]),
            Some((-59.5, 50.5))
        );
        cursor.release();
        assert_eq!(cursor.release_point(6.0, [0, 0], [0.0, 0.0]), None);
    }

    #[test]
    fn prototype_pointer_samples_use_absolute_painted_target_space() {
        let cursor = NodeDragPointer::default();
        cursor.down.set(Some(sample(2.0, 1, [10.25, 30.75])));
        cursor.press(2.0, [10, 31], true);
        cursor.step.set(Some(sample(3.0, 1, [68.5, 31.5])));
        let held = cursor.move_point(3.0, [69, 32], 1, true);
        assert_eq!(held, Some((68.5, 31.5)));
        cursor.up.set(Some(sample(4.0, 1, [108.5, 83.5])));
        assert_eq!(
            cursor.release_sample(4.0, [108, 83], [40.0, 52.0], true),
            held
        );
    }
}
