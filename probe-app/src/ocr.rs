use std::time::Instant;

use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;

pub fn recognize(rgba: &[u8], width: u32, height: u32) -> anyhow::Result<String> {
    let limit = OcrEngine::MaxImageDimension()?;
    let mut report = format!("图片 {width}×{height}，系统允许的最长边 {limit}");
    let buffer = CryptographicBuffer::CreateFromByteArray(rgba)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Rgba8,
        width as i32,
        height as i32,
    )?;
    let bitmap = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8)?;
    let languages = OcrEngine::AvailableRecognizerLanguages()?;
    if languages.Size()? == 0 {
        report.push_str("\n没有安装任何识别语言");
    }
    for language in languages {
        let tag = language.LanguageTag()?;
        let engine =
            OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(&tag))?)?;
        let started = Instant::now();
        let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
        report.push_str(&format!(
            "\n[{tag}] {} ms，{} 行",
            started.elapsed().as_millis(),
            lines.Size()?
        ));
        for line in lines.into_iter().take(12) {
            report.push_str(&format!("\n  {}", line.Text()?));
        }
    }
    Ok(report)
}
