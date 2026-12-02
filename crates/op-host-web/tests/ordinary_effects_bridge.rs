//! Keep ordinary effect dispatch and real CanvasKit pixel checks in the Web CI lane.

#![cfg(feature = "canvaskit")]

#[test]
fn canvas_kit_backend_dispatches_ordinary_effects() {
    let backend = include_str!("../src/canvaskit/backend.rs");
    let bindings = include_str!("../src/canvaskit/bindings.rs");
    let ops = include_str!("../src/canvaskit/ops.rs");

    assert!(backend.contains("self.ck.push_blur_layer(sigma)"));
    assert!(backend.contains("ops::fill_drop_shadow(&self.ck, rect, radius, blur, color)"));
    assert!(ops.contains("ck.fill_drop_shadow("));
    assert!(bindings.contains("js_name = pushBlurLayer"));
    assert!(bindings.contains("js_name = fillDropShadow"));
}

#[test]
fn ordinary_effect_pixels_in_real_canvaskit() {
    let output = std::process::Command::new("node")
        .args([
            "--test",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/op_ck_bridge_effects.test.mjs"
            ),
        ])
        .output()
        .expect("Node is required for CanvasKit pixel tests");
    assert!(
        output.status.success(),
        "CanvasKit pixel assertions failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
