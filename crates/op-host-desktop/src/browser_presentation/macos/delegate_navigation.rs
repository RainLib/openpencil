//! Navigation generations and standard WebKit requests, owned by the delegate.

use std::ptr;

use objc2::{rc::Retained, DeclaredClass};
use objc2_foundation::{
    NSError, NSString, NSURLErrorCancelled, NSURLErrorDomain, NSURLRequest, NSURL,
};
use objc2_web_kit::{WKNavigation, WKWebView};
use url::Url;

use super::{Delegate, NavigationDenial, Phase};

impl Delegate {
    pub(super) fn remember_navigation(&self, navigation: Option<&WKNavigation>) {
        self.ivars()
            .navigation
            .set(navigation.map(|nav| ptr::from_ref(nav) as usize));
    }

    pub(super) fn current_navigation(&self, navigation: Option<&WKNavigation>) -> bool {
        let active = self.ivars().navigation.get();
        is_current(active, navigation.map(|nav| ptr::from_ref(nav) as usize))
    }

    pub(super) fn load_address(&self, web: &WKWebView, address: &Url) {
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

    pub(super) fn load_url(&self, web: &WKWebView, url: Retained<NSURL>) {
        if !self.accepting_navigation() {
            return;
        }
        // SAFETY: the URL is retained in this native navigation operation.
        if unsafe { url.isFileURL() } {
            self.retry_local(web, &url);
            return;
        }
        if let Err(reason) = self.check_frame(Some(&url), true) {
            self.set_notice(&reason.to_string(), true);
            return;
        }
        self.ivars().local.clear_direct();
        self.ivars().requested.replace(Some(url.clone()));
        self.ivars().show_start.set(false);
        self.set_phase(web, Phase::Loading);
        // SAFETY: WebKit retains the request as needed and revalidates it
        // through our delegate. No extra headers or host credentials.
        let navigation = unsafe { web.loadRequest(&NSURLRequest::requestWithURL(&url)) };
        self.remember_navigation(navigation.as_deref());
        if navigation.is_none() {
            self.set_phase(
                web,
                Phase::Failed("This address could not be opened.".into()),
            );
        }
    }

    pub(super) fn check_frame(
        &self,
        url: Option<&NSURL>,
        main: bool,
    ) -> Result<(), NavigationDenial> {
        let url = url.ok_or(NavigationDenial::InvalidAddress)?;
        // SAFETY: inspect Foundation's parsed components as well as the
        // canonical serialization, since WebKit supplied this NSURL.
        unsafe {
            if url.user().is_some() || url.password().is_some() {
                return Err(NavigationDenial::Credentials);
            }
            if url.isFileURL() {
                return self
                    .ivars()
                    .local
                    .permits_result(url)
                    .then_some(())
                    .ok_or(NavigationDenial::LocalPreviewScope);
            }
            let address = url
                .absoluteString()
                .ok_or(NavigationDenial::InvalidAddress)?;
            self.ivars().policy.frame(&address.to_string(), main)
        }
    }

    pub(super) fn report_denial(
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

    pub(super) fn load_failed(&self, web: &WKWebView, error: &NSError) {
        if !self.accepting_navigation() {
            return;
        }
        // SAFETY: only inspect the domain and code. Never expose or log an
        // error description that includes a private navigation URL.
        let expected_cancel = unsafe {
            error.domain().as_ref() == NSURLErrorDomain && error.code() == NSURLErrorCancelled
        };
        if !expected_cancel {
            self.ivars().local.clear_direct();
            self.set_phase(
                web,
                Phase::Failed("Page could not be loaded. Try another address or reload.".into()),
            );
        } else {
            self.sync_navigation(web);
        }
    }
}

fn is_current(active: Option<usize>, callback: Option<usize>) -> bool {
    active.is_none() || callback.is_none() || active == callback
}

#[cfg(test)]
mod tests {
    use super::is_current;

    #[test]
    fn stale_completion_does_not_replace_the_current_page() {
        assert!(!is_current(Some(2), Some(1)));
        assert!(is_current(Some(2), Some(2)));
        assert!(is_current(None, Some(1)));
        assert!(is_current(Some(2), None));
    }
}
