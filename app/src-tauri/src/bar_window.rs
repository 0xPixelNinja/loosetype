use loosetype_contracts::{BarPlacement, BarSpot};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize};

const MARGIN: f64 = 24.0;

/// Plain placement with no native fixes, until the overlay crates are joined.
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
    ))
}

fn position(
    spot: BarSpot,
    origin: PhysicalPosition<i32>,
    area: PhysicalSize<i32>,
    bar: PhysicalSize<i32>,
    margin: i32,
) -> PhysicalPosition<i32> {
    let x = match spot {
        BarSpot::TopLeft | BarSpot::BottomLeft => margin,
        BarSpot::BottomCenter => (area.width - bar.width) / 2,
        BarSpot::TopRight | BarSpot::BottomRight => area.width - bar.width - margin,
    };
    let y = match spot {
        BarSpot::TopLeft | BarSpot::TopRight => margin,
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
        assert_eq!(
            place(BarSpot::BottomRight),
            PhysicalPosition::new(-264, 972)
        );
    }
}
