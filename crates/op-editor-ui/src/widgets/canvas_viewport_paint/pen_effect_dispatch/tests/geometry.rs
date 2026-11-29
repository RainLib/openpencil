use super::*;

#[test]
fn pen_effect_dispatch_uses_the_full_source_but_keeps_inner_hits_screen_culled() {
    let mut node = fixture();
    let offscreen = Rect::xywh(110.0, 40.0, 12.0, 18.0);
    node.children.push(shape("turn", offscreen, Color::BLUE));
    node.effect_stack = vec![stage("last", &[("object", PenEffectInput::Object)])];
    let mut backend = Fake::new(Failure::None);
    backend.clip_rect(SCISSOR);
    let hits = draw_node(&mut backend, &node, true, SCISSOR);
    assert!(
        hits.selected_node.is_none(),
        "offscreen subtree has no screen overlay"
    );
    let events = backend.trace.borrow();
    let attempt = attempts(&events);
    assert_eq!(attempt[0].bounds.size, Point2D::new(401.0, 192.0));
    assert!(events.contains(&Event::Fill(
        Target::Object(1),
        Rect::xywh(445.0, 167.0, 48.0, 72.0),
        Color::BLUE,
    )));
    assert!(!events.contains(&Event::Clip(Target::Object(1), SCISSOR)));
}

#[test]
fn pen_effect_dispatch_keeps_ordered_path_for_an_unsupported_own_shadow_caster() {
    let mut node = fixture();
    node.kind = NodeKind::Path;
    node.svg_path = Some("M0 0 H64 V48 H0 Z".into());
    node.effect_stack = vec![
        shadow(-8.0, 0.0, 4.0, false, Color::BLACK),
        stage("last", &[("object", PenEffectInput::Object)]),
    ];
    let mut backend = Fake::new(Failure::None);
    draw_node(&mut backend, &node, true, VIEW);
    let events = backend.trace.borrow();
    assert!(events.contains(&Event::Discard(Target::Canvas, 1)));
    assert!(events.contains(&Event::OldFilter(Target::Texture(1), Filter::Shadow)));
    assert!(events.contains(&Event::OldShader(Target::Texture(1), "// last".into())));
    assert!(!events.contains(&Event::Commit(Target::Canvas, 1)));
}
