//! The bar as a panel that never takes the keyboard. Main thread only.

use loosetype_contracts::{BarPlacement, BarSpot};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::WebviewWindow;
use tauri_nspanel::{CollectionBehavior, Panel, PanelLevel};

use crate::placement::{Column, Rect, Row, place};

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

/// Shows the panel on the screen with the focused window, or takes it away.
pub(crate) fn arrange(
    panel: &LoosetypeBarPanel,
    wanted: Option<BarPlacement>,
    mtm: MainThreadMarker,
) {
    let Some(bar) = wanted else {
        panel.hide();
        return;
    };
    // `mainScreen` is the screen of the window that receives the keys, not the one with the
    // menu bar. With no screen at all, the next display change brings us back here.
    let Some(screen) = NSScreen::mainScreen(mtm) else {
        return;
    };
    let visible = screen.visibleFrame();
    let area = Rect {
        x: visible.origin.x,
        y: visible.origin.y,
        width: visible.size.width,
        height: visible.size.height,
    };
    let (column, row) = corner(bar.spot);
    let frame = place(
        area,
        f64::from(bar.width),
        f64::from(bar.height),
        column,
        row,
    );
    panel.set_level(PanelLevel::Status.value());
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .can_join_all_spaces()
            .full_screen_auxiliary()
            .stationary()
            .ignores_cycle()
            .value(),
    );
    panel.as_panel().setFrame_display(
        NSRect::new(
            NSPoint::new(frame.x, frame.y),
            NSSize::new(frame.width, frame.height),
        ),
        true,
    );
    panel.order_front_regardless();
}

fn corner(spot: BarSpot) -> (Column, Row) {
    match spot {
        BarSpot::TopLeft => (Column::Left, Row::Top),
        BarSpot::TopRight => (Column::Right, Row::Top),
        BarSpot::BottomLeft => (Column::Left, Row::Bottom),
        BarSpot::BottomCenter => (Column::Center, Row::Bottom),
        BarSpot::BottomRight => (Column::Right, Row::Bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_spot_is_a_different_corner() {
        assert_eq!(corner(BarSpot::TopLeft), (Column::Left, Row::Top));
        assert_eq!(corner(BarSpot::TopRight), (Column::Right, Row::Top));
        assert_eq!(corner(BarSpot::BottomLeft), (Column::Left, Row::Bottom));
        assert_eq!(corner(BarSpot::BottomCenter), (Column::Center, Row::Bottom));
        assert_eq!(corner(BarSpot::BottomRight), (Column::Right, Row::Bottom));
    }
}
