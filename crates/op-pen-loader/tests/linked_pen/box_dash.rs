use super::*;
use op_editor_core::render_backend::PathDashPlacement;

#[test]
fn linked_stroke_overrides_use_the_resolved_native_kind_and_keep_explicit_policy() {
    let library = br##"{
        "version":"2.26",
        "children":[{"type":"frame","id":"card","reusable":true,"layout":"none",
          "width":240,"height":180,"stroke":"#f24919","strokeWidth":6,"strokeDash":[10,4],
          "children":[
            {"type":"rectangle","id":"band","width":154,"height":103,
             "stroke":"#f24919","strokeWidth":6,"strokeDash":[17,10]},
            {"type":"rectangle","id":"explicit","width":154,"height":103,
             "stroke":{"thickness":6,"dashPattern":[17,10],"dashPlacement":"boxSideFit",
                       "fill":[{"type":"solid","color":"#aabbcc"}]}},
            {"type":"path","id":"path","width":154,"height":103,"geometry":"M0 0H154V103Z",
             "stroke":"#f24919","strokeWidth":6}
          ]}]
    }"##;
    let source = br##"{
        "version":"2.26","imports":{"v":"./v.lib.pen"},"children":[
           {"type":"ref","ref":"v:card","id":"instance","strokeDash":[17,10],
            "descendants":{
              "v:band":{"stroke":"#123456","strokeDash":[11,6]},
              "v:explicit":{"stroke":{"thickness":4,"dashPattern":[17,10],"dashPlacement":"boxSideFit",
                                      "fill":[{"type":"solid","color":"#aabbcc"}]}},
              "v:path":{"strokeDash":[17,10]}
            }}]}
    "##;
    let sources = BTreeMap::from([("v", &library[..])]);
    let original = LinkedPenDocument::parse(source).unwrap();
    assert_eq!(original.authored_bytes(), source);
    let reopened = LinkedPenDocument::parse(original.authored_bytes()).unwrap();
    let projected = reopened
        .project_for_canvas(&sources, &BTreeMap::new())
        .unwrap();
    assert!(projected.diagnostics.is_empty());
    let resolved = scene(&projected);
    for (id, intervals, width) in [
        ("instance", &[17.0, 10.0][..], 6.0),
        ("instance__v:band", &[11.0, 6.0][..], 6.0),
        ("instance__v:explicit", &[17.0, 10.0][..], 4.0),
    ] {
        let n = at(&resolved, id);
        let style = n.stroke_pattern.as_ref().unwrap();
        assert!(
            matches!(style.placement(), PathDashPlacement::BoxSideFit),
            "{id}"
        );
        assert_eq!(style.intervals(), intervals);
        assert_eq!(n.stroke.unwrap().width, width);
    }
    let path = at(&resolved, "instance__v:path");
    assert!(matches!(
        path.stroke_pattern.as_ref().unwrap().placement(),
        PathDashPlacement::Continuous
    ));
}
