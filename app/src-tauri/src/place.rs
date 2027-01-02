//! Where the main window was, for the next time it opens.

#[cfg(any(windows, target_os = "macos"))]
mod window;

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

/// The position is in the units of the whole desktop: pixels on Windows, points on a Mac. The size
/// is in points, so that it stays right when the scaling changes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    is_maximized: bool,
}

/// A screen without its taskbar or menu bar, in the units of the desktop.
#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// Units for one point.
    scale: f64,
}

impl Area {
    fn shared_with(&self, place: &Place) -> f64 {
        let shared = |start: f64, length: f64, from: f64, points: f64| {
            (start + length).min(from + points * self.scale) - start.max(from)
        };
        let wide = shared(self.x, self.width, place.x, place.width);
        let high = shared(self.y, self.height, place.y, place.height);
        wide.max(0.0) * high.max(0.0)
    }
}

impl Place {
    /// Wholly on the screen that shows most of it. `None` when no screen shows any.
    fn fit(self, areas: &[Area]) -> Option<Self> {
        let area = areas
            .iter()
            .filter(|area| area.shared_with(&self) > 0.0)
            .max_by(|a, b| a.shared_with(&self).total_cmp(&b.shared_with(&self)))?;
        let width = self.width.min(area.width / area.scale);
        let height = self.height.min(area.height / area.scale);
        let inside = |at: f64, start: f64, room: f64| at.min(start + room).max(start);
        Some(Self {
            x: inside(self.x, area.x, area.width - width * area.scale),
            y: inside(self.y, area.y, area.height - height * area.scale),
            width,
            height,
            ..self
        })
    }
}

pub struct LastPlace {
    file: PathBuf,
    place: Mutex<Option<Place>>,
}

impl LastPlace {
    /// A file that is missing or broken is the same as a first start.
    pub fn read(file: PathBuf) -> Self {
        let place = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            file,
            place: Mutex::new(place),
        }
    }

    pub fn write(&self) {
        let Some(place) = self.get() else { return };
        let written = serde_json::to_vec(&place)
            .map_err(std::io::Error::other)
            .and_then(|bytes| fs::write(&self.file, bytes));
        if let Err(error) = written {
            tracing::warn!(kind = %error.kind(), "the place of the window was not saved");
        }
    }

    fn get(&self) -> Option<Place> {
        *self.place.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: Area = Area {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1040.0,
        scale: 1.0,
    };
    /// To the left of the first, at 150 percent.
    const SECOND: Area = Area {
        x: -2880.0,
        y: 0.0,
        width: 2880.0,
        height: 1700.0,
        scale: 1.5,
    };

    fn place(x: f64, y: f64, width: f64, height: f64) -> Place {
        Place {
            x,
            y,
            width,
            height,
            is_maximized: false,
        }
    }

    #[test]
    fn stays_where_it_was() {
        let before = place(300.0, 120.0, 1200.0, 800.0);
        assert_eq!(before.fit(&[FIRST, SECOND]), Some(before));
        let other = place(-2000.0, 100.0, 1200.0, 800.0);
        assert_eq!(other.fit(&[FIRST, SECOND]), Some(other));
    }

    #[test]
    fn a_screen_that_is_gone_is_not_used() {
        let before = place(-2000.0, 100.0, 1200.0, 800.0);
        assert_eq!(before.fit(&[FIRST]), None);
    }

    #[test]
    fn comes_back_onto_the_screen_that_shows_most_of_it() {
        let over = place(-300.0, 600.0, 1200.0, 800.0);
        assert_eq!(
            over.fit(&[FIRST, SECOND]),
            Some(place(0.0, 240.0, 1200.0, 800.0))
        );
    }

    #[test]
    fn is_no_larger_than_the_screen() {
        let small = Area {
            width: 1366.0,
            height: 708.0,
            scale: 1.25,
            ..FIRST
        };
        let fitted = place(100.0, 50.0, 1200.0, 800.0).fit(&[small]);
        assert_eq!(fitted, Some(place(0.0, 0.0, 1092.8, 566.4)));
    }

    #[test]
    fn a_broken_file_is_a_first_start() {
        let dir = tempfile::tempdir().expect("a folder");
        let file = dir.path().join("window.json");
        assert_eq!(LastPlace::read(file.clone()).get(), None);
        fs::write(&file, "{").expect("written");
        assert_eq!(LastPlace::read(file.clone()).get(), None);

        let kept = place(1.0, 2.0, 900.0, 600.0);
        let last = LastPlace {
            file: file.clone(),
            place: Mutex::new(Some(kept)),
        };
        last.write();
        assert_eq!(LastPlace::read(file).get(), Some(kept));
    }
}
