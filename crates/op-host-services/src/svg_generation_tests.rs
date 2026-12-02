use super::*;
use reqwest::{Method, Url};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const FIXTURE_KEY: &str = "r121-fixture-only-not-a-real-key";
const PROMPT: &str = "  A compass mark\nwith a small Ω  ";
const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><rect width="4" height="4"/></svg>"#;

fn expected_request() -> Value {
    json!({"model": "arrow-2", "prompt": PROMPT, "n": 1, "stream": false})
}

fn fixture_response(svg: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "id": "r121-fixture",
        "created": 0,
        "data": [{"mime_type": "image/svg+xml", "svg": svg}],
        "usage": {"input_tokens": 4, "output_tokens": 20, "total_tokens": 24}
    }))
    .unwrap()
}

#[test]
fn builds_exact_json_and_sensitive_bearer_at_the_fixed_production_endpoint() {
    let client = client_builder().build().unwrap();
    let request = generation_request(&client, FIXTURE_KEY, PROMPT).unwrap();
    assert_eq!(request.method(), &Method::POST);
    assert_eq!(
        request.url().as_str(),
        "https://api.quiver.ai/v1/svgs/generations"
    );
    assert_eq!(request.headers()[header::ACCEPT], "application/json");
    assert_eq!(request.headers()[header::CONTENT_TYPE], "application/json");
    let auth = &request.headers()[header::AUTHORIZATION];
    assert_eq!(auth.to_str().unwrap(), format!("Bearer {FIXTURE_KEY}"));
    assert!(auth.is_sensitive());
    let body = request.body().and_then(reqwest::Body::as_bytes).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(body).unwrap(),
        expected_request()
    );
}

#[test]
fn validates_blank_inputs_header_injection_and_doc_prompt_limit() {
    assert_eq!(
        validate_inputs(" \t", PROMPT),
        Err(SvgGenerationError::MissingApiKey)
    );
    assert_eq!(
        validate_inputs("fixture\r\nX-Injected: fixture", PROMPT),
        Err(SvgGenerationError::InvalidApiKey)
    );
    assert_eq!(
        validate_inputs(FIXTURE_KEY, "\n "),
        Err(SvgGenerationError::MissingPrompt)
    );
    let max = "界".repeat(10_000);
    assert_eq!(validate_inputs(FIXTURE_KEY, &max), Ok(FIXTURE_KEY));
    assert_eq!(
        validate_inputs(FIXTURE_KEY, &(max + "界")),
        Err(SvgGenerationError::PromptTooLong)
    );
}

#[test]
fn returns_svg_as_received_and_uses_the_first_document_in_a_batch() {
    let xml =
        format!("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- generated -->\n{SVG}\n");
    for svg in [SVG, xml.as_str(), "<svg/>"] {
        assert_eq!(inline_svg(&fixture_response(svg)).unwrap(), svg);
    }
    let body = json!({"data": [
        {"mime_type": "image/svg+xml", "svg": &xml},
        {"mime_type": "image/svg+xml", "svg": "<svg/>"}
    ]});
    assert_eq!(
        inline_svg(&serde_json::to_vec(&body).unwrap()).unwrap(),
        xml
    );
}

#[test]
fn rejects_invalid_json_missing_fields_empty_results_and_non_svg_payloads() {
    use SvgGenerationError::{InvalidResponse, InvalidSvg, MissingSvg};
    for malformed in [
        "not JSON",
        "{}",
        r#"{"data":[{"url":"https://example.invalid/never-fetch"}]}"#,
        r#"{"data":[{"mime_type":"image/svg+xml","svg":null}]}"#,
    ] {
        assert_eq!(inline_svg(malformed.as_bytes()), Err(InvalidResponse));
    }
    assert_eq!(inline_svg(&[0xff]), Err(InvalidResponse));
    assert_eq!(inline_svg(br#"{"data":[]}"#), Err(MissingSvg));
    for not_svg in [
        "",
        "<svg",
        "<svg-wrapper/>",
        "<!-- <svg/> --><html/>",
        "<?xml version=\"1.0\"?><html><svg/></html>",
        "https://example.invalid/never-fetch.svg",
        "data:image/svg+xml;base64,PHN2Zy8+",
    ] {
        assert_eq!(
            inline_svg(&fixture_response(not_svg)),
            Err(InvalidSvg),
            "{not_svg:?}"
        );
    }
    let raster_mime = json!({"data": [{"mime_type": "image/png", "svg": SVG}]});
    assert_eq!(
        inline_svg(&serde_json::to_vec(&raster_mime).unwrap()),
        Err(InvalidSvg)
    );
}

fn fixed_reply(status: &str, extra_headers: &str, body: &[u8]) -> Vec<u8> {
    let mut response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n{extra_headers}\r\n",
        body.len()
    )
    .into_bytes();
    response.extend_from_slice(body);
    response
}

/// The real requester/parser runs against one loopback response. The test
/// overrides the request URL, not the production endpoint or client policy.
async fn exchange(reply: Vec<u8>, hold_open: bool) -> Result<String, SvgGenerationError> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let client = client_builder().https_only(false).build().unwrap();
    let mut request = generation_request(&client, FIXTURE_KEY, PROMPT).unwrap();
    *request.url_mut() = Url::parse(&format!("http://{addr}/v1/svgs/generations")).unwrap();

    let server = async {
        let (socket, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(socket);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            assert!(stream.read_line(&mut head).await.unwrap() > 0);
        }
        let len: usize = head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(key, _)| key.eq_ignore_ascii_case("Content-Length"))
            .unwrap()
            .1
            .trim()
            .parse()
            .unwrap();
        let mut posted = vec![0; len];
        stream.read_exact(&mut posted).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&posted).unwrap(),
            expected_request()
        );
        let mut socket = stream.into_inner();
        socket.write_all(&reply).await.unwrap();
        // For cap tests, the peer stays open and never supplies the end of
        // the body. The client must finish without waiting for EOF.
        (head, hold_open.then_some(socket))
    };
    let (result, (head, _open_socket)) =
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(send_generation(&client, request), server)
        })
        .await
        .expect("the client cannot follow a redirect, retry, or wait on an already over-cap body");
    assert!(head.starts_with("POST /v1/svgs/generations HTTP/1.1\r\n"));
    assert!(head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .any(|(key, value)| {
            key.eq_ignore_ascii_case("Authorization")
                && value.trim() == format!("Bearer {FIXTURE_KEY}")
        }));
    result
}

#[tokio::test]
async fn handles_successful_and_invalid_success_bodies_over_http() {
    let body = fixture_response(SVG);
    let success = exchange(fixed_reply("200 OK", "", &body), false).await;
    assert_eq!(success.unwrap(), SVG);
    let invalid = exchange(fixed_reply("200 OK", "", b"not JSON"), false).await;
    assert_eq!(invalid, Err(SvgGenerationError::InvalidResponse));
}

#[tokio::test]
async fn status_errors_are_redacted_and_redirects_are_not_followed() {
    let body = format!("{{\"message\":\"upstream detail {FIXTURE_KEY}\"}}");
    for (status, expected, headers) in [
        ("401 Unauthorized", 401, ""),
        ("429 Too Many Requests", 429, "Retry-After: 0\r\n"),
        ("503 Service Unavailable", 503, ""),
        (
            "307 Temporary Redirect",
            307,
            "Location: /do-not-follow\r\n",
        ),
    ] {
        let result = exchange(fixed_reply(status, headers, body.as_bytes()), false).await;
        let error = result.unwrap_err();
        assert_eq!(error, SvgGenerationError::HttpStatus { status: expected });
        let rendered = format!("{error:?} {error}");
        for secret in [FIXTURE_KEY, "upstream detail", "/do-not-follow"] {
            assert!(!rendered.contains(secret));
        }
    }
}

#[tokio::test]
async fn does_not_resubmit_a_post_when_the_peer_drops_the_connection() {
    let result = exchange(Vec::new(), false).await;
    assert_eq!(result, Err(SvgGenerationError::RequestFailed));
}

#[tokio::test]
async fn stops_on_oversized_content_length_and_chunked_bodies_without_eof() {
    let declared = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        MAX_RESPONSE_BYTES + 1
    );
    let result = exchange(declared.into_bytes(), true).await;
    assert_eq!(result, Err(SvgGenerationError::ResponseBodyUnavailable));

    let mut chunked = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",
        MAX_RESPONSE_BYTES
    )
    .into_bytes();
    // No terminating zero chunk. Without the streaming cap, reads stall.
    chunked.resize(chunked.len() + MAX_RESPONSE_BYTES, b' ');
    chunked.extend_from_slice(b"\r\n1\r\n \r\n");
    let result = exchange(chunked, true).await;
    assert_eq!(result, Err(SvgGenerationError::ResponseBodyUnavailable));
}
