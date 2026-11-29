//! Pinned footer Image option pressed through Add to context.

use super::WidgetHostNative;
use op_editor_core::{AgentSettingsTab, Locale};

const VIEWPORT_W: f32 = 1200.0;
const VIEWPORT_H: f32 = 800.0;

fn seed_profile(host: &mut WidgetHostNative) {
    let settings = &mut host.editor_state_mut().editor_ui.agent_settings;
    settings.add_image_gen_profile();
    settings.image_gen_profiles[0].api_key = "sk-image".into();
}

fn press_image_option(host: &mut WidgetHostNative, key: &'static str) {
    host.editor_state_mut().editor_ui.locale = Locale::EnUs;
    let dock = host.ai_chat_rect(VIEWPORT_W, VIEWPORT_H).unwrap();
    let plus = dock.origin + op_editor_ui::Point2D::new(19.0, dock.size.y - 20.5);
    assert!(host.apply_press(plus.x, plus.y, VIEWPORT_W, VIEWPORT_H));
    assert!(!host.editor_state().chat.pending_attachment_pick);
    let tree = host.accessibility_tree_update(VIEWPORT_W, VIEWPORT_H);
    let name = op_i18n::translate(Locale::EnUs, key);
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(name))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert!(host.apply_press(
        ((bounds.x0 + bounds.x1) * 0.5) as f32,
        ((bounds.y0 + bounds.y1) * 0.5) as f32,
        VIEWPORT_W,
        VIEWPORT_H,
    ));
}

#[test]
fn unconfigured_image_gen_press_opens_settings_on_the_images_tab() {
    let mut host = WidgetHostNative::new();
    host.editor_state_mut().editor_ui.enter_chat_tab();
    press_image_option(&mut host, "collab.chat.imageGenConfigure");

    let state = host.editor_state();
    assert!(
        !state.editor_ui.agent_settings.image_gen_enabled,
        "an unconfigured press must not flip the flag"
    );
    assert!(state.editor_ui.agent_settings_open);
    assert_eq!(state.editor_ui.agent_settings.tab, AgentSettingsTab::Images);
}

#[test]
fn configured_image_gen_press_toggles_the_flag_in_place() {
    let mut host = WidgetHostNative::new();
    host.editor_state_mut().editor_ui.enter_chat_tab();
    seed_profile(&mut host);
    press_image_option(&mut host, "collab.chat.imageGenName");
    assert!(
        host.editor_state()
            .editor_ui
            .agent_settings
            .image_gen_enabled
    );
    assert!(!host.editor_state().editor_ui.agent_settings_open);

    press_image_option(&mut host, "collab.chat.imageGenName");
    assert!(
        !host
            .editor_state()
            .editor_ui
            .agent_settings
            .image_gen_enabled
    );
}
