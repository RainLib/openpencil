//! The window-owned Desktop composer index. A single cancellable worker
//! publishes metadata for the currently mounted saved design only.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use op_editor_core::chat::composer_mentions::{ChatProjectFile, ChatProjectFiles};
use op_editor_core::chat::MAX_ATTACHMENT_BYTES;
use winit::event_loop::EventLoopProxy;

use crate::{DesktopApp, DesktopEvent};
use chat_project_files::{ProjectListing, ProjectScope, RootLimits};

#[path = "chat_project_files.rs"]
mod chat_project_files;
#[path = "chat_project_fs.rs"]
mod chat_project_fs;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    epoch: u64,
    path: PathBuf,
}

impl Binding {
    pub fn active(app: &DesktopApp) -> Option<Self> {
        if app.host.home_visible() || app.host.editor_state().is_bundled_library() {
            return None;
        }
        let path = app.current_path.as_ref()?;
        if !op_host_services::doc_io::is_supported_document(path) {
            return None;
        }
        Some(Self {
            epoch: app.host.document_epoch(),
            path: path.clone(),
        })
    }
}

type Outcome = std::io::Result<(ProjectScope, ProjectListing)>;

struct Job {
    cancelled: Arc<AtomicBool>,
    receive: mpsc::Receiver<Outcome>,
}

impl Job {
    fn spawn(
        binding: Binding,
        chosen_root: Option<PathBuf>,
        grant: Option<ProjectScope>,
        wake: Option<EventLoopProxy<DesktopEvent>>,
    ) -> std::io::Result<Self> {
        let (send, receive) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancelled);
        std::thread::Builder::new()
            .name("chat-project-index".into())
            .spawn(move || {
                let outcome = (|| {
                    let scope = match grant {
                        Some(grant) => grant,
                        None => {
                            ProjectScope::grant(&binding.path, chosen_root.as_deref(), &limits())?
                        }
                    };
                    let listing = scope.scan(&binding.path, MAX_ATTACHMENT_BYTES as u64, || {
                        stop.load(Ordering::Relaxed)
                    })?;
                    Ok((scope, listing))
                })();
                let _ = send.send(outcome);
                if let Some(wake) = wake {
                    let _ = wake.send_event(DesktopEvent::ChatProjectReady);
                }
            })?;
        Ok(Self { cancelled, receive })
    }
}

struct Snapshot {
    first: u32,
    listing: ProjectListing,
    visible: Arc<Vec<ChatProjectFile>>,
}

#[derive(Default)]
pub(super) struct ProjectContext {
    binding: Option<Binding>,
    chosen_root: Option<PathBuf>,
    grant: Option<ProjectScope>,
    snapshot: Option<Snapshot>,
    job: Option<Job>,
    open: bool,
    failed: bool,
    next_id: u32,
}

impl ProjectContext {
    fn reset_scan(&mut self) {
        self.snapshot = None;
        self.failed = false;
        if let Some(job) = &self.job {
            job.cancelled.store(true, Ordering::Relaxed);
        }
    }

    fn set_binding(&mut self, binding: Option<Binding>) {
        if self.binding != binding {
            self.reset_scan();
            self.grant = None;
            self.chosen_root = None;
            self.binding = binding;
        }
    }

    pub fn choose_root(&mut self, binding: Binding, root: PathBuf) {
        self.set_binding(Some(binding));
        self.reset_scan();
        self.grant = None;
        self.chosen_root = Some(root);
    }

    fn sync(
        &mut self,
        binding: Option<Binding>,
        open: bool,
        wake: Option<EventLoopProxy<DesktopEvent>>,
    ) -> ChatProjectFiles {
        self.set_binding(binding);
        if !open && self.open {
            self.reset_scan();
        }
        self.open = open;
        self.poll();
        let Some(binding) = &self.binding else {
            return ChatProjectFiles::NeedsSavedDesign;
        };
        if open && self.snapshot.is_none() && !self.failed && self.job.is_none() {
            match Job::spawn(
                binding.clone(),
                self.chosen_root.clone(),
                self.grant.clone(),
                wake,
            ) {
                Ok(job) => self.job = Some(job),
                Err(_) => self.failed = true,
            }
        }
        if let Some(snapshot) = &self.snapshot {
            ChatProjectFiles::Ready {
                files: Arc::clone(&snapshot.visible),
                limited: snapshot.listing.limited,
            }
        } else if self.failed {
            ChatProjectFiles::Unavailable
        } else {
            ChatProjectFiles::Loading
        }
    }

    fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        let outcome = match job.receive.try_recv() {
            Ok(outcome) => outcome.ok(),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let cancelled = job.cancelled.load(Ordering::Relaxed);
        self.job = None;
        if cancelled || !self.open {
            return;
        }
        let Some((grant, listing)) = outcome else {
            self.failed = true;
            return;
        };
        let first = self.next_id;
        let Some(end) = first.checked_add(listing.entries.len() as u32) else {
            self.failed = true;
            return;
        };
        self.next_id = end;
        let visible = listing
            .entries
            .iter()
            .zip(first..end)
            .map(|(entry, id)| ChatProjectFile {
                id,
                name: entry.name.clone(),
                relative_path: entry.relative_path.clone(),
            })
            .collect();
        self.grant = Some(grant);
        self.snapshot = Some(Snapshot {
            first,
            listing,
            visible: Arc::new(visible),
        });
    }

    pub fn read_selected<T>(
        &self,
        binding: &Binding,
        id: u32,
        read: impl FnOnce(&str, &File) -> Option<T>,
    ) -> Option<T> {
        if self.binding.as_ref() != Some(binding) {
            return None;
        }
        let snapshot = self.snapshot.as_ref()?;
        let entry = snapshot
            .listing
            .entries
            .get(id.checked_sub(snapshot.first)? as usize)?;
        let file = self.grant.as_ref()?.resolve(&binding.path, entry).ok()?;
        let output = read(&entry.name, &file.file)?;
        file.unchanged().then_some(output)
    }
}

pub(super) fn sync_sources(app: &mut DesktopApp) {
    let binding = Binding::active(app);
    let state = app.host.editor_state_mut();
    let status = app.chat_project.sync(
        binding,
        state.chat.context_mention_open(),
        app.mcp_wake_proxy.clone(),
    );
    let project = &mut state.editor_ui.chat_mention_sources.project_files;
    if project.as_ref() != Some(&status) {
        *project = Some(status);
        // An entry may have moved or disappeared. Never keep a positional
        // highlight from a previous project's rows.
        if state.chat.context_mention_open() {
            state.chat.set_mention_highlight(0, 0);
        }
        app.redraw_dirty = true;
    }
}

pub(super) fn choose_folder(app: &mut DesktopApp) -> bool {
    let Some(binding) = Binding::active(app) else {
        return false;
    };
    let mut dialog =
        rfd::FileDialog::new().set_title("Choose a folder containing the active design");
    if let Some(parent) = binding.path.parent() {
        dialog = dialog.set_directory(parent);
    }
    let Some(folder) = dialog.pick_folder() else {
        return false;
    };
    if Binding::active(app).as_ref() != Some(&binding) {
        return false;
    }
    app.chat_project.choose_root(binding, folder);
    sync_sources(app);
    true
}

fn limits() -> RootLimits {
    let containers = [
        dirs::home_dir(),
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::audio_dir(),
        dirs::picture_dir(),
        dirs::public_dir(),
        dirs::video_dir(),
    ];
    let private = [
        dirs::config_dir(),
        dirs::preference_dir(),
        dirs::data_local_dir(),
        dirs::cache_dir(),
        dirs::runtime_dir(),
        dirs::state_dir(),
        dirs::home_dir().map(|home| home.join("Library")),
    ];
    let canonical = |path: Option<PathBuf>| path.and_then(|path| Path::canonicalize(&path).ok());
    RootLimits {
        broad: containers.into_iter().filter_map(canonical).collect(),
        private: private.into_iter().filter_map(canonical).collect(),
    }
}

#[cfg(test)]
#[path = "chat_project_context_tests.rs"]
mod tests;
