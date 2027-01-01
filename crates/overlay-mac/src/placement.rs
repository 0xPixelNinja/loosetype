//! Where the bar goes. Units are points and `y` grows upwards, as AppKit counts them.

const MARGIN: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Column {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Row {
    Top,
    Bottom,
}

/// The bar's frame inside `area`, the part of a screen without the Dock and the menu bar. A bar
/// that does not fit starts at the area's bottom left corner on that axis.
pub(crate) fn place(area: Rect, width: f64, height: f64, column: Column, row: Row) -> Rect {
    let x = match column {
        Column::Left => area.x + MARGIN,
        Column::Center => area.x + (area.width - width) / 2.0,
        Column::Right => area.x + area.width - width - MARGIN,
    };
    let y = match row {
        Row::Top => area.y + area.height - height - MARGIN,
        Row::Bottom => area.y + MARGIN,
    };
    Rect {
        // Half points blur text on a screen that is not Retina.
        x: x.round().min(area.x + area.width - width).max(area.x),
        y: y.round().min(area.y + area.height - height).max(area.y),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn corner(area: Rect, column: Column, row: Row) -> (f64, f64) {
        let bar = place(area, 240.0, 44.0, column, row);
        assert_eq!((bar.width, bar.height), (240.0, 44.0));
        (bar.x, bar.y)
    }

    #[test]
    fn clears_the_dock_below_and_the_menu_bar_above() {
        // A 1440 by 900 screen with a 70 point Dock and a 25 point menu bar.
        let screen = area(0.0, 70.0, 1440.0, 805.0);
        assert_eq!(corner(screen, Column::Center, Row::Bottom), (600.0, 94.0));
        assert_eq!(corner(screen, Column::Left, Row::Top), (24.0, 807.0));
        assert_eq!(corner(screen, Column::Right, Row::Top), (1176.0, 807.0));
        assert_eq!(corner(screen, Column::Left, Row::Bottom), (24.0, 94.0));
        assert_eq!(corner(screen, Column::Right, Row::Bottom), (1176.0, 94.0));
    }

    #[test]
    fn clears_a_dock_at_the_side() {
        let screen = area(80.0, 0.0, 1360.0, 875.0);
        assert_eq!(corner(screen, Column::Left, Row::Bottom), (104.0, 24.0));
        assert_eq!(corner(screen, Column::Center, Row::Bottom), (640.0, 24.0));
    }

    #[test]
    fn stays_on_a_screen_left_of_and_below_the_main_one() {
        let screen = area(-1920.0, -1080.0, 1920.0, 1055.0);
        assert_eq!(
            corner(screen, Column::Center, Row::Bottom),
            (-1080.0, -1056.0)
        );
        assert_eq!(corner(screen, Column::Right, Row::Top), (-264.0, -93.0));
    }

    #[test]
    fn starts_on_a_whole_point() {
        let screen = area(0.0, 0.0, 1441.0, 875.0);
        assert_eq!(corner(screen, Column::Center, Row::Bottom), (601.0, 24.0));
    }

    #[test]
    fn a_bar_that_barely_fits_gives_up_the_margin_first() {
        let screen = area(0.0, 0.0, 250.0, 50.0);
        assert_eq!(corner(screen, Column::Left, Row::Bottom), (10.0, 6.0));
        assert_eq!(corner(screen, Column::Right, Row::Top), (0.0, 0.0));
    }

    #[test]
    fn a_bar_larger_than_the_screen_keeps_its_start_visible() {
        let screen = area(100.0, 50.0, 200.0, 30.0);
        for column in [Column::Left, Column::Center, Column::Right] {
            for row in [Row::Top, Row::Bottom] {
                assert_eq!(corner(screen, column, row), (100.0, 50.0));
            }
        }
    }
}
