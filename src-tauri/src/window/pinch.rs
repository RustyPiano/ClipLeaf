use std::cell::OnceCell;
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};
use objc2_core_foundation::{kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType,
};

thread_local! {
    static TAP: OnceCell<CFRetained<CFMachPort>> = const { OnceCell::new() };
}

fn forward(event: &CGEvent) -> Option<()> {
    let mtm = MainThreadMarker::new()?;
    let pinch = NSEvent::eventWithCGEvent(event)?;
    if pinch.r#type() != NSEventType::Magnify
        || super::frontmost_app_pid() == Some(std::process::id() as i32)
    {
        return None;
    }
    let content = pinch.window(mtm)?.contentView()?;
    content
        .hitTest(pinch.locationInWindow())?
        .magnifyWithEvent(&pinch);
    Some(())
}

unsafe extern "C-unwind" fn received(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _info: *mut c_void,
) -> *mut CGEvent {
    if kind.0 as usize == NSEventType::Gesture.0 {
        forward(unsafe { event.as_ref() });
    }
    event.as_ptr()
}

pub(super) fn listen() {
    if !crate::accessibility::is_trusted() {
        return;
    }
    TAP.with(|tap| {
        if let Some(port) = tap.get() {
            return CGEvent::tap_enable(port, true);
        }
        let created = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::AnnotatedSessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                NSEventMask::Gesture.0,
                Some(received),
                null_mut(),
            )
        };
        let source = created.and_then(|port| {
            let source = CFMachPort::new_run_loop_source(None, Some(&port), 0)?;
            let _ = tap.set(port);
            Some(source)
        });
        match (source, CFRunLoop::main()) {
            (Some(source), Some(main)) => {
                main.add_source(Some(&source), unsafe { kCFRunLoopCommonModes })
            }
            _ => log::error!("Could not listen for pinches over QuickBar"),
        }
    });
}
