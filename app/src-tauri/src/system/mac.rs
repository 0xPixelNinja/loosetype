use std::sync::Arc;

use loosetype_context_mac::MacContextReader;
use loosetype_contracts::{Clock, CodeName, ErrorCode, LanguageTag, OverlayHost, Result};
use loosetype_deliver_mac::{MacDelivery, MacProbe};
use loosetype_hotkeys_mac::MacHotkeys;
use loosetype_overlay_mac::MacOverlay;
use loosetype_permissions_mac::MacPermissions;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSLocale, NSProcessInfo, NSString, NSURL};
use tauri::{AppHandle, Manager};

use super::SystemParts;

pub fn parts(app: &AppHandle, clock: Arc<dyn Clock>) -> Result<SystemParts> {
    let asked = app.clone();
    Ok(SystemParts {
        hotkeys: Box::new(MacHotkeys::new(clock, Box::new(on_main(app.clone())))?),
        probe: Arc::new(MacProbe),
        context: Arc::new(MacContextReader),
        delivery: Arc::new(MacDelivery::new(on_main(app.clone()))),
        permissions: Arc::new(MacPermissions::new(move || {
            crate::real::look_around(&asked)
        })),
    })
}

fn on_main(app: AppHandle) -> impl Fn(Box<dyn FnOnce() + Send>) + Send + Sync + 'static {
    move |work| {
        if let Err(error) = app.run_on_main_thread(work) {
            tracing::warn!(%error, "the main thread is gone");
        }
    }
}

pub fn overlay(app: &AppHandle) -> Result<Arc<dyn OverlayHost>> {
    let window = app.get_webview_window("bar").ok_or(ErrorCode::NotFound)?;
    Ok(Arc::new(MacOverlay::new(window)?))
}

pub fn computer() -> (CodeName, u32, fn(&LanguageTag) -> String) {
    let info = NSProcessInfo::processInfo();
    let version = info.operatingSystemVersion();
    let text = format!(
        "{}.{}.{}",
        version.majorVersion, version.minorVersion, version.patchVersion
    );
    (
        CodeName::parse(&text).unwrap_or_else(|_| super::unknown()),
        (info.physicalMemory() / (1024 * 1024)) as u32,
        language_name,
    )
}

fn language_name(tag: &LanguageTag) -> String {
    let code = NSString::from_str(tag.as_str());
    let own = NSLocale::localeWithLocaleIdentifier(&code);
    own.localizedStringForLocaleIdentifier(&code).to_string()
}

pub fn open_address(address: &str) -> Result<()> {
    let address = NSURL::URLWithString(&NSString::from_str(address)).ok_or(ErrorCode::Internal)?;
    if NSWorkspace::sharedWorkspace().openURL(&address) {
        Ok(())
    } else {
        Err(ErrorCode::Internal.into())
    }
}
