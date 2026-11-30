//! Local HTML preview for an address explicitly submitted to the AppKit field.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use objc2::{msg_send_id, rc::Retained, sel, DeclaredClass};
use objc2_foundation::{NSObjectProtocol, NSString, NSURL};
use objc2_web_kit::{WKFrameInfo, WKNavigationAction, WKNavigationType, WKWebView};
use url::Url;

use super::{
    super::super::local_preview::{self, LocalAccess, LocalPreview},
    Delegate, NavigationDenial, Phase,
};

pub(super) enum Input {
    Web(Url),
    Local(LocalPreview),
}

impl Input {
    pub(super) fn url(&self) -> &Url {
        match self {
            Self::Web(url) => url,
            Self::Local(page) => &page.entry,
        }
    }
}

#[derive(Default)]
pub(super) struct LocalSession {
    document: RefCell<Option<PathBuf>>,
    access: RefCell<LocalAccess>,
}

impl LocalSession {
    pub(super) fn set_document_path(&self, path: Option<&Path>) {
        if self.document.borrow().as_deref() != path {
            self.document.replace(path.map(Path::to_path_buf));
        }
    }

    pub(super) fn display(&self, url: &Url) -> String {
        local_preview::display_address(url, self.document.borrow().as_deref())
    }

    pub(super) fn clear_direct(&self) {
        self.access.borrow_mut().clear_direct();
    }

    pub(super) fn permits_result(&self, url: &NSURL) -> bool {
        parsed_url(url).is_some_and(|url| self.access.borrow().permits_result(&url))
    }

    pub(super) fn permits_action(
        &self,
        url: &NSURL,
        main: bool,
        action: &WKNavigationAction,
    ) -> bool {
        let Some(url) = parsed_url(url) else {
            return false;
        };
        // SAFETY: inspect only the WebKit-supplied action and source frame.
        // The SDK version used by objc2 has no binding for sourceFrame.
        let (source, history) = unsafe {
            let source: Option<Retained<WKFrameInfo>> =
                if action.respondsToSelector(sel!(sourceFrame)) {
                    msg_send_id![action, sourceFrame]
                } else {
                    None
                };
            let source = source
                .and_then(|frame| frame.request().URL())
                .and_then(|url| parsed_url(&url));
            let history = matches!(
                action.navigationType(),
                WKNavigationType::BackForward | WKNavigationType::Reload
            );
            (source, history)
        };
        self.access
            .borrow_mut()
            .permits_action(&url, source.as_ref(), main, history)
    }
}

impl Delegate {
    pub(in super::super) fn set_document_path(&self, path: Option<&Path>) {
        self.ivars().local.set_document_path(path);
    }

    pub(super) fn resolve_input(&self, input: &str) -> Result<Input, String> {
        let state = self.ivars();
        if let Some(local) =
            LocalPreview::from_input(input, state.local.document.borrow().as_deref())
        {
            return local.map(Input::Local).map_err(|error| error.to_string());
        }
        state
            .policy
            .submitted_address(input)
            .map(Input::Web)
            .map_err(|error| error.to_string())
    }

    pub(super) fn load_input(&self, web: &WKWebView, input: Input) {
        match input {
            Input::Web(address) => self.load_address(web, &address),
            Input::Local(page) => self.load_local(web, page),
        }
    }

    pub(super) fn retry_local(&self, web: &WKWebView, url: &NSURL) {
        let Some(url) = parsed_url(url) else {
            return;
        };
        let page = self.ivars().local.access.borrow().reload(&url);
        if let Some(page) = page {
            self.load_local(web, page);
        } else {
            self.set_phase(
                web,
                Phase::Failed("This local HTML page could not be found or opened.".into()),
            );
        }
    }

    fn load_local(&self, web: &WKWebView, page: LocalPreview) {
        if !self.accepting_navigation() {
            return;
        }
        // SAFETY: both Foundation URLs come from canonical local paths. The
        // selected file's directory is only a read scope, not a web origin.
        let urls = unsafe {
            NSURL::URLWithString(&NSString::from_str(page.entry.as_str())).zip(
                NSURL::URLWithString(&NSString::from_str(page.read_scope.as_str())),
            )
        };
        let Some((url, scope)) = urls else {
            self.set_notice(&NavigationDenial::InvalidAddress.to_string(), true);
            return;
        };
        let state = self.ivars();
        state.local.access.borrow_mut().begin(page);
        state.requested.replace(Some(url.clone()));
        state.show_start.set(false);
        self.set_phase(web, Phase::Loading);
        // SAFETY: use the native file-loading entry point without changing
        // WebKit's process sandbox or its cross-origin file preferences.
        let navigation = unsafe { web.loadFileURL_allowingReadAccessToURL(&url, &scope) };
        self.remember_navigation(navigation.as_deref());
        if navigation.is_none() {
            state.local.clear_direct();
            self.set_phase(
                web,
                Phase::Failed("This local page could not be opened.".into()),
            );
        }
    }
}

pub(super) fn parsed_url(url: &NSURL) -> Option<Url> {
    // SAFETY: NSURL is retained for the call to its public URL serializer.
    let address = unsafe { url.absoluteString() }?;
    Url::parse(&address.to_string()).ok()
}
