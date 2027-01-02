//! Where the bar goes, in physical pixels.

use loosetype_contracts::{BarPlacement, BarSpot};

/// Distance from the edges of the work area, in logical pixels.
const MARGIN: f64 = 24.0;
/// Distance from the screen's own bottom when no taskbar is there.
const EDGE: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Screen {
    /// The whole screen.
    pub monitor: Rect,
    /// The screen without the taskbar. A taskbar that hides itself takes nothing away.
    pub work: Rect,
    /// A window covers the screen, and the taskbar with it.
    pub full_screen: bool,
    /// The display scaling of this screen, 1.0 at 96 DPI.
    pub scale: f64,
    /// The text size setting. It zooms the page, so the bar's size grows with it.
    pub text_scale: f64,
}

pub(crate) const SPOTS: [BarSpot; 8] = [
    BarSpot::TopLeft,
    BarSpot::TopCenter,
    BarSpot::TopRight,
    BarSpot::MiddleLeft,
    BarSpot::MiddleRight,
    BarSpot::BottomLeft,
    BarSpot::BottomCenter,
    BarSpot::BottomRight,
];

/// Where the pointer took hold: from the middle of the bar, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grip {
    x: f64,
    y: f64,
}

impl Rect {
    pub fn covers(self, other: Rect) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.width >= other.x + other.width
            && self.y + self.height >= other.y + other.height
    }

    /// Twice the middle, so that it stays a whole number.
    fn middle(self) -> (i32, i32) {
        (2 * self.x + self.width, 2 * self.y + self.height)
    }

    /// The frame `part` of the way to `end`, from 0 to 1. The size is already that of `end`.
    pub fn towards(self, end: Rect, part: f64) -> Rect {
        let between = |a: i32, b: i32| a + (f64::from(b - a) * part).round() as i32;
        Rect {
            x: between(self.x, end.x),
            y: between(self.y, end.y),
            ..end
        }
    }
}

impl Screen {
    pub fn grip(self, frame: Rect, pointer: (i32, i32)) -> Grip {
        let (x, y) = frame.middle();
        Grip {
            x: (f64::from(pointer.0) - f64::from(x) / 2.0) / self.scale,
            y: (f64::from(pointer.1) - f64::from(y) / 2.0) / self.scale,
        }
    }

    /// The bar's frame while it hangs on the pointer. `self` is the screen under the pointer.
    pub fn held(self, bar: BarPlacement, grip: Grip, pointer: (i32, i32)) -> Rect {
        let sized = self.frame(bar);
        let from = |at: i32, grip: f64, size: i32| {
            (f64::from(at) - grip * self.scale - f64::from(size) / 2.0).round() as i32
        };
        Rect {
            x: from(pointer.0, grip.x, sized.width),
            y: from(pointer.1, grip.y, sized.height),
            ..sized
        }
    }

    /// The place whose bar would lie closest to `frame`.
    pub fn nearest(self, bar: BarPlacement, frame: Rect) -> BarSpot {
        let (x, y) = frame.middle();
        let away = |spot: &BarSpot| {
            let (to_x, to_y) = self.frame(BarPlacement { spot: *spot, ..bar }).middle();
            i64::from(to_x - x).pow(2) + i64::from(to_y - y).pow(2)
        };
        SPOTS.into_iter().min_by_key(away).unwrap_or(bar.spot)
    }

    pub fn frame(self, bar: BarPlacement) -> Rect {
        let work = if self.full_screen {
            self.monitor
        } else {
            self.work
        };
        let pixels = |logical: f64| (logical * self.scale).round() as i32;
        // Rounded up, so a fraction of a pixel never cuts the page off. The small step back
        // keeps a whole number from growing through floating point error.
        let size = |logical: u32, most: i32| {
            let exact = f64::from(logical) * self.text_scale * self.scale;
            ((exact - 1e-6).ceil() as i32).min(most).max(1)
        };
        let width = size(bar.width, work.width);
        let height = size(bar.height, work.height);
        let margin = pixels(MARGIN);
        let bare = work.y + work.height == self.monitor.y + self.monitor.height;
        let below = if bare { pixels(EDGE) } else { margin };
        let (free_x, free_y) = (work.width - width, work.height - height);
        let x = match bar.spot {
            BarSpot::TopLeft | BarSpot::MiddleLeft | BarSpot::BottomLeft => margin.min(free_x),
            BarSpot::TopCenter | BarSpot::BottomCenter => free_x / 2,
            BarSpot::TopRight | BarSpot::MiddleRight | BarSpot::BottomRight => {
                (free_x - margin).max(0)
            }
        };
        let y = match bar.spot {
            BarSpot::TopLeft | BarSpot::TopCenter | BarSpot::TopRight => margin.min(free_y),
            BarSpot::MiddleLeft | BarSpot::MiddleRight => free_y / 2,
            BarSpot::BottomLeft | BarSpot::BottomCenter | BarSpot::BottomRight => {
                (free_y - below).max(0)
            }
        };
        Rect {
            x: work.x + x,
            y: work.y + y,
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: i32, y: i32, width: i32, height: i32, scale: f64) -> Screen {
        let work = Rect {
            x,
            y,
            width,
            height,
        };
        Screen {
            // A taskbar below.
            monitor: Rect {
                height: height + 48,
                ..work
            },
            work,
            full_screen: false,
            scale,
            text_scale: 1.0,
        }
    }

    fn bar(spot: BarSpot) -> BarPlacement {
        BarPlacement {
            spot,
            width: 240,
            height: 44,
        }
    }

    fn corners(screen: Screen) -> [(i32, i32); 8] {
        SPOTS.map(|spot| {
            let frame = screen.frame(bar(spot));
            (frame.x, frame.y)
        })
    }

    #[test]
    fn eight_spots_at_normal_scaling() {
        assert_eq!(
            corners(screen(0, 0, 1920, 1040, 1.0)),
            [
                (24, 24),
                (840, 24),
                (1656, 24),
                (24, 498),
                (1656, 498),
                (24, 972),
                (840, 972),
                (1656, 972)
            ]
        );
    }

    #[test]
    fn taskbar_on_each_side() {
        let left = screen(60, 0, 1860, 1080, 1.0).frame(bar(BarSpot::BottomLeft));
        assert_eq!((left.x, left.y), (84, 1012));
        let right = screen(0, 0, 1860, 1080, 1.0).frame(bar(BarSpot::BottomRight));
        assert_eq!((right.x, right.y), (1596, 1012));
        let top = screen(0, 40, 1920, 1040, 1.0).frame(bar(BarSpot::TopLeft));
        assert_eq!((top.x, top.y), (24, 64));
        let bottom = screen(0, 0, 1920, 1040, 1.0).frame(bar(BarSpot::BottomCenter));
        assert_eq!((bottom.x, bottom.y), (840, 972));
    }

    #[test]
    fn a_second_screen_left_of_and_above_the_first() {
        assert_eq!(
            corners(screen(-2560, -400, 2560, 1380, 1.5)),
            [
                (-2524, -364),
                (-1460, -364),
                (-396, -364),
                (-2524, 257),
                (-396, 257),
                (-2524, 878),
                (-1460, 878),
                (-396, 878)
            ]
        );
    }

    #[test]
    fn size_and_margin_follow_the_scaling_of_the_screen() {
        for (scale, width, height, margin) in [
            (1.0, 240, 44, 24),
            (1.25, 300, 55, 30),
            (1.5, 360, 66, 36),
            (2.0, 480, 88, 48),
        ] {
            let frame = screen(1920, 0, 3840, 2100, scale).frame(bar(BarSpot::TopLeft));
            let expected = Rect {
                x: 1920 + margin,
                y: margin,
                width,
                height,
            };
            assert_eq!(frame, expected, "at {scale}");
        }
    }

    #[test]
    fn the_window_is_never_smaller_than_the_page() {
        let screen = Screen {
            text_scale: 1.1,
            ..screen(0, 0, 1920, 1040, 1.25)
        };
        let frame = screen.frame(BarPlacement {
            spot: BarSpot::TopLeft,
            width: 101,
            height: 32,
        });
        // 138.875 and 44 pixels.
        assert_eq!((frame.width, frame.height), (139, 44));
    }

    #[test]
    fn larger_text_grows_the_bar_but_not_the_margin() {
        let large = Screen {
            text_scale: 1.5,
            ..screen(0, 0, 1920, 1040, 1.0)
        };
        let frame = large.frame(bar(BarSpot::BottomRight));
        assert_eq!((frame.width, frame.height), (360, 66));
        assert_eq!((frame.x, frame.y), (1536, 950));
    }

    #[test]
    fn a_bar_larger_than_the_screen_stays_inside_it() {
        let small = screen(100, 50, 200, 30, 1.0);
        for spot in SPOTS {
            assert_eq!(small.frame(bar(spot)), small.work, "{spot:?}");
        }
    }

    #[test]
    fn each_place_is_the_nearest_to_itself() {
        for screen in [
            screen(0, 0, 1920, 1040, 1.0),
            screen(-2560, -400, 2560, 1380, 1.5),
        ] {
            for spot in SPOTS {
                let frame = screen.frame(bar(spot));
                assert_eq!(screen.nearest(bar(BarSpot::BottomCenter), frame), spot);
            }
        }
    }

    #[test]
    fn a_bar_let_go_goes_to_the_place_nearest_to_it() {
        let screen = screen(0, 0, 1920, 1040, 1.0);
        let at = |x, y| {
            let frame = Rect {
                x,
                y,
                width: 240,
                height: 44,
            };
            screen.nearest(bar(BarSpot::BottomCenter), frame)
        };
        assert_eq!(at(300, 100), BarSpot::TopLeft);
        assert_eq!(at(600, 100), BarSpot::TopCenter);
        assert_eq!(at(100, 300), BarSpot::MiddleLeft);
        assert_eq!(at(1500, 600), BarSpot::MiddleRight);
        assert_eq!(at(900, 700), BarSpot::BottomCenter);
        assert_eq!(at(-500, 2000), BarSpot::BottomLeft);
    }

    #[test]
    fn a_held_bar_keeps_its_grip_on_the_pointer_across_scalings() {
        let first = screen(0, 0, 1920, 1040, 1.0);
        let second = screen(1920, 0, 2560, 1380, 1.5);
        let start = first.frame(bar(BarSpot::TopLeft));
        // 30 right of the middle and 10 below it.
        let grip = first.grip(start, (174, 56));
        assert_eq!(first.held(bar(BarSpot::TopLeft), grip, (174, 56)), start);
        let moved = second.held(bar(BarSpot::TopLeft), grip, (3000, 500));
        assert_eq!(
            moved,
            Rect {
                x: 2775,
                y: 452,
                width: 360,
                height: 66
            }
        );
    }

    #[test]
    fn a_movement_ends_in_the_place_and_at_its_size() {
        let from = screen(0, 0, 1920, 1040, 1.0).frame(bar(BarSpot::TopLeft));
        let end = screen(0, 0, 1920, 1040, 1.5).frame(bar(BarSpot::BottomRight));
        assert_eq!(from.towards(end, 1.0), end);
        let half = from.towards(end, 0.5);
        assert_eq!((half.width, half.height), (end.width, end.height));
        assert_eq!(half.x, i32::midpoint(from.x, end.x));
    }

    /// 1920 by 1080, with a work area of this height.
    fn work_of(height: i32) -> Screen {
        Screen {
            monitor: Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            ..screen(0, 0, 1920, height, 1.0)
        }
    }

    #[test]
    fn without_a_taskbar_below_it_sits_close_to_the_edge() {
        // A taskbar that hides itself, or one at the top or a side.
        let hidden = work_of(1080);
        assert_eq!(hidden.frame(bar(BarSpot::BottomCenter)).y, 1080 - 44 - 12);
        assert_eq!(hidden.frame(bar(BarSpot::BottomLeft)).x, 24);
        assert_eq!(hidden.frame(bar(BarSpot::TopLeft)).y, 24);
    }

    #[test]
    fn full_screen_drops_to_the_edge_of_the_monitor() {
        let full = Screen {
            full_screen: true,
            ..work_of(1032)
        };
        assert_eq!(full.frame(bar(BarSpot::BottomCenter)).y, 1080 - 44 - 12);
        assert_eq!(full.frame(bar(BarSpot::MiddleRight)).y, (1080 - 44) / 2);
        assert_eq!(work_of(1032).frame(bar(BarSpot::BottomCenter)).y, 964);
    }

    #[test]
    fn only_a_window_over_the_whole_monitor_covers_it() {
        let monitor = work_of(1032).monitor;
        assert!(monitor.covers(monitor));
        // A maximized window reaches past the sides and stops at the taskbar.
        let maximized = Rect {
            x: -8,
            y: -8,
            width: 1936,
            height: 1048,
        };
        assert!(!maximized.covers(monitor));
    }
}
