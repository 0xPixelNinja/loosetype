//! Reads the place from the window and puts the window there.

use std::sync::PoisonError;

#[cfg(target_os = "macos")]
use tauri::LogicalPosition;
#[cfg(windows)]
use tauri::PhysicalPosition;
use tauri::{LogicalSize, Monitor, WebviewWindow};

use super::{Area, LastPlace, Place};
use crate::frame::is_maximized;

impl Area {
    fn of(monitor: &Monitor) -> Self {
        let area = monitor.work_area();
        let pixels = pixels_per_unit(monitor.scale_factor());
        Self {
            x: f64::from(area.position.x) / pixels,
            y: f64::from(area.position.y) / pixels,
            width: f64::from(area.size.width) / pixels,
            height: f64::from(area.size.height) / pixels,
            scale: monitor.scale_factor() / pixels,
        }
    }
}

fn pixels_per_unit(scale: f64) -> f64 {
    if cfg!(target_os = "macos") {
        scale
    } else {
        1.0
    }
}

impl Place {
    fn of(window: &WebviewWindow) -> tauri::Result<Self> {
        let scale = window.scale_factor()?;
        let pixels = pixels_per_unit(scale);
        let position = window.inner_position()?;
        let size = window.inner_size()?.to_logical(scale);
        Ok(Self {
            x: f64::from(position.x) / pixels,
            y: f64::from(position.y) / pixels,
            width: size.width,
            height: size.height,
            is_maximized: false,
        })
    }

    fn apply(&self, window: &WebviewWindow) -> tauri::Result<()> {
        move_to(window, self.x, self.y)?;
        window.set_size(LogicalSize::new(self.width, self.height))?;
        // Around what is seen, Windows has an invisible edge that belongs to the window.
        let (inner, outer) = (window.inner_position()?, window.outer_position()?);
        let pixels = pixels_per_unit(window.scale_factor()?);
        move_to(
            window,
            self.x - f64::from(inner.x - outer.x) / pixels,
            self.y - f64::from(inner.y - outer.y) / pixels,
        )
    }
}

#[cfg(target_os = "macos")]
fn move_to(window: &WebviewWindow, x: f64, y: f64) -> tauri::Result<()> {
    window.set_position(LogicalPosition::new(x, y))
}

#[cfg(windows)]
fn move_to(window: &WebviewWindow, x: f64, y: f64) -> tauri::Result<()> {
    window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))
}

impl LastPlace {
    /// Shows a new window where the last one was.
    pub fn restore(&self, window: &WebviewWindow) -> tauri::Result<()> {
        let last = self.get();
        let screens = window.available_monitors()?;
        let areas: Vec<_> = screens.iter().map(Area::of).collect();
        if let Some(place) = last.and_then(|place| place.fit(&areas)) {
            place.apply(window)?;
        }
        window.show()?;
        // Maximised while hidden, it would forget its other size.
        if last.is_some_and(|place| place.is_maximized) {
            window.maximize()?;
        }
        Ok(())
    }

    /// When it was moved or its size changed. While it fills the screen, the size before counts.
    pub fn note(&self, window: &WebviewWindow) -> tauri::Result<()> {
        if window.is_minimized()? || window.is_fullscreen()? || !window.is_visible()? {
            return Ok(());
        }
        // On a Mac a zoomed window is one of another size.
        let is_maximized = cfg!(not(target_os = "macos")) && is_maximized(window)?;
        let now = Place::of(window)?;
        let mut place = self.place.lock().unwrap_or_else(PoisonError::into_inner);
        *place = Some(match *place {
            Some(before) if is_maximized => Place {
                is_maximized,
                ..before
            },
            _ => Place {
                is_maximized,
                ..now
            },
        });
        Ok(())
    }
}
