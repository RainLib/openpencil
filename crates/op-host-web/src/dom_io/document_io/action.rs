//! Surface-aware routing for the shared FileMenu actions.

use super::*;
use op_editor_core::FileAction;

/// Consume a pending file action raised by a press dispatcher.
/// Mirrors the desktop's `persistence::run_action` routing; called
/// from the mousedown listener right after `codegen_web::drain_codegen_flags`,
/// once the press-time `inner` borrow is released. The flag is taken
/// FIRST so a failed handler can't re-fire on every later press.
pub(crate) fn drain_pending_file_action<C: RepaintContext + 'static>(inner: &InnerRc<C>) {
    let (action, daemon_bound) = {
        let mut b = inner.borrow_mut();
        let daemon_bound = b.daemon_actions_allowed();
        let pending = &mut b
            .host_mut()
            .editor_state_mut()
            .editor_ui
            .pending_file_action;
        (pending.take(), daemon_bound)
    };
    let Some(action) = action else {
        return;
    };
    if !daemon_bound {
        if crate::bundled_library::allows_file_action(action) {
            save_to_browser(inner);
        } else {
            let mut b = inner.borrow_mut();
            let host = b.host_mut();
            host.editor_state_mut().notify_document_rejection(
                op_editor_core::CollabGateReason::ReadOnly,
                crate::listener::now_ms_perf(),
            );
            host.mark_editor_state_dirty();
            let _ = b.repaint();
        }
        return;
    }
    match action {
        FileAction::Home => {
            // Studio Home over the same document (desktop `run_action`
            // parity). A live workspace stays active underneath, so Home's
            // footer offers 回到工作区 and a running generation keeps going.
            let mut b = inner.borrow_mut();
            let ui = &mut b.host_mut().editor_state_mut().editor_ui;
            ui.entry_surface = op_editor_core::EntrySurface::Home;
            ui.home.visible = true;
            b.host_mut().mark_editor_state_dirty();
            let _ = b.repaint();
        }
        FileAction::New => new_document(inner),
        // Native test builds type-check the browser IO without desktop sessions.
        #[cfg(not(target_arch = "wasm32"))]
        FileAction::ActivateDocumentTab(_)
        | FileAction::CloseDocumentTab(_)
        | FileAction::OpenChatHistory(_) => {}
        FileAction::OpenBundledLibrary => {
            let locale =
                crate::bundled_library::file_menu_locale(inner.borrow().host().editor_state());
            if let Some(locale) = locale {
                if let Err(error) = crate::bundled_library::open_from_file_menu(locale) {
                    web_sys::console::error_1(&error);
                }
            }
        }
        FileAction::Open => open_document(inner),
        FileAction::LinkProjectAssets => super::super::project_images::link_project_assets(inner),
        FileAction::Save => save_document(inner, true),
        FileAction::SaveAs => save_document(inner, false),
        FileAction::ExportImage => {
            // Same fallback as the desktop run_action: open the
            // format/scale picker dialog; Export raises
            // `ExportImageConfirm` which lands below.
            let mut b = inner.borrow_mut();
            b.host_mut()
                .editor_state_mut()
                .editor_ui
                .open_export_dialog();
            b.host_mut().mark_editor_state_dirty();
            let _ = b.repaint();
        }
        FileAction::ExportImageConfirm => export_image(inner),
        FileAction::ExportMotionConfirm => export_motion(inner),
        FileAction::ExportDeckPdfSelection => {
            // Unlike the batch / slideshow / pptx rows below, this one IS
            // reachable in a browser: the slides rail paints its export
            // menu on every host, and the daemon already writes the
            // whole-deck PDF the sibling row asks for. Only the board
            // list differs.
            let b = inner.borrow();
            let state = b.host().editor_state();
            let boards = op_editor_core::preview_slideshow::selected_page_boards(state);
            request_pdf_download(state, Some(&boards));
        }
        FileAction::ExportAllFrames => {
            // Web leaves `batch_frame_export_supported` at `false`, so
            // the File menu never paints the row that raises this — a
            // browser has no directory to write a frame set into. Kept
            // as an explicit no-op branch so the shared action stays
            // exhaustive without inventing a web-only fan-out of
            // downloads.
        }
        FileAction::ExportSlideshowHtml => {
            // Same shape as the batch row above: web leaves
            // `deck_html_export_supported` at `false`, so the File menu
            // never paints the row that raises this. Kept as an explicit
            // no-op branch so the shared action stays exhaustive without
            // inventing a browser download path here.
        }
        FileAction::ExportPptx => {
            // Same shape as the two export rows above: the deck rows are
            // gated on `deck_html_export_supported`, which web leaves at
            // `false`, so this action never reaches a browser. Kept as an
            // explicit no-op branch so the shared action stays
            // exhaustive.
        }
        FileAction::Share => {
            // Gated like the deck rows: web leaves
            // `deck_html_export_supported` at `false`, so neither the File
            // menu row nor the workspace button that raise this is shown.
        }
        FileAction::ImportFigma => import_figma(inner),
        FileAction::FinishFigmaImport(_) => {
            // Desktop alone holds a PreparedFig between modal steps.
            // Keep the shared action exhaustive without introducing a
            // second web-side cache or changing web's all-page import.
            let mut b = inner.borrow_mut();
            let ui = &mut b.host_mut().editor_state_mut().editor_ui;
            ui.figma_import_pages.clear();
            ui.figma_import_page_select = Default::default();
            ui.figma_import_open = false;
            b.host_mut().mark_editor_state_dirty();
            let _ = b.repaint();
        }
        FileAction::ImportHtml => import_html_file(inner),
        FileAction::ImportImageOrSvg(placement) => import_image_or_svg(inner, placement),
        FileAction::PickFillImage => pick_fill_image(inner),
        FileAction::RelinkImage => relink_image(inner),
        FileAction::OpenRecent(i) => open_recent_document(inner, i),
        FileAction::ClearRecent => {
            let mut b = inner.borrow_mut();
            b.host_mut()
                .editor_state_mut()
                .editor_ui
                .recent_files
                .clear();
            b.host_mut().mark_editor_state_dirty();
            let _ = b.repaint();
        }
    }
}
