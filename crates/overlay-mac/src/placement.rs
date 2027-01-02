//! Where the bar goes. Units are points and `y` grows upwards, as AppKit counts them.

use loosetype_contracts::{BarPlacement, BarSpot};

/// Distance from the left and right of the visible area.
const SIDE: f64 = 24.0;
/// Distance from the Dock below and the menu bar above. The page adds about a point.
const GAP: f64 = 8.0;
/// Distance from the screen's own bottom when no Dock is there.
const EDGE: f64 = 12.0;

const SPOTS: [BarSpot; 8] = [
    BarSpot::TopLeft,
    BarSpot::TopCenter,
    BarSpot::TopRight,
    BarSpot::MiddleLeft,
    BarSpot::MiddleRight,
    BarSpot::BottomLeft,
    BarSpot::BottomCenter,
    BarSpot::BottomRight,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    pub frame: Rect,
    /// Without the Dock and the menu bar.
    pub visible: Rect,
    /// The height of the camera notch, 0 without one.
    pub notch: f64,
    /// A window covers the screen, so the Dock and the menu bar are out of sight.
    pub full_screen: bool,
}

/// A window as the system lists it: `y` grows downwards from the top of the first screen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Window {
    /// 0 for the windows of programs; the Dock and the menu bar lie above.
    pub layer: i64,
    pub alpha: f64,
    pub bounds: Rect,
}

/// Whether a program's window covers the screen at `frame`, with or without the strip beside the
/// notch. `first_height` is the height of the first screen.
pub(crate) fn is_full_screen(
    frame: Rect,
    notch: f64,
    first_height: f64,
    windows: &[Window],
) -> bool {
    windows.iter().any(|window| {
        let bounds = from_top_left(window.bounds, first_height);
        window.layer == 0
            && window.alpha > 0.0
            && bounds.x <= frame.x + 1.0
            && bounds.x + bounds.width >= frame.x + frame.width - 1.0
            && bounds.y <= frame.y + 1.0
            && bounds.y + bounds.height >= frame.y + frame.height - notch - 1.0
    })
}

/// Where the pointer took hold: from the middle of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grip {
    x: f64,
    y: f64,
}

impl Rect {
    fn middle(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn holds(self, (x, y): (f64, f64)) -> bool {
        (self.x..=self.x + self.width).contains(&x) && (self.y..=self.y + self.height).contains(&y)
    }

    pub fn grip(self, pointer: (f64, f64)) -> Grip {
        let (x, y) = self.middle();
        Grip {
            x: pointer.0 - x,
            y: pointer.1 - y,
        }
    }

    /// The frame `part` of the way to `end`, from 0 to 1. The size is already that of `end`.
    pub fn towards(self, end: Rect, part: f64) -> Rect {
        Rect {
            x: self.x + (end.x - self.x) * part,
            y: self.y + (end.y - self.y) * part,
            ..end
        }
    }
}

/// How close to an edge counts as pushing against it, which brings a hidden Dock out.
const PUSH: f64 = 4.0;

/// Whether the pointer is at the bottom, left or right edge of the screen at `frame`, where a
/// Dock can be.
pub(crate) fn at_an_edge(frame: Rect, pointer: (f64, f64)) -> bool {
    frame.holds(pointer)
        && (pointer.1 <= frame.y + PUSH
            || pointer.0 <= frame.x + PUSH
            || pointer.0 >= frame.x + frame.width - PUSH)
}

/// A frame counted from the top left of the first screen, as Accessibility and the window list
/// count, in the coordinates of this module.
pub(crate) fn from_top_left(frame: Rect, first_height: f64) -> Rect {
    Rect {
        y: first_height - frame.y - frame.height,
        ..frame
    }
}

/// The part of a hidden Dock that has come out on this screen. It stays out only while the
/// pointer is on it or pushes against the edge, whatever frame the Dock reports.
pub(crate) fn dock_out(dock: Rect, screen: Rect, pointer: (f64, f64)) -> Option<Rect> {
    let left = dock.x.max(screen.x);
    let bottom = dock.y.max(screen.y);
    let out = Rect {
        x: left,
        y: bottom,
        width: (dock.x + dock.width).min(screen.x + screen.width) - left,
        height: (dock.y + dock.height).min(screen.y + screen.height) - bottom,
    };
    let near = Rect {
        x: out.x - GAP,
        y: out.y - GAP,
        width: out.width + 2.0 * GAP,
        height: out.height + 2.0 * GAP,
    };
    (out.width >= 1.0 && out.height >= 1.0 && (at_an_edge(screen, pointer) || near.holds(pointer)))
        .then_some(out)
}

/// `bar`, moved away from the edge the Dock came out of as far as the two would overlap.
pub(crate) fn clear_of(bar: Rect, dock: Rect, screen: Rect) -> Rect {
    let overlaps = bar.x < dock.x + dock.width
        && dock.x < bar.x + bar.width
        && bar.y < dock.y + dock.height
        && dock.y < bar.y + bar.height;
    if !overlaps {
        return bar;
    }
    if dock.width >= dock.height {
        Rect {
            y: (dock.y + dock.height + GAP).round(),
            ..bar
        }
    } else if dock.middle().0 < screen.middle().0 {
        Rect {
            x: (dock.x + dock.width + GAP).round(),
            ..bar
        }
    } else {
        Rect {
            x: (dock.x - GAP - bar.width).round(),
            ..bar
        }
    }
}

/// The bar's frame while it hangs on the pointer.
pub(crate) fn held(bar: BarPlacement, grip: Grip, pointer: (f64, f64)) -> Rect {
    let (width, height) = (f64::from(bar.width), f64::from(bar.height));
    Rect {
        x: (pointer.0 - grip.x - width / 2.0).round(),
        y: (pointer.1 - grip.y - height / 2.0).round(),
        width,
        height,
    }
}

impl Screen {
    /// No room is kept for a Dock: it hides itself, or a window covers the screen.
    pub fn dock_hidden(self) -> bool {
        self.full_screen
            || (self.visible.x <= self.frame.x
                && self.visible.x + self.visible.width >= self.frame.x + self.frame.width
                && self.visible.y - self.frame.y < EDGE)
    }

    /// The bar's frame in its place. A bar that does not fit starts at the bottom left corner on
    /// that axis.
    pub fn place(self, bar: BarPlacement) -> Rect {
        let (width, height) = (f64::from(bar.width), f64::from(bar.height));
        // The system may still leave room for the Dock and the menu bar of another space.
        let area = if self.full_screen {
            self.frame
        } else {
            self.visible
        };
        // A menu bar that hides itself still leaves the notch.
        let top = (area.y + area.height).min(self.frame.y + self.frame.height - self.notch);
        let x = match bar.spot {
            BarSpot::TopLeft | BarSpot::MiddleLeft | BarSpot::BottomLeft => area.x + SIDE,
            BarSpot::TopCenter | BarSpot::BottomCenter => area.x + (area.width - width) / 2.0,
            BarSpot::TopRight | BarSpot::MiddleRight | BarSpot::BottomRight => {
                area.x + area.width - width - SIDE
            }
        };
        let y = match bar.spot {
            BarSpot::TopLeft | BarSpot::TopCenter | BarSpot::TopRight => top - height - GAP,
            BarSpot::MiddleLeft | BarSpot::MiddleRight => area.y + (top - area.y - height) / 2.0,
            BarSpot::BottomLeft | BarSpot::BottomCenter | BarSpot::BottomRight => {
                (area.y + GAP).max(self.frame.y + EDGE)
            }
        };
        Rect {
            // Half points blur text on a screen that is not Retina.
            x: x.round().min(area.x + area.width - width).max(area.x),
            y: y.round().min(top - height).max(area.y),
            width,
            height,
        }
    }

    /// The place whose bar would lie closest to `frame`.
    pub fn nearest(self, bar: BarPlacement, frame: Rect) -> BarSpot {
        let (x, y) = frame.middle();
        let away = |spot: BarSpot| {
            let (to_x, to_y) = self.place(BarPlacement { spot, ..bar }).middle();
            (to_x - x).powi(2) + (to_y - y).powi(2)
        };
        SPOTS
            .into_iter()
            .min_by(|a, b| away(*a).total_cmp(&away(*b)))
            .unwrap_or(bar.spot)
    }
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

    /// 1440 by 900 with a 25 point menu bar, and what else is taken away from it.
    fn screen(left: f64, bottom: f64) -> Screen {
        Screen {
            frame: rect(0.0, 0.0, 1440.0, 900.0),
            visible: rect(left, bottom, 1440.0 - left, 875.0 - bottom),
            notch: 0.0,
            full_screen: false,
        }
    }

    fn bar(spot: BarSpot) -> BarPlacement {
        BarPlacement {
            spot,
            width: 240,
            height: 44,
        }
    }

    fn at(screen: Screen, spot: BarSpot) -> (f64, f64) {
        let frame = screen.place(bar(spot));
        assert_eq!((frame.width, frame.height), (240.0, 44.0));
        (frame.x, frame.y)
    }

    #[test]
    fn sits_close_above_the_dock() {
        let screen = screen(0.0, 70.0);
        assert_eq!(at(screen, BarSpot::BottomLeft), (24.0, 78.0));
        assert_eq!(at(screen, BarSpot::BottomCenter), (600.0, 78.0));
        assert_eq!(at(screen, BarSpot::BottomRight), (1176.0, 78.0));
    }

    #[test]
    fn keeps_off_the_edge_without_a_dock_below() {
        // Hidden, hidden with the strip that brings it back, and at the side.
        for (screen, x) in [
            (screen(0.0, 0.0), 600.0),
            (screen(0.0, 4.0), 600.0),
            (screen(80.0, 0.0), 640.0),
        ] {
            assert_eq!(at(screen, BarSpot::BottomCenter), (x, 12.0));
        }
        assert_eq!(at(screen(80.0, 0.0), BarSpot::BottomLeft), (104.0, 12.0));
    }

    #[test]
    fn stays_below_the_menu_bar_and_the_notch() {
        let screen = screen(0.0, 70.0);
        assert_eq!(at(screen, BarSpot::TopLeft), (24.0, 823.0));
        assert_eq!(at(screen, BarSpot::TopCenter), (600.0, 823.0));
        assert_eq!(at(screen, BarSpot::TopRight), (1176.0, 823.0));
        // The menu bar hides itself.
        let notched = Screen {
            frame: rect(0.0, 0.0, 1440.0, 900.0),
            visible: rect(0.0, 0.0, 1440.0, 900.0),
            notch: 32.0,
            full_screen: false,
        };
        assert_eq!(at(notched, BarSpot::TopCenter), (600.0, 816.0));
    }

    #[test]
    fn the_middles_are_half_way_up() {
        let screen = screen(0.0, 70.0);
        assert_eq!(at(screen, BarSpot::MiddleLeft), (24.0, 451.0));
        assert_eq!(at(screen, BarSpot::MiddleRight), (1176.0, 451.0));
    }

    #[test]
    fn stays_on_a_screen_left_of_and_below_the_main_one() {
        let screen = Screen {
            frame: rect(-1920.0, -1080.0, 1920.0, 1080.0),
            visible: rect(-1920.0, -1080.0, 1920.0, 1055.0),
            notch: 0.0,
            full_screen: false,
        };
        assert_eq!(at(screen, BarSpot::BottomCenter), (-1080.0, -1068.0));
        assert_eq!(at(screen, BarSpot::TopRight), (-264.0, -77.0));
    }

    #[test]
    fn a_bar_larger_than_the_screen_keeps_its_start_visible() {
        let screen = Screen {
            frame: rect(100.0, 50.0, 200.0, 30.0),
            visible: rect(100.0, 50.0, 200.0, 30.0),
            notch: 0.0,
            full_screen: false,
        };
        for spot in SPOTS {
            assert_eq!(at(screen, spot), (100.0, 50.0), "{spot:?}");
        }
    }

    #[test]
    fn a_bar_let_go_goes_to_the_place_nearest_to_it() {
        let screen = screen(0.0, 70.0);
        for spot in SPOTS {
            let frame = screen.place(bar(spot));
            assert_eq!(screen.nearest(bar(BarSpot::BottomCenter), frame), spot);
        }
        let near = |x, y| screen.nearest(bar(BarSpot::BottomCenter), rect(x, y, 240.0, 44.0));
        // `y` grows upwards.
        assert_eq!(near(600.0, 700.0), BarSpot::TopCenter);
        assert_eq!(near(50.0, 400.0), BarSpot::MiddleLeft);
        assert_eq!(near(-300.0, -200.0), BarSpot::BottomLeft);
    }

    #[test]
    fn a_held_bar_keeps_its_grip_on_the_pointer() {
        let start = screen(0.0, 70.0).place(bar(BarSpot::BottomCenter));
        let pointer = (start.x + 150.0, start.y + 12.0);
        let grip = start.grip(pointer);
        assert_eq!(held(bar(BarSpot::BottomCenter), grip, pointer), start);
        let moved = held(bar(BarSpot::BottomCenter), grip, (-500.0, 1000.0));
        assert_eq!((moved.x, moved.y), (-650.0, 988.0));
    }

    #[test]
    fn a_movement_ends_in_the_place() {
        let end = rect(100.0, 60.0, 240.0, 44.0);
        let from = rect(0.0, 0.0, 48.0, 32.0);
        assert_eq!(from.towards(end, 1.0), end);
        assert_eq!(from.towards(end, 0.5), rect(50.0, 30.0, 240.0, 44.0));
    }

    #[test]
    fn full_screen_drops_to_the_edge_whatever_room_is_still_kept() {
        for (left, bottom) in [(0.0, 70.0), (80.0, 0.0)] {
            let screen = Screen {
                full_screen: true,
                ..screen(left, bottom)
            };
            assert_eq!(at(screen, BarSpot::BottomCenter), (600.0, 12.0));
            assert_eq!(at(screen, BarSpot::BottomLeft), (24.0, 12.0));
            assert_eq!(at(screen, BarSpot::MiddleLeft), (24.0, 428.0));
            assert_eq!(at(screen, BarSpot::TopRight), (1176.0, 848.0));
        }
    }

    #[test]
    fn a_dock_at_the_side_moves_that_edge_only_while_it_shows() {
        let screen = screen(80.0, 0.0);
        assert_eq!(at(screen, BarSpot::MiddleLeft), (104.0, 416.0));
        assert_eq!(at(screen, BarSpot::TopLeft), (104.0, 823.0));
        assert_eq!(at(screen, BarSpot::BottomLeft), (104.0, 12.0));
    }

    fn window(layer: i64, x: f64, y: f64, width: f64, height: f64) -> Window {
        Window {
            layer,
            alpha: 1.0,
            bounds: rect(x, y, width, height),
        }
    }

    #[test]
    fn a_window_over_the_whole_screen_is_full_screen() {
        let screen = rect(0.0, 0.0, 1512.0, 982.0);
        let full = |notch, windows: &[Window]| is_full_screen(screen, notch, 982.0, windows);
        assert!(full(0.0, &[window(0, 0.0, 0.0, 1512.0, 982.0)]));
        // Below the notch only.
        assert!(full(32.0, &[window(0, 0.0, 32.0, 1512.0, 950.0)]));
        // Zoomed under the menu bar, with the Dock hidden.
        assert!(!full(32.0, &[window(0, 0.0, 37.0, 1512.0, 945.0)]));
        assert!(!full(0.0, &[window(0, 0.0, 25.0, 1512.0, 957.0)]));
        // The Dock's own window and an invisible one.
        assert!(!full(0.0, &[window(20, 0.0, 0.0, 1512.0, 982.0)]));
        let unseen = Window {
            alpha: 0.0,
            ..window(0, 0.0, 0.0, 1512.0, 982.0)
        };
        assert!(!full(0.0, &[unseen]));
        assert!(!full(0.0, &[]));
    }

    #[test]
    fn full_screen_is_told_apart_for_each_screen() {
        // Right of the first screen, and reaching higher.
        let second = rect(1512.0, 0.0, 1920.0, 1080.0);
        let on_second = [window(0, 1512.0, -98.0, 1920.0, 1080.0)];
        assert!(is_full_screen(second, 0.0, 982.0, &on_second));
        let first = rect(0.0, 0.0, 1512.0, 982.0);
        assert!(!is_full_screen(first, 0.0, 982.0, &on_second));
    }

    #[test]
    fn a_screen_holds_the_points_on_it() {
        let screen = rect(-1920.0, 0.0, 1920.0, 1080.0);
        assert!(screen.holds((-1.0, 500.0)));
        assert!(!screen.holds((1.0, 500.0)));
    }

    #[test]
    fn a_dock_is_hidden_when_no_room_is_kept_for_it() {
        assert!(screen(0.0, 0.0).dock_hidden());
        assert!(screen(0.0, 4.0).dock_hidden());
        assert!(!screen(0.0, 70.0).dock_hidden());
        assert!(!screen(80.0, 0.0).dock_hidden());
        let full = Screen {
            full_screen: true,
            ..screen(0.0, 70.0)
        };
        assert!(full.dock_hidden());
    }

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    };

    #[test]
    fn a_dock_counts_only_while_it_is_out_and_the_pointer_brought_it() {
        // Sliding in from below, 20 points so far.
        let sliding = rect(400.0, -50.0, 640.0, 70.0);
        let out = rect(400.0, 0.0, 640.0, 20.0);
        assert_eq!(dock_out(sliding, SCREEN, (700.0, 0.0)), Some(out));
        assert_eq!(dock_out(sliding, SCREEN, (700.0, 15.0)), Some(out));
        assert_eq!(dock_out(sliding, SCREEN, (700.0, 400.0)), None);
        // Hidden below the screen.
        let hidden = rect(400.0, -75.0, 640.0, 70.0);
        assert_eq!(dock_out(hidden, SCREEN, (700.0, 0.0)), None);
        // On another screen.
        let other = rect(1900.0, 0.0, 640.0, 70.0);
        assert_eq!(dock_out(other, SCREEN, (700.0, 0.0)), None);
    }

    #[test]
    fn the_bar_rises_only_as_far_as_the_dock_would_cover_it() {
        let dock = rect(400.0, 0.0, 640.0, 70.0);
        let middle = rect(600.0, 12.0, 240.0, 44.0);
        assert_eq!(
            clear_of(middle, dock, SCREEN),
            rect(600.0, 78.0, 240.0, 44.0)
        );
        let corner = rect(24.0, 12.0, 240.0, 44.0);
        assert_eq!(clear_of(corner, dock, SCREEN), corner);
    }

    #[test]
    fn a_dock_at_a_side_pushes_the_bar_inwards() {
        let left = rect(0.0, 200.0, 70.0, 500.0);
        let bar = rect(24.0, 420.0, 240.0, 44.0);
        assert_eq!(clear_of(bar, left, SCREEN), rect(78.0, 420.0, 240.0, 44.0));
        let right = rect(1370.0, 200.0, 70.0, 500.0);
        let bar = rect(1176.0, 420.0, 240.0, 44.0);
        assert_eq!(
            clear_of(bar, right, SCREEN),
            rect(1122.0, 420.0, 240.0, 44.0)
        );
    }

    #[test]
    fn the_pointer_pushes_against_the_three_edges_a_dock_can_be_on() {
        assert!(at_an_edge(SCREEN, (700.0, 0.0)));
        assert!(at_an_edge(SCREEN, (0.0, 500.0)));
        assert!(at_an_edge(SCREEN, (1439.0, 500.0)));
        assert!(!at_an_edge(SCREEN, (700.0, 899.0)));
        assert!(!at_an_edge(SCREEN, (700.0, -10.0)));
    }

    #[test]
    fn a_frame_from_the_top_left_is_turned_over() {
        let frame = from_top_left(rect(10.0, 830.0, 640.0, 70.0), 900.0);
        assert_eq!(frame, rect(10.0, 0.0, 640.0, 70.0));
    }
}
