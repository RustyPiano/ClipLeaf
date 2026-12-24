#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn position(area: Bounds, settings: Bounds, width: f64, height: f64) -> (f64, f64) {
    let gap = 10.0;
    let right = settings.x + settings.width;
    let left = settings.x - width;
    let max_x = area.x + (area.width - width).max(0.0);
    let max_y = area.y + (area.height - height).max(0.0);
    let y = (settings.y + (settings.height - height) / 2.0).clamp(area.y, max_y);
    if right <= max_x {
        ((right + gap).clamp(area.x, max_x), y)
    } else if left >= area.x {
        ((left - gap).clamp(area.x, max_x), y)
    } else {
        ((max_x - gap).max(area.x), (area.y + gap).min(max_y))
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn settings_window() -> Option<Bounds> {
    use core_graphics::window::{
        kCGNullWindowID, kCGWindowListOptionOnScreenOnly, CGWindowListCopyWindowInfo,
    };
    use objc2::rc::Retained;
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::{ns_string, NSArray, NSDictionary, NSNumber, NSString};

    let pid = NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!(
        "com.apple.systempreferences"
    ))
    .firstObject()?
    .processIdentifier();
    let windows = unsafe {
        let list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID);
        Retained::<NSArray<NSDictionary<NSString>>>::from_raw(list.cast_mut().cast())?
    };
    windows
        .iter()
        .filter_map(|window| {
            let number = |key: &NSString| {
                Some(
                    window
                        .objectForKey(key)?
                        .downcast_ref::<NSNumber>()?
                        .intValue(),
                )
            };
            if number(ns_string!("kCGWindowOwnerPID"))? != pid
                || number(ns_string!("kCGWindowLayer"))? != 0
            {
                return None;
            }
            let value = window.objectForKey(ns_string!("kCGWindowBounds"))?;
            let rect = value.downcast_ref::<NSDictionary>()?;
            let coordinate = |key: &NSString| {
                Some(
                    rect.objectForKey(key)?
                        .downcast_ref::<NSNumber>()?
                        .doubleValue(),
                )
            };
            let bounds = Bounds {
                x: coordinate(ns_string!("X"))?,
                y: coordinate(ns_string!("Y"))?,
                width: coordinate(ns_string!("Width"))?,
                height: coordinate(ns_string!("Height"))?,
            };
            (bounds.width >= 400.0 && bounds.height >= 300.0).then_some(bounds)
        })
        .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
}

#[cfg(target_os = "macos")]
pub(crate) fn place(panel: &objc2_app_kit::NSWindow, settings: Bounds) -> Result<(), String> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;
    use objc2_foundation::NSPoint;

    let screens = NSScreen::screens(MainThreadMarker::new().ok_or("Expected main thread")?);
    let top = screens
        .firstObject()
        .ok_or("No display for permission guide")?
        .frame()
        .max()
        .y;
    let overlap = |screen: &NSScreen| {
        let frame = screen.frame();
        let right = frame.max().x.min(settings.x + settings.width);
        let bottom = (top - frame.min().y).min(settings.y + settings.height);
        (right - frame.min().x.max(settings.x)).max(0.0)
            * (bottom - (top - frame.max().y).max(settings.y)).max(0.0)
    };
    let screen = screens
        .iter()
        .max_by(|a, b| overlap(a).total_cmp(&overlap(b)))
        .ok_or("No display for System Settings")?;
    let frame = screen.visibleFrame();
    let area = Bounds {
        x: frame.origin.x,
        y: top - frame.max().y,
        width: frame.size.width,
        height: frame.size.height,
    };
    let size = panel.frame().size;
    let (x, y) = position(area, settings, size.width, size.height);
    panel.setFrameTopLeftPoint(NSPoint::new(x, top - y));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_right_then_left_then_top_edge_away_from_add_button() {
        let screen = Bounds {
            x: -1440.0,
            y: 25.0,
            width: 1440.0,
            height: 875.0,
        };
        let settings = Bounds {
            x: -1300.0,
            y: 100.0,
            width: 800.0,
            height: 600.0,
        };
        assert_eq!(position(screen, settings, 300.0, 240.0), (-490.0, 280.0));
        let exact = Bounds {
            x: -1100.0,
            ..settings
        };
        assert_eq!(position(screen, exact, 300.0, 240.0), (-300.0, 280.0));
        let right = Bounds {
            x: -810.0,
            y: 720.0,
            ..settings
        };
        assert_eq!(position(screen, right, 300.0, 240.0), (-1120.0, 660.0));
        let wide = Bounds {
            width: 1220.0,
            ..settings
        };
        assert_eq!(position(screen, wide, 300.0, 240.0), (-310.0, 35.0));
    }
}
