// SPDX-License-Identifier: Apache-2.0
//! The share sheet, the file picker and the settings of the system.

use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSDictionary, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{
    UIActivityViewController, UIApplication, UIApplicationOpenSettingsURLString, UIDocumentPickerDelegate,
    UIDocumentPickerViewController, UIViewController,
};
use objc2_uniform_type_identifiers::UTTypeItem;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

type Picked = Box<dyn Fn(Vec<PathBuf>)>;

define_class!(
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Picked]
    struct Chooser;

    unsafe impl NSObjectProtocol for Chooser {}

    unsafe impl UIDocumentPickerDelegate for Chooser {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            let files = urls.iter().filter_map(|u| u.path()).map(|p| PathBuf::from(p.to_string())).collect();
            (self.ivars())(files);
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _: &UIDocumentPickerViewController) {
            (self.ivars())(Vec::new());
        }
    }
);

thread_local! {
    /// The picker keeps no hold on it.
    static CHOOSER: RefCell<Option<Retained<Chooser>>> = const { RefCell::new(None) };
}

/// The page on top, which shows the next one.
fn top(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
    #[allow(deprecated)]
    let windows = UIApplication::sharedApplication(mtm).windows();
    let mut page = windows.iter().find_map(|w| w.rootViewController())?;
    while let Some(next) = page.presentedViewController() {
        page = next;
    }
    Some(page)
}

/// On an iPad a sheet hangs on a place of the page, here at the bottom in the middle.
fn show(mtm: MainThreadMarker, sheet: &UIViewController) -> Option<()> {
    let page = top(mtm)?;
    if let (Some(popover), Some(view)) = (sheet.popoverPresentationController(), page.view()) {
        let size = view.bounds().size;
        popover.setSourceView(Some(&view));
        popover.setSourceRect(CGRect::new(CGPoint::new(size.width / 2.0, size.height - 2.0), CGSize::new(1.0, 1.0)));
    }
    page.presentViewController_animated_completion(sheet, true, None);
    Some(())
}

fn share(item: Retained<AnyObject>) -> Option<()> {
    let mtm = MainThreadMarker::new()?;
    let items = NSArray::from_retained_slice(&[item]);
    let sheet = UIActivityViewController::alloc(mtm);
    // SAFETY: the items are an address or a text, which the sheet knows.
    let sheet = unsafe { UIActivityViewController::initWithActivityItems_applicationActivities(sheet, &items, None) };
    show(mtm, &sheet)
}

/// The sheet with the other apps, which also saves to Files.
pub fn share_file(path: &Path) -> bool {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    share(Retained::into_super(Retained::into_super(url))).is_some()
}

pub fn share_text(text: &str) -> bool {
    share(Retained::into_super(Retained::into_super(NSString::from_str(text)))).is_some()
}

/// Lets somebody choose files. `picked` gets copies, or nothing when it was closed.
pub fn pick(picked: impl Fn(Vec<PathBuf>) + 'static) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    // SAFETY: a constant of the system.
    let all = NSArray::from_slice(&[unsafe { UTTypeItem }]);
    let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(
        UIDocumentPickerViewController::alloc(mtm),
        &all,
        true,
    );
    let chooser = Chooser::alloc(mtm).set_ivars(Box::new(picked) as Picked);
    // SAFETY: the plain init of NSObject.
    let chooser: Retained<Chooser> = unsafe { msg_send![super(chooser), init] };
    picker.setDelegate(Some(ProtocolObject::from_ref(&*chooser)));
    picker.setAllowsMultipleSelection(true);
    CHOOSER.set(Some(chooser));
    show(mtm, &picker).is_some()
}

/// The page of this app in the settings of the phone.
pub fn settings() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    // SAFETY: a constant of the system.
    let address = NSURL::URLWithString(unsafe { UIApplicationOpenSettingsURLString });
    if let Some(address) = address {
        // SAFETY: no options.
        unsafe {
            UIApplication::sharedApplication(mtm).openURL_options_completionHandler(
                &address,
                &NSDictionary::new(),
                None,
            );
        }
    }
}

/// The other drawings of the symbol lie in the bundle under these names. None is the usual one.
pub fn symbol() -> Option<String> {
    UIApplication::sharedApplication(MainThreadMarker::new()?).alternateIconName().map(|name| name.to_string())
}

pub fn set_symbol(name: Option<&str>) {
    if let Some(mtm) = MainThreadMarker::new() {
        let name = name.map(NSString::from_str);
        UIApplication::sharedApplication(mtm).setAlternateIconName_completionHandler(name.as_deref(), None);
    }
}

pub fn stay_awake(on: bool) {
    if let Some(mtm) = MainThreadMarker::new() {
        UIApplication::sharedApplication(mtm).setIdleTimerDisabled(on);
    }
}
