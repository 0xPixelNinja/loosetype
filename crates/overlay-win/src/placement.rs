//! Where the bar goes, in physical pixels.

use loosetype_contracts::{BarPlacement, BarSpot};

/// Distance from the edges of the work area, in logical pixels.
const MARGIN: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Screen {
    /// The screen without the taskbar.
    pub work: Rect,
    /// The display scaling of this screen, 1.0 at 96 DPI.
    pub scale: f64,
    /// The text size setting. It zooms the page, so the bar's size grows with it.
    pub text_scale: f64,
}

impl Screen {
    pub fn frame(self, bar: BarPlacement) -> Rect {
        let work = self.work;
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
        let (free_x, free_y) = (work.width - width, work.height - height);
        let x = match bar.spot {
            BarSpot::TopLeft | BarSpot::BottomLeft => margin.min(free_x),
            BarSpot::BottomCenter => free_x / 2,
            BarSpot::TopRight | BarSpot::BottomRight => (free_x - margin).max(0),
        };
        let y = match bar.spot {
            BarSpot::TopLeft | BarSpot::TopRight => margin.min(free_y),
            _ => (free_y - margin).max(0),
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

    const SPOTS: [BarSpot; 5] = [
        BarSpot::TopLeft,
        BarSpot::TopRight,
        BarSpot::BottomLeft,
        BarSpot::BottomCenter,
        BarSpot::BottomRight,
    ];

    fn screen(x: i32, y: i32, width: i32, height: i32, scale: f64) -> Screen {
        Screen {
            work: Rect {
                x,
                y,
                width,
                height,
            },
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

    fn corners(screen: Screen) -> [(i32, i32); 5] {
        SPOTS.map(|spot| {
            let frame = screen.frame(bar(spot));
            (frame.x, frame.y)
        })
    }

    #[test]
    fn five_spots_at_normal_scaling() {
        assert_eq!(
            corners(screen(0, 0, 1920, 1040, 1.0)),
            [(24, 24), (1656, 24), (24, 972), (840, 972), (1656, 972)]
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
                (-396, -364),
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
}
