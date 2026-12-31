// SPDX-License-Identifier: Apache-2.0
//! The print sheet of the system, which also saves as PDF.

use objc2::{
    extern_class, extern_conformance, msg_send,
    rc::{Allocated, Retained},
    runtime::AnyObject,
    MainThreadMarker, MainThreadOnly,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{UIPrintInfo, UIPrintInteractionController, UIResponder, UIView};
use std::{cell::RefCell, time::Duration};

extern_class!(
    /// The bindings of this class are only there for a Mac.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WKWebView"]
    struct WebView;
);

extern_conformance!(
    unsafe impl NSObjectProtocol for WebView {}
);

/// Longer than this no page of ours needs to be laid out.
const TRIES: u32 = 50;

thread_local! {
    /// Laid out here, and kept until the next one, as the sheet draws from it.
    static PAGE: RefCell<Option<(Retained<WebView>, String)>> = const { RefCell::new(None) };
}

/// Prints a page of HTML with its drawings. On the main thread.
pub fn page(name: &str, html: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(595.0, 842.0));
    let view: Allocated<WebView> = WebView::alloc(mtm);
    // SAFETY: the plain init of a view.
    let view: Retained<WebView> = unsafe { msg_send![view, initWithFrame: frame] };
    // SAFETY: the method takes a text and an address, which may be missing.
    let _: Option<Retained<AnyObject>> =
        unsafe { msg_send![&view, loadHTMLString: &*NSString::from_str(html), baseURL: None::<&NSURL>] };
    PAGE.set(Some((view, name.to_string())));
    wait(TRIES);
    true
}

fn wait(left: u32) {
    let look = move || {
        let busy = PAGE.with_borrow(|page| {
            // SAFETY: a question without arguments.
            page.as_ref().is_some_and(|(view, _)| unsafe { msg_send![view, isLoading] })
        });
        if busy && left > 0 {
            wait(left - 1);
        } else {
            show();
        }
    };
    let _ = std::thread::Builder::new().name("print".into()).spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        dispatch2::DispatchQueue::main().exec_async(look);
    });
}

fn show() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    PAGE.with_borrow(|page| {
        let Some((view, name)) = page else { return };
        let sheet = UIPrintInteractionController::sharedPrintController(mtm);
        let info = UIPrintInfo::printInfo(mtm);
        info.setJobName(&NSString::from_str(name));
        sheet.setPrintInfo(Some(&info));
        sheet.setPrintFormatter(Some(&view.viewPrintFormatter()));
        // SAFETY: nobody waits for the end.
        unsafe { sheet.presentAnimated_completionHandler(true, std::ptr::null_mut()) };
    });
}
