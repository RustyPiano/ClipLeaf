use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{class, define_class, msg_send, sel, ClassType, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSPanel, NSResponder, NSWindow, NSWindowStyleMask};

define_class!(
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ClipLeafQuickBarPanel"]
    struct QuickBarPanel;

    impl QuickBarPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            unsafe { msg_send![super(self, class!(TaoWindow)), canBecomeKeyWindow] }
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            unsafe { msg_send![super(self, class!(TaoWindow)), canBecomeMainWindow] }
        }

        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            unsafe { msg_send![super(self, class!(TaoWindow)), sendEvent: event] }
        }

        #[unsafe(method(setStyleMask:))]
        fn set_style_mask(&self, mask: NSWindowStyleMask) {
            let mask = panel_style(mask);
            unsafe {
                let _: () = msg_send![super(self, class!(TaoWindow)), setStyleMask: mask];
                let _: () = msg_send![self, _setPreventsActivation: true];
            }
        }
    }
);

fn panel_style(mask: NSWindowStyleMask) -> NSWindowStyleMask {
    mask | NSWindowStyleMask::NonactivatingPanel
}

fn layout_fits(original: usize, panel: usize, state_offset: isize) -> bool {
    panel <= original && state_offset >= 0 && panel <= state_offset as usize
}

pub(super) fn install(window: &NSWindow) -> Result<(), String> {
    let object: &AnyObject = window.as_ref();
    let original: &AnyClass = unsafe { msg_send![window, class] };
    let panel = QuickBarPanel::class();
    if Some(original) != AnyClass::get(c"TaoWindow")
        || original.superclass() != Some(NSWindow::class())
    {
        return Err(format!("Unexpected QuickBar window class: {original}"));
    }
    let state = original
        .instance_variable(c"ivars")
        .ok_or("Missing TaoWindow state")?;
    if !layout_fits(
        original.instance_size(),
        panel.instance_size(),
        state.offset(),
    ) {
        return Err("NSPanel layout conflicts with TaoWindow state".into());
    }
    panel
        .verify_sel::<(Bool,), ()>(sel!(_setPreventsActivation:))
        .map_err(|error| format!("NSPanel does not support _setPreventsActivation: {error}"))?;
    unsafe {
        objc2::ffi::object_setClass(std::ptr::from_ref(object).cast_mut(), panel);
    }
    window.setStyleMask(panel_style(window.styleMask()));
    if !window
        .styleMask()
        .contains(NSWindowStyleMask::NonactivatingPanel)
    {
        return Err("Could not set QuickBar nonactivating panel style".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_must_fit_before_tao_state_even_with_allocation_padding() {
        assert!(layout_fits(536, 528, 528));
        assert!(!layout_fits(536, 536, 528));
        assert!(!layout_fits(536, 544, 544));
        assert!(!layout_fits(536, 528, -1));
    }

    #[test]
    fn replacing_the_style_preserves_tao_flags_and_prevents_activation() {
        let inactive = NSWindowStyleMask::NonactivatingPanel;
        assert_eq!(panel_style(NSWindowStyleMask::Borderless), inactive);
        let flags = NSWindowStyleMask::Titled | NSWindowStyleMask::Resizable;
        assert_eq!(panel_style(flags), flags | inactive);
        assert_eq!(panel_style(flags | inactive), flags | inactive);
    }
}
