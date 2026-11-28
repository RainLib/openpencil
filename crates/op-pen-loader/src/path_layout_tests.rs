use crate::pen_document_to_payload;

fn load_widths(src: &str) -> (f32, f32) {
    let parsed = jian_ops_schema::load_str(src).expect("canonical load");
    let loaded = pen_document_to_payload(&parsed.value);
    let root = &loaded.payload.pages[0].children[0];
    let fit_path = root
        .children
        .iter()
        .find(|node| node.id == "fit-path")
        .expect("fill path");
    let fixed_path = root
        .children
        .iter()
        .find(|node| node.id == "fixed-path")
        .expect("fixed path");
    (fit_path.w, fixed_path.w)
}

#[test]
fn path_fill_container_width_resolves_inside_none_layout_parent() {
    let src = r##"{
      "version":"1.0.0",
      "pages":[{
        "id":"p","name":"P",
        "children":[{
          "type":"frame","id":"root","width":320,"height":260,"layout":"none",
          "children":[
            {"type":"path","id":"fit-path","x":0,"y":0,"width":"fill_container","height":240,
             "d":"M0 0 L640 120 L0 240"},
            {"type":"path","id":"fixed-path","x":0,"y":0,"width":120,"height":40,
             "d":"M0 0 L120 40"}
          ]
        }]
      }],
      "children":[]
    }"##;

    let (fit_w, fixed_w) = load_widths(src);

    assert_eq!(
        fit_w, 320.0,
        "fill_container path should resolve to the numeric parent width"
    );
    assert_eq!(fixed_w, 120.0, "numeric path width must stay authored");
}

#[test]
fn numeric_svg_path_in_free_layout_retains_its_fractional_solved_box() {
    let src = r##"{
      "version":"1.0.0",
      "children":[{
        "type":"frame","id":"art","x":-65.5,"y":253,"width":230,"height":138,"clipContent":true,
        "children":[
          {"type":"path","id":"curve","x":56.25,"y":77.15,"width":103.75,"height":53.1,
           "d":"M0 0 L103.75 12 L80 53.1 Z"},
          {"type":"rectangle","id":"rect","x":56.25,"y":77.15,"width":103.75,"height":53.1}
        ]
      },{
        "type":"frame","id":"row","x":40,"y":10,"width":390,"height":70,"layout":"horizontal",
        "children":[
          {"type":"path","id":"flow","width":103.75,"height":53.1,"d":"M0 0 L103.75 12 L80 53.1 Z"}
        ]
      }]
    }"##;
    let parsed = jian_ops_schema::load_str(src).expect("canonical load");
    let scene = crate::pen_document_to_layout_scene(&parsed.value, &Default::default(), 0);
    let roots = &scene.active_page().expect("one page").children;
    let curve = roots[0].children[0].bounds;
    let other = roots[0].children[1].bounds;
    let flow = roots[1].children[0].bounds;
    assert!((curve.origin.x - (-9.25)).abs() < 0.0001);
    assert!((curve.origin.y - 330.15).abs() < 0.0001);
    assert!((curve.size.x - 103.75).abs() < 0.0001);
    assert!((curve.size.y - 53.1).abs() < 0.0001);
    assert_eq!((other.size.x, other.size.y), (104.0, 53.0));
    assert_eq!((flow.size.x, flow.size.y), (104.0, 53.0));
}
