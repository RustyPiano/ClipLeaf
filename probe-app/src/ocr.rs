use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{anyhow, ensure, Context, Result};
use clipboard_win::{formats::CF_HDROP, raw::format_name_big, EnumFormats};
use windows::core::HSTRING;
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap,
};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::{FileAccessMode, StorageFile};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

fn with_winrt(work: impl FnOnce() -> Result<String>) -> Result<String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let result = work();
    unsafe { RoUninitialize() };
    result
}

pub fn recognize_clipboard() -> Result<String> {
    let mut clipboard = arboard::Clipboard::new()?;
    let data = clipboard.get();
    let formats = EnumFormats::new().collect::<Vec<_>>();
    let result = if formats.contains(&CF_HDROP) {
        data.file_list()
            .context("无法读取复制的文件列表")
            .and_then(|paths| with_winrt(|| recognize_file(&paths)))
    } else {
        data.image()
            .context("无法读取剪贴板图片")
            .and_then(|image| recognize(&image.bytes, image.width as u32, image.height as u32))
    };
    result.with_context(|| {
        if formats.is_empty() {
            return "剪贴板为空或无法枚举格式".to_owned();
        }
        let names = formats
            .into_iter()
            .map(|format| format_name_big(format).unwrap_or_else(|| "未命名格式".to_owned()))
            .collect::<Vec<_>>();
        format!("剪贴板格式：{}", names.join("、"))
    })
}

fn recognize_file(paths: &[PathBuf]) -> Result<String> {
    let decoders = BitmapDecoder::GetDecoderInformationEnumerator()?;
    let mut extensions = Vec::new();
    for index in 0..decoders.Size()? {
        let formats = decoders.GetAt(index)?.FileExtensions()?;
        for i in 0..formats.Size()? {
            extensions.push(
                formats
                    .GetAt(i)?
                    .to_string_lossy()
                    .trim_start_matches('.')
                    .to_ascii_lowercase(),
            );
        }
    }
    let path = paths
        .iter()
        .find(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    extensions
                        .iter()
                        .any(|known| ext.eq_ignore_ascii_case(known))
                        && !path.is_dir()
                })
        })
        .context("复制的文件中没有系统支持的图片")?;
    let decoder =
        open_image(path).map_err(|error| anyhow!("无法打开图片文件（{}）", error.code()))?;
    let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    check_size(width, height)?;
    let bitmap = decoder
        .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?
        .get()?;
    recognize_bitmap(&bitmap, width, height)
}

fn open_image(path: &Path) -> windows::core::Result<BitmapDecoder> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.get()?;
    let stream = file.OpenAsync(FileAccessMode::Read)?.get()?;
    BitmapDecoder::CreateAsync(&stream)?.get()
}

fn check_size(width: u32, height: u32) -> Result<()> {
    let limit = OcrEngine::MaxImageDimension()?;
    ensure!(
        width.max(height) <= limit,
        "图片 {width}×{height} 超过最长边限制 {limit}"
    );
    Ok(())
}

pub fn recognize(rgba: &[u8], width: u32, height: u32) -> Result<String> {
    with_winrt(|| {
        check_size(width, height)?;
        let buffer = CryptographicBuffer::CreateFromByteArray(rgba)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Rgba8,
            width as i32,
            height as i32,
        )?;
        let bitmap = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8)?;
        recognize_bitmap(&bitmap, width, height)
    })
}

fn recognize_bitmap(bitmap: &SoftwareBitmap, width: u32, height: u32) -> Result<String> {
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
        let result = engine.RecognizeAsync(bitmap)?.get()?;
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
