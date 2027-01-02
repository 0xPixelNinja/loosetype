//! The screens on fake data.

use std::sync::Arc;

use loosetype_contracts::{AppService, BarPlacement, BarSpot};
use loosetype_testkit::{FakeApp, Scene};
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewWindowBuilder,
};

use crate::{Service, forward_events};

const MARGIN: f64 = 24.0;

/// Linux has no real parts. Elsewhere `LOOSETYPE_SCENE` asks for the fake, in development builds
/// only, so that an installed app can never be one.
pub fn scene() -> Option<Scene> {
    let asked = std::env::var("LOOSETYPE_SCENE").ok();
    let scene = asked.map(|name| Scene::parse(&name).unwrap_or_default());
    if cfg!(target_os = "linux") {
        Some(scene.unwrap_or_default())
    } else {
        scene.filter(|_| cfg!(debug_assertions))
    }
}

pub fn start(handle: &AppHandle, scene: Scene) -> tauri::Result<()> {
    let service: Arc<dyn AppService> = Arc::new(FakeApp::new(scene));
    handle.manage(Service {
        app: Arc::clone(&service),
        is_fake: true,
    });
    forward_events(handle, service.as_ref());
    for config in &handle.config().app.windows {
        if !config.create {
            WebviewWindowBuilder::from_config(handle, config)?.build()?;
        }
    }
    Ok(())
}

/// Plain placement with no native fixes.
pub fn place(app: &AppHandle, bar: BarPlacement) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("bar") else {
        return Ok(());
    };
    let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) else {
        return Ok(());
    };
    let area = monitor.work_area();
    let size: PhysicalSize<i32> = LogicalSize::new(f64::from(bar.width), f64::from(bar.height))
        .to_physical(monitor.scale_factor());
    let margin = (MARGIN * monitor.scale_factor()).round() as i32;
    window.set_size(size)?;
    window.set_position(position(
        bar.spot,
        area.position,
        area.size.cast(),
        size,
        margin,
    ))?;
    window.show()
}

fn position(
    spot: BarSpot,
    origin: PhysicalPosition<i32>,
    area: PhysicalSize<i32>,
    bar: PhysicalSize<i32>,
    margin: i32,
) -> PhysicalPosition<i32> {
    let x = match spot {
        BarSpot::TopLeft | BarSpot::MiddleLeft | BarSpot::BottomLeft => margin,
        BarSpot::TopCenter | BarSpot::BottomCenter => (area.width - bar.width) / 2,
        BarSpot::TopRight | BarSpot::MiddleRight | BarSpot::BottomRight => {
            area.width - bar.width - margin
        }
    };
    let y = match spot {
        BarSpot::TopLeft | BarSpot::TopCenter | BarSpot::TopRight => margin,
        BarSpot::MiddleLeft | BarSpot::MiddleRight => (area.height - bar.height) / 2,
        _ => area.height - bar.height - margin,
    };
    PhysicalPosition::new(origin.x + x, origin.y + y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inside_the_work_area() {
        let origin = PhysicalPosition::new(-1920, 40);
        let area = PhysicalSize::new(1920, 1000);
        let bar = PhysicalSize::new(240, 44);
        let place = |spot| position(spot, origin, area, bar, 24);
        assert_eq!(
            place(BarSpot::BottomCenter),
            PhysicalPosition::new(-1080, 972)
        );
        assert_eq!(place(BarSpot::TopLeft), PhysicalPosition::new(-1896, 64));
        assert_eq!(place(BarSpot::TopRight), PhysicalPosition::new(-264, 64));
        assert_eq!(place(BarSpot::TopCenter), PhysicalPosition::new(-1080, 64));
        assert_eq!(
            place(BarSpot::MiddleLeft),
            PhysicalPosition::new(-1896, 518)
        );
        assert_eq!(
            place(BarSpot::MiddleRight),
            PhysicalPosition::new(-264, 518)
        );
        assert_eq!(
            place(BarSpot::BottomRight),
            PhysicalPosition::new(-264, 972)
        );
    }
}
