// SPDX-License-Identifier: Apache-2.0
//! The question for the face, the finger or the code of the phone, and what others see of the app
//! while it is not in front.

use block2::RcBlock;
use objc2::{rc::Retained, runtime::Bool, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{NSError, NSNotification, NSNotificationCenter, NSNotificationName, NSString};
use objc2_local_authentication::{LAContext, LAPolicy};
use objc2_ui_kit::{
    UIApplication, UIApplicationDidBecomeActiveNotification, UIApplicationDidEnterBackgroundNotification, UIColor,
    UIView,
};
use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
};

/// Whether the phone itself has a code, without which it has nothing to ask for.
pub fn is_secure() -> bool {
    // SAFETY: asks an object that was just made.
    unsafe { LAContext::new().canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthentication) }.is_ok()
}

/// `answer` runs on the main thread. A phone without a code has nothing to ask for, and lets everybody in.
pub fn ask(answer: impl Fn(bool) + Clone + Send + 'static) {
    if !is_secure() {
        return answer(true);
    }
    // SAFETY: a new one for each question, or an old answer would count.
    let context = unsafe { LAContext::new() };
    let done = RcBlock::new(move |good: Bool, _: *mut NSError| {
        let (good, answer) = (good.as_bool(), answer.clone());
        dispatch2::DispatchQueue::main().exec_async(move || answer(good));
    });
    let why = NSString::from_str("To open your activities and health values.");
    // SAFETY: the text is not empty.
    unsafe {
        context.evaluatePolicy_localizedReason_reply(LAPolicy::DeviceOwnerAuthentication, &why, &done);
    }
}

thread_local! {
    static HIDES: Cell<bool> = const { Cell::new(false) };
    static AWAY: Cell<bool> = const { Cell::new(false) };
    static COVER: RefCell<Option<Retained<UIView>>> = const { RefCell::new(None) };
}

/// Whether the list of open apps shows an empty page.
pub fn hide(on: bool) {
    HIDES.set(on);
}

/// The system takes its picture for the list of open apps right after the app has left.
fn cover(mtm: MainThreadMarker) {
    #[allow(deprecated)]
    let windows = UIApplication::sharedApplication(mtm).windows();
    let Some(window) = windows.firstObject() else { return };
    let cover = UIView::initWithFrame(UIView::alloc(mtm), window.bounds());
    cover.setBackgroundColor(Some(&UIColor::systemBackgroundColor()));
    window.addSubview(&cover);
    COVER.set(Some(cover));
}

fn when(name: &NSNotificationName, what: impl Fn(MainThreadMarker) + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        if let Some(mtm) = MainThreadMarker::new() {
            what(mtm);
        }
    });
    // SAFETY: the system sends these on the main thread, where the block was made. It is never
    // taken away, as the app listens until it ends.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            None,
            None,
            &block,
        );
    }
}

/// Tells when the app leaves the front and when it is back. The question for the face also takes the
/// front for a moment, which does not count.
pub fn follow(tell: impl Fn(bool) + Clone + 'static) {
    let left = tell.clone();
    // SAFETY: constants of the system.
    let (leaves, comes) =
        unsafe { (UIApplicationDidEnterBackgroundNotification, UIApplicationDidBecomeActiveNotification) };
    when(leaves, move |mtm| {
        if HIDES.get() && COVER.with_borrow(Option::is_none) {
            cover(mtm);
        }
        AWAY.set(true);
        left(false);
    });
    when(comes, move |_| {
        if let Some(cover) = COVER.take() {
            cover.removeFromSuperview();
        }
        if AWAY.take() {
            tell(true);
        }
    });
}
