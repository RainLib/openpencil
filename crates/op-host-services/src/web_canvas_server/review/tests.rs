use std::io::{Cursor, Read};

use super::*;
use crate::web_canvas_server::{
    online_run_loop::serve_one_online,
    tenant::{TenantLimits, WriteBarrier},
    tenant_auth::StaticVerifier,
    tenant_store::TenantStore,
};

#[path = "thread_tests.rs"]
mod threads;

const HOST: &str = "127.0.0.1:39420";
const ORIGIN: &str = "http://127.0.0.1:39420";

struct Wire {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Wire {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Wire {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.output.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Reply {
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn status(&self, code: u16) {
        assert!(
            self.head.starts_with(&format!("HTTP/1.1 {code} ")),
            "{}",
            self.head
        );
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("JSON")
    }
}

fn registry(enabled: bool) -> TenantRegistry {
    let mut registry = TenantRegistry::with_store(
        39420,
        TenantLimits::default(),
        vec![ORIGIN.into()],
        TenantStore::new(None),
    );
    if enabled {
        registry.reviews =
            Some(Reviews::local(HOST.parse().unwrap(), registry.allow_origins()).unwrap());
    }
    registry
}

fn send(
    registry: &TenantRegistry,
    credential: &str,
    method: &str,
    path: &str,
    payload: &str,
) -> Reply {
    request(
        registry,
        &format!("Authorization: Bearer {credential}\r\n"),
        method,
        path,
        payload,
    )
}

fn request(
    registry: &TenantRegistry,
    headers: &str,
    method: &str,
    path: &str,
    payload: &str,
) -> Reply {
    let verifier = StaticVerifier::parse("owner=Owner,viewer=Viewer,other=Other,read=Viewer:read");
    let input = format!("{method} {path} HTTP/1.1\r\nHost: {HOST}\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}", payload.len());
    let mut stream = Wire {
        input: Cursor::new(input.into_bytes()),
        output: Vec::new(),
    };
    serve_one_online(&mut stream, registry, &verifier, &WriteBarrier::default())
        .expect("online connection");
    let split = stream
        .output
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap();
    Reply {
        head: String::from_utf8(stream.output[..split].to_vec()).unwrap(),
        body: stream.output[split + 4..].to_vec(),
    }
}

fn post(registry: &TenantRegistry, who: &str, path: &str, value: serde_json::Value) -> Reply {
    send(registry, who, "POST", path, &value.to_string())
}

fn save_draft(registry: &TenantRegistry, title: &str, color: &str) {
    post(registry, "owner", "/api/mcp/document", json!({"document": {
        "version":"1.2", "name":title, "children":[
            {"type":"rectangle", "id":"box", "width":80,"height":45,"fill":[{"type":"solid","color":color}]}
        ]
    }})).status(200);
}

fn create(registry: &TenantRegistry, comments: bool, download: bool) -> String {
    let reply = post(
        registry,
        "owner",
        "/api/review",
        json!({
            "viewerId":"Viewer", "policy":{"allowComments":comments,"allowDownload":download}
        }),
    );
    reply.status(201);
    let value = reply.json();
    assert_eq!(value["version"], 1);
    let id = value["id"].as_str().unwrap();
    assert_eq!(value["url"], format!("/review/{id}"));
    id.into()
}

#[test]
fn route_is_opt_in_and_binds_to_its_exact_loopback_origin() {
    send(&registry(false), "owner", "GET", "/review", "").status(404);
    assert!(Reviews::local("0.0.0.0:39420".parse().unwrap(), &[ORIGIN.into()]).is_err());
    assert!(Reviews::local(HOST.parse().unwrap(), &["https://canvas.example".into()]).is_err());
    assert!(Reviews::local(
        HOST.parse().unwrap(),
        &[ORIGIN.into(), "https://canvas.example".into()]
    )
    .is_err());
    let local = registry(true);
    request(
        &local,
        "Authorization: Bearer owner\r\nOrigin: https://canvas.example\r\n",
        "GET",
        "/review",
        "",
    )
    .status(403);
    request(&local, "", "GET", "/review", "").status(401);
    request(
        &local,
        "Cookie: op_hub_session=owner\r\n",
        "POST",
        "/api/review",
        "{}",
    )
    .status(403);
}

#[test]
fn one_versioned_link_has_independent_permissions_and_freezes_source() {
    let registry = registry(true);
    save_draft(&registry, "First version", "#183641");
    let id = create(&registry, true, false);
    let link = format!("/review/{id}");
    let api = format!("/api/review/{id}");
    let preview = format!("{api}/preview/1");
    let page = send(&registry, "viewer", "GET", &link, "");
    page.status(200);
    assert!(page.head.contains("Cache-Control: private, no-store"));
    assert!(!String::from_utf8_lossy(&page.body).contains("First version"));
    let view = send(&registry, "viewer", "GET", &api, "").json();
    assert_eq!(view["title"], "First version");
    assert_eq!(view["owner"], false);
    assert_eq!(view["canDownload"], false);
    assert!(view.get("source").is_none());
    send(&registry, "other", "GET", &link, "").status(404);
    send(
        &registry,
        "viewer",
        "GET",
        "/api/mcp/document?tenant=Owner",
        "",
    )
    .status(403);
    let denied = send(&registry, "viewer", "GET", &format!("{api}/download/1"), "");
    denied.status(403);
    assert_eq!(denied.json()["error"], "review-download-disabled");
    let png = send(&registry, "viewer", "GET", &preview, "");
    png.status(200);
    assert!(png.body.starts_with(b"\x89PNG\r\n\x1a\n"));

    let feedback = json!({"version":1,"text":"Underline the total <please>."});
    post(
        &registry,
        "read",
        &format!("{api}/comment"),
        feedback.clone(),
    )
    .status(403);
    let posted = request(
        &registry,
        &format!("Cookie: op_hub_session=viewer\r\nOrigin: {ORIGIN}\r\n"),
        "POST",
        &format!("{api}/comment"),
        &feedback.to_string(),
    );
    posted.status(201);
    let comment = &posted.json()["comments"][0];
    assert_eq!(comment["author"], "Viewer");
    assert_eq!(comment["version"], 1);
    let original = send(&registry, "owner", "GET", "/api/mcp/document", "").json();
    assert!(!original.to_string().contains("Underline the total"));
    post(
        &registry,
        "viewer",
        &format!("{api}/revoke"),
        json!({"version":1}),
    )
    .status(403);

    save_draft(&registry, "Second version", "#D05B3A");
    assert_eq!(
        send(&registry, "viewer", "GET", &preview, "").body,
        png.body
    );
    let next = json!({"version":1,"policy":{"allowComments":false,"allowDownload":true}});
    post(&registry, "viewer", &format!("{api}/update"), next.clone()).status(403);
    let updated = post(&registry, "owner", &format!("{api}/update"), next.clone());
    updated.status(200);
    let value = updated.json();
    assert_eq!(value["url"], link);
    assert_eq!(value["version"], 2);
    assert_eq!(value["comments"][0]["version"], 1);
    post(&registry, "owner", &format!("{api}/update"), next).status(409);
    post(
        &registry,
        "viewer",
        &format!("{api}/comment"),
        json!({"version":2,"text":"Another note"}),
    )
    .status(403);
    send(&registry, "viewer", "GET", &preview, "").status(409);
    let download = format!("{api}/download/2");
    let source = send(&registry, "viewer", "GET", &download, "");
    source.status(200);
    assert!(source
        .head
        .contains("attachment; filename=\"openpencil-review-v2.op\""));
    assert_eq!(source.json()["name"], "Second version");
    post(
        &registry,
        "owner",
        &format!("{api}/revoke"),
        json!({"version":2}),
    )
    .status(200);
    for path in [&link, &api, &preview, &download] {
        send(&registry, "viewer", "GET", path, "").status(404);
    }
    post(&registry, "viewer", &format!("{api}/comment"), feedback).status(404);
}

#[test]
fn local_review_explicitly_refuses_media_instead_of_resolving_assets() {
    assert!(capture::contains_media(
        &json!({"children":[{"type":"ref","descendants":{"icon":{"fill":[{"type":"image","url":"./owned.png"}]}}}]})
    ));
    assert!(!capture::contains_media(
        &json!({"children":[{"type":"frame","name":"image"}]})
    ));
    assert!(!capture::contains_media(
        &json!({"uniforms":{"background":{"source":"backdrop"}}})
    ));
    let registry = registry(true);
    post(
        &registry,
        "owner",
        "/api/mcp/document",
        json!({"document":{"version":"1.2","children":[
            {"type":"image","id":"img","src":"./own-demo.png","width":40,"height":30}
        ]}}),
    )
    .status(200);
    let error = post(
        &registry,
        "owner",
        "/api/review",
        json!({"viewerId":"Viewer","policy":{"allowComments":true,"allowDownload":false}}),
    );
    error.status(422);
    assert_eq!(error.json()["error"], "review-assets-not-packaged");

    post(
        &registry,
        "owner",
        "/api/mcp/document",
        json!({"document":{"version":"1.2","children":[{
            "type":"rectangle","id":"shader","width":40,"height":30,
            "fill":[{"type":"shader",
                "sksl":"uniform shader sampleImage; half4 main(float2 p) { return sampleImage.eval(p); }",
                "uniforms":{"sampleImage":{"source":"image","url":"./texture.png"}}
            }]
        }]}}),
    )
    .status(200);
    let error = post(
        &registry,
        "owner",
        "/api/review",
        json!({"viewerId":"Viewer","policy":{"allowComments":true,"allowDownload":true}}),
    );
    error.status(422);
    assert_eq!(error.json()["error"], "review-assets-not-packaged");
}
