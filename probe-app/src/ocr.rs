use std::time::Instant;

use anyhow::{ensure, Result};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

pub fn recognize(rgba: &[u8], width: u32, height: u32) -> Result<String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let result = read_bitmap(rgba, width, height);
    unsafe { RoUninitialize() };
    result
}

fn read_bitmap(rgba: &[u8], width: u32, height: u32) -> Result<String> {
    let limit = OcrEngine::MaxImageDimension()?;
    ensure!(
        width.max(height) <= limit,
        "图片 {width}×{height} 超过最长边限制 {limit}"
    );
    let buffer = CryptographicBuffer::CreateFromByteArray(rgba)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Rgba8,
        width as i32,
        height as i32,
    )?;
    let bitmap = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8)?;
    let languages = OcrEngine::AvailableRecognizerLanguages()?;
    let count = languages.Size()?;
    ensure!(count > 0, "未安装识别语言");
    let mut report = format!("图片 {width}×{height}");
    let mut found = false;
    for index in 0..count {
        let language = languages.GetAt(index)?;
        let tag = language.LanguageTag()?;
        let engine = OcrEngine::TryCreateFromLanguage(&language)?;
        let started = Instant::now();
        let result = engine.RecognizeAsync(&bitmap)?.get()?;
        let elapsed = started.elapsed().as_millis();
        let text = result.Text()?.to_string_lossy();
        found |= !text.trim().is_empty();
        report.push_str(&format!(
            "\n[{tag}] {elapsed} ms，{} 行",
            result.Lines()?.Size()?
        ));
        for line in text.lines().take(12) {
            report.push_str(&format!("\n  {line}"));
        }
    }
    ensure!(found, "{report}\n未识别出文字");
    Ok(report)
}
