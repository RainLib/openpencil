//! First-run preferences never touch the agent or MCP configuration.
use op_host_native::WidgetHostNative;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

const FILE: &str = "welcome.json";
const VERSION: u8 = 1;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    completed: u8,
    muted: bool,
    resume_step: Option<usize>,
}

pub(crate) fn restore(host: &mut WidgetHostNative, launch_without_file: bool) {
    crate::test_config_root::guard_user_config();
    let prefs: Preferences = op_config_store::read_json(FILE)
        .ok()
        .flatten()
        .unwrap_or_default();
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.welcome.muted = prefs.muted;
    ui.welcome.resume_step = prefs
        .resume_step
        .filter(|s| *s < op_editor_core::editor_ui_state::onboarding::STEPS.len());
    ui.welcome.completed = prefs.completed >= VERSION;
    if launch_without_file {
        if !ui.welcome.completed || ui.welcome.resume_step.is_some() {
            host.show_welcome_tour(true);
        } else if ui.entry_surface == op_editor_core::EntrySurface::Home {
            host.show_new_chat_landing();
        }
    }
}

pub(crate) fn persist(host: &mut WidgetHostNative) {
    let w = &mut host.editor_state_mut().editor_ui.welcome;
    if !w.save_requested {
        return;
    }
    crate::test_config_root::guard_user_config();
    let prefs = Preferences {
        completed: if w.completed { VERSION } else { 0 },
        muted: w.muted,
        resume_step: w.resume_step,
    };
    if let Err(err) = op_config_store::write_json(FILE, &prefs) {
        eprintln!("[welcome] {err}");
    }
    w.save_requested = false;
}

#[derive(Default)]
pub(crate) struct IntroSound {
    started: Option<u64>,
    player: Option<op_audio::PreviewPlayer>,
}
impl IntroSound {
    pub(crate) fn tick(&mut self, ui: &op_editor_core::EditorUiState, now: u64) {
        let w = &ui.welcome;
        let elapsed = now.saturating_sub(w.entered_ms);
        if w.step != Some(0)
            || w.close_confirm
            || w.muted
            || elapsed >= op_editor_core::editor_ui_state::onboarding::INTRO_MS
        {
            self.player = None;
            self.started = None;
            return;
        }
        if self.started == Some(w.entered_ms) {
            return;
        }
        self.started = Some(w.entered_ms);
        self.player = op_audio::PreviewPlayer::start(chime(), elapsed)
            .ok()
            .flatten();
    }
}

// Original startup sound. The folded mark has a low crescendo, its opening
// lands on the 1.2 s transient, and the resonant tail decays with the glint.
fn chime() -> &'static [u8] {
    static CLIP: OnceLock<Vec<u8>> = OnceLock::new();
    CLIP.get_or_init(|| {
        const RATE: f32 = 44_100.;
        let duration = op_editor_core::editor_ui_state::onboarding::INTRO_MS;
        let frames = (duration * 44_100 / 1000) as usize;
        let mut pcm = Vec::with_capacity(frames * 4);
        let mut noise = 907_018u32;
        let mut lowpass = 0.;
        for n in 0..frames {
            let t = n as f32 / RATE;
            let tau = std::f32::consts::TAU;
            let buildup = (t / 1.19).min(1.).powf(1.23) * (-((t - 1.18).max(0.)) * 6.).exp();
            let ring = (t - 1.17).max(0.);
            let impact = (1. - (-ring * 55.).exp()) * (-ring * 1.28).exp();
            let tail = (-((t - 3.2).max(0.)) * 2.1).exp();
            let shimmer = (-((t - 0.87) / 0.18).powi(2)).exp();
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let white = noise as f32 / u32::MAX as f32 * 2. - 1.;
            lowpass += 0.07 * (white - lowpass);
            let body = (tau * (52. * t + 0.4 * (tau * t * 1.45).sin())).sin();
            let overtone = (tau * 106.4 * t).sin();
            let wash = 0.035 * buildup * (0.6 * overtone + body + 0.38 * lowpass);
            let bell = shimmer * (0.026 * (tau * 519. * t).sin() + 0.018 * (tau * 968. * t).sin());
            let resonance = impact
                * tail
                * (0.22 * body
                    + 0.054 * (tau * 67. * t).sin()
                    + 0.035 * overtone
                    + 0.044 * lowpass);
            let width = (tau * 53.17 * t).sin() * impact * tail * 0.021;
            for sample in [
                wash + bell + resonance - width,
                wash + bell + resonance + width,
            ] {
                pcm.extend_from_slice(&((sample * i16::MAX as f32) as i16).to_le_bytes());
            }
        }
        pcm
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welcome_boot_restores_postponed_step_and_completed_landing() {
        crate::test_config_root::guard_user_config();
        let mut first = WidgetHostNative::new();
        restore(&mut first, true);
        assert_eq!(first.editor_state().editor_ui.welcome.step, Some(0));
        let w = &mut first.editor_state_mut().editor_ui.welcome;
        w.go(3, 1200);
        w.muted = true;
        w.postpone();
        persist(&mut first);

        let mut file_launch = WidgetHostNative::new();
        restore(&mut file_launch, false);
        let w = &file_launch.editor_state().editor_ui.welcome;
        assert!(w.step.is_none() && !w.landing);
        assert_eq!(w.resume_step, Some(3));

        let mut resumed = WidgetHostNative::new();
        restore(&mut resumed, true);
        let w = &mut resumed.editor_state_mut().editor_ui.welcome;
        assert_eq!(w.step, Some(3));
        assert!(w.muted);
        w.go(6, 1400);
        w.next(1480);
        persist(&mut resumed);

        let mut completed = WidgetHostNative::new();
        completed.editor_state_mut().editor_ui.entry_surface = op_editor_core::EntrySurface::Home;
        restore(&mut completed, true);
        let w = &completed.editor_state().editor_ui.welcome;
        assert!(w.step.is_none() && w.landing && w.completed && w.muted);
        assert_eq!(w.resume_step, None);
    }

    #[test]
    fn welcome_native_audio_stops_on_mute_and_navigation() {
        let Some(folder) = std::env::var_os("OPENPENCIL_WELCOME_QA_DIR") else {
            return;
        };
        let mut host = WidgetHostNative::new();
        host.show_welcome_tour(true);
        let ui = &mut host.editor_state_mut().editor_ui;
        let mut sound = IntroSound::default();
        sound.tick(ui, 10);
        assert!(sound.player.is_some());
        ui.welcome.muted = true;
        sound.tick(ui, 310);
        assert!(sound.player.is_none());
        ui.welcome.muted = false;
        sound.tick(ui, 670);
        assert!(sound.player.is_some());
        ui.welcome.go(1, 850);
        sound.tick(ui, 850);
        assert!(sound.player.is_none());
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(std::path::Path::new(&folder).join("native-audio-events.json"),
            r#"[{"ms":10,"player":"started"},{"ms":310,"player":"stopped-on-mute"},{"ms":670,"player":"resumed-from-offset"},{"ms":850,"player":"stopped-on-next"}]"#).unwrap();
    }

    #[test]
    fn welcome_chime_has_synchronized_attack_and_decay() {
        let data = chime();
        let rms = |ms: usize| {
            let start = ms * 44_100 / 1000 * 4;
            let block = &data[start..start + 8820];
            (block
                .chunks_exact(4)
                .map(|p| f64::from(i16::from_le_bytes([p[0], p[1]])).powi(2))
                .sum::<f64>()
                / (block.len() / 4) as f64)
                .sqrt()
        };
        assert_eq!(data.len(), (4_967 * 44_100 / 1000) * 4);
        assert!(rms(1240) > rms(250) * 4.);
        assert!(rms(3500) > rms(4600) * 5.);
        if let Some(folder) = std::env::var_os("OPENPENCIL_WELCOME_QA_DIR") {
            std::fs::create_dir_all(&folder).unwrap();
            let mut wav = b"RIFF".to_vec();
            wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            for part in [
                16_u32.to_le_bytes(),
                [1, 0, 2, 0],
                44100_u32.to_le_bytes(),
                176400_u32.to_le_bytes(),
                [4, 0, 16, 0],
            ] {
                wav.extend_from_slice(&part);
            }
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
            wav.extend_from_slice(data);
            std::fs::write(
                std::path::Path::new(&folder).join("openpencil-intro.wav"),
                wav,
            )
            .unwrap();
        }
    }
}
