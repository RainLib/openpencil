//! P1 document motion in Preview: the session glue around jian-core's
//! motion triggers (mount, in-view, transitions, the switch tween), which
//! run against the Preview scene and timeline.

use jian_core::Runtime;
use jian_ops_schema::motion::{MotionPreference, MotionTrigger};
use op_editor_ui::layout_scene::LayoutScene;
use op_editor_ui::shader_clock::{begin_playback_sample, PlaybackSampleScope};

pub(crate) fn has_in_view_animations(runtime: &Runtime) -> bool {
    runtime.document.as_ref().is_some_and(|document| {
        document.tree.nodes.values().any(|node| {
            node.schema
                .motion_declarations()
                .1
                .is_some_and(|declarations| {
                    declarations
                        .iter()
                        .any(|animation| animation.trigger == MotionTrigger::InView)
                })
        })
    })
}

impl crate::session::PreviewSession {
    pub fn set_motion_preference(&mut self, host: MotionPreference) {
        self.host_motion_preference = host;
        let lifecycle_started = self.motion.lifecycle_started();
        self.animation.clear();
        self.motion.reset_screen();
        self.motion
            .set_initial_lifecycle_values(&self.runtime, &self.scene, &self.animation);
        if lifecycle_started {
            self.begin_lifecycle_at(self.last_now_ms);
        }
    }

    /// Replay authored motion on the current screen while retaining the
    /// route, scroll position and interactive state.
    pub fn replay_motion(&mut self, host_now_ms: u64) {
        self.set_now_ms(host_now_ms);
        self.animation.clear();
        self.motion.reset_screen();
        self.begin_lifecycle_at(self.last_now_ms);
        let scene = self.overlay_runtime_state_without_animation(&self.scene);
        self.observe_motion(&scene);
    }

    pub fn effective_motion_preference(&self) -> MotionPreference {
        let document = self
            .reset_seed
            .document
            .motion
            .unwrap_or(MotionPreference::Full);
        document.more_reduced(self.host_motion_preference)
    }

    pub(crate) fn start_mount_animations(&self, now_ms: u64) {
        self.motion.start_mount_animations(
            &self.runtime,
            &self.scene,
            &self.animation,
            self.effective_motion_preference(),
            now_ms,
        );
    }

    /// Admit lifecycle animations only after the host has put the preview on
    /// its steady surface. Before this edge, lifecycle declarations paint at
    /// their first keyframe and in-view observation is disabled.
    pub fn begin_lifecycle(&mut self, host_now_ms: u64) {
        self.debug.note_host_time(host_now_ms);
        self.begin_lifecycle_at(self.logical_frame_time(host_now_ms));
    }

    pub(crate) fn begin_lifecycle_at(&mut self, now_ms: u64) {
        if !self.motion.begin_lifecycle() {
            return;
        }
        self.last_now_ms = now_ms;
        self.playback_started_ms = Some(now_ms);
        self.motion
            .set_initial_lifecycle_values(&self.runtime, &self.scene, &self.animation);
        self.start_mount_animations(now_ms);
        let scene = self.overlay_runtime_state_without_animation(&self.scene);
        self.motion.observe_toggle_progress(
            &self.runtime,
            &scene,
            &self.animation,
            self.effective_motion_preference(),
            now_ms,
        );
    }

    /// Elapsed time since this screen mounted, measured on the same logical
    /// clock that drives its vector entrance and the screen transition.
    pub(crate) fn shader_sample_ms(&self, now_ms: u64) -> u64 {
        if self.effective_motion_preference() == MotionPreference::Reduced {
            return 0;
        }
        self.playback_started_ms
            .map_or(0, |started| now_ms.saturating_sub(started))
    }

    pub(crate) fn begin_shader_sample(&self) -> PlaybackSampleScope {
        let advancing = self.playback_started_ms.is_some()
            && !self.debug.is_paused()
            && self.effective_motion_preference() == MotionPreference::Full;
        begin_playback_sample(self.shader_sample_ms(self.last_now_ms), advancing)
    }

    pub(crate) fn scene_motion_needs_overlay(&self) -> bool {
        // In-view observation can start the first track on an otherwise
        // static page, even when its first keyframe equals the authored pose.
        self.animation.has_visual_state()
            || (self.has_in_view_animations && self.motion.lifecycle_started())
    }

    pub(crate) fn observe_motion(&self, scene: &LayoutScene) {
        if !self.motion.lifecycle_started() {
            return;
        }
        let effective = self.effective_motion_preference();
        self.motion.observe_transitions(
            &self.runtime,
            scene,
            &self.animation,
            effective,
            self.last_now_ms,
        );
        self.motion.observe_toggle_progress(
            &self.runtime,
            scene,
            &self.animation,
            effective,
            self.last_now_ms,
        );
        self.motion.observe_in_view(
            &self.runtime,
            scene,
            &self.animation,
            effective,
            self.last_now_ms,
        );
    }

    /// Re-read switch `checked` after runtime input so the intrinsic
    /// toggle tween starts at the event timestamp, not the next paint.
    pub(crate) fn sync_toggle_progress(&self) {
        if !self.has_switch_widgets || !self.motion.lifecycle_started() {
            return;
        }
        let scene = self.overlay_runtime_state_without_animation(&self.scene);
        self.motion.observe_toggle_progress(
            &self.runtime,
            &scene,
            &self.animation,
            self.effective_motion_preference(),
            self.last_now_ms,
        );
    }
}
