//! Calls back after the events that can lose or misplace the bar: a display change, sleep, another
//! space and another program in front, which both can hide or show the Dock.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidActivateApplicationNotification,
    NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidWakeNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName, NSObject};

struct Ivars {
    repair: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: `NSObject` has no rules for subclasses, and this class has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "LoosetypeBarWatcher"]
    #[ivars = Ivars]
    struct Watcher;

    impl Watcher {
        #[unsafe(method(changed:))]
        fn changed(&self, _notification: &NSNotification) {
            (self.ivars().repair)();
        }
    }
);

/// Watches for as long as the app runs. Call it once, on the main thread.
pub(crate) fn start(repair: impl Fn() + 'static) {
    let watcher = Watcher::alloc().set_ivars(Ivars {
        repair: Box::new(repair),
    });
    // SAFETY: `init` of `NSObject` takes no arguments and returns the object.
    let watcher: Retained<Watcher> = unsafe { msg_send![super(watcher), init] };
    let add = |center: &NSNotificationCenter, name: &NSNotificationName| {
        let observer: &AnyObject = &watcher;
        // SAFETY: `changed:` takes the notification and returns nothing, as the center expects.
        unsafe {
            center.addObserver_selector_name_object(observer, sel!(changed:), Some(name), None);
        }
    };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: AppKit sets these constants before any code of ours runs.
    unsafe {
        add(
            &NSNotificationCenter::defaultCenter(),
            NSApplicationDidChangeScreenParametersNotification,
        );
        add(&workspace, NSWorkspaceDidWakeNotification);
        add(&workspace, NSWorkspaceScreensDidWakeNotification);
        add(&workspace, NSWorkspaceActiveSpaceDidChangeNotification);
        add(&workspace, NSWorkspaceDidActivateApplicationNotification);
    }
    // The centers do not keep their observers alive.
    std::mem::forget(watcher);
}
