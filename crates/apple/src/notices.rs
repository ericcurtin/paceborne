// SPDX-License-Identifier: Apache-2.0
//! Reminders that the phone shows by itself, also while the app is closed.

use block2::{DynBlock, RcBlock};
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{Bool, ProtocolObject},
    AnyThread, DefinedClass,
};
use objc2_foundation::{
    NSCalendar, NSCalendarIdentifierGregorian, NSDateComponents, NSError, NSObject, NSObjectProtocol, NSString,
};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNCalendarNotificationTrigger, UNMutableNotificationContent,
    UNNotification, UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use std::{
    cell::RefCell,
    ptr::NonNull,
    sync::atomic::{AtomicU8, Ordering},
};

/// The system keeps the first 64 and forgets the rest.
const MOST: usize = 64;

const UNKNOWN: u8 = 0;
const YES: u8 = 1;
const NO: u8 = 2;
/// The system answers this question only later, so the last answer is kept.
static ALLOWED: AtomicU8 = AtomicU8::new(UNKNOWN);

pub struct Notice {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// Of the day, 0 to 1439.
    pub minute: u32,
    pub title: String,
    pub text: String,
    /// The page behind it.
    pub open: String,
}

type Tapped = Box<dyn Fn(&str)>;

define_class!(
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Tapped]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl UNUserNotificationCenterDelegate for Listener {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn comes(
            &self,
            _: &UNUserNotificationCenter,
            _: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let all = UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound;
            done.call((all,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn tapped(&self, _: &UNUserNotificationCenter, response: &UNNotificationResponse, done: &DynBlock<dyn Fn()>) {
            let name = response.notification().request().identifier().to_string();
            if let Some((_, open)) = name.split_once(' ') {
                (self.ivars())(open);
            }
            done.call(());
        }
    }
);

thread_local! {
    /// The system keeps no hold on it.
    static LISTENER: RefCell<Option<Retained<Listener>>> = const { RefCell::new(None) };
}

/// `tapped` gets the page of a reminder. Before the start of the app has ended, or the tap that
/// started it is lost.
pub fn listen(tapped: impl Fn(&str) + 'static) {
    let listener = Listener::alloc().set_ivars(Box::new(tapped) as Tapped);
    // SAFETY: the plain init of NSObject.
    let listener: Retained<Listener> = unsafe { msg_send![super(listener), init] };
    UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(&*listener)));
    LISTENER.set(Some(listener));
}

/// None until somebody was asked.
pub fn allowed() -> Option<bool> {
    match ALLOWED.load(Ordering::Relaxed) {
        YES => Some(true),
        NO => Some(false),
        _ => None,
    }
}

/// Looks up whether reminders are allowed. `then` runs on the main thread.
pub fn look(then: impl Fn() + Clone + Send + 'static) {
    let done = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        // SAFETY: the system hands over an object that lives during the call.
        let state = match unsafe { settings.as_ref() }.authorizationStatus() {
            UNAuthorizationStatus::NotDetermined => UNKNOWN,
            UNAuthorizationStatus::Denied => NO,
            _ => YES,
        };
        ALLOWED.store(state, Ordering::Relaxed);
        dispatch2::DispatchQueue::main().exec_async(then.clone());
    });
    UNUserNotificationCenter::currentNotificationCenter().getNotificationSettingsWithCompletionHandler(&done);
}

/// The phone asks once. Later it answers by itself. `answer` runs on the main thread.
pub fn ask(answer: impl Fn(bool) + Clone + Send + 'static) {
    let done = RcBlock::new(move |good: Bool, _: *mut NSError| {
        let good = good.as_bool();
        ALLOWED.store(if good { YES } else { NO }, Ordering::Relaxed);
        let answer = answer.clone();
        dispatch2::DispatchQueue::main().exec_async(move || answer(good));
    });
    UNUserNotificationCenter::currentNotificationCenter().requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &done,
    );
}

/// Puts these, the next one first, in the place of all that were planned before.
pub fn plan(list: &[Notice]) {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    center.removeAllPendingNotificationRequests();
    // SAFETY: a constant of the system.
    let calendar = NSCalendar::calendarWithIdentifier(unsafe { NSCalendarIdentifierGregorian });
    for (n, notice) in list.iter().take(MOST).enumerate() {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&notice.title));
        content.setBody(&NSString::from_str(&notice.text));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let at = NSDateComponents::new();
        at.setCalendar(calendar.as_deref());
        at.setYear(notice.year as isize);
        at.setMonth(notice.month as isize);
        at.setDay(notice.day as isize);
        at.setHour((notice.minute / 60) as isize);
        at.setMinute((notice.minute % 60) as isize);
        let trigger = UNCalendarNotificationTrigger::triggerWithDateMatchingComponents_repeats(&at, false);
        let name = NSString::from_str(&format!("{n} {}", notice.open));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&name, &content, Some(&trigger));
        center.addNotificationRequest_withCompletionHandler(&request, None);
    }
}
