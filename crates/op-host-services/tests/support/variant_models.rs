//! Two loopback-only OpenAI-compatible test transports. The planner and
//! generator are real callers; only model responses are scripted.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use op_editor_core::{BuiltinAgentConfig, BuiltinAgentKind, BuiltinAgentPresetKey};
use serde_json::{json, Value};

pub const BRIEF: &str = "Design one 390×844 mobile dashboard for a neighborhood library";
pub const WAIT: Duration = Duration::from_secs(20);
pub const AZURE: &str = "test-azure-orchestration";
pub const EMBER: &str = "test-ember-orchestration";

pub fn evidence_path(file: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("OP_VARIANT_MODEL_EVIDENCE_DIR")?);
    std::fs::create_dir_all(&dir).expect("create fixture evidence directory");
    Some(dir.join(file))
}

#[derive(Debug, Clone)]
pub struct ModelCall {
    pub path: String,
    pub model: String,
    pub planner: bool,
    pub has_brief: bool,
    pub uses_predecessor: bool,
    pub inherits_azure_content: bool,
}

pub struct LoopbackModel {
    base_url: String,
    calls: Arc<Mutex<Vec<ModelCall>>>,
    held: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LoopbackModel {
    pub fn new(mark: &'static str, color: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback fixture");
        listener.set_nonblocking(true).unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let held = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (calls, held, stop) = (calls.clone(), held.clone(), stop.clone());
            thread::spawn(move || {
                let mut requests = Vec::new();
                while !stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let (calls, held) = (calls.clone(), held.clone());
                            requests.push(thread::spawn(move || {
                                respond(stream, &calls, &held, mark, color);
                            }));
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(error) => panic!("loopback fixture failed: {error}"),
                    }
                }
                for request in requests {
                    request.join().unwrap();
                }
            })
        };
        Self {
            base_url,
            calls,
            held,
            stop,
            thread: Some(thread),
        }
    }

    pub fn config(&self, id: &str, model: &str) -> BuiltinAgentConfig {
        BuiltinAgentConfig {
            id: id.into(),
            preset: BuiltinAgentPresetKey::Custom,
            display_name: id.into(),
            kind: BuiltinAgentKind::OpenAiCompat,
            api_key: "loopback-fixture-not-a-credential".into(),
            models: vec![model.into()],
            base_url: self.base_url.clone(),
            enabled: true,
        }
    }

    pub fn hold_generation(&self, held: bool) {
        self.held.store(held, Ordering::Release);
    }

    pub fn calls(&self) -> Vec<ModelCall> {
        self.calls.lock().unwrap().clone()
    }

    pub fn assert_transport(&self, model: &str) {
        let calls = self.calls();
        assert!(calls.iter().any(|call| call.planner), "{calls:?}");
        assert!(calls.iter().any(|call| !call.planner), "{calls:?}");
        assert!(
            calls.iter().all(|call| call.path == "/v1/chat/completions"
                && call.model == model
                && call.has_brief),
            "{calls:?}"
        );
    }
}

impl Drop for LoopbackModel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.hold_generation(false);
        self.thread.take().unwrap().join().unwrap();
    }
}

fn read_body(stream: &mut TcpStream) -> Option<(String, Value)> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let path = line.split_whitespace().nth(1)?.to_owned();
    let mut content_len = 0;
    loop {
        line.clear();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_len = value.trim().parse().ok()?;
            }
        }
    }
    let mut body = vec![0; content_len];
    reader.read_exact(&mut body).ok()?;
    Some((path, serde_json::from_slice(&body).ok()?))
}

fn respond(
    mut stream: TcpStream,
    calls: &Mutex<Vec<ModelCall>>,
    held: &AtomicBool,
    mark: &str,
    color: &str,
) {
    let Some((path, body)) = read_body(&mut stream) else {
        return;
    };
    let prompt = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let predecessor = prompt
        .split_once("Predecessor layers (editable IDs):\n")
        .and_then(|(_, nodes)| {
            serde_json::Deserializer::from_str(nodes)
                .into_iter::<Value>()
                .next()
        })
        .and_then(Result::ok);
    let planner = prompt.contains("PLAN OUTPUT SHAPE")
        || prompt.contains("Plan one variation of the editable predecessor");
    calls.lock().unwrap().push(ModelCall {
        path,
        model: body["model"].as_str().unwrap().into(),
        planner,
        has_brief: prompt.contains(BRIEF),
        uses_predecessor: predecessor.is_some(),
        inherits_azure_content: predecessor
            .as_ref()
            .is_some_and(|nodes| nodes.to_string().contains("Azure Library")),
    });
    let content = if let Some(nodes) = predecessor {
        if planner {
            json!({"summary":"Change the inherited Library Overview","inspiration":"a museum exhibit"}).to_string()
        } else if prompt.contains("Iteration mode: style.") {
            let section = named(&nodes, "Library Overview").expect("existing section");
            format!("U({}, {});", section["id"], json!({"fill":color}))
        } else if prompt.contains("Iteration mode: creative.") {
            let title = named(&nodes, "Overview title").expect("existing title");
            format!(
                "U({}, {});",
                title["id"],
                json!({"content":format!("Exhibit · {mark}")})
            )
        } else {
            let section = named(&nodes, "Library Overview").expect("existing section");
            format!("U({}, {});", section["id"], json!({"gap":36}))
        }
    } else if planner {
        json!({
            "rootFrame": {"id":"root","name":"Library","width":390,"height":844,
                "layout":"vertical","fill":[{"type":"solid","color":"#FFFFFF"}]},
            "sharedContext": {},
            "subtasks":[{"id":"hero","label":"Library Overview","region":{"width":390,"height":250}}]
        }).to_string()
    } else {
        let section = json!({
            "type":"frame","name":"Library Overview","x":0,"y":0,"width":390,"height":250,
            "layout":"vertical","padding":24,"gap":12,
            "fill":[{"type":"solid","color":color}],
            "children":[
                {"type":"text","name":"Overview title","content":mark,"fontSize":24,"fill":"#FFFFFF"},
                {"type":"text","name":"Overview detail","content":"Browse books from your local library","fontSize":16,"fill":"#FFFFFF"}
            ]
        });
        format!("I(null, {section});")
    };
    let data = json!({"choices":[{"delta":{"content":content}}]});
    let sse = format!("data: {data}\n\ndata: [DONE]\n\n");
    let headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        sse.len()
    );
    if stream.write_all(headers.as_bytes()).is_err() {
        return;
    }
    if !planner {
        let started = Instant::now();
        while held.load(Ordering::Acquire) && started.elapsed() < WAIT {
            thread::sleep(Duration::from_millis(2));
        }
    }
    // The stream may have been intentionally cancelled by the member stop.
    let _ = stream.write_all(sse.as_bytes());
}

fn named<'a>(forest: &'a Value, name: &str) -> Option<&'a Value> {
    forest.as_array()?.iter().find_map(|node| {
        if node["name"] == name {
            Some(node)
        } else {
            named(&node["children"], name)
        }
    })
}
