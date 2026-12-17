use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

use super::layout::{line, Rect};
use super::{Failure, ImageTextLine};

impl From<windows::core::Error> for Failure {
    fn from(_: windows::core::Error) -> Self {
        Self::Image("Windows.Media.Ocr recognition failed")
    }
}

pub(super) fn background() -> Result<(), &'static str> {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) }
        .map_err(|_| "Cannot set background thread priority")
}

fn engine() -> windows::core::Result<Option<OcrEngine>> {
    let languages = OcrEngine::AvailableRecognizerLanguages()?;
    let count = languages.Size()?;
    if count == 0 {
        return Ok(None);
    }
    let mut selected = languages.GetAt(0)?;
    for index in 0..count {
        let language = languages.GetAt(index)?;
        if language.LanguageTag()?.to_string_lossy().starts_with("zh-") {
            selected = language;
            break;
        }
    }
    OcrEngine::TryCreateFromLanguage(&selected).map(Some)
}

pub(super) fn recognize(bytes: &[u8]) -> Result<Vec<ImageTextLine>, Failure> {
    let image = image::load_from_memory(bytes).map_err(|_| Failure::Decode)?;
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
        .map_err(|_| Failure::Service("Windows Runtime unavailable"))?;
    let result = recognize_image(image);
    unsafe { RoUninitialize() };
    result
}

fn recognize_image(image: image::DynamicImage) -> Result<Vec<ImageTextLine>, Failure> {
    let engine = engine()
        .map_err(|_| Failure::Service("Windows.Media.Ocr unavailable"))?
        .ok_or(Failure::Service(
            "No Windows OCR recognition language is installed",
        ))?;
    let limit = OcrEngine::MaxImageDimension()?;
    let mut pixels = if image.width().max(image.height()) > limit {
        image.thumbnail(limit, limit)
    } else {
        image
    }
    .into_rgba8();
    let (width, height) = pixels.dimensions();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let buffer = CryptographicBuffer::CreateFromByteArray(pixels.as_raw())?;
    drop(pixels);
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )?;
    drop(buffer);
    let result = engine.RecognizeAsync(&bitmap)?.get()?;
    let angle = match result.TextAngle() {
        Ok(angle) => angle.Value()?.to_radians(),
        Err(error) if error.code().is_ok() => 0.,
        Err(error) => return Err(error.into()),
    };
    let native = result.Lines()?;
    let mut lines = Vec::new();
    for i in 0..native.Size()? {
        let row = native.GetAt(i)?;
        let text = row.Text()?.to_string_lossy();
        let words = row.Words()?;
        let mut boxes = Vec::new();
        let mut rest = text.as_str();
        let mut offset = 0;
        for j in 0..words.Size()? {
            let word = words.GetAt(j)?;
            let value = word.Text()?.to_string_lossy();
            let at = rest
                .find(&value)
                .ok_or("Inconsistent Windows OCR word range")?;
            offset += rest[..at].encode_utf16().count();
            let end = offset + value.encode_utf16().count();
            let bounds = word.BoundingRect()?;
            boxes.push((
                offset..end,
                Rect {
                    x: bounds.X.into(),
                    y: bounds.Y.into(),
                    width: bounds.Width.into(),
                    height: bounds.Height.into(),
                },
            ));
            rest = &rest[at + value.len()..];
            offset = end;
        }
        let mut index = 0;
        let recognized = line(&text, |range| {
            while index < boxes.len() && boxes[index].0.end <= range.start {
                index += 1;
            }
            let mut overlap = boxes[index..]
                .iter()
                .take_while(|(span, _)| span.start < range.end);
            let mut rect = overlap.next().ok_or("Missing Windows OCR word bounds")?.1;
            for (_, other) in overlap {
                let right = (rect.x + rect.width).max(other.x + other.width);
                let bottom = (rect.y + rect.height).max(other.y + other.height);
                rect.x = rect.x.min(other.x);
                rect.y = rect.y.min(other.y);
                rect.width = right - rect.x;
                rect.height = bottom - rect.y;
            }
            Ok(normalize(rect, width.into(), height.into(), angle))
        })?;
        lines.push(recognized);
    }
    Ok(lines)
}

fn normalize(rect: Rect, width: f64, height: f64, angle: f64) -> Rect {
    let (sin, cos) = angle.sin_cos();
    let dx = rect.x + (rect.width - width) / 2.;
    let dy = rect.y + (rect.height - height) / 2.;
    let w = rect.width * cos.abs() + rect.height * sin.abs();
    let h = rect.height * cos.abs() + rect.width * sin.abs();
    Rect {
        x: (dx * cos - dy * sin + (width - w) / 2.) / width,
        y: (dx * sin + dy * cos + (height - h) / 2.) / height,
        width: w / width,
        height: h / height,
    }
}
