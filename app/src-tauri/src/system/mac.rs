use std::sync::Arc;

use loosetype_context_mac::MacContextReader;
use loosetype_contracts::{Clock, CodeName, ErrorCode, LanguageTag, OverlayHost, Result};
use loosetype_deliver_mac::{MacDelivery, MacProbe};
use loosetype_hotkeys_mac::MacHotkeys;
use loosetype_overlay_mac::{MacGuide, MacOverlay, Points, is_split};
use loosetype_permissions_mac::MacPermissions;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSLocale, NSProcessInfo, NSString, NSURL};
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_specta::Event;

use super::SystemParts;
use crate::guide::{GuideNotice, GuideView, ListSide};

pub fn parts(app: &AppHandle, clock: Arc<dyn Clock>) -> Result<SystemParts> {
    let asked = app.clone();
    let delivery = Arc::new(MacDelivery::new(on_main(app.clone())));
    app.manage(Arc::clone(&delivery));
    Ok(SystemParts {
        hotkeys: Box::new(MacHotkeys::new(clock, Box::new(on_main(app.clone())))?),
        probe: Arc::new(MacProbe),
        context: Arc::new(MacContextReader),
        delivery,
        permissions: Arc::new(MacPermissions::new(move || {
            crate::real::look_around(&asked)
        })),
    })
}

/// Before the main thread waits for the last dictation: it cannot hand over offered text then.
pub fn about_to_quit(app: &AppHandle) {
    if let Some(delivery) = app.try_state::<Arc<MacDelivery>>() {
        delivery.quit();
    }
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

pub struct Guide(MacGuide);

impl Guide {
    pub fn show(&self) {
        self.0.show();
    }

    pub fn hide(&self) {
        self.0.hide();
    }

    pub fn resize(&self, width: u16, height: u16) {
        self.0.resize(width, height);
    }
}

pub fn guide_view(guide: Option<&Guide>) -> GuideView {
    GuideView {
        is_split: is_split(),
        list_side: guide.map_or(ListSide::Nowhere, |guide| list_side(guide.0.points())),
    }
}

fn list_side(points: Points) -> ListSide {
    match points {
        Points::Left => ListSide::Left,
        Points::Right => ListSide::Right,
        Points::Up => ListSide::Up,
        Points::Down => ListSide::Down,
        Points::Nowhere => ListSide::Nowhere,
    }
}

/// The guide's window, hidden until there is something to stand beside.
pub fn guide(app: &AppHandle) -> tauri::Result<Guide> {
    let page = WebviewUrl::App("guide.html".into());
    // The same as the bar's, which must not take the focus either.
    let window = WebviewWindowBuilder::new(app, "guide", page)
        .title("Loosetype")
        .inner_size(336.0, 260.0)
        .visible(false)
        .transparent(true)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .accept_first_mouse(true)
        // A hidden page must still tell its size.
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .build()?;
    let app = app.clone();
    Ok(Guide(MacGuide::new(window, move |points| {
        let view = GuideView {
            is_split: is_split(),
            list_side: list_side(points),
        };
        if let Err(error) = GuideNotice(view).emit(&app) {
            tracing::warn!(%error, "the guide did not hear where the list is");
        }
    })))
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
