//! Exercise real HTTP permissions, versioned pins, and inspection data.

use super::*;

#[test]
fn reviewer_can_pin_and_reply_but_only_owner_can_resolve_or_reopen() {
    let registry = registry(true);
    save_draft(&registry, "Frozen invoice", "#30405a");
    let id = create(&registry, true, false);
    let api = format!("/api/review/{id}");
    let comment = format!("{api}/comment");
    let reply = format!("{api}/reply");
    let resolve = format!("{api}/resolve");
    let source = send(&registry, "owner", "GET", "/api/mcp/document", "").body;
    let raster = send(&registry, "viewer", "GET", &format!("{api}/preview/1"), "").body;

    for point in [
        json!({"x":-0.02,"y":0.5}),
        json!({"x":0.1,"y":1.01}),
        json!({"x":0.3}),
    ] {
        post(
            &registry,
            "viewer",
            &comment,
            json!({"version":1,"text":"Outside","anchor":point}),
        )
        .status(400);
    }
    let point = json!({"x":0.28125,"y":0.65625});
    let post_pin = json!({"version":1,"text":"Please increase the contrast.","anchor":point});
    post(&registry, "other", &comment, post_pin.clone()).status(404);
    post(&registry, "read", &comment, post_pin.clone()).status(403);
    let posted = post(&registry, "viewer", &comment, post_pin);
    posted.status(201);
    let view = posted.json();
    let pin = &view["comments"][0];
    assert_eq!(pin["id"], 1);
    assert_eq!(pin["version"], 1);
    assert_eq!(pin["anchor"], point);
    assert_eq!(pin["resolved"], false);
    assert_eq!(pin["replies"], json!([]));
    let payload = json!({"version":1,"commentId":1,"text":"Follow-up from reviewer"});
    post(&registry, "read", &reply, payload.clone()).status(403);
    post(&registry, "other", &reply, payload.clone()).status(404);
    let replied = post(&registry, "viewer", &reply, payload);
    replied.status(201);
    assert_eq!(
        replied.json()["comments"][0]["replies"][0]["author"],
        "Viewer"
    );
    let missing = post(
        &registry,
        "viewer",
        &reply,
        json!({"version":1,"commentId":2,"text":"Unknown"}),
    );
    missing.status(404);
    assert_eq!(missing.json()["error"], "review-thread-not-found");
    let resolved = json!({"version":1,"commentId":1,"resolved":true});
    post(&registry, "viewer", &resolve, resolved.clone()).status(403);
    post(&registry, "other", &resolve, resolved.clone()).status(404);
    let previous = post(&registry, "owner", &resolve, resolved);
    previous.status(200);
    assert_eq!(previous.json()["comments"][0]["resolved"], true);
    let reopened = post(
        &registry,
        "owner",
        &resolve,
        json!({"version":1,"commentId":1,"resolved":false}),
    );
    reopened.status(200);
    assert_eq!(reopened.json()["comments"][0]["resolved"], false);
    assert_eq!(
        send(&registry, "owner", "GET", "/api/mcp/document", "").body,
        source
    );
    assert_eq!(
        send(&registry, "viewer", "GET", &format!("{api}/preview/1"), "").body,
        raster
    );

    // The same link moves to a new version. Do not reinterpret a historical
    // coordinate as a pin on the new page. Feedback stays labeled with v1.
    save_draft(&registry, "Next invoice", "#816544");
    let updated = post(
        &registry,
        "owner",
        &format!("{api}/update"),
        json!({
            "version":1,"policy":{"allowComments":false,"allowDownload":false}
        }),
    );
    updated.status(200);
    assert_eq!(updated.json()["version"], 2);
    assert_eq!(updated.json()["comments"][0]["version"], 1);
    assert_eq!(updated.json()["comments"][0]["anchor"], point);
    post(
        &registry,
        "owner",
        &reply,
        json!({"version":1,"commentId":1,"text":"Stale action"}),
    )
    .status(409);
    post(
        &registry,
        "viewer",
        &reply,
        json!({"version":2,"commentId":1,"text":"No permission"}),
    )
    .status(403);
    post(
        &registry,
        "owner",
        &resolve,
        json!({"version":1,"commentId":1,"resolved":true}),
    )
    .status(409);
    post(
        &registry,
        "owner",
        &format!("{api}/revoke"),
        json!({"version":2}),
    )
    .status(200);
    post(
        &registry,
        "viewer",
        &reply,
        json!({"version":2,"commentId":1,"text":"Revoked"}),
    )
    .status(404);
    post(
        &registry,
        "owner",
        &resolve,
        json!({"version":2,"commentId":1,"resolved":true}),
    )
    .status(404);
}

#[test]
fn layer_search_is_bound_to_visible_geometry_and_paint_values_in_the_snapshot() {
    let registry = registry(true);
    post(&registry, "owner", "/api/mcp/document", json!({"activePageIndex":0,"document":{
        "version":"1.2","name":"Release board",
        "variables": {
            "board-ink":{"type":"color","value":"#225588"},
            "hidden-ink":{"type":"color","value":"#F1EE35"},
            "clipped-ink":{"type":"color","value":"#1AB135"},
            "inactive-ink":{"type":"color","value":"#334444"}
        },
        "pages":[{"id":"review","name":"Current board","children":[
            {"type":"frame","id":"frame-a","name":"Release board","x":10,"y":20,
             "width":200,"height":100,"layout":"none","clipContent":true,
             "fill":[{"type":"solid","color":"#ffffff"}],"children":[
                {"type":"rectangle","id":"paint-box","name":"Visible total","x":50,"y":30,
                 "width":50,"height":20,"fill":[{"type":"solid","color":"$board-ink"}]},
                {"type":"rectangle","id":"redacted-name","name":"Hidden salary memo","visible":false,
                 "x":50,"y":30,"width":20,"height":20,"fill":[{"type":"solid","color":"$hidden-ink"}]},
                {"type":"rectangle","id":"offline-note","name":"Clipped note","x":220,"y":30,
                 "width":20,"height":20,"fill":[{"type":"solid","color":"$clipped-ink"}]}
            ]}
        ]}, {"id":"inactive","name":"Private notes","children":[
            {"type":"rectangle","id":"second-page-edit-id","name":"Other page token",
             "width":10,"height":15,"fill":[{"type":"solid","color":"$inactive-ink"}]}
        ]}]
    }})).status(200);
    let id = create(&registry, true, false);
    let api = format!("/api/review/{id}");
    let view = send(&registry, "viewer", "GET", &api, "").json();
    let layers = view["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 2, "{view}");
    assert_eq!(layers[0]["name"], "Release board");
    assert_eq!(layers[1]["name"], "Visible total");
    assert_eq!(layers[1]["id"], 2);
    let bounds = &layers[1]["bounds"];
    for (key, expected) in [("x", 0.25), ("y", 0.3), ("width", 0.25), ("height", 0.2)] {
        assert!(
            (bounds[key].as_f64().unwrap() - expected).abs() < 1e-6,
            "{bounds}"
        );
    }
    assert_eq!(
        view["variables"],
        json!([{"name":"board-ink","value":"#225588"}])
    );
    let metadata = view.to_string();
    for hidden in [
        "paint-box",
        "Hidden salary memo",
        "Clipped note",
        "Private notes",
        "hidden-ink",
        "clipped-ink",
        "inactive-ink",
    ] {
        assert!(!metadata.contains(hidden), "unexpected metadata: {hidden}");
    }
    assert!(view.get("source").is_none());
    send(&registry, "viewer", "GET", &format!("{api}/download/1"), "").status(403);
    send(&registry, "other", "GET", &api, "").status(404);
}
