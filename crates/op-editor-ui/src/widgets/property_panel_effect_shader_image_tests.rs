use super::*;
use crate::widgets::property_panel_test_support::CountingBackend;
use crate::ImageDrawMode;

const PNG: &[u8] = include_bytes!("../../../op-editor-core/tests/fixtures/shader-texture-2x2.png");
const PREVIEW: Element = Element::Parameter(SAMPLER, Part::Preview);
const PATH: Element = Element::Parameter(SAMPLER, Part::ImageReference);
const CHOOSE: Element = Element::Parameter(SAMPLER, Part::ImageChooseFile);
const LOCATE: Element = Element::Parameter(SAMPLER, Part::ImageLocate);

#[test]
fn shader_image_card_has_distinct_preview_path_chooser_and_disabled_locate() {
    for size in [(1298.0, 900.0), (820.0, 760.0)] {
        let mut host = host(size);
        host.state.editor_ui.shader_image_file_picker_supported = true;
        click(
            &mut host,
            Element::Parameter(SAMPLER, Part::Mode(Mode::Image)),
        );
        let view = shader_card::body(&host.state, host.layout());
        let preview = view.control(PREVIEW);
        let field = view.control(PATH);
        let choose = view.control(CHOOSE);
        assert_eq!(preview.size, Point2D::new(230.0, 92.0));
        assert_eq!(field.size, Point2D::new(202.0, 24.0));
        assert_eq!(field.origin, preview.origin + Point2D::new(0.0, 96.0));
        assert_eq!(
            choose,
            Rect::xywh(preview.origin.x + 206.0, field.origin.y, 24.0, 24.0)
        );
        assert!(!view.elements().contains(&LOCATE));
        let tree = host.tree();
        assert!(!Host::node(&tree, Role::Label, "No image")
            .1
            .supports_action(Action::Click));
        assert!(Host::node(&tree, Role::Button, "Choose image file")
            .1
            .supports_action(Action::Click));
        click(&mut host, PREVIEW);
        assert!(model::take_shader_image_request(&mut host.state).is_none());

        click(&mut host, PATH);
        host.state.ui.property_input.set_text("images/missing.png");
        host.key("Enter", false);
        let view = shader_card::body(&host.state, host.layout());
        assert_eq!(view.control(PATH).size.x, 174.0);
        assert_eq!(view.control(CHOOSE), choose);
        let tree = host.tree();
        Host::node(&tree, Role::Label, "Couldn't load image");
        let locate = Host::node(&tree, Role::Button, "Show in folder").1;
        assert!(locate.is_disabled());
        assert!(!locate.supports_action(Action::Click));
        click(&mut host, LOCATE);
        assert!(model::take_shader_image_request(&mut host.state).is_none());

        click(&mut host, CHOOSE);
        let picked = model::take_shader_image_request(&mut host.state).unwrap();
        let file = model::ShaderImageFile::prepare("r206.png", PNG.to_vec()).unwrap();
        assert!(model::finish_shader_image(
            &mut host.state,
            picked,
            Ok(Some(file))
        ));
        let tree = host.tree();
        Host::node(&tree, Role::Label, "Image preview");
        let (_, path) = Host::node(&tree, Role::TextInput, "Image path or URL");
        assert_eq!(path.value(), Some("images/r206.png"));

        let panel = PropertyPanel::for_selection(&host.state).unwrap();
        let mut backend = CountingBackend {
            image_decode_ready: Some(true),
            ..Default::default()
        };
        paint(
            &mut PaintCx {
                backend: &mut backend,
            },
            &host.state,
            &panel,
            host.rail(),
            size,
        );
        assert!(backend
            .images
            .iter()
            .any(|(rect, _, len)| *rect == preview && *len == PNG.len()));
        assert!(backend.image_modes.contains(&ImageDrawMode::Crop));
        click(&mut host, PREVIEW);
        assert!(model::take_shader_image_request(&mut host.state).is_none());
    }
}

#[test]
fn shader_image_preview_uses_only_the_existing_linked_project_binding_for_relative_paths() {
    let mut host = host((1298.0, 900.0));
    click(
        &mut host,
        Element::Parameter(SAMPLER, Part::Mode(Mode::Image)),
    );
    assert!(!shader_card::body(&host.state, host.layout())
        .elements()
        .contains(&CHOOSE));
    assert!(model::set_shader_parameter(
        &mut host.state,
        SAMPLER,
        "images/tiles.png"
    ));
    Host::node(&host.tree(), Role::Label, "Couldn't load image");
    let mut linked = op_editor_core::project_images::ProjectImageBuilder::default();
    linked.insert_bytes("images/tiles.png".into(), PNG);
    host.state.project_images = linked.finish();
    Host::node(&host.tree(), Role::Label, "Image preview");
    assert_eq!(
        model::shader_image_reference(&host.state, SAMPLER),
        Some("images/tiles.png")
    );
}
