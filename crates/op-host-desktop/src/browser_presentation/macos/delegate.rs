//! Main-thread WebKit navigation policy and native toolbar actions.

#[path = "delegate_menus.rs"]
mod menus;
#[path = "delegate_preview.rs"]
mod preview;
#[path = "delegate_surface.rs"]
mod surface;

use block2::Block;
use objc2::{
    declare_class, msg_send_id, mutability,
    rc::{Retained, Weak},
    runtime::{AnyObject, ProtocolObject},
    sel, ClassType, DeclaredClass,
};
use objc2_app_kit::{NSButton, NSMenuItem, NSView};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSError, NSHTTPURLResponse, NSKeyValueObservingOptions, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSRect, NSString,
    NSURLAuthenticationChallenge, NSURLCredential, NSURLErrorCancelled, NSURLErrorDomain,
    NSURLRequest, NSURLSessionAuthChallengeDisposition as AuthDisposition, NSURL,
};
use objc2_web_kit::{
    WKContentRuleList, WKDownload, WKFrameInfo, WKMediaCaptureType, WKNavigation,
    WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKOpenPanelParameters, WKPermissionDecision, WKSecurityOrigin,
    WKUIDelegate, WKWebView, WKWebViewConfiguration, WKWindowFeatures,
};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr,
    rc::Rc,
};
use url::Url;

use super::{
    super::policy::{NavigationDenial, NavigationPolicy},
    super::{
        sidebar_layout::{Device, Preview},
        BrowserAction, CaptureKind,
    },
    controls::{RecentPage, Toolbar, ZOOMS},
    picker::{self, Picker},
    Mode,
};

static OBSERVATION: u8 = 0;
const OBSERVED: &[&str] = &["URL", "canGoBack", "canGoForward"];

enum History {
    Back,
    Forward,
    Reload,
}

enum Phase {
    Preparing,
    Start,
    Loading,
    Page,
    Failed(String),
}

fn observation_context() -> *mut c_void {
    ptr::addr_of!(OBSERVATION).cast_mut().cast()
}

pub(super) struct State {
    web: Weak<WKWebView>,
    toolbar: RefCell<Option<(Mode, Rc<Toolbar>)>>,
    policy: NavigationPolicy,
    emit: Box<dyn Fn(Mode, BrowserAction)>,
    live: Cell<bool>,
    ready: Cell<bool>,
    initial: RefCell<Option<Url>>,
    requested: RefCell<Option<Retained<NSURL>>>,
    phase: RefCell<Phase>,
    notice: RefCell<(String, bool)>,
    show_start: Cell<bool>,
    recent: RefCell<Vec<RecentPage>>,
    device: Cell<Device>,
    zoom: Cell<f64>,
    initial_scroll: Cell<Option<(f64, f64)>>,
    page_loaded: Cell<bool>,
    page_epoch: Cell<u64>,
    bounds: Cell<NSRect>,
    picker: Picker,
}

declare_class!(
    pub(super) struct Delegate;

    unsafe impl ClassType for Delegate {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "OpenPencilBrowserPresentationDelegate";
    }
    impl DeclaredClass for Delegate { type Ivars = State; }
    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl Delegate {
        #[method(submitAddress:)]
        fn submit_address(&self, _sender: Option<&AnyObject>) {
            let state = self.ivars();
            let (Some(web), Some(toolbar)) = (state.web.load(), self.toolbar()) else {
                return;
            };
            // SAFETY: AppKit calls this target for the committed field value.
            let input = unsafe { toolbar.address.stringValue().to_string() };
            match state.policy.submitted_address(&input) {
                Ok(address) => {
                    if self.accepting_navigation() {
                        self.load_address(&web, &address);
                        self.focus_web(&web);
                        self.sync_navigation(&web);
                    } else if self.address_enabled() {
                        state.initial.replace(Some(address));
                    }
                }
                Err(reason) => self.set_notice(&reason.to_string(), true),
            }
        }

        #[method(focusBrowserAddress:)]
        fn focus_address(&self, _sender: Option<&AnyObject>) {
            self.select_address();
        }

        #[method(openBrowserRecent:)]
        fn open_recent(&self, sender: &NSButton) {
            self.open_recent_page(sender);
        }

        #[method(clearBrowserRecent:)]
        fn clear_recent(&self, _sender: Option<&AnyObject>) {
            self.ivars().recent.borrow_mut().clear();
            if let Some(web) = self.ivars().web.load() {
                self.sync_surface(&web);
            }
        }

        #[method(goBack:)]
        fn back(&self, _sender: Option<&AnyObject>) {
            self.navigate(History::Back);
        }

        #[method(goForward:)]
        fn forward(&self, _sender: Option<&AnyObject>) {
            self.navigate(History::Forward);
        }

        #[method(reloadPage:)]
        fn reload(&self, _sender: Option<&AnyObject>) {
            self.navigate(History::Reload);
        }

        #[method(closeBrowser:)]
        fn exit(&self, _sender: Option<&AnyObject>) {
            self.send(BrowserAction::Close);
        }

        #[method(openBrowserSidebar:)]
        fn open_sidebar(&self, _sender: Option<&AnyObject>) {
            self.send(BrowserAction::OpenSidebar);
        }

        #[method(toggleBrowserExpanded:)]
        fn toggle_expanded(&self, _sender: Option<&AnyObject>) {
            self.send(BrowserAction::ToggleExpanded);
        }

        #[method(showBrowserHistory:)]
        fn show_history(&self, sender: &NSButton) {
            self.show_history_menu(sender);
        }

        #[method(goToBrowserHistoryItem:)]
        fn go_to_history_item(&self, sender: &NSMenuItem) {
            self.jump_to_history_item(sender);
        }

        #[method(showBrowserMore:)]
        fn more(&self, sender: &NSButton) {
            self.show_more_menu(sender);
        }

        #[method(toggleBrowserStart:)]
        fn toggle_start(&self, _sender: Option<&AnyObject>) {
            self.toggle_start_surface();
        }

        #[method(dismissBrowserNotice:)]
        fn dismiss_notice(&self, _sender: Option<&AnyObject>) {
            self.status("");
        }

        #[method(changeBrowserDevice:)]
        fn change_device(&self, _sender: Option<&AnyObject>) {
            let state = self.ivars();
            let device = state.device.get().next();
            state.device.set(device);
            if device == Device::Responsive {
                state.zoom.set(state.zoom.get().max(0.25));
            }
            self.layout(state.bounds.get());
        }

        #[method(changeBrowserZoom:)]
        fn change_zoom(&self, sender: &NSMenuItem) {
            // SAFETY: the native zoom menu uses the stable ZOOMS indices.
            let at = unsafe { sender.tag() } as usize;
            if let Some(&(_, zoom)) = ZOOMS.get(at) {
                let minimum = if self.ivars().device.get() == Device::Responsive { 0.25 } else { 0.1 };
                self.ivars().zoom.set(zoom.max(minimum));
                self.layout(self.ivars().bounds.get());
            }
        }

        #[method(pickBrowserElement:)]
        fn pick_element(&self, _sender: Option<&AnyObject>) {
            if self.ivars().picker.state() != picker::PickState::Idle {
                self.clear_pick();
                self.status("");
                return;
            }
            if let Some(web) = self.capture_web() {
                self.status("Click an element on the page, or press Esc to cancel.");
                if let Some(window) = web.window() {
                    window.makeFirstResponder(Some(&web));
                }
                picker::start(self, &web);
                self.sync_sidebar_controls();
            }
        }

        #[method(reproduceBrowser:)]
        fn reproduce(&self, _sender: Option<&AnyObject>) {
            self.send(BrowserAction::Capture(CaptureKind::Editable));
        }

        #[method(showBrowserCaptureScopes:)]
        fn screenshot(&self, sender: &NSButton) {
            self.show_capture_menu(sender);
        }

        #[method(screenshotVisible:)]
        fn screenshot_visible(&self, _sender: Option<&AnyObject>) {
            self.send(BrowserAction::Capture(CaptureKind::Visible));
        }

        #[method(screenshotPage:)]
        fn screenshot_page(&self, _sender: Option<&AnyObject>) {
            self.send(BrowserAction::Capture(CaptureKind::Page));
        }

        #[method(observeValueForKeyPath:ofObject:change:context:)]
        fn observe(
            &self,
            _key: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            context: *mut c_void,
        ) {
            if context == observation_context() && self.ivars().live.get() {
                if let Some(web) = self.ivars().web.load() {
                    self.sync_navigation(&web);
                }
            }
        }
    }

    unsafe impl WKNavigationDelegate for Delegate {
        #[method(webView:decidePolicyForNavigationAction:decisionHandler:)]
        fn decide_action(
            &self,
            web: &WKWebView,
            action: &WKNavigationAction,
            reply: &Block<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: these are WebKit's typed callback arguments. The
            // download property is only present starting in macOS 11.3.
            let (result, report, main) = unsafe {
                match action.targetFrame() {
                    None => (Err(NavigationDenial::Popup), true, false),
                    Some(frame) => {
                        let main = frame.isMainFrame();
                        let url = action.request().URL();
                        let result = if action.respondsToSelector(sel!(shouldPerformDownload))
                            && action.shouldPerformDownload()
                        {
                            Err(NavigationDenial::Download)
                        } else {
                            self.check_frame(url.as_deref(), main)
                        };
                        if main && result.is_ok() && self.accepting_navigation() {
                            self.ivars().requested.replace(url);
                        }
                        (result, main, main)
                    }
                }
            };
            self.report_denial(web, &result, report, main);
            reply.call((if self.accepting_navigation() && result.is_ok() {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }

        #[method(webView:decidePolicyForNavigationResponse:decisionHandler:)]
        fn decide_response(
            &self,
            web: &WKWebView,
            response: &WKNavigationResponse,
            reply: &Block<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // SAFETY: typed response access is confined to WebKit's callback.
            let (result, main) = unsafe {
                let main = response.isForMainFrame();
                let headers = response.response();
                let result = self.check_frame(headers.URL().as_deref(), main).and_then(|()| {
                    if !response.canShowMIMEType() || is_attachment(&headers) {
                        Err(NavigationDenial::Download)
                    } else {
                        Ok(())
                    }
                });
                (result, main)
            };
            self.report_denial(web, &result, main, main);
            reply.call((if self.accepting_navigation() && result.is_ok() {
                WKNavigationResponsePolicy::Allow
            } else {
                WKNavigationResponsePolicy::Cancel
            },));
        }

        #[method(webView:didStartProvisionalNavigation:)]
        fn started(&self, web: &WKWebView, _navigation: Option<&WKNavigation>) {
            if self.accepting_navigation() {
                self.reset_page();
                self.ivars().show_start.set(false);
                self.set_phase(web, Phase::Loading);
            }
        }

        #[method(webView:didFinishNavigation:)]
        fn finished(&self, web: &WKWebView, _navigation: Option<&WKNavigation>) {
            if self.accepting_navigation() {
                self.ivars().page_loaded.set(true);
                self.restore_initial_scroll(web);
                self.record_recent(web);
                self.set_phase(web, Phase::Page);
            }
        }

        #[method(webView:didFailProvisionalNavigation:withError:)]
        fn failed_provisional(&self, web: &WKWebView, _nav: Option<&WKNavigation>, error: &NSError) {
            self.load_failed(web, error);
        }

        #[method(webView:didFailNavigation:withError:)]
        fn failed_navigation(&self, web: &WKWebView, _nav: Option<&WKNavigation>, error: &NSError) {
            self.load_failed(web, error);
        }

        #[method(webViewWebContentProcessDidTerminate:)]
        fn terminated(&self, web: &WKWebView) {
            if self.accepting_navigation() {
                self.reset_page();
                self.set_phase(web, Phase::Failed("WebKit stopped. Reload to restore the page.".into()));
            }
        }

        #[method(webView:didReceiveAuthenticationChallenge:completionHandler:)]
        fn authenticate(
            &self,
            _web: &WKWebView,
            _challenge: &NSURLAuthenticationChallenge,
            reply: &Block<dyn Fn(AuthDisposition, *mut NSURLCredential)>,
        ) {
            // Some WebKit versions deliver a forwarded challenge object.
            // Let WebKit validate the server instead of messaging that object
            // through the Foundation bindings. Supply no app credentials.
            let disposition = if self.accepting_navigation() {
                AuthDisposition::NSURLSessionAuthChallengePerformDefaultHandling
            } else {
                AuthDisposition::NSURLSessionAuthChallengeCancelAuthenticationChallenge
            };
            reply.call((disposition, ptr::null_mut()));
        }

        #[method(webView:navigationAction:didBecomeDownload:)]
        fn deny_action_download(&self, _web: &WKWebView, _action: &WKNavigationAction, download: &WKDownload) {
            // SAFETY: WebKit only invokes this callback on systems with
            // WKDownload support. No destination or download delegate is set.
            unsafe { download.cancel(None) };
        }

        #[method(webView:navigationResponse:didBecomeDownload:)]
        fn deny_response_download(&self, _web: &WKWebView, _response: &WKNavigationResponse, download: &WKDownload) {
            // SAFETY: same as the action callback.
            unsafe { download.cancel(None) };
        }
    }

    unsafe impl WKUIDelegate for Delegate {
        #[method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:)]
        fn deny_popup(
            &self,
            _web: &WKWebView,
            _config: &WKWebViewConfiguration,
            _action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            None
        }

        // Only native chrome may exit. A page's window.close is not a host
        // close request and must not close the browser or the editor window.
        #[method(webViewDidClose:)]
        fn ignore_page_close(&self, _web: &WKWebView) {}

        #[method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:)]
        fn deny_local_files(
            &self,
            _web: &WKWebView,
            _parameters: &WKOpenPanelParameters,
            _frame: &WKFrameInfo,
            reply: &Block<dyn Fn(*mut NSArray<NSURL>)>,
        ) {
            reply.call((ptr::null_mut(),));
        }

        #[method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:)]
        fn deny_capture(
            &self,
            _web: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _kind: WKMediaCaptureType,
            reply: &Block<dyn Fn(WKPermissionDecision)>,
        ) {
            reply.call((WKPermissionDecision::Deny,));
        }
    }
);

impl Delegate {
    pub(super) fn new(
        mtm: MainThreadMarker,
        web: &WKWebView,
        policy: NavigationPolicy,
        initial: Option<Url>,
        preview: Preview,
        emit: impl Fn(Mode, BrowserAction) + 'static,
    ) -> Retained<Self> {
        let delegate = mtm.alloc::<Self>().set_ivars(State {
            web: Weak::new(web),
            toolbar: RefCell::new(None),
            policy,
            emit: Box::new(emit),
            live: Cell::new(false),
            ready: Cell::new(false),
            initial: RefCell::new(initial),
            requested: RefCell::new(None),
            phase: RefCell::new(Phase::Preparing),
            notice: RefCell::new((String::new(), false)),
            show_start: Cell::new(false),
            recent: RefCell::new(Vec::new()),
            device: Cell::new(preview.device),
            zoom: Cell::new(preview.zoom),
            initial_scroll: Cell::new(preview.scroll),
            page_loaded: Cell::new(false),
            page_epoch: Cell::new(0),
            bounds: Cell::new(NSRect::ZERO),
            picker: Picker::default(),
        });
        // SAFETY: NSObject initialization, after Rust ivars are installed.
        unsafe { msg_send_id![super(delegate), init] }
    }

    pub(super) fn install(&self, web: &WKWebView) {
        self.ivars().live.set(true);
        // SAFETY: Session owns web and this delegate through teardown. All
        // observed properties are documented as KVO-compliant on WKWebView.
        unsafe {
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web.setUIDelegate(Some(ProtocolObject::from_ref(self)));
            for key in OBSERVED {
                web.addObserver_forKeyPath_options_context(
                    self,
                    &NSString::from_str(key),
                    NSKeyValueObservingOptions::empty(),
                    observation_context(),
                );
            }
        }
    }

    pub(super) fn dispose(&self, web: &WKWebView) {
        if !self.ivars().live.replace(false) {
            return;
        }
        // SAFETY: unregister the exact observations installed by attach
        // while both objects are still alive, then stop the native load.
        unsafe {
            for key in OBSERVED {
                web.removeObserver_forKeyPath_context(
                    self,
                    &NSString::from_str(key),
                    observation_context(),
                );
            }
            web.setNavigationDelegate(None);
            web.setUIDelegate(None);
            web.stopLoading();
        }
    }

    pub(super) fn mount(&self, panel: &NSView, mode: Mode, toolbar: Toolbar) {
        let toolbar = Rc::new(toolbar);
        self.ivars().toolbar.replace(Some((mode, toolbar.clone())));
        toolbar.attach(panel, self);
        if let Some(web) = self.ivars().web.load() {
            self.sync_navigation(&web);
        }
    }

    pub(super) fn unmount(&self) {
        // Do not destroy WebKit or stop loading when changing the viewport.
        // Its back/forward list, form inputs and in-memory DOM live in the view.
        if self.ivars().picker.state() == picker::PickState::Selecting {
            self.clear_pick();
            self.status("");
        }
        if let Some((_, toolbar)) = self.ivars().toolbar.take() {
            toolbar.detach();
        }
    }

    pub(super) fn send(&self, action: BrowserAction) {
        if let Some(mode) = self.mode() {
            (self.ivars().emit)(mode, action);
        }
    }

    pub(super) fn handle_shortcut(&self, key: &str) -> bool {
        match key {
            "l" => self.select_address(),
            "r" => self.navigate(History::Reload),
            "[" => self.navigate(History::Back),
            "]" => self.navigate(History::Forward),
            _ => return false,
        }
        true
    }

    fn navigate(&self, direction: History) {
        let Some(web) = self
            .ivars()
            .web
            .load()
            .filter(|_| self.accepting_navigation())
        else {
            return;
        };
        // SAFETY: these operations use WebKit's own history and still pass
        // through the policy callbacks for resulting frame loads.
        unsafe {
            match direction {
                History::Back if web.canGoBack() => {
                    self.leave_start(&web);
                    let _ = web.goBack();
                }
                History::Forward if web.canGoForward() => {
                    self.leave_start(&web);
                    let _ = web.goForward();
                }
                History::Reload if self.can_reload(&web) => {
                    self.leave_start(&web);
                    let failed = matches!(*self.ivars().phase.borrow(), Phase::Failed(_));
                    let requested = self.ivars().requested.borrow().clone();
                    match (failed, requested) {
                        (true, Some(url)) => self.load_url(&web, url),
                        (_, retry) => {
                            if web.reload().is_none() {
                                if let Some(url) = retry {
                                    self.load_url(&web, url);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn mode(&self) -> Option<Mode> {
        self.ivars()
            .toolbar
            .borrow()
            .as_ref()
            .map(|(mode, _)| *mode)
    }

    pub(super) fn toolbar(&self) -> Option<Rc<Toolbar>> {
        self.ivars()
            .toolbar
            .borrow()
            .as_ref()
            .map(|(_, toolbar)| toolbar.clone())
    }

    pub(super) fn select_address(&self) {
        if let Some(toolbar) = self.toolbar().filter(|_| self.address_enabled()) {
            // SAFETY: select the actual native field, independently of WebKit.
            unsafe { toolbar.address.selectText(None) };
        }
    }

    pub(super) fn policy_compiled(&self, rule_list: Option<&WKContentRuleList>) {
        let state = self.ivars();
        let Some(web) = state.web.load().filter(|_| state.live.get()) else {
            return;
        };
        let Some(rule_list) = rule_list else {
            self.set_phase(
                &web,
                Phase::Failed("Browser policy could not be prepared. Nothing was loaded.".into()),
            );
            return;
        };
        // SAFETY: install the compiled boundary on this view before any
        // request. Never fall back to an unguarded or persistent config.
        unsafe {
            web.configuration()
                .userContentController()
                .addContentRuleList(rule_list)
        };
        state.ready.set(true);
        let initial = state.initial.take();
        if let Some(address) = initial {
            self.load_address(&web, &address);
        } else {
            state.phase.replace(Phase::Start);
            self.sync_navigation(&web);
        }
    }

    fn accepting_navigation(&self) -> bool {
        let state = self.ivars();
        state.live.get() && state.ready.get()
    }

    fn load_address(&self, web: &WKWebView, address: &Url) {
        // SAFETY: Foundation receives a normalized HTTP(S) URL, not raw
        // user input, a file URL, or a base URL.
        let url = unsafe { NSURL::URLWithString(&NSString::from_str(address.as_str())) };
        if let Some(url) = url {
            self.load_url(web, url);
        } else {
            self.set_phase(
                web,
                Phase::Failed("This address could not be opened.".into()),
            );
        }
    }

    fn load_url(&self, web: &WKWebView, url: Retained<NSURL>) {
        if !self.accepting_navigation() {
            return;
        }
        if let Err(reason) = self.check_frame(Some(&url), true) {
            self.set_notice(&reason.to_string(), true);
            return;
        }
        self.ivars().requested.replace(Some(url.clone()));
        self.ivars().show_start.set(false);
        self.set_phase(web, Phase::Loading);
        // SAFETY: WebKit retains the request as needed and revalidates it
        // through our delegate. No extra headers or host credentials.
        if unsafe { web.loadRequest(&NSURLRequest::requestWithURL(&url)) }.is_none() {
            self.set_phase(
                web,
                Phase::Failed("This address could not be opened.".into()),
            );
        }
    }

    fn check_frame(&self, url: Option<&NSURL>, main: bool) -> Result<(), NavigationDenial> {
        let url = url.ok_or(NavigationDenial::InvalidAddress)?;
        // SAFETY: inspect Foundation's parsed components as well as the
        // canonical serialization, since WebKit supplied this NSURL.
        unsafe {
            if url.user().is_some() || url.password().is_some() {
                return Err(NavigationDenial::Credentials);
            }
            let address = url
                .absoluteString()
                .ok_or(NavigationDenial::InvalidAddress)?;
            self.ivars().policy.frame(&address.to_string(), main)
        }
    }

    fn report_denial(
        &self,
        web: &WKWebView,
        result: &Result<(), NavigationDenial>,
        visible: bool,
        main: bool,
    ) {
        if visible && self.accepting_navigation() {
            if let Err(reason) = result {
                let loading = matches!(*self.ivars().phase.borrow(), Phase::Loading);
                if main && loading {
                    self.set_phase(web, Phase::Failed(reason.to_string()));
                } else {
                    self.set_notice(&reason.to_string(), true);
                }
            }
        }
    }

    fn load_failed(&self, web: &WKWebView, error: &NSError) {
        if !self.accepting_navigation() {
            return;
        }
        // SAFETY: only inspect the domain and code. Never expose or log an
        // error description that includes a private navigation URL.
        let expected_cancel = unsafe {
            error.domain().as_ref() == NSURLErrorDomain && error.code() == NSURLErrorCancelled
        };
        if !expected_cancel {
            self.set_phase(
                web,
                Phase::Failed("Page could not be loaded. Try another address or reload.".into()),
            );
        } else {
            self.sync_navigation(web);
        }
    }

    pub(super) fn status(&self, text: &str) {
        self.set_notice(text, false);
    }
}

fn is_attachment(response: &objc2_foundation::NSURLResponse) -> bool {
    if !response.isKindOfClass(NSHTTPURLResponse::class()) {
        return false;
    }
    // SAFETY: isKindOfClass verified the Foundation subclass.
    let http = unsafe { &*(ptr::from_ref(response).cast::<NSHTTPURLResponse>()) };
    unsafe { http.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition")) }.is_some_and(
        |value| {
            value
                .to_string()
                .split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("attachment"))
        },
    )
}
