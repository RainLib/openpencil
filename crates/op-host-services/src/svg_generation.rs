//! QuiverAI's native text-to-SVG transport. This is separate from image
//! generation and returns source for the editable SVG importer.
//!
//! Contract: <https://docs.quiver.ai/api-reference/create-svgs/generate-svg>.
//! Default production model: <https://quiver.ai/models/arrow-2>.

use std::{fmt, time::Duration};

use op_editor_core::svg_generation_session::MAX_SVG_PROMPT_CHARS as MAX_PROMPT_CHARS;
use reqwest::{header, Client, ClientBuilder, Request};
use serde::{Deserialize, Serialize};

const QUIVER_ENDPOINT: &str = "https://api.quiver.ai/v1/svgs/generations";
const QUIVER_MODEL: &str = "arrow-2";
const SVG_MIME_TYPE: &str = "image/svg+xml";
const MAX_RESPONSE_MIB: usize = 4;
const MAX_RESPONSE_BYTES: usize = MAX_RESPONSE_MIB * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Explicit operator opt-in. Kept on the host, outside shared editor state.
pub fn operator_quiver_api_key() -> Option<String> {
    let key = std::env::var("OPENPENCIL_QUIVER_API_KEY").ok()?;
    valid_key(key.trim()).then_some(key)
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic())
}

/// Safe to surface at the host boundary. No variant stores input, a response
/// body, or raw transport/parser diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgGenerationError {
    MissingApiKey,
    InvalidApiKey,
    MissingPrompt,
    PromptTooLong,
    ClientBuild,
    RequestBuild,
    RequestFailed,
    RequestTimedOut,
    HttpStatus {
        status: u16,
    },
    /// The capped reader stopped on a size violation or an interrupted body.
    ResponseBodyUnavailable,
    InvalidResponse,
    MissingSvg,
    InvalidSvg,
}

impl fmt::Display for SvgGenerationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingApiKey => f.write_str("QuiverAI API key is required"),
            Self::InvalidApiKey => f.write_str("QuiverAI API key contains unsupported characters"),
            Self::MissingPrompt => f.write_str("An SVG generation prompt is required"),
            Self::PromptTooLong => {
                write!(f, "The SVG prompt exceeds {MAX_PROMPT_CHARS} characters")
            }
            Self::ClientBuild => f.write_str("Could not initialize the QuiverAI HTTP client"),
            Self::RequestBuild => f.write_str("Could not prepare the QuiverAI SVG request"),
            Self::RequestFailed => f.write_str("The QuiverAI SVG request failed"),
            Self::RequestTimedOut => f.write_str("The QuiverAI SVG request timed out"),
            Self::HttpStatus { status } => write!(f, "QuiverAI returned HTTP {status}"),
            Self::ResponseBodyUnavailable => write!(
                f,
                "Could not read the QuiverAI response within the {MAX_RESPONSE_MIB} MiB limit"
            ),
            Self::InvalidResponse => f.write_str("QuiverAI returned an invalid SVG response"),
            Self::MissingSvg => f.write_str("QuiverAI returned no SVG"),
            Self::InvalidSvg => f.write_str("QuiverAI did not return inline SVG markup"),
        }
    }
}

impl std::error::Error for SvgGenerationError {}

#[derive(Serialize)]
struct GenerationRequest<'a> {
    model: &'static str,
    prompt: &'a str,
    n: u8,
    stream: bool,
}

#[derive(Deserialize)]
struct GenerationResponse {
    data: Vec<SvgDocument>,
}

#[derive(Deserialize)]
struct SvgDocument {
    mime_type: String,
    svg: String,
}

/// Perform one non-streaming generation at the fixed QuiverAI endpoint.
///
/// Returns the first document's inline SVG without rewriting it. The caller
/// must give the untrusted markup to the editable importer, not render it as
/// active markup. This transport never follows output URLs.
pub async fn generate_quiver_svg(
    api_key: &str,
    prompt: &str,
) -> Result<String, SvgGenerationError> {
    let api_key = validate_inputs(api_key, prompt)?;
    let client = client_builder()
        .build()
        .map_err(|_| SvgGenerationError::ClientBuild)?;
    let request = generation_request(&client, api_key, prompt)?;
    send_generation(&client, request).await
}

fn validate_inputs<'key>(
    api_key: &'key str,
    prompt: &str,
) -> Result<&'key str, SvgGenerationError> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return Err(SvgGenerationError::MissingApiKey);
    }
    if !valid_key(api_key) {
        return Err(SvgGenerationError::InvalidApiKey);
    }
    if prompt.trim().is_empty() {
        return Err(SvgGenerationError::MissingPrompt);
    }
    if prompt.chars().take(MAX_PROMPT_CHARS + 1).count() > MAX_PROMPT_CHARS {
        return Err(SvgGenerationError::PromptTooLong);
    }
    Ok(api_key)
}

fn client_builder() -> ClientBuilder {
    Client::builder()
        .use_rustls_tls()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        // A failed connection does not prove the provider did not bill it.
        .retry(reqwest::retry::never())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
}

fn generation_request(
    client: &Client,
    api_key: &str,
    prompt: &str,
) -> Result<Request, SvgGenerationError> {
    client
        .post(QUIVER_ENDPOINT)
        .bearer_auth(api_key)
        .header(header::ACCEPT, "application/json")
        .json(&GenerationRequest {
            model: QUIVER_MODEL,
            prompt,
            n: 1,
            stream: false,
        })
        .build()
        .map_err(|_| SvgGenerationError::RequestBuild)
}

async fn send_generation(client: &Client, request: Request) -> Result<String, SvgGenerationError> {
    let response = client.execute(request).await.map_err(|error| {
        if error.is_timeout() {
            SvgGenerationError::RequestTimedOut
        } else {
            SvgGenerationError::RequestFailed
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        // Do not buffer or echo the body, even for a redirect.
        return Err(SvgGenerationError::HttpStatus {
            status: status.as_u16(),
        });
    }
    let bytes = crate::web_image_search::read_capped(response, MAX_RESPONSE_BYTES)
        .await
        .ok_or(SvgGenerationError::ResponseBodyUnavailable)?;
    inline_svg(&bytes)
}

fn inline_svg(body: &[u8]) -> Result<String, SvgGenerationError> {
    let response: GenerationResponse =
        serde_json::from_slice(body).map_err(|_| SvgGenerationError::InvalidResponse)?;
    // Quiver's planner can return more outputs than requested. Use the
    // first complete document in the response without relying on n == 1.
    let first = response
        .data
        .into_iter()
        .next()
        .ok_or(SvgGenerationError::MissingSvg)?;
    if first.mime_type != SVG_MIME_TYPE
        // Recognize the SVG root, including XML declarations and comments.
        // This is not XML validation or sanitization. The importer owns that.
        || op_util::image_dimensions::encoded_svg_intrinsic_metadata(first.svg.as_bytes()).is_none()
    {
        return Err(SvgGenerationError::InvalidSvg);
    }
    Ok(first.svg)
}

#[cfg(test)]
#[path = "svg_generation_tests.rs"]
mod tests;
