//! Desktop pump for the image-node property section: drives the
//! Search popover (Openverse → Wikimedia, TS
//! `server/api/ai/image-search.ts`), the Generate popover
//! (OpenAI / Gemini / Replicate, TS `server/api/ai/image-generate.ts`),
//! and the authorized local-image status behind the warning row.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use jian_ops_schema::node::PenNode;
use op_editor_core::agent_settings::ImageGenProfile;
use op_editor_core::image_panel_state::{
    ImageAssetCheck, ImageAssetStatus, ImageGeneratePhase, ImageSearchHit, ImageSearchSource,
};
use op_editor_core::project_images::{is_relative_source, ProjectImages};
use op_host_native::widget_host::WidgetHostNative;

use crate::asset_fetch_error::AssetFetchError;
use crate::image_generate_host::run_generate_blocking;
use crate::image_search_session::{fetch_image_data_url, OpenverseCredentials};

struct SearchOutcome {
    results: Vec<ImageSearchHit>,
    source: Option<ImageSearchSource>,
}

#[derive(Default)]
pub struct ImagePanelJobs {
    search_spawned: u64,
    search_job: Option<Receiver<SearchOutcome>>,
    generate_spawned: u64,
    generate_job: Option<Receiver<Result<String, AssetFetchError>>>,
    pub(crate) svg: crate::svg_generation_host::SvgGenerationJobs,
}

impl ImagePanelJobs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a worker is in flight (keeps the winit loop waking).
    pub fn is_pending(&self) -> bool {
        self.search_job.is_some() || self.generate_job.is_some() || self.svg.is_pending()
    }

    /// Per-frame pump: refresh the asset check, spawn newly requested
    /// search / generate jobs, land finished ones. Returns `true`
    /// when editor state changed (a repaint is due).
    pub fn pump(&mut self, host: &mut WidgetHostNative, current_path: &Option<PathBuf>) -> bool {
        let mut changed = false;
        changed |= self.refresh_asset_check(host, current_path);
        changed |= self.spawn_search_if_requested(host);
        changed |= self.poll_search(host);
        changed |= self.spawn_generate_if_requested(host);
        changed |= self.poll_generate(host);
        changed
    }

    // --- Local-asset check -------------------------------------------

    fn refresh_asset_check(
        &mut self,
        host: &mut WidgetHostNative,
        current_path: &Option<PathBuf>,
    ) -> bool {
        let next = selected_image_src(host).map(|(node_id, src)| ImageAssetCheck {
            status: asset_status(
                &src,
                current_path.is_some(),
                &host.editor_state().project_images,
            ),
            node_id,
            src,
        });
        let current = &mut host.editor_state_mut().editor_ui.image_panel.asset_check;
        if *current == next {
            return false;
        }
        *current = next;
        true
    }

    // --- Search --------------------------------------------------------

    fn spawn_search_if_requested(&mut self, host: &mut WidgetHostNative) -> bool {
        let state = host.editor_state();
        let panel = &state.editor_ui.image_panel;
        if !panel.search_loading || panel.search_epoch == self.search_spawned {
            return false;
        }
        self.search_spawned = panel.search_epoch;
        let query = panel.search_query.text().to_owned();
        let credentials = OpenverseCredentials::from_state(state);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(run_search_blocking(&query, credentials.as_ref()));
        });
        self.search_job = Some(rx);
        false
    }

    fn poll_search(&mut self, host: &mut WidgetHostNative) -> bool {
        let Some(rx) = self.search_job.as_ref() else {
            return false;
        };
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => SearchOutcome {
                results: Vec::new(),
                source: None,
            },
        };
        self.search_job = None;
        let panel = &mut host.editor_state_mut().editor_ui.image_panel;
        panel.search_loading = false;
        // Land the results only if the popover is still open (a
        // dismissed popover discards the late response).
        if panel.search_open {
            panel.search_results = outcome.results;
            panel.search_source = outcome.source;
        }
        host.mark_editor_state_dirty();
        true
    }

    // --- Generate --------------------------------------------------------

    fn spawn_generate_if_requested(&mut self, host: &mut WidgetHostNative) -> bool {
        let state = host.editor_state();
        let panel = &state.editor_ui.image_panel;
        if panel.generate_phase != ImageGeneratePhase::Loading
            || panel.generate_epoch == self.generate_spawned
        {
            return false;
        }
        self.generate_spawned = panel.generate_epoch;
        let prompt = panel.generate_prompt.text().to_owned();
        let Some(profile) = active_image_gen_profile(state).cloned() else {
            let panel = &mut host.editor_state_mut().editor_ui.image_panel;
            panel.generate_phase = ImageGeneratePhase::Error;
            panel.generate_error = "Image generation not configured".to_string();
            return true;
        };
        let (width, height) = selected_image_dimensions(host);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // `run_generate_blocking` reports its provider's own message;
            // carry it so the panel's error text is unchanged.
            let _ = tx.send(
                run_generate_blocking(&prompt, &profile, width, height)
                    .map_err(|error| AssetFetchError::Generate(error.to_string())),
            );
        });
        self.generate_job = Some(rx);
        false
    }

    fn poll_generate(&mut self, host: &mut WidgetHostNative) -> bool {
        let Some(rx) = self.generate_job.as_ref() else {
            return false;
        };
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(AssetFetchError::GenerateWorkerVanished),
        };
        self.generate_job = None;
        let panel = &mut host.editor_state_mut().editor_ui.image_panel;
        if panel.generate_open && panel.generate_phase == ImageGeneratePhase::Loading {
            match outcome {
                Ok(url) => {
                    panel.generate_preview = Some(Arc::new(url));
                    panel.generate_phase = ImageGeneratePhase::Preview;
                }
                Err(error) => {
                    // TS truncates the surfaced message to 200 chars.
                    panel.generate_error = error.to_string().chars().take(200).collect();
                    panel.generate_phase = ImageGeneratePhase::Error;
                }
            }
        }
        host.mark_editor_state_dirty();
        true
    }
}

fn selected_image_src(host: &WidgetHostNative) -> Option<(String, String)> {
    match host.editor_state().selected_node() {
        Some(PenNode::Image(image)) => Some((image.base.id.clone(), image.src.to_string())),
        _ => None,
    }
}

fn selected_image_dimensions(host: &WidgetHostNative) -> (Option<f64>, Option<f64>) {
    use jian_ops_schema::sizing::SizingBehavior;
    match host.editor_state().selected_node() {
        Some(PenNode::Image(image)) => {
            let num = |s: &Option<SizingBehavior>| match s {
                Some(SizingBehavior::Number(px)) => Some(*px),
                _ => None,
            };
            (num(&image.width), num(&image.height))
        }
        _ => (None, None),
    }
}

pub(crate) fn active_image_gen_profile(
    state: &op_editor_core::EditorState,
) -> Option<&ImageGenProfile> {
    state
        .editor_ui
        .agent_settings
        .active_image_gen_profile()
        .filter(|p| p.usable())
}

fn asset_status(src: &str, has_document_path: bool, images: &ProjectImages) -> ImageAssetStatus {
    let trimmed = src.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty()
        || lower.starts_with("data:")
        || lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("blob:")
    {
        return ImageAssetStatus::Ok;
    }
    if images.get(src).is_some() {
        ImageAssetStatus::LinkedLocal
    } else if !has_document_path && is_relative_source(src) {
        ImageAssetStatus::Unresolved
    } else {
        ImageAssetStatus::Missing
    }
}

// --- Search backend (TS image-search.ts) -----------------------------
//
// The provider ladder (Openverse → two-keyword retry → Wikimedia, result
// parsing, thumbnail materialization) is single-sourced in
// `op_host_services::web_image_search`. The desktop supplies its own
// client (desktop user-agent) and its own thumbnail fetcher so each
// downloaded thumb still goes through the skia down-scale pass before it
// becomes a `data:` URL the panel painter renders (and writes into
// `ImageNode.src` on select).

fn run_search_blocking(query: &str, credentials: Option<&OpenverseCredentials>) -> SearchOutcome {
    // Runtime-aware bridge (see `image_generate_host::run_generate_blocking`):
    // a private current-thread runtime here would abort the process if this
    // sync entry point were ever reached from a tokio worker.
    op_host_services::chat_runtime::block_on_anywhere(run_search(query, credentials))
}

async fn run_search(query: &str, credentials: Option<&OpenverseCredentials>) -> SearchOutcome {
    let Ok(client) = reqwest::Client::builder()
        .use_rustls_tls()
        .timeout(Duration::from_secs(8))
        .user_agent(concat!("openpencil-desktop/", env!("CARGO_PKG_VERSION")))
        .build()
    else {
        return SearchOutcome {
            results: Vec::new(),
            source: None,
        };
    };
    let outcome = op_host_services::web_image_search::run_search_with_fetcher(
        &client,
        query,
        credentials.map(OpenverseCredentials::as_web),
        |url: String| {
            let client = client.clone();
            async move { fetch_image_data_url(&client, &url).await }
        },
    )
    .await;
    SearchOutcome {
        results: outcome
            .results
            .into_iter()
            .map(|hit| ImageSearchHit {
                id: hit.id,
                thumb_data_url: Arc::new(hit.thumb_data_url),
                attribution: hit.attribution,
            })
            .collect(),
        source: outcome.source.map(|source| match source {
            "openverse" => ImageSearchSource::Openverse,
            _ => ImageSearchSource::Wikimedia,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_panel_generation_sends_user_prompt_without_page_context() {
        let (profile, request) = crate::image_generate_host::test_support::capture_provider();
        let mut host = WidgetHostNative::new();
        let state = host.editor_state_mut();
        state.doc.name = Some("Brand Design Portfolio".into());
        state.editor_ui.agent_settings.image_gen_profiles = vec![profile.clone()];
        state.editor_ui.agent_settings.active_image_gen_profile_id = Some(profile.id);
        let prompt = "  My exact hand-written image prompt.\n Keep this wording.  ";
        let panel = &mut state.editor_ui.image_panel;
        panel.generate_prompt.set_text(prompt);
        panel.generate_phase = ImageGeneratePhase::Loading;
        panel.generate_epoch = 1;
        let mut jobs = ImagePanelJobs::new();
        assert!(!jobs.spawn_generate_if_requested(&mut host));
        let body = request.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(body["prompt"], prompt);
        assert!(jobs
            .generate_job
            .take()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .is_ok());
    }

    #[test]
    fn asset_status_reflects_the_project_binding_instead_of_probing_paths() {
        let empty = ProjectImages::default();
        assert_eq!(
            asset_status("data:image/png;base64,AA==", false, &empty),
            ImageAssetStatus::Ok
        );
        assert_eq!(
            asset_status("https://x/y.png", false, &empty),
            ImageAssetStatus::Ok
        );
        assert_eq!(
            asset_status("./a.png", false, &empty),
            ImageAssetStatus::Unresolved
        );
        assert_eq!(
            asset_status("/tmp/absolute.png", true, &empty),
            ImageAssetStatus::Missing
        );
        let linked = ProjectImages::from_wire(serde_json::json!({
            "./a.png": "data:image/png;base64,AA=="
        }));
        assert_eq!(
            asset_status("./a.png", true, &linked),
            ImageAssetStatus::LinkedLocal
        );
        assert_eq!(
            asset_status("missing.png", true, &linked),
            ImageAssetStatus::Missing
        );
    }
}
