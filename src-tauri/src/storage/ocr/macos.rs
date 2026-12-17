use objc2::rc::{autoreleasepool, Allocated, Retained};
use objc2::runtime::NSObject;
use objc2::{class, msg_send};
use objc2_app_kit::NSBitmapImageRep;
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSError, NSQualityOfService, NSRange, NSRect, NSString,
};

use super::layout::{line, Rect};
use super::{Failure, ImageTextLine};

#[link(name = "Vision", kind = "framework")]
extern "C" {}

extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
}

pub(super) fn background() -> Result<(), &'static str> {
    if unsafe { pthread_set_qos_class_self_np(NSQualityOfService::Utility.0 as u32, 0) } != 0 {
        return Err("Cannot set background QoS");
    }
    Ok(())
}

pub(super) fn recognize(bytes: &[u8]) -> Result<Vec<ImageTextLine>, Failure> {
    autoreleasepool(|_| unsafe {
        let image = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(bytes))
            .and_then(|bitmap| bitmap.CGImage())
            .ok_or(Failure::Decode)?;
        let request: Retained<NSObject> = msg_send![class!(VNRecognizeTextRequest), new];
        let _: () = msg_send![&request, setRecognitionLevel: 0isize];
        let error = std::ptr::null_mut::<*mut NSError>();
        let supported: Option<Retained<NSArray<NSString>>> =
            msg_send![&request, supportedRecognitionLanguagesAndReturnError: error];
        let supported = supported.ok_or("Vision language query failed")?;
        let languages: Vec<_> = ["zh-Hans", "zh-Hant", "en-US", "ja-JP", "ko-KR"]
            .into_iter()
            .map(NSString::from_str)
            .filter(|tag| supported.containsObject(tag))
            .collect();
        if languages.is_empty() {
            return Err(Failure::Service(
                "Vision has no supported recognition language",
            ));
        }
        let languages = NSArray::from_retained_slice(&languages);
        let _: () = msg_send![&request, setRecognitionLanguages: &*languages];
        let options = NSDictionary::<NSString, NSObject>::new();
        let handler: Allocated<NSObject> = msg_send![class!(VNImageRequestHandler), alloc];
        let handler: Retained<NSObject> =
            msg_send![handler, initWithCGImage: &*image, options: &*options];
        let requests = NSArray::from_slice(&[&*request]);
        let success: bool = msg_send![&handler, performRequests: &*requests, error: error];
        if !success {
            return Err(Failure::Image("Vision recognition failed"));
        }
        let observations: Option<Retained<NSArray<NSObject>>> = msg_send![&request, results];
        let observations = observations.ok_or("Missing Vision results")?;
        let mut lines = Vec::with_capacity(observations.count());
        for observation in observations.iter() {
            let candidates: Retained<NSArray<NSObject>> =
                msg_send![&observation, topCandidates: 1usize];
            let candidate = candidates.firstObject().ok_or("Missing Vision candidate")?;
            let text: Retained<NSString> = msg_send![&candidate, string];
            let whole: NSRect = msg_send![&observation, boundingBox];
            lines.push(line(&text.to_string(), |range| {
                let range = NSRange::new(range.start, range.len());
                let location: Option<Retained<NSObject>> =
                    msg_send![&candidate, boundingBoxForRange: range, error: error];
                let rect: NSRect = match location {
                    Some(location) => msg_send![&location, boundingBox],
                    None => whole,
                };
                Ok(Rect {
                    x: rect.origin.x,
                    y: 1. - rect.origin.y - rect.size.height,
                    width: rect.size.width,
                    height: rect.size.height,
                })
            })?);
        }
        Ok(lines)
    })
}
