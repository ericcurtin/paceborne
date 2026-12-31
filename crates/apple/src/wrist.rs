// SPDX-License-Identifier: Apache-2.0
//! Our own app on an Apple Watch, over the link that the system keeps between the two. For the rest
//! of Paceborne it is one more sensor. The app for the watch is in `apple/watch`.
//!
//! The watch sends the short number of a characteristic and its bytes. The phone sends what a watch
//! shows, and that is one kind of message only.

use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
    AnyThread,
};
use objc2_foundation::{NSData, NSError};
use objc2_watch_connectivity::{WCSession, WCSessionActivationState, WCSessionDelegate};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

/// Stands where a sensor has its Bluetooth address.
pub const ADDRESS: &str = "apple-watch";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News<'a> {
    /// Whether the watch has our app, and whether that is open.
    State {
        installed: bool,
        open: bool,
    },
    Value(u16, &'a [u8]),
}

type Tell = Arc<dyn Fn(News) + Send + Sync>;

static EARS: Mutex<Vec<(u64, Tell)>> = Mutex::new(Vec::new());

fn ears() -> MutexGuard<'static, Vec<(u64, Tell)>> {
    EARS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Without the lock, because an answer may listen or stop listening.
fn tell(news: News) {
    let all: Vec<Tell> = ears().iter().map(|e| e.1.clone()).collect();
    for ear in all {
        ear(news);
    }
}

/// The state, once the system has built up the link.
fn state(session: &WCSession) -> Option<News<'static>> {
    // SAFETY: plain questions to the one session of the app.
    unsafe {
        (session.activationState() == WCSessionActivationState::Activated)
            .then(|| News::State { installed: session.isWatchAppInstalled(), open: session.isReachable() })
    }
}

fn changed(session: &WCSession) {
    if let Some(state) = state(session) {
        tell(state);
    }
}

define_class!(
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    // The system calls these on a thread of its own.
    unsafe impl WCSessionDelegate for Listener {
        #[unsafe(method(session:activationDidCompleteWithState:error:))]
        fn activated(&self, session: &WCSession, _: WCSessionActivationState, _: Option<&NSError>) {
            changed(session);
        }

        #[unsafe(method(sessionDidBecomeInactive:))]
        fn inactive(&self, _: &WCSession) {
            tell(News::State { installed: false, open: false });
        }

        /// The owner changed to another watch.
        #[unsafe(method(sessionDidDeactivate:))]
        fn ended(&self, session: &WCSession) {
            // SAFETY: the delegate is still set.
            unsafe { session.activateSession() };
        }

        #[unsafe(method(sessionWatchStateDidChange:))]
        fn watch(&self, session: &WCSession) {
            changed(session);
        }

        #[unsafe(method(sessionReachabilityDidChange:))]
        fn reach(&self, session: &WCSession) {
            changed(session);
        }

        #[unsafe(method(session:didReceiveMessageData:))]
        fn received(&self, _: &WCSession, data: &NSData) {
            if let [high, low, bytes @ ..] = data.to_vec().as_slice() {
                tell(News::Value(u16::from_be_bytes([*high, *low]), bytes));
            }
        }
    }
);

/// The one session of the app. It is built up when somebody listens for the first time.
fn session() -> Option<Retained<WCSession>> {
    static BEGIN: Once = Once::new();
    // SAFETY: the session keeps no hold on its delegate, so that is given away and lives for ever.
    unsafe {
        if !WCSession::isSupported() {
            return None;
        }
        let session = WCSession::defaultSession();
        BEGIN.call_once(|| {
            let listener: Retained<Listener> = msg_send![Listener::alloc(), init];
            session.setDelegate(Some(ProtocolObject::from_ref(&*listener)));
            std::mem::forget(listener);
            session.activateSession();
        });
        Some(session)
    }
}

/// Hears the watch until this is dropped.
pub struct Listening(u64);

impl Drop for Listening {
    fn drop(&mut self) {
        ears().retain(|e| e.0 != self.0);
    }
}

pub fn listen(tell: impl Fn(News) + Send + Sync + 'static) -> Listening {
    static NEXT: Mutex<u64> = Mutex::new(0);
    let number = {
        let mut next = NEXT.lock().unwrap_or_else(PoisonError::into_inner);
        *next += 1;
        *next
    };
    let tell: Tell = Arc::new(tell);
    ears().push((number, tell.clone()));
    if let Some(state) = session().as_deref().and_then(state) {
        tell(state);
    }
    Listening(number)
}

/// Shows these lines on the watch. Nothing happens while its app is closed.
pub fn send(bytes: &[u8]) {
    let Some(session) = session() else { return };
    // SAFETY: nobody waits for an answer, and a message that does not arrive is followed by the next.
    unsafe {
        if session.activationState() == WCSessionActivationState::Activated && session.isReachable() {
            session.sendMessageData_replyHandler_errorHandler(&NSData::with_bytes(bytes), None, None);
        }
    }
}
