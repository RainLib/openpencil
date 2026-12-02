//! Authenticated, loopback-only snapshot reviews. Not live tenant sharing.

mod capture;
mod projection;
mod store;

use std::collections::HashMap;
use std::io::Write;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;

use super::tenant::TenantRegistry;
use super::tenant_auth::ResolvedIdentity;
use super::{Result, WebCanvasError};
use crate::mcp_serve::HttpRequest;
use store::{Capture, Review};

pub(super) const LOCAL_REVIEW_ENV: &str = "OPENPENCIL_ONLINE_LOCAL_REVIEW";
const MAX_BODY_BYTES: usize = 4096;
const HTML: &str = include_str!("review.html");
const CSS: &str = include_str!("review.css");
const JS: &str = include_str!("review.js");

pub(super) struct Reviews {
    authority: String,
    origin: String,
    entries: Mutex<HashMap<String, Review>>,
}

impl Reviews {
    pub(super) fn local(addr: SocketAddr, origins: &[String]) -> Result<Self> {
        let authority = addr.to_string();
        let origin = format!("http://{authority}");
        if !addr.ip().is_loopback() || origins != [origin.as_str()] {
            return Err(WebCanvasError::Config(format!(
                "{LOCAL_REVIEW_ENV}=1 requires a loopback bind and its single matching HTTP origin in {}",
                super::origin_guard::WEB_ALLOWED_ORIGINS_ENV
            )));
        }
        Ok(Self {
            authority,
            origin,
            entries: Mutex::default(),
        })
    }

    fn accepts(&self, req: &HttpRequest) -> bool {
        req.host.as_deref() == Some(self.authority.as_str())
            && req
                .origin
                .as_deref()
                .is_none_or(|origin| origin == self.origin)
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Policy {
    allow_comments: bool,
    allow_download: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Publish {
    viewer_id: String,
    policy: Policy,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Update {
    version: u32,
    policy: Policy,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Version {
    version: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feedback {
    version: u32,
    text: String,
    #[serde(default)]
    anchor: Option<Anchor>,
}

/// A point on the published raster, independent of any reviewer camera.
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    x: f64,
    y: f64,
}

impl Anchor {
    fn inside(self) -> bool {
        (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Reply {
    version: u32,
    comment_id: usize,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Resolution {
    version: u32,
    comment_id: usize,
    resolved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Error {
    NotFound,
    BadRequest,
    WrongMethod,
    InvalidAuthority,
    OwnerRequired,
    DownloadDisabled,
    CommentsDisabled,
    ThreadNotFound,
    VersionChanged,
    PayloadTooLarge,
    ArtifactTooLarge,
    PreviewUnavailable,
    AssetsNotPackaged,
    Capacity,
    Unavailable,
}

impl Error {
    fn reply(self) -> Response {
        let (status, code, message) = match self {
            Self::NotFound => ("404 Not Found", "review-not-found", "This review link is unavailable or you do not have access."),
            Self::BadRequest => ("400 Bad Request", "invalid-review-request", "Check the account ID, version and review fields."),
            Self::WrongMethod => ("405 Method Not Allowed", "review-method-not-allowed", "This method is not allowed for the review route."),
            Self::InvalidAuthority => ("403 Forbidden", "review-local-origin-required", "Local reviews require their configured loopback origin."),
            Self::OwnerRequired => ("403 Forbidden", "review-owner-required", "Only the publishing owner can manage this review or resolve its threads."),
            Self::DownloadDisabled => ("403 Forbidden", "review-download-disabled", "The owner has not allowed downloading the design."),
            Self::CommentsDisabled => ("403 Forbidden", "review-comments-disabled", "The owner has not allowed posting comments."),
            Self::ThreadNotFound => ("404 Not Found", "review-thread-not-found", "This feedback thread is no longer available."),
            Self::VersionChanged => ("409 Conflict", "review-version-changed", "This snapshot changed. Reload the current version and retry."),
            Self::PayloadTooLarge => ("413 Payload Too Large", "review-request-too-large", "This review request is too large."),
            Self::ArtifactTooLarge => ("413 Payload Too Large", "review-artifact-too-large", "The design or its preview is too large for this local review."),
            Self::PreviewUnavailable => ("422 Unprocessable Content", "review-preview-unavailable", "A preview could not be rendered. Select a page with visible content."),
            Self::AssetsNotPackaged => ("422 Unprocessable Content", "review-assets-not-packaged", "This local review does not package images or timed media. Publish a vector/text copy."),
            Self::Capacity => ("429 Too Many Requests", "review-capacity", "The local review or comment limit has been reached."),
            Self::Unavailable => ("503 Service Unavailable", "review-unavailable", "The local review service is temporarily unavailable."),
        };
        Response::json(status, &json!({ "error": code, "message": message }))
    }
}

struct Response {
    status: &'static str,
    mime: &'static str,
    bytes: Arc<[u8]>,
    filename: Option<String>,
}

impl Response {
    fn new(status: &'static str, mime: &'static str, bytes: impl Into<Arc<[u8]>>) -> Self {
        Self {
            status,
            mime,
            bytes: bytes.into(),
            filename: None,
        }
    }

    fn json(status: &'static str, body: &impl Serialize) -> Self {
        Self::new(
            status,
            "application/json",
            serde_json::to_vec(body).expect("review wire data serializes"),
        )
    }

    fn write(self, stream: &mut impl Write) -> Result<()> {
        let disposition = self.filename.as_deref().map_or_else(String::new, |name| {
            format!("Content-Disposition: attachment; filename=\"{name}\"\r\n")
        });
        write!(stream,
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{disposition}\
             Cache-Control: private, no-store\r\nReferrer-Policy: no-referrer\r\n\
             X-Content-Type-Options: nosniff\r\n\
             Content-Security-Policy: default-src 'none'; img-src 'self'; style-src 'self'; \
             script-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'\r\n\
             Connection: close\r\n\r\n", self.status, self.mime, self.bytes.len())
            .and_then(|_| stream.write_all(&self.bytes))
            .and_then(|_| stream.flush())
            .map_err(|error| WebCanvasError::Transport(format!("write review response: {error}")))
    }
}

pub(super) fn is_route(path: &str) -> bool {
    path == "/review"
        || path.starts_with("/review/")
        || path == "/api/review"
        || path.starts_with("/api/review/")
}

pub(super) fn serve(
    stream: &mut impl Write,
    req: &HttpRequest,
    identity: &ResolvedIdentity,
    registry: &TenantRegistry,
) -> Result<()> {
    let Some(reviews) = &registry.reviews else {
        return Error::NotFound.reply().write(stream);
    };
    if !reviews.accepts(req) {
        return Error::InvalidAuthority.reply().write(stream);
    }
    if let Some(refusal) =
        super::tool_scopes::check_rest_scope(identity.via, identity.scopes, &req.method, &req.path)
    {
        return Response::json(
            refusal.http_status(),
            &json!({ "error": refusal.code(), "message": refusal.to_string() }),
        )
        .write(stream);
    }
    match reviews.dispatch(req, identity, registry) {
        Ok(reply) => reply,
        Err(Error::NotFound) if req.method == "GET" && req.path.starts_with("/review/") => {
            Response::new(
                "404 Not Found",
                "text/html; charset=utf-8",
                include_str!("unavailable.html").as_bytes(),
            )
        }
        Err(error) => error.reply(),
    }
    .write(stream)
}

impl Reviews {
    fn dispatch(
        &self,
        req: &HttpRequest,
        who: &ResolvedIdentity,
        registry: &TenantRegistry,
    ) -> std::result::Result<Response, Error> {
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/review") => {
                return Ok(Response::new(
                    "200 OK",
                    "text/html; charset=utf-8",
                    HTML.as_bytes(),
                ))
            }
            ("GET", "/review/client.js") => {
                return Ok(Response::new(
                    "200 OK",
                    "text/javascript; charset=utf-8",
                    JS.as_bytes(),
                ))
            }
            ("GET", "/review/style.css") => {
                return Ok(Response::new(
                    "200 OK",
                    "text/css; charset=utf-8",
                    CSS.as_bytes(),
                ))
            }
            ("POST", "/api/review") => {
                let publication: Publish = body(req)?;
                let viewer_id = publication.viewer_id.trim();
                if viewer_id.is_empty()
                    || viewer_id.chars().count() > 256
                    || viewer_id.chars().any(char::is_control)
                    || viewer_id == who.user_id
                {
                    return Err(Error::BadRequest);
                }
                let snapshot = capture::current(registry, who)?;
                let view = self.publish(who, viewer_id.to_owned(), publication.policy, snapshot)?;
                return Ok(Response::json("201 Created", &view));
            }
            (_, "/api/review" | "/review") => return Err(Error::WrongMethod),
            _ => {}
        }
        if let Some(id) = req.path.strip_prefix("/review/").filter(|id| valid_id(id)) {
            if req.method != "GET" {
                return Err(Error::WrongMethod);
            }
            self.view(id, who)?;
            return Ok(Response::new(
                "200 OK",
                "text/html; charset=utf-8",
                HTML.as_bytes(),
            ));
        }
        let path = req
            .path
            .strip_prefix("/api/review/")
            .ok_or(Error::NotFound)?;
        let (id, rest) = path.split_once('/').unwrap_or((path, ""));
        if !valid_id(id) {
            return Err(Error::NotFound);
        }
        match (req.method.as_str(), rest) {
            ("GET", "") => Ok(Response::json("200 OK", &self.view(id, who)?)),
            ("POST", "update") => {
                let update: Update = body(req)?;
                self.check_owner(id, who, update.version)?;
                let capture = capture::current(registry, who)?;
                Ok(Response::json(
                    "200 OK",
                    &self.update(id, who, update.version, update.policy, capture)?,
                ))
            }
            ("POST", "comment") => {
                let feedback: Feedback = body(req)?;
                if feedback.anchor.is_some_and(|anchor| !anchor.inside()) {
                    return Err(Error::BadRequest);
                }
                let text = feedback_text(&feedback.text)?;
                Ok(Response::json(
                    "201 Created",
                    &self.comment(id, who, feedback.version, text, feedback.anchor)?,
                ))
            }
            ("POST", "reply") => {
                let reply: Reply = body(req)?;
                let text = feedback_text(&reply.text)?;
                Ok(Response::json(
                    "201 Created",
                    &self.reply(id, who, reply.version, reply.comment_id, text)?,
                ))
            }
            ("POST", "resolve") => {
                let resolution: Resolution = body(req)?;
                Ok(Response::json(
                    "200 OK",
                    &self.resolve(id, who, resolution)?,
                ))
            }
            ("POST", "revoke") => {
                let data: Version = body(req)?;
                self.revoke(id, who, data.version)?;
                Ok(Response::json(
                    "200 OK",
                    &json!({"revoked": true, "version": data.version}),
                ))
            }
            ("GET", rest) => self.serve_version(id, rest, who),
            _ => Err(Error::WrongMethod),
        }
    }

    fn serve_version(
        &self,
        id: &str,
        path: &str,
        who: &ResolvedIdentity,
    ) -> std::result::Result<Response, Error> {
        let (resource, version) = path.split_once('/').ok_or(Error::NotFound)?;
        let version = version.parse::<u32>().map_err(|_| Error::NotFound)?;
        let download = match resource {
            "preview" => false,
            "download" => true,
            _ => return Err(Error::NotFound),
        };
        let bytes = self.bytes(id, who, version, download)?;
        if download {
            let mut reply = Response::new("200 OK", "application/octet-stream", bytes);
            reply.filename = Some(format!("openpencil-review-v{version}.op"));
            Ok(reply)
        } else {
            Ok(Response::new("200 OK", "image/png", bytes))
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

fn body<T: DeserializeOwned>(req: &HttpRequest) -> std::result::Result<T, Error> {
    if req.body.len() > MAX_BODY_BYTES {
        return Err(Error::PayloadTooLarge);
    }
    if !super::origin_guard::content_type_is_json(req.content_type.as_deref()) {
        return Err(Error::BadRequest);
    }
    serde_json::from_str(&req.body).map_err(|_| Error::BadRequest)
}

fn feedback_text(value: &str) -> std::result::Result<String, Error> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 1000 {
        return Err(Error::BadRequest);
    }
    Ok(value.to_owned())
}

#[cfg(test)]
mod tests;
