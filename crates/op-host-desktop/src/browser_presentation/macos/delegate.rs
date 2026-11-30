//! Main-thread WebKit navigation policy and native toolbar actions.

#[path = "delegate_preview.rs"]
mod preview;

use block2::Block;
use objc2::{
    declare_class, msg_send_id, mutability,
    rc::{Retained, Weak},
    runtime::{AnyObject, ProtocolObject},
    sel, ClassType, DeclaredClass,
};
use objc2_app_kit::NSView;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSError, NSHTTPURLResponse, NSKeyValueObservingOptions, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSRect, NSString,
    NSURLAuthenticationChallenge, NSURLAuthenticationMethodServerTrust, NSURLCredential,
    NSURLErrorCancelled, NSURLErrorDomain, NSURLRequest,
    NSURLSessionAuthChallengeDisposition as AuthDisposition, NSURL,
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
    controls::{Toolbar, ZOOMS},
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
    last_submitted: RefCell<Option<Retained<NSURL>>>,
    status: RefCell<String>,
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
                    if let Some(window) = web.window() {
                        window.makeFirstResponder(Some(&web));
                    }
                    if self.accepting_navigation() {
                        self.load_address(&web, &address);
                    } else if state.live.get() {
                        state.initial.replace(Some(address));
                    }
                }
                Err(reason) => self.status(&reason.to_string()),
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
        fn change_zoom(&self, _sender: Option<&AnyObject>) {
            if let Some((_, zoom)) = self.toolbar()
                .and_then(|toolbar| toolbar.zoom_selection()).and_then(|index| ZOOMS.get(index)) {
                self.ivars().zoom.set(*zoom);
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
            _web: &WKWebView,
            action: &WKNavigationAction,
            reply: &Block<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: these are WebKit's typed callback arguments. The
            // download property is only present starting in macOS 11.3.
            let (result, report) = unsafe {
                match action.targetFrame() {
                    None => (Err(NavigationDenial::Popup), true),
                    Some(frame) => {
                        let main = frame.isMainFrame();
                        let result = if action.respondsToSelector(sel!(shouldPerformDownload))
                            && action.shouldPerformDownload()
                        {
                            Err(NavigationDenial::Download)
                        } else {
                            self.check_frame(action.request().URL().as_deref(), main)
                        };
                        (result, main)
                    }
                }
            };
            self.report_denial(&result, report);
            reply.call((if self.accepting_navigation() && result.is_ok() {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }

        #[method(webView:decidePolicyForNavigationResponse:decisionHandler:)]
        fn decide_response(
            &self,
            _web: &WKWebView,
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
            self.report_denial(&result, main);
            reply.call((if self.accepting_navigation() && result.is_ok() {
                WKNavigationResponsePolicy::Allow
            } else {
                WKNavigationResponsePolicy::Cancel
            },));
        }

        #[method(webView:didStartProvisionalNavigation:)]
        fn started(&self, _web: &WKWebView, _navigation: Option<&WKNavigation>) {
            if self.accepting_navigation() {
                self.reset_page();
                self.status("Loading…");
            }
        }

        #[method(webView:didFinishNavigation:)]
        fn finished(&self, web: &WKWebView, _navigation: Option<&WKNavigation>) {
            if self.accepting_navigation() {
                self.ivars().page_loaded.set(true);
                self.restore_initial_scroll(web);
                self.status("");
                self.sync_navigation(web);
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
                self.status("WebKit stopped. Reload to restore the page.");
                self.sync_navigation(web);
            }
        }

        #[method(webView:didReceiveAuthenticationChallenge:completionHandler:)]
        fn authenticate(
            &self,
            _web: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            reply: &Block<dyn Fn(AuthDisposition, *mut NSURLCredential)>,
        ) {
            // SAFETY: inspect the supplied challenge. Never provide a stored
            // credential or override WebKit's normal certificate validation.
            let server_trust = unsafe {
                challenge.protectionSpace().authenticationMethod().as_ref()
                    == NSURLAuthenticationMethodServerTrust
            };
            let disposition = if self.accepting_navigation() && server_trust {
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
            last_submitted: RefCell::new(None),
            status: RefCell::new("Preparing Browser…".into()),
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
        toolbar.status(&self.ivars().status.borrow());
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
                    let _ = web.goBack();
                }
                History::Forward if web.canGoForward() => {
                    let _ = web.goForward();
                }
                History::Reload if web.reload().is_none() => {
                    let submitted = self.ivars().last_submitted.borrow().clone();
                    if let Some(url) = submitted {
                        self.load_url(&web, &url);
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
        if let Some(toolbar) = self.toolbar() {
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
            self.status("Browser policy could not be prepared. Nothing was loaded.");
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
            self.status("Enter a URL to browse or import a page.");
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
        if let Some(url) = url.filter(|url| self.check_frame(Some(url), true).is_ok()) {
            // SAFETY: this updates only the native toolbar for this session.
            if let Some(toolbar) = self.toolbar() {
                unsafe {
                    toolbar
                        .address
                        .setStringValue(&NSString::from_str(address.as_str()))
                };
            }
            self.ivars().last_submitted.replace(Some(url.clone()));
            self.load_url(web, &url);
        } else {
            self.status("This address could not be opened.");
        }
    }

    fn load_url(&self, web: &WKWebView, url: &NSURL) {
        // SAFETY: WebKit retains the request as needed and revalidates it
        // through our delegate. No extra headers or host credentials.
        unsafe {
            let _ = web.loadRequest(&NSURLRequest::requestWithURL(url));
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

    fn report_denial(&self, result: &Result<(), NavigationDenial>, visible: bool) {
        if visible && self.accepting_navigation() {
            if let Err(reason) = result {
                self.status(&reason.to_string());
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
            self.status("Page could not be loaded. Try another address or reload.");
        }
        self.sync_navigation(web);
    }

    fn sync_navigation(&self, web: &WKWebView) {
        let state = self.ivars();
        let Some(toolbar) = self.toolbar() else {
            return;
        };
        let ready = self.accepting_navigation();
        // SAFETY: AppKit controls and WebKit state are accessed on the main
        // thread. Do not replace the current native text editor's draft.
        unsafe {
            toolbar.address.setEnabled(state.live.get());
            toolbar.back.setEnabled(ready && web.canGoBack());
            toolbar.forward.setEnabled(ready && web.canGoForward());
            let url = web.URL();
            toolbar
                .reload
                .setEnabled(ready && (url.is_some() || state.last_submitted.borrow().is_some()));
            if toolbar.address.currentEditor().is_none() {
                let address = url
                    .filter(|url| self.check_frame(Some(url), true).is_ok())
                    .and_then(|url| url.absoluteString())
                    .or_else(|| {
                        state
                            .last_submitted
                            .borrow()
                            .as_ref()
                            .and_then(|url| url.absoluteString())
                    })
                    .or_else(|| {
                        state
                            .initial
                            .borrow()
                            .as_ref()
                            .map(|url| NSString::from_str(url.as_str()))
                    });
                if let Some(address) = address {
                    toolbar.address.setStringValue(&address);
                }
            }
        }
        self.sync_sidebar_controls();
    }

    pub(super) fn status(&self, text: &str) {
        if let Some(toolbar) = self.toolbar() {
            toolbar.status(text);
        }
        self.ivars().status.replace(text.to_owned());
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
