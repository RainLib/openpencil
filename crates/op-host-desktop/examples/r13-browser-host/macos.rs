use op_editor_core::{
    browser_layer, editor_ui_state::FileAction, EditorState, NodeId, PenDocument,
};
use op_host_native::{NativeBackend, NativeFrameBackend, SharedSkiaContext, WidgetHostNative};
use std::{
    error::Error,
    ffi::{c_char, c_void, CString},
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
    ptr::NonNull,
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowId},
};

const SOURCE: &str = "http://127.0.0.1:8741/index.html";
const DOCUMENT: &str = "web01-live-browser-slot";
const SLOT: &str = "browser-slot";
const SIDEBAR: f32 = 480.0;
const MIN_WIDTH: f32 = 1200.0;

#[derive(Debug, Clone, Copy)]
enum LabEvent {
    Opened,
    Closed,
    Save,
}

type Notify = extern "C" fn(*mut c_void, i32);
type Bind = unsafe extern "C" fn(*mut c_void, *const c_char, Notify, *mut c_void) -> *mut c_void;
type Action = unsafe extern "C" fn(*mut c_void);
type Show = unsafe extern "C" fn(*mut c_void) -> i32;

struct Dock {
    ptr: NonNull<c_void>,
    show: Show,
    close: Action,
    release: Action,
    // The Swift view's callbacks never outlive the owned dock.
    _proxy: Box<EventLoopProxy<LabEvent>>,
}

extern "C" fn notification(data: *mut c_void, event: i32) {
    if data.is_null() {
        return;
    }
    let event = match event {
        0 => LabEvent::Closed,
        1 => LabEvent::Opened,
        2 => LabEvent::Save,
        _ => return,
    };
    // SAFETY: the same boxed proxy is held until the Swift dock removes its
    // monitor, cancels its generation and releases its delegates.
    let proxy = unsafe { &*data.cast::<EventLoopProxy<LabEvent>>() };
    let _ = proxy.send_event(event);
}

impl Dock {
    fn bind(
        window: &Window,
        library: &Path,
        source: &str,
        proxy: EventLoopProxy<LabEvent>,
    ) -> Result<Self, Box<dyn Error>> {
        let RawWindowHandle::AppKit(handle) = window.window_handle()?.as_raw() else {
            return Err("Not an AppKit view".into());
        };
        let source = CString::new(source)?;
        let mut proxy = Box::new(proxy);
        let data = std::ptr::from_mut(&mut *proxy).cast();
        // SAFETY: only the separately built local lab library is loaded,
        // never a path from the document. Symbols use the C ABI declared in
        // BrowserDock.swift. The live NSView is borrowed on the main thread.
        let library = unsafe { libloading::Library::new(library) }?;
        let (bind, show, close, release) = unsafe {
            (
                *library.get::<Bind>(b"op_r13_new\0")?,
                *library.get::<Show>(b"op_r13_show\0")?,
                *library.get::<Action>(b"op_r13_close\0")?,
                *library.get::<Action>(b"op_r13_drop\0")?,
            )
        };
        // Objective-C classes and a pending WebKit compilation callback may
        // outlive the view. Never unload this single library in the lab process.
        std::mem::forget(library);
        let ptr = unsafe { bind(handle.ns_view.as_ptr(), source.as_ptr(), notification, data) };
        let ptr = NonNull::new(ptr).ok_or("WebKit dock could not bind to this winit stage")?;
        Ok(Self {
            ptr,
            show,
            close,
            release,
            _proxy: proxy,
        })
    }

    fn show(&self) -> bool {
        // SAFETY: the call originates from the owning winit main-thread loop.
        (unsafe { (self.show)(self.ptr.as_ptr()) }) == 1
    }

    fn close(&self) {
        // SAFETY: the call originates from the owning winit main-thread loop.
        unsafe { (self.close)(self.ptr.as_ptr()) }
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        // SAFETY: this is the single ownership transfer created by bind and
        // it happens before the window is dropped and the library unloaded.
        unsafe { (self.release)(self.ptr.as_ptr()) }
    }
}

fn prepared_document(raw: &str) -> Result<EditorState, Box<dyn Error>> {
    let doc = serde_json::from_str::<PenDocument>(raw)?;
    if doc.id.as_deref() != Some(DOCUMENT) || doc.pages.is_some() || doc.children.len() != 1 {
        return Err("Use the supplied, disposable WEB-01 .op file".into());
    }
    let mut state = EditorState::from_document(doc);
    op_pen_loader::apply_editor_meta_or_legacy_fallback(
        &mut state,
        op_pen_loader::extract_editor_meta(raw),
    );
    state.editor_ui.home.visible = false;
    state.set_single_selection(NodeId::new(SLOT));
    if selected_source(&state).is_none() {
        return Err(
            "Select the versioned WEB-01 Browser slot with the exact local fixture URL".into(),
        );
    }
    Ok(state)
}

fn selected_source(state: &EditorState) -> Option<browser_layer::BrowserSource> {
    let source = browser_layer::source(browser_layer::selected_slot(state)?)?;
    (source.url() == SOURCE).then_some(source)
}

fn editor_width(window: f32, open: bool) -> f32 {
    // The shared Inspector already has an 8 pt right inset.
    (window - if open { SIDEBAR } else { 0.0 }).max(0.0)
}

fn canonical_copy(state: &EditorState) -> Result<Vec<u8>, Box<dyn Error>> {
    let doc = serde_json::to_string_pretty(&state.doc)?;
    let mut result = Vec::new();
    op_pen_loader::write_source_with_current_schema(
        &mut result,
        &doc,
        op_pen_loader::EditorMeta::from_state(state),
    )?;
    result.push(b'\n');
    Ok(result)
}

struct Lab {
    proxy: EventLoopProxy<LabEvent>,
    shim: PathBuf,
    window: Option<Window>,
    context: Option<SharedSkiaContext>,
    backend: Option<NativeBackend>,
    host: WidgetHostNative,
    dock: Option<Dock>,
    visible: bool,
    cursor: [f32; 2],
    modifiers: ModifiersState,
    save_path: PathBuf,
    error: Option<String>,
}

impl Lab {
    fn size(&self) -> (f32, f32, f32) {
        let window = self.window.as_ref().unwrap();
        let size = window.inner_size().to_logical::<f32>(window.scale_factor());
        (
            editor_width(size.width, self.visible),
            size.height,
            window.scale_factor() as f32,
        )
    }

    fn redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn enter_browser(&mut self) {
        if selected_source(self.host.editor_state()).is_none() || self.dock.is_none() {
            return;
        }
        // Clear and clip the editor's pixels before attaching a native view.
        // Do not let the first AppKit commit cover any prior Inspector/menu.
        self.visible = true;
        self.paint();
        if !self.dock.as_ref().is_some_and(Dock::show) {
            self.visible = false;
            self.redraw();
        }
    }

    fn save_copy(&self) {
        // This experiment never overwrites an existing document, not even
        // its synthetic input. It has no recent-files list or file dialog.
        let copy = (|| -> Result<(), Box<dyn Error>> {
            let bytes = canonical_copy(self.host.editor_state())?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&self.save_path)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            Ok(())
        })();
        match copy {
            Ok(()) => eprintln!("R13: saved fixture copy {}", self.save_path.display()),
            Err(error) => eprintln!("R13: did not save fixture copy: {error}"),
        }
    }

    fn apply_pending_file(&mut self) {
        if let Some(action) = self
            .host
            .editor_state_mut()
            .editor_ui
            .pending_file_action
            .take()
        {
            if matches!(action, FileAction::Save | FileAction::SaveAs) {
                self.save_copy();
            } else {
                eprintln!("R13: {action:?} is outside this window probe");
            }
        }
    }

    fn paint(&mut self) {
        let (w, h, dpi) = self.size();
        let Some(context) = &mut self.context else {
            return;
        };
        let Some(backend) = &mut self.backend else {
            return;
        };
        context.begin_frame();
        context.with_frame(|canvas, _| {
            canvas.clear(skia_safe::Color::BLACK);
            canvas.save();
            canvas.reset_matrix();
            canvas.scale((dpi, dpi));
            // Keep the real host's document, menus, Inspector and hit
            // plane outside the separately owned AppKit child view.
            canvas.clip_rect(skia_safe::Rect::from_wh(w, h), None, Some(false));
            let mut frame = NativeFrameBackend::new(backend, canvas);
            self.host.paint(&mut frame, w, h);
            canvas.restore();
        });
        context.present();
    }

    fn run_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let window = event_loop.create_window(
            Window::default_attributes()
                .with_title("R13 Browser lab — B Browse · Esc Exit · ⌘S Save copy")
                .with_inner_size(LogicalSize::new(1440.0, 820.0))
                .with_min_inner_size(LogicalSize::new(MIN_WIDTH, 600.0)),
        )?;
        let mut context = SharedSkiaContext::new_desktop(&window)?;
        let source = selected_source(self.host.editor_state()).ok_or("WEB-01 slot lost")?;
        let dock = match Dock::bind(&window, &self.shim, source.url(), self.proxy.clone()) {
            Ok(dock) => dock,
            Err(error) => {
                context.teardown()?;
                return Err(error);
            }
        };
        self.backend = Some(NativeBackend::with_dpi(window.scale_factor() as f32));
        self.context = Some(context);
        self.dock = Some(dock);
        self.window = Some(window);
        eprintln!("R13: native design ready; Browsing is not started");
        self.redraw();
        Ok(())
    }
}

impl ApplicationHandler<LabEvent> for Lab {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(error) = self.run_window(event_loop) {
                self.error = Some(error.to_string());
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: LabEvent) {
        match event {
            LabEvent::Opened => {
                self.visible = true;
                eprintln!("R13: dock opened; editor viewport reserved");
            }
            LabEvent::Closed => {
                self.visible = false;
                eprintln!("R13: dock removed; design focus requested");
            }
            LabEvent::Save => self.save_copy(),
        }
        self.redraw();
    }

    fn window_event(&mut self, loop_: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().is_none_or(|w| id != w.id()) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => loop_.exit(),
            WindowEvent::RedrawRequested => self.paint(),
            WindowEvent::Resized(size) => {
                if let Some(context) = &mut self.context {
                    if let Err(error) = context.resize(size.width, size.height) {
                        self.error = Some(error.to_string());
                        loop_.exit();
                    }
                }
                self.redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(backend) = &mut self.backend {
                    backend.set_dpi(scale_factor as f32);
                }
                self.redraw();
            }
            WindowEvent::ModifiersChanged(state) => self.modifiers = state.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let (w, _, dpi) = self.size();
                let position = position.to_logical::<f32>(dpi as f64);
                self.cursor = [position.x, position.y];
                if position.x < w && self.host.apply_cursor_move(position.x, position.y) {
                    self.redraw();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (w, h, _) = self.size();
                let [x, y] = self.cursor;
                if state == ElementState::Pressed && x < w {
                    self.host.apply_press(x, y, w, h);
                    let selection_still_valid = selected_source(self.host.editor_state()).is_some();
                    if !selection_still_valid {
                        if let Some(dock) = &self.dock {
                            dock.close();
                        }
                    }
                }
                if state == ElementState::Released {
                    self.host.apply_release_with_viewport(w, h);
                }
                self.apply_pending_file();
                self.redraw();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                match event.logical_key.as_ref() {
                    Key::Character("b") if self.modifiers.is_empty() && !self.visible => {
                        self.enter_browser();
                    }
                    Key::Character("s") if self.modifiers == ModifiersState::SUPER => {
                        self.save_copy();
                    }
                    Key::Named(NamedKey::Escape) if self.visible => {
                        if let Some(dock) = &self.dock {
                            dock.close();
                        }
                    }
                    Key::Named(NamedKey::ArrowRight) if !self.visible => {
                        if self.host.editor_state_mut().translate_selected(1.0, 0.0) {
                            eprintln!("R13: design selection received ArrowRight");
                            self.redraw();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.dock.take();
        if let Some(mut context) = self.context.take() {
            if let Err(error) = context.teardown() {
                self.error = Some(error.to_string());
            }
        }
        self.window.take();
    }
}

pub(super) fn run() -> Result<(), Box<dyn Error>> {
    let [shim, input, output]: [PathBuf; 3] = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "Pass <lab dylib> <WEB-01 .op> <new save-copy path>")?;
    let shim = shim.canonicalize()?;
    let state = prepared_document(&std::fs::read_to_string(input)?)?;
    let event_loop = EventLoop::<LabEvent>::with_user_event().build()?;
    let mut host = WidgetHostNative::new();
    if !host.replace_editor_state(state) {
        return Err("Could not install experiment document".into());
    }
    let mut lab = Lab {
        proxy: event_loop.create_proxy(),
        shim,
        window: None,
        context: None,
        backend: None,
        host,
        dock: None,
        visible: false,
        cursor: [0.0; 2],
        modifiers: ModifiersState::empty(),
        save_path: output,
        error: None,
    };
    event_loop.run_app(&mut lab)?;
    match lab.error {
        Some(error) => Err(error.into()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../../tools/r13-browser-host/browser.op");

    #[test]
    fn only_versioned_web01_source_is_eligible() {
        let state = prepared_document(SAMPLE).unwrap();
        assert_eq!(selected_source(&state).unwrap().url(), SOURCE);
        for invalid in [
            "file:///index.html",
            "http://127.0.0.1:8742/index.html",
            "http://127.0.0.1:8741/blocked.html",
            "https://example.com/index.html",
        ] {
            assert!(prepared_document(&SAMPLE.replace(SOURCE, invalid)).is_err());
        }
    }

    #[test]
    fn design_copy_keeps_source_geometry_and_never_reads_browsing_state() {
        let mut state = prepared_document(SAMPLE).unwrap();
        assert!(state.translate_selected(1.0, 0.0));
        let json = canonical_copy(&state).unwrap();
        let raw = String::from_utf8(json).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(saved["children"][0]["x"], 81.0);
        assert_eq!(saved["children"][0]["y"], 110.0);
        assert_eq!(saved["children"][0]["width"], 540.0);
        assert_eq!(saved["children"][0]["height"], 540.0);
        assert_eq!(
            selected_source(&prepared_document(&raw).unwrap())
                .unwrap()
                .url(),
            SOURCE
        );
        assert!(!raw.contains("receipt.html") && !raw.contains("WEB01-42"));
    }

    #[test]
    fn inspector_dock_keeps_browser_outside_editor_viewport() {
        let state = prepared_document(SAMPLE).unwrap();
        for total in [MIN_WIDTH, 1298.0, 1440.0] {
            let width = editor_width(total, true);
            let layout = op_editor_ui::widgets::editor_workspace::EditorWorkspaceLayout::new(
                &state, width, 820.0,
            );
            assert!(layout.inspector_open);
            assert_eq!(layout.inspector.size.x, 221.0);
            assert_eq!(width, total - SIDEBAR);
            assert_eq!(
                width - (layout.inspector.origin.x + layout.inspector.size.x),
                8.0
            );
            assert_eq!(editor_width(total, false), total);
        }
    }
}
