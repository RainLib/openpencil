use super::*;
use op_editor_core::{editor_ui_state::onboarding::STEPS, AgentProvider, McpCli};
use op_editor_ui::{Point2D, Rect};
const W: f32 = 1579.;
const H: f32 = 1130.;

fn click(host: &mut WidgetHostNative, w: f32, h: f32, action: Action) {
    let item = view::controls(host.editor_state(), w, h)
        .into_iter()
        .find(|it| it.action == action)
        .unwrap();
    let p = item.rect.origin + item.rect.size * 0.5;
    assert!(host.apply_press(p.x, p.y, w, h));
    host.apply_release_with_viewport(w, h);
}

fn capture(host: &mut WidgetHostNative, w: f32, h: f32, name: &str) {
    let Some(folder) = std::env::var_os("OPENPENCIL_WELCOME_QA_DIR") else {
        return;
    };
    let mut backend = crate::backend::NativeBackend::with_dpi(1.);
    let mut surface = skia_safe::surfaces::raster_n32_premul((w as i32, h as i32)).unwrap();
    {
        let mut frame = crate::backend::NativeFrameBackend::new(&mut backend, surface.canvas());
        host.paint(&mut frame, w, h);
    }
    let image = surface
        .image_snapshot()
        .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
        .unwrap();
    let output = std::path::Path::new(&folder).join(format!("{name}.png"));
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    std::fs::write(output, image.as_bytes()).unwrap();
}

#[test]
fn welcome_seven_steps_real_controls_landing_and_canvas() {
    let mut host = WidgetHostNative::new();
    host.set_now_ms(100);
    host.show_welcome_tour(true);
    let initial = host.editor_state().editor_ui.agent_settings.mcp_cli_enabled;
    assert_eq!(host.next_animation_deadline_ms(), Some(112));
    if std::env::var_os("OPENPENCIL_WELCOME_QA_DIR").is_some() {
        let mut movie = WidgetHostNative::new();
        movie.set_now_ms(100);
        movie.show_welcome_tour(true);
        for frame in 0..149 {
            movie.set_now_ms(100 + frame * 1000 / 30);
            capture(&mut movie, 960., 688., &format!(".intro-frames/{frame:03}"));
        }
    }
    for stamp in [200, 900, 1900, 4000, 5100] {
        host.set_now_ms(stamp);
        capture(&mut host, W, H, &format!("01-welcome-{stamp}ms"));
    }
    assert!(host.next_animation_deadline_ms().is_none());
    click(&mut host, W, H, Action::Next);
    host.set_now_ms(5400);
    capture(&mut host, W, H, "02-agents");
    click(&mut host, W, H, Action::Connect(AgentProvider::CodexCli));
    assert!(host.editor_state().editor_ui.agent_settings_open);
    assert!(host
        .editor_state()
        .editor_ui
        .agent_settings
        .pending_provider_connect
        .is_some());
    assert!(host.apply_escape());
    assert!(!host.editor_state().editor_ui.agent_settings_open);
    click(&mut host, W, H, Action::Next);
    assert_eq!(
        host.editor_state().editor_ui.agent_settings.mcp_cli_enabled,
        initial
    );
    for cli in [McpCli::ClaudeCode, McpCli::Codex] {
        click(&mut host, W, H, Action::Mcp(cli));
    }
    host.set_now_ms(5700);
    capture(&mut host, W, H, "03-mcp");
    click(&mut host, W, H, Action::ShowConfig);
    assert!(host.editor_state().editor_ui.welcome.config_expanded);
    click(&mut host, W, H, Action::CopyConfig);
    click(&mut host, W, H, Action::CloseConfig);
    for (idx, name) in [
        (3, "04-features"),
        (4, "05-import"),
        (5, "06-code"),
        (6, "07-community"),
    ] {
        click(&mut host, W, H, Action::Next);
        host.set_now_ms(6000 + idx as u64 * 300);
        assert_eq!(host.editor_state().editor_ui.welcome.step, Some(idx));
        capture(&mut host, W, H, name);
    }
    click(&mut host, W, H, Action::Next);
    let ui = &host.editor_state().editor_ui;
    assert!(ui.welcome.completed && ui.welcome.landing && !ui.home.visible);
    capture(&mut host, W, H, "08-new-chat");
    click(&mut host, W, H, Action::Suggested(0));
    assert_eq!(host.editor_state().chat.input.text(), view::SUGGESTIONS[0]);
    click(&mut host, W, H, Action::Canvas);
    assert!(!host.welcome_surface());
}

#[test]
fn welcome_keyboard_resume_and_compact_bounds() {
    let mut host = WidgetHostNative::new();
    host.show_welcome_tour(true);
    for _ in 1..4 {
        assert!(host.welcome_key("ArrowRight", false, false));
    }
    assert!(host.welcome_key("Escape", false, false));
    click(&mut host, 960., 640., Action::CancelClose);
    assert_eq!(host.editor_state().editor_ui.welcome.step, Some(3));
    click(&mut host, 960., 640., Action::Close);
    click(&mut host, 960., 640., Action::Postpone);
    assert_eq!(host.editor_state().editor_ui.welcome.resume_step, Some(3));
    host.show_welcome_tour(true);
    assert_eq!(host.editor_state().editor_ui.welcome.step, Some(3));
    let tree = host.accessibility_tree_update(960., 640.);
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.label().is_some_and(|s| s.contains(STEPS[3]))));
    for step in 0..7 {
        host.editor_state_mut().editor_ui.welcome.go(step, 400);
        let items = view::controls(host.editor_state(), 960., 640.);
        for control in items {
            let p = control.rect.origin + control.rect.size * 0.5;
            assert!(
                Rect::xywh(0., 0., 960., 640.).contains(p),
                "{step} {:?}",
                control.action
            );
            assert_ne!(
                view::hit(host.editor_state(), 960., 640., Point2D::new(0., 0.))
                    .map(|(_, it)| it.action),
                Some(control.action)
            );
        }
    }
}

#[test]
fn welcome_landing_composer_routes_context_model_and_skill_menus() {
    use op_editor_core::chat::composer_mentions::BundledChatSkill;
    use op_editor_ui::widgets::AIChatPlaceholder;
    let mut host = WidgetHostNative::new();
    host.show_new_chat_landing();
    host.editor_state_mut()
        .editor_ui
        .chat_mention_sources
        .bundled_skills = Some(std::sync::Arc::new(vec![BundledChatSkill {
        name: "Design system".into(),
        description: "Build reusable components".into(),
    }]));
    let dock = view::landing_composer_rect(host.editor_state(), W, H, 0);
    assert_eq!(dock.size.y, 100.);
    for action in [
        AIChatHit::ToggleComposerContext,
        AIChatHit::ToggleModelPicker,
    ] {
        let p = {
            let panel = AIChatPlaceholder::from_editor(host.editor_state());
            let start = dock.origin;
            (0..dock.size.y as usize)
                .step_by(3)
                .find_map(|dy| {
                    (0..dock.size.x as usize).step_by(3).find_map(|dx| {
                        let p = start + Point2D::new(dx as f32, dy as f32);
                        (panel.hit_test_current_build(dock, p) == Some(action.clone())).then_some(p)
                    })
                })
                .expect("visible landing trigger")
        };
        host.apply_press(p.x, p.y, W, H);
        host.apply_release_with_viewport(W, H);
        assert!(host.landing_composer_popup_open(), "{action:?}");
        assert_eq!(
            host.apply_editor_navigation_key("Escape", "", None, (false, false, false), false),
            Some(true)
        );
        assert!(!host.landing_composer_popup_open());
    }
    host.editor_state_mut().chat.open_skill_menu(50);
    assert!(host.landing_composer_popup_open());
    assert!(!host.welcome_key("Enter", false, false));
    assert_eq!(
        host.apply_editor_navigation_key("Enter", "", None, (false, false, false), false),
        Some(true)
    );
    assert!(!host.landing_composer_popup_open());
    assert!(host.editor_state().chat.pending_send.is_none());
}
