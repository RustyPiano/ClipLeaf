use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use objc2_app_kit::{NSWindow, NSWindowStyleMask};

extern "C-unwind" fn is_nonactivating(_: &AnyObject, _: Sel) -> Bool {
    Bool::YES
}

extern "C-unwind" fn set_style_mask(window: &AnyObject, _: Sel, mask: NSWindowStyleMask) {
    unsafe {
        let _: () = msg_send![super(window, class!(TaoWindow)), setStyleMask: mask];
        let _: () = msg_send![window, _setPreventsActivation: true];
    }
}

pub(super) fn install(window: &NSWindow) -> Result<(), String> {
    let original: &AnyClass = unsafe { msg_send![window, class] };
    if Some(original) != AnyClass::get(c"TaoWindow") {
        return Err(format!("Unexpected QuickBar window class: {original}"));
    }
    for selector in [sel!(_isNonactivatingPanel), sel!(_setPreventsActivation:)] {
        if original.instance_method(selector).is_none() {
            return Err(format!("NSWindow does not support {selector}"));
        }
    }
    let mut builder = ClassBuilder::new(c"ClipLeafQuickBarPanel", original)
        .ok_or("QuickBar panel class already exists")?;
    unsafe {
        builder.add_method(
            sel!(_isNonactivatingPanel),
            is_nonactivating as extern "C-unwind" fn(_, _) -> _,
        );
        builder.add_method(
            sel!(setStyleMask:),
            set_style_mask as extern "C-unwind" fn(_, _, _),
        );
        let object: &AnyObject = window.as_ref();
        objc2::ffi::object_setClass(std::ptr::from_ref(object).cast_mut(), builder.register());
        let _: () = msg_send![window, _setPreventsActivation: true];
    }
    Ok(())
}
