use std::sync::Mutex;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use tauri::{Manager, PhysicalPosition, PhysicalRect, PhysicalSize, Runtime, WebviewWindow};
use tauri_plugin_store::{Store, StoreExt};

use super::{invalidate_panel_shadow, quickbar_monitor, to_string, QUICKBAR_WINDOW_LABEL};

const STORE: &str = "quickbar.json";
const POSITION: &str = "position";
const QUICKBAR_MAX_WIDTH: f64 = 820.0;
const QUICKBAR_MAX_HEIGHT: f64 = 600.0;

static DRAG_ORIGIN: Mutex<Option<PhysicalPosition<i32>>> = Mutex::new(None);

#[derive(Serialize, Deserialize)]
struct RelativePosition {
    x: f64,
    y: f64,
}

fn window_size(area: PhysicalSize<u32>, scale: f64) -> PhysicalSize<u32> {
    let width = (f64::from(area.width) * 0.92).min(QUICKBAR_MAX_WIDTH * scale);
    let height = (f64::from(area.height) * 0.7).min(QUICKBAR_MAX_HEIGHT * scale);
    PhysicalSize::new(
        width.round().max(1.0) as u32,
        height.round().max(1.0) as u32,
    )
}

fn position_range(
    area: &PhysicalRect<i32, u32>,
    size: PhysicalSize<u32>,
) -> PhysicalRect<i32, u32> {
    PhysicalRect {
        position: area.position,
        size: PhysicalSize::new(
            area.size.width.saturating_sub(size.width),
            area.size.height.saturating_sub(size.height),
        ),
    }
}

fn relative_position(
    range: &PhysicalRect<i32, u32>,
    position: PhysicalPosition<i32>,
) -> RelativePosition {
    let offset = |value: i32, origin: i32, span: u32| {
        ((f64::from(value) - f64::from(origin)) / f64::from(span.max(1))).clamp(0.0, 1.0)
    };
    RelativePosition {
        x: offset(position.x, range.position.x, range.size.width),
        y: offset(position.y, range.position.y, range.size.height),
    }
}

fn window_position(
    range: &PhysicalRect<i32, u32>,
    saved: Option<RelativePosition>,
) -> PhysicalPosition<i32> {
    let width = range.size.width;
    let height = range.size.height;
    let (x, y) = match saved {
        Some(position) => (
            (position.x.clamp(0.0, 1.0) * f64::from(width)).round() as i32,
            (position.y.clamp(0.0, 1.0) * f64::from(height)).round() as i32,
        ),
        None => ((width / 2) as i32, (height / 3) as i32),
    };
    PhysicalPosition::new(range.position.x + x, range.position.y + y)
}

#[tauri::command]
pub fn start_quickbar_drag(window: WebviewWindow) -> Result<(), String> {
    if window.label() != QUICKBAR_WINDOW_LABEL {
        return Err("Unexpected drag source".into());
    }
    let origin = window.outer_position().map_err(to_string)?;
    window.start_dragging().map_err(to_string)?;
    DRAG_ORIGIN.lock().unwrap().get_or_insert(origin);
    Ok(())
}

pub(crate) fn remember_drag(window: &WebviewWindow) {
    let Some(origin) = DRAG_ORIGIN.lock().unwrap().take() else {
        return;
    };
    if let Err(error) = save_position(window, origin) {
        log::warn!("Failed to save QuickBar position: {error}");
    }
}

fn save_position(window: &WebviewWindow, origin: PhysicalPosition<i32>) -> anyhow::Result<()> {
    let position = window.outer_position()?;
    if position == origin || window.is_minimized()? {
        return Ok(());
    }
    let monitor = window
        .current_monitor()?
        .context("No monitor for QuickBar")?;
    let range = position_range(monitor.work_area(), window.outer_size()?);
    let store = window.store(STORE)?;
    store.set(
        POSITION,
        serde_json::to_value(relative_position(&range, position))?,
    );
    store.save()?;
    Ok(())
}

fn load_position(store: &Store<impl Runtime>) -> Option<RelativePosition> {
    let value = store.get(POSITION)?;
    serde_json::from_value(value)
        .inspect_err(|e| log::warn!("Invalid QuickBar position: {e}"))
        .ok()
}

pub(super) fn restore(window: &WebviewWindow) -> Result<bool, String> {
    let Some(monitor) = quickbar_monitor(window) else {
        log::warn!("No monitor detected for QuickBar positioning");
        return Ok(false);
    };
    let store = window.store(STORE).map_err(to_string)?;
    let area = monitor.work_area();
    let scale = monitor.scale_factor().max(0.1);
    let size = window_size(area.size, scale);
    let position = window_position(&position_range(area, size), load_position(&store));
    let scale_changed = window.scale_factor().map_err(to_string)? != scale;
    let resized = scale_changed || window.inner_size().map_err(to_string)? != size;
    if resized {
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::WidgetExt;
            let logical = size.to_logical::<i32>(scale);
            window
                .gtk_window()
                .map_err(to_string)?
                .set_size_request(logical.width, logical.height);
        }
        #[cfg(not(windows))]
        let size = size.to_logical::<f64>(scale);
        window.set_size(size).map_err(to_string)?;
    }
    let moved = scale_changed
        || (cfg!(target_os = "linux") && !window.is_visible().map_err(to_string)?)
        || window.outer_position().map_err(to_string)? != position;
    if moved {
        #[cfg(not(windows))]
        let position = position.to_logical::<f64>(scale);
        window.set_position(position).map_err(to_string)?;
    }
    Ok(resized || moved)
}

fn clear_position(store: &Store<impl Runtime>) -> Result<(), String> {
    DRAG_ORIGIN.lock().unwrap().take();
    store.delete(POSITION);
    store.save().map_err(to_string)
}

#[tauri::command]
pub fn reset_quickbar_position(window: WebviewWindow) -> Result<(), String> {
    if !matches!(
        window.label(),
        QUICKBAR_WINDOW_LABEL | super::SETTINGS_WINDOW_LABEL
    ) {
        return Err("Unexpected window".into());
    }
    let store = window.store(STORE).map_err(to_string)?;
    clear_position(&store)?;
    let bar = super::get_window(window.app_handle(), QUICKBAR_WINDOW_LABEL)?;
    if bar.is_visible().map_err(to_string)? && restore(&bar)? {
        invalidate_panel_shadow(&bar);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_survives_reloading_and_reset_discards_pending_drag() {
        use tauri::test::{mock_builder, mock_context, noop_assets};

        let app = mock_builder()
            .plugin(tauri_plugin_store::Builder::default().build())
            .build(mock_context(noop_assets()))
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STORE);
        let store = app.store(&path).unwrap();
        let area = PhysicalRect {
            position: PhysicalPosition::new(-1920, 24),
            size: PhysicalSize::new(1920, 1040),
        };
        let range = position_range(&area, window_size(area.size, 1.0));
        let dragged = PhysicalPosition::new(-1533, 283);
        store.set(
            POSITION,
            serde_json::to_value(relative_position(&range, dragged)).unwrap(),
        );
        store.save().unwrap();
        store.close_resource();
        let store = app.store(&path).unwrap();
        assert_eq!(window_position(&range, load_position(&store)), dragged);

        *DRAG_ORIGIN.lock().unwrap() = Some(dragged);
        clear_position(&store).unwrap();
        assert!(DRAG_ORIGIN.lock().unwrap().is_none());
        store.close_resource();
        let store = app.store(&path).unwrap();
        assert!(load_position(&store).is_none());
        assert_eq!(
            window_position(&range, None),
            PhysicalPosition::new(-1370, 170)
        );
    }

    #[test]
    fn moving_between_displays_preserves_relative_position_and_respects_work_area() {
        let source = PhysicalRect {
            position: PhysicalPosition::new(0, 0),
            size: PhysicalSize::new(1920, 1080),
        };
        let range = position_range(&source, window_size(source.size, 1.0));
        let saved = relative_position(&range, PhysicalPosition::new(825, 120));
        let target = PhysicalRect {
            position: PhysicalPosition::new(-2560, 24),
            size: PhysicalSize::new(2560, 1440),
        };
        let range = position_range(&target, window_size(target.size, 1.5));
        assert_eq!(
            window_position(&range, Some(saved)),
            PhysicalPosition::new(-1562, 159)
        );
        let outside = relative_position(&range, PhysicalPosition::new(-2800, 800));
        assert_eq!(
            window_position(&range, Some(outside)),
            PhysicalPosition::new(-2560, 564)
        );
    }
}
