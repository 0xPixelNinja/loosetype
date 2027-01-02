//! Where the guide beside System Settings stands, and whether it shows. No system calls, so this
//! is tested on every system.

use crate::placement::Rect;

/// Room between the guide and the edge of the screen. The guide's window has its own room around
/// what is drawn, so it may touch the settings window.
const MARGIN: f64 = 8.0;
/// The list of apps is in the upper part of the settings window.
const LIST_FROM_TOP: f64 = 170.0;
/// How far up the screen it stands when there is no window to stand beside.
const ALONE_UP: f64 = 0.12;

/// Where the list is, seen from the guide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Points {
    Left,
    Right,
    Up,
    Down,
    /// The settings window was not found.
    #[default]
    Nowhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Front {
    Settings,
    Other,
}

/// `had_window` says whether the settings window was seen since the guide was asked for: one that
/// was there and is gone was closed by the user.
pub(crate) fn shows(front: Front, has_window: bool, had_window: bool) -> bool {
    front == Front::Settings && (has_window || !had_window)
}

/// `CGWindowList` counts `y` downwards from the top of the main screen, `AppKit` upwards from its
/// bottom.
pub(crate) fn from_top(window: Rect, main_height: f64) -> Rect {
    Rect {
        y: main_height - window.y - window.height,
        ..window
    }
}

/// `screens` are the usable parts of the screens, the one with the keyboard first. `mirrored` is a
/// system that reads from right to left, whose switches are at the left of their rows.
///
/// Beside the window it never covers a switch. In a window that leaves no room it stands over the
/// bottom of the sidebar, which has none.
pub(crate) fn stand(
    window: Option<Rect>,
    screens: &[Rect],
    width: f64,
    height: f64,
    mirrored: bool,
) -> Option<(Rect, Points)> {
    let first = *screens.first()?;
    let frame = |area: Rect, x: f64, y: f64| Rect {
        x: x.round().min(area.x + area.width - width).max(area.x),
        y: y.round().min(area.y + area.height - height).max(area.y),
        width,
        height,
    };
    let Some(window) = window else {
        let x = first.x + (first.width - width) / 2.0;
        let y = first.y + first.height * ALONE_UP;
        return Some((frame(first, x, y), Points::Nowhere));
    };
    let shared = |area: &Rect| overlap(*area, window);
    let area = screens
        .iter()
        .copied()
        .max_by(|a, b| shared(a).total_cmp(&shared(b)))
        .unwrap_or(first);

    let (right, top) = (window.x + window.width, window.y + window.height);
    let level = top - LIST_FROM_TOP - height / 2.0;
    let on_right = (right + width + MARGIN <= area.x + area.width).then_some((right, Points::Left));
    let on_left =
        (window.x - width - MARGIN >= area.x).then_some((window.x - width, Points::Right));
    let beside = if mirrored {
        on_left.or(on_right)
    } else {
        on_right.or(on_left)
    };
    if let Some((x, points)) = beside {
        return Some((frame(area, x, level), points));
    }

    let under_switches = if mirrored { window.x } else { right - width };
    if window.y - height - MARGIN >= area.y {
        return Some((frame(area, under_switches, window.y - height), Points::Up));
    }
    if top + height + MARGIN <= area.y + area.height {
        return Some((frame(area, under_switches, top), Points::Down));
    }

    let (x, points) = if mirrored {
        (right - width, Points::Left)
    } else {
        (window.x, Points::Right)
    };
    Some((frame(area, x, window.y), points))
}

fn overlap(a: Rect, b: Rect) -> f64 {
    let along = |start: f64, length: f64, other: f64, other_length: f64| {
        ((start + length).min(other + other_length) - start.max(other)).max(0.0)
    };
    along(a.x, a.width, b.x, b.width) * along(a.y, a.height, b.y, b.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 70.0,
        width: 1440.0,
        height: 805.0,
    };

    fn at(window: Rect, mirrored: bool) -> (f64, f64, Points) {
        let (guide, points) = stand(Some(window), &[SCREEN], 360.0, 240.0, mirrored).unwrap();
        (guide.x, guide.y, points)
    }

    #[test]
    fn stands_beside_the_switches_level_with_the_list() {
        let window = rect(380.0, 200.0, 640.0, 600.0);
        assert_eq!(at(window, false), (1020.0, 510.0, Points::Left));
        assert_eq!(at(window, true), (20.0, 510.0, Points::Right));
    }

    #[test]
    fn takes_the_other_side_when_one_is_full() {
        let window = rect(700.0, 200.0, 715.0, 600.0);
        assert_eq!(at(window, false), (340.0, 510.0, Points::Right));
        let window = rect(20.0, 200.0, 715.0, 600.0);
        assert_eq!(at(window, true), (735.0, 510.0, Points::Left));
    }

    #[test]
    fn goes_below_or_above_when_neither_side_has_room() {
        let window = rect(200.0, 320.0, 1040.0, 500.0);
        assert_eq!(at(window, false), (880.0, 80.0, Points::Up));
        assert_eq!(at(window, true), (200.0, 80.0, Points::Up));
        let window = rect(200.0, 80.0, 1040.0, 500.0);
        assert_eq!(at(window, false), (880.0, 580.0, Points::Down));
    }

    #[test]
    fn over_a_window_that_fills_the_screen_it_keeps_to_the_sidebar() {
        assert_eq!(at(SCREEN, false), (0.0, 70.0, Points::Right));
        assert_eq!(at(SCREEN, true), (1080.0, 70.0, Points::Left));
    }

    #[test]
    fn never_covers_the_trailing_end_of_the_window() {
        for x in (-200..1200).step_by(40) {
            for y in (0..700).step_by(40) {
                let window = rect(f64::from(x), f64::from(y), 715.0, 600.0);
                let (guide, _) = stand(Some(window), &[SCREEN], 360.0, 240.0, false).unwrap();
                let switches = rect(window.x + 600.0, window.y, 115.0, window.height);
                // A window pushed far off the screen has no place left beside its switches.
                if window.x >= 0.0 && window.x + window.width <= SCREEN.width {
                    assert_eq!(overlap(guide, switches), 0.0, "{window:?}");
                }
                assert_eq!(overlap(guide, SCREEN), 360.0 * 240.0, "{window:?}");
            }
        }
    }

    #[test]
    fn follows_the_window_to_its_screen() {
        let screens = [SCREEN, rect(-1920.0, -200.0, 1920.0, 1055.0)];
        let window = rect(-1500.0, 100.0, 715.0, 600.0);
        let (guide, _) = stand(Some(window), &screens, 360.0, 240.0, false).unwrap();
        assert_eq!((guide.x, guide.y), (-785.0, 410.0));
    }

    #[test]
    fn without_a_window_it_waits_low_in_the_middle() {
        let (guide, points) = stand(None, &[SCREEN], 360.0, 240.0, false).unwrap();
        assert_eq!((guide.x, guide.y, points), (540.0, 167.0, Points::Nowhere));
        assert_eq!(stand(None, &[], 360.0, 240.0, false), None);
    }

    #[test]
    fn turns_the_window_list_upside_up() {
        let window = from_top(rect(100.0, 50.0, 715.0, 600.0), 900.0);
        assert_eq!(window, rect(100.0, 250.0, 715.0, 600.0));
    }

    #[test]
    fn shows_only_while_the_settings_are_in_front() {
        assert!(shows(Front::Settings, true, false));
        assert!(shows(Front::Settings, false, false));
        assert!(
            !shows(Front::Settings, false, true),
            "the window was closed"
        );
        assert!(!shows(Front::Other, true, true));
    }
}
