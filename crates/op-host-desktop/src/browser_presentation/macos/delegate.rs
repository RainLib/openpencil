//! Main-thread WebKit navigation policy and native toolbar actions.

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
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSString,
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
};
use url::Url;

use super::{
    super::policy::{NavigationDenial, NavigationPolicy},
    controls::Toolbar,
};

static OBSERVATION: u8 = 0;
const OBSERVED: &[&str] = &["URL", "canGoBack", "canGoForward"];

fn observation_context() -> *mut c_void {
    ptr::addr_of!(OBSERVATION).cast_mut().cast()
}

pub(super) struct State {
    web: Weak<WKWebView>,
    toolbar: Toolbar,
    policy: NavigationPolicy,
    exit: Box<dyn Fn()>,
    mounted: Cell<bool>,
    exit_requested: Cell<bool>,
    ready: Cell<bool>,
    last_submitted: RefCell<Option<Retained<NSURL>>>,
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
            let Some(web) = state.web.load().filter(|_| self.accepting_navigation()) else {
                return;
            };
            // SAFETY: AppKit calls this target for the committed field value.
            let input = unsafe { state.toolbar.address.stringValue().to_string() };
            match state.policy.address(&input) {
                Ok(address) => {
                    if let Some(window) = web.window() {
                        window.makeFirstResponder(Some(&web));
                    }
                    self.load_address(&web, &address);
                }
                Err(reason) => state.toolbar.status(&reason.to_string()),
            }
        }

        #[method(goBack:)]
        fn back(&self, _sender: Option<&AnyObject>) {
            if let Some(web) = self.ivars().web.load().filter(|_| self.accepting_navigation()) {
                // SAFETY: these operations address WebKit's own history, and
                // resulting frame loads still go through the policy delegate.
                unsafe {
                    if web.canGoBack() {
                        let _ = web.goBack();
                    }
                }
            }
        }

        #[method(goForward:)]
        fn forward(&self, _sender: Option<&AnyObject>) {
            if let Some(web) = self.ivars().web.load().filter(|_| self.accepting_navigation()) {
                // SAFETY: same as Back, using the page's own forward list.
                unsafe {
                    if web.canGoForward() {
                        let _ = web.goForward();
                    }
                }
            }
        }

        #[method(reloadPage:)]
        fn reload(&self, _sender: Option<&AnyObject>) {
            if let Some(web) = self.ivars().web.load().filter(|_| self.accepting_navigation()) {
                // SAFETY: native WebKit reload stays within the same view.
                if unsafe { web.reload() }.is_none() {
                    // A failed first load may not have a committed entry yet.
                    let submitted = self.ivars().last_submitted.borrow().clone();
                    if let Some(url) = submitted {
                        self.load_url(&web, &url);
                    }
                }
            }
        }

        #[method(exitPresentation:)]
        fn exit(&self, _sender: Option<&AnyObject>) {
            self.request_exit();
        }

        #[method(observeValueForKeyPath:ofObject:change:context:)]
        fn observe(
            &self,
            _key: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            context: *mut c_void,
        ) {
            if context == observation_context() && self.ivars().mounted.get() {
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
                self.ivars().toolbar.status("Loading…");
            }
        }

        #[method(webView:didFinishNavigation:)]
        fn finished(&self, web: &WKWebView, _navigation: Option<&WKNavigation>) {
            if self.accepting_navigation() {
                self.ivars().toolbar.status("");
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
                self.ivars().toolbar.status("WebKit stopped. Reload or exit to design.");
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
        toolbar: Toolbar,
        policy: NavigationPolicy,
        exit: impl Fn() + 'static,
    ) -> Retained<Self> {
        let delegate = mtm.alloc::<Self>().set_ivars(State {
            web: Weak::new(web),
            toolbar,
            policy,
            exit: Box::new(exit),
            mounted: Cell::new(false),
            exit_requested: Cell::new(false),
            ready: Cell::new(false),
            last_submitted: RefCell::new(None),
        });
        // SAFETY: NSObject initialization, after Rust ivars are installed.
        unsafe { msg_send_id![super(delegate), init] }
    }

    pub(super) fn attach(&self, panel: &NSView, web: &WKWebView) {
        self.ivars().mounted.set(true);
        // SAFETY: Session owns web and this delegate through detach. All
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
            panel.addSubview(web);
        }
        self.ivars().toolbar.attach(panel, self);
        self.sync_navigation(web);
    }

    pub(super) fn detach(&self, web: &WKWebView) {
        if !self.ivars().mounted.replace(false) {
            return;
        }
        self.ivars().toolbar.detach();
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

    pub(super) fn request_exit(&self) {
        let state = self.ivars();
        if state.mounted.get() && !state.exit_requested.replace(true) {
            (state.exit)();
        }
    }

    pub(super) fn select_address(&self) {
        if self.accepting_navigation() {
            // SAFETY: select the actual native field, independently of WebKit.
            unsafe { self.ivars().toolbar.address.selectText(None) };
        }
    }

    pub(super) fn policy_compiled(&self, rule_list: Option<&WKContentRuleList>, initial: &Url) {
        let state = self.ivars();
        let Some(web) = state
            .web
            .load()
            .filter(|_| state.mounted.get() && !state.exit_requested.get())
        else {
            return;
        };
        let Some(rule_list) = rule_list else {
            state
                .toolbar
                .status("Browser policy could not be prepared. Nothing was loaded.");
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
        self.load_address(&web, initial);
    }

    fn accepting_navigation(&self) -> bool {
        let state = self.ivars();
        state.mounted.get() && !state.exit_requested.get() && state.ready.get()
    }

    fn load_address(&self, web: &WKWebView, address: &Url) {
        // SAFETY: Foundation receives a normalized HTTP(S) URL, not raw
        // user input, a file URL, or a base URL.
        let url = unsafe { NSURL::URLWithString(&NSString::from_str(address.as_str())) };
        if let Some(url) = url.filter(|url| self.check_frame(Some(url), true).is_ok()) {
            // SAFETY: this updates only the native toolbar for this session.
            unsafe {
                self.ivars()
                    .toolbar
                    .address
                    .setStringValue(&NSString::from_str(address.as_str()))
            };
            self.ivars().last_submitted.replace(Some(url.clone()));
            self.load_url(web, &url);
        } else {
            self.ivars()
                .toolbar
                .status("This address could not be opened.");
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
                self.ivars().toolbar.status(&reason.to_string());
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
            self.ivars()
                .toolbar
                .status("Page could not be loaded. Try another address or exit to design.");
        }
        self.sync_navigation(web);
    }

    fn sync_navigation(&self, web: &WKWebView) {
        let state = self.ivars();
        let toolbar = &state.toolbar;
        let ready = self.accepting_navigation();
        // SAFETY: AppKit controls and WebKit state are accessed on the main
        // thread. Do not replace the current native text editor's draft.
        unsafe {
            toolbar.address.setEnabled(ready);
            toolbar.back.setEnabled(ready && web.canGoBack());
            toolbar.forward.setEnabled(ready && web.canGoForward());
            let url = web.URL();
            toolbar
                .reload
                .setEnabled(ready && (url.is_some() || state.last_submitted.borrow().is_some()));
            if toolbar.address.currentEditor().is_none() {
                if let Some(address) = url
                    .filter(|url| self.check_frame(Some(url), true).is_ok())
                    .and_then(|url| url.absoluteString())
                {
                    toolbar.address.setStringValue(&address);
                }
            }
        }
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
