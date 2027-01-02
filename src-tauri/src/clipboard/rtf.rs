use objc2::{rc::autoreleasepool, runtime::AnyObject, AllocAnyThread};
use objc2_app_kit::{
    NSAttributedStringAppKitDocumentFormats, NSAttributedStringDocumentFormats,
    NSCharacterEncodingDocumentAttribute, NSDocumentTypeDocumentAttribute,
    NSExcludedElementsDocumentAttribute, NSHTMLTextDocumentType, NSPasteboard, NSPasteboardTypeRTF,
};
use objc2_foundation::{
    ns_string, NSArray, NSAttributedString, NSData, NSDictionary, NSNumber, NSRange, NSString,
    NSUTF8StringEncoding,
};

pub(super) fn clipboard_html(text: &str, max_bytes: usize) -> Option<String> {
    if text.len() > max_bytes {
        return None;
    }
    autoreleasepool(|_| {
        let data = NSPasteboard::generalPasteboard().dataForType(unsafe { NSPasteboardTypeRTF })?;
        if data.is_empty() || data.len() > max_bytes {
            return None;
        }
        to_html(&data, text)
    })
}

fn to_html(data: &NSData, text: &str) -> Option<String> {
    let Some(rich) = (unsafe {
        NSAttributedString::initWithRTF_documentAttributes(NSAttributedString::alloc(), data, None)
    }) else {
        log::warn!("Clipboard: could not decode RTF");
        return None;
    };
    if rich.string().to_string() != text {
        return None;
    }

    let excluded = NSArray::from_slice(&[
        ns_string!("doctype"),
        ns_string!("html"),
        ns_string!("head"),
        ns_string!("meta"),
        ns_string!("body"),
        ns_string!("style"),
    ]);
    let encoding = NSNumber::numberWithUnsignedInteger(NSUTF8StringEncoding);
    let attributes = unsafe {
        NSDictionary::<NSString, AnyObject>::from_slices(
            &[
                NSDocumentTypeDocumentAttribute,
                NSCharacterEncodingDocumentAttribute,
                NSExcludedElementsDocumentAttribute,
            ],
            &[NSHTMLTextDocumentType, &encoding, &excluded],
        )
    };
    let range = NSRange::new(0, rich.length());
    let html = unsafe { rich.dataFromRange_documentAttributes_error(range, &attributes) }
        .inspect_err(|error| log::warn!("Clipboard: RTF export failed ({})", error.code()))
        .ok()?;
    let html = String::from_utf8(html.to_vec())
        .inspect_err(|_| log::warn!("Clipboard: invalid UTF-8 in exported HTML"))
        .ok()
        .filter(|html| !html.is_empty())?;
    if text.ends_with(['\n', '\r', '\u{2029}']) {
        return Some(html);
    }
    let last_paragraph = html
        .trim_end()
        .strip_suffix("</p>")
        .and_then(|body| body.rsplit_once("<p"));
    match last_paragraph {
        Some((before, paragraph)) if paragraph.starts_with([' ', '>']) => {
            Some(format!("{before}<span{paragraph}</span>"))
        }
        _ => Some(html),
    }
}
