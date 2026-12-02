//! Frame clock for animated SkSL shader fills (issue #255).
//!
//! A shader fill that declares `uniform float time;` (or `half time`) gets
//! the elapsed seconds bound to it on every canvas frame, the same way the
//! scene builder binds `size`; an authored `time` value is overridden.
//!
//! The clock is paint-scoped rather than threaded through `PaintCx`: a host
//! opens a [`FrameScope`] around its canvas paint. Preview or motion export
//! can override that ambient clock with a playback sample. Static export,
//! screenshots, and thumbnails paint without a clock and bind `time = 0`.
//! The host scope records whether a live shader was drawn, so it can keep
//! requesting frames and the native pan cache can stand aside.

use std::cell::Cell;

/// Frame interval requested while an animated shader is on screen.
pub const ANIMATED_SHADER_FRAME_MS: u64 = 16;

thread_local! {
    /// Seconds bound to `time` for the frame in progress; `None` outside a
    /// host frame (exports).
    static FRAME_TIME_S: Cell<Option<f32>> = const { Cell::new(None) };
    static PLAYBACK_SAMPLE: Cell<Option<PlaybackSample>> = const { Cell::new(None) };
    /// Host clock at the first frame, so `time` starts near zero and keeps
    /// f32 precision however large the host's millisecond clock is.
    static EPOCH_MS: Cell<Option<u64>> = const { Cell::new(None) };
    /// An animated shader was painted in the frame in progress.
    static PAINTED: Cell<bool> = const { Cell::new(false) };
    /// The last completed frame painted an animated shader.
    static ON_SCREEN: Cell<bool> = const { Cell::new(false) };
}

/// One host canvas frame. Dropping it publishes whether an animated shader
/// was painted and restores the previous (normally absent) clock.
pub struct FrameScope {
    previous: Option<f32>,
}

/// Open a host frame at host clock `now_ms`.
pub fn begin_frame(now_ms: u64) -> FrameScope {
    let epoch = EPOCH_MS.with(|epoch| *epoch.get().get_or_insert(now_ms));
    EPOCH_MS.with(|cell| cell.set(Some(epoch)));
    let seconds = sample_seconds(now_ms.saturating_sub(epoch));
    PAINTED.with(|painted| painted.set(false));
    FrameScope {
        previous: FRAME_TIME_S.with(|time| time.replace(Some(seconds))),
    }
}

impl Drop for FrameScope {
    fn drop(&mut self) {
        ON_SCREEN.with(|on| on.set(PAINTED.with(Cell::get)));
        FRAME_TIME_S.with(|time| time.set(self.previous));
    }
}

/// Convert the integer millisecond sample shared by vector tracks and
/// exporters into the shader's seconds uniform.
pub fn sample_seconds(time_ms: u64) -> f32 {
    (time_ms as f64 / 1000.0) as f32
}

#[derive(Clone, Copy)]
struct PlaybackSample {
    seconds: f32,
    advancing: bool,
}

/// Scoped playback time overriding both ambient and timeline-only fills.
/// An advancing sample can request host frames. A paused, outgoing, or
/// offline sample never schedules frames of its own.
#[must_use = "the scope holds the playback sample until dropped"]
pub struct PlaybackSampleScope(Option<PlaybackSample>);

pub fn begin_playback_sample(time_ms: u64, advancing: bool) -> PlaybackSampleScope {
    let sample = PlaybackSample {
        seconds: sample_seconds(time_ms),
        advancing,
    };
    PlaybackSampleScope(PLAYBACK_SAMPLE.with(|time| time.replace(Some(sample))))
}

impl Drop for PlaybackSampleScope {
    fn drop(&mut self) {
        PLAYBACK_SAMPLE.with(|time| time.set(self.0));
    }
}

/// Paint an offline sample without changing the host clock or wake state.
pub fn with_sample_time<T>(time_ms: u64, paint: impl FnOnce() -> T) -> T {
    let _sample = begin_playback_sample(time_ms, false);
    paint()
}

/// A timeline-only shader stays at its first frame in the idle editor.
/// An explicit playback sample uses the same time as an ambient shader.
pub(crate) fn bind_sample_time(sksl: &str) -> Option<f32> {
    bind(sksl, false)
}

/// The value to bind to `time` for `sksl`, or `None` when the program has
/// no `time` uniform. Marks the frame as animated when time is advancing.
pub fn bind_time(sksl: &str) -> Option<f32> {
    bind(sksl, true)
}

fn bind(sksl: &str, ambient: bool) -> Option<f32> {
    if !declares_time_uniform(sksl) {
        return None;
    }
    let frame_time = FRAME_TIME_S.with(Cell::get);
    let sample = PLAYBACK_SAMPLE.with(Cell::get);
    if frame_time.is_some() && sample.map_or(ambient, |sample| sample.advancing) {
        PAINTED.with(|painted| painted.set(true));
    }
    Some(
        sample
            .map(|sample| sample.seconds)
            .or(frame_time.filter(|_| ambient))
            .unwrap_or(0.0),
    )
}

/// Whether the last completed host frame painted an animated shader.
pub fn animated_shader_on_screen() -> bool {
    ON_SCREEN.with(Cell::get)
}

/// Detect a live shader in a speculative raster without counting the raster as
/// presented. The caller discards it when animated and paints the live view.
pub fn probe_detached_paint<T>(paint: impl FnOnce() -> T) -> (T, bool) {
    struct RestorePainted(bool);
    impl Drop for RestorePainted {
        fn drop(&mut self) {
            PAINTED.with(|painted| painted.set(self.0));
        }
    }
    let _restore = RestorePainted(PAINTED.with(|painted| painted.replace(false)));
    (paint(), PAINTED.with(Cell::get))
}

/// `uniform float time;` / `uniform half time;` anywhere in the source.
pub fn declares_time_uniform(sksl: &str) -> bool {
    let mut tokens = sksl
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|token| !token.is_empty());
    let mut window = [
        tokens.next().unwrap_or_default(),
        tokens.next().unwrap_or_default(),
    ];
    tokens.any(|token| {
        let matched =
            window[0] == "uniform" && matches!(window[1], "float" | "half") && token == "time";
        window = [window[1], token];
        matched
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANIMATED: &str = "uniform float2 size;\nuniform half time;\nhalf4 main(float2 p) { return half4(sin(time)); }";

    #[test]
    fn discarded_capture_cannot_mark_an_offscreen_shader_as_presented() {
        let frame = begin_frame(200);
        let (_, animated) = probe_detached_paint(|| bind_time(ANIMATED));
        assert!(animated);
        drop(frame);
        assert!(!animated_shader_on_screen());

        let frame = begin_frame(300);
        bind_time(ANIMATED);
        let (_, animated) = probe_detached_paint(|| {});
        assert!(!animated);
        drop(frame);
        assert!(animated_shader_on_screen());
    }

    #[test]
    fn timeline_only_shaders_ignore_idle_redraws_and_sample_export_time() {
        let frame = begin_frame(12_000);
        assert_eq!(bind_sample_time(ANIMATED), Some(0.0));
        with_sample_time(2180, || assert_eq!(bind_sample_time(ANIMATED), Some(2.18)));
        assert_eq!(bind_sample_time(ANIMATED), Some(0.0));
        drop(frame);
        assert!(!animated_shader_on_screen());
    }

    #[test]
    fn only_a_declared_time_uniform_is_bound() {
        assert!(declares_time_uniform(ANIMATED));
        assert!(declares_time_uniform("uniform float time;"));
        assert!(!declares_time_uniform(
            "uniform float timeScale; float time = 1.0;"
        ));
        assert_eq!(bind_time("half4 main(float2 p) { return half4(1); }"), None);
    }

    #[test]
    fn nested_playback_samples_restore_the_clock_and_only_live_paint_wakes() {
        {
            let _frame = begin_frame(9_000);
            let _paused = begin_playback_sample(120, false);
            assert_eq!(bind_time(ANIMATED), Some(0.12));
            with_sample_time(500, || {
                assert_eq!(bind_sample_time(ANIMATED), Some(0.5));
            });
            assert_eq!(bind_sample_time(ANIMATED), Some(0.12));
        }
        assert!(!animated_shader_on_screen());
        {
            let _frame = begin_frame(10_000);
            {
                let _playing = begin_playback_sample(250, true);
                assert_eq!(bind_sample_time(ANIMATED), Some(0.25));
            }
            assert_eq!(bind_sample_time(ANIMATED), Some(0.0));
        }
        assert!(animated_shader_on_screen());
    }

    #[test]
    fn exports_render_at_time_zero_and_frames_advance_the_clock() {
        // No host frame: deterministic export.
        assert_eq!(bind_time(ANIMATED), Some(0.0));
        {
            let _frame = begin_frame(10_000);
            assert_eq!(bind_time(ANIMATED), Some(0.0));
        }
        assert!(animated_shader_on_screen());
        {
            let _frame = begin_frame(12_500);
            assert_eq!(bind_time(ANIMATED), Some(2.5));
        }
        // A frame that paints no animated shader clears the flag, and the
        // clock is gone again outside the frame.
        {
            let _frame = begin_frame(13_000);
        }
        assert!(!animated_shader_on_screen());
        assert_eq!(bind_time(ANIMATED), Some(0.0));
    }
}
