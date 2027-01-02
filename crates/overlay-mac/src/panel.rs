//! The bar as a panel that never takes the keyboard. Main thread only.

use loosetype_contracts::BarPlacement;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::WebviewWindow;
use tauri_nspanel::{CollectionBehavior, Panel, PanelLevel};

use crate::placement::{Grip, Rect, Screen, at_an_edge, clear_of, held, is_full_screen};
use crate::{drag, fullscreen};

pub(crate) use class::LoosetypeBarPanel;

// The macro brings its own imports, which would clash with ours.
mod class {
    tauri_nspanel::tauri_panel! {
        panel!(LoosetypeBarPanel {
            config: {
                can_become_key_window: false,
                can_become_main_window: false,
                is_floating_panel: true
            }
        })
    }
}

pub(crate) fn convert(window: &WebviewWindow) -> Result<LoosetypeBarPanel, String> {
    let panel = LoosetypeBarPanel::from_window(window).map_err(|error| error.to_string())?;
    // Without this a click on the bar brings Loosetype to the front.
    panel
        .add_style_mask(NSWindowStyleMask::NonactivatingPanel)
        .map_err(|error| error.to_string())?;
    panel.set_hides_on_deactivate(false);
    Ok(panel)
}

/// The screen the user put the bar on, while the keys stay on the screen they were on then.
#[derive(Clone, Copy)]
pub(crate) struct Dropped {
    on: Rect,
    keys_on: Rect,
}

/// Shows the panel on the screen with the focused window, or takes it away. With a grip it hangs
/// on the pointer instead.
pub(crate) fn arrange(
    panel: &LoosetypeBarPanel,
    wanted: Option<BarPlacement>,
    grip: Option<Grip>,
    dock: Option<Rect>,
    dropped: &mut Option<Dropped>,
    mtm: MainThreadMarker,
) {
    let Some(bar) = wanted else {
        panel.hide();
        return;
    };
    let frame = match grip {
        Some(grip) => held(bar, grip, drag::position()),
        None => match screen(dropped, mtm) {
            Some(screen) => home(screen, bar, dock),
            // With no screen at all, the next display change brings us back here.
            None => return,
        },
    };
    panel.set_level(PanelLevel::Status.value());
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .can_join_all_spaces()
            .full_screen_auxiliary()
            .stationary()
            .ignores_cycle()
            .value(),
    );
    set_frame(panel, frame);
    panel.order_front_regardless();
}

/// The bar's place on this screen, clear of a Dock that has come out.
pub(crate) fn home(screen: Screen, bar: BarPlacement, dock: Option<Rect>) -> Rect {
    let place = screen.place(bar);
    dock.map_or(place, |dock| clear_of(place, dock, screen.frame))
}

pub(crate) fn set_frame(panel: &LoosetypeBarPanel, frame: Rect) {
    panel.as_panel().setFrame_display(
        NSRect::new(
            NSPoint::new(frame.x, frame.y),
            NSSize::new(frame.width, frame.height),
        ),
        true,
    );
}

pub(crate) fn frame(panel: &LoosetypeBarPanel) -> Rect {
    rect(panel.as_panel().frame())
}

/// Takes the screen under the pointer for the bar, and answers with it.
pub(crate) fn drop_here(dropped: &mut Option<Dropped>, mtm: MainThreadMarker) -> Option<Screen> {
    let at = drag::position();
    let screens = NSScreen::screens(mtm);
    let on = screens.iter().find(|screen| rect(screen.frame()).holds(at));
    if let (Some(on), Some(keys_on)) = (&on, NSScreen::mainScreen(mtm)) {
        *dropped = Some(Dropped {
            on: rect(on.frame()),
            keys_on: rect(keys_on.frame()),
        });
    }
    screen(dropped, mtm)
}

/// The screen the bar belongs on.
pub(crate) fn screen(dropped: &mut Option<Dropped>, mtm: MainThreadMarker) -> Option<Screen> {
    // `mainScreen` is the screen of the window that receives the keys, not the one with the
    // menu bar.
    let main = NSScreen::mainScreen(mtm)?;
    let kept = dropped
        .filter(|kept| kept.keys_on == rect(main.frame()))
        .and_then(|kept| {
            NSScreen::screens(mtm)
                .iter()
                .find(|screen| rect(screen.frame()) == kept.on)
        });
    if kept.is_none() {
        *dropped = None;
    }
    let screen = kept.unwrap_or(main);
    let frame = rect(screen.frame());
    let notch = screen.safeAreaInsets().top;
    let first_height = first_height(mtm)?;
    Some(Screen {
        frame,
        visible: rect(screen.visibleFrame()),
        notch,
        full_screen: is_full_screen(frame, notch, first_height, &fullscreen::windows()),
    })
}

/// The height of the screen that coordinates are counted from.
pub(crate) fn first_height(mtm: MainThreadMarker) -> Option<f64> {
    Some(NSScreen::screens(mtm).firstObject()?.frame().size.height)
}

/// Whether the pointer pushes against an edge of any screen.
pub(crate) fn pointer_at_an_edge(mtm: MainThreadMarker) -> bool {
    let at = drag::position();
    NSScreen::screens(mtm)
        .iter()
        .any(|screen| at_an_edge(rect(screen.frame()), at))
}

fn rect(frame: NSRect) -> Rect {
    Rect {
        x: frame.origin.x,
        y: frame.origin.y,
        width: frame.size.width,
        height: frame.size.height,
    }
}
