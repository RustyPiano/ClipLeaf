use std::time::Instant;

use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::{FileAccessMode, StorageFile};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;

pub fn run(image: &str) -> anyhow::Result<()> {
    let mut length = 0;
    let identity = unsafe { GetCurrentPackageFullName(&mut length, windows::core::PWSTR::null()) };
    println!(
        "package identity lookup returned {} (15700 means no identity)",
        identity.0
    );
    println!("longest side accepted: {}", OcrEngine::MaxImageDimension()?);

    let path = std::path::absolute(image)?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
    let stream = file.OpenAsync(FileAccessMode::Read)?.get()?;
    let bitmap = BitmapDecoder::CreateAsync(&stream)?
        .get()?
        .GetSoftwareBitmapAsync()?
        .get()?;

    let languages = OcrEngine::AvailableRecognizerLanguages()?;
    println!("installed OCR languages: {}", languages.Size()?);
    for language in languages {
        let tag = language.LanguageTag()?;
        println!("== {tag}");
        let engine = OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&tag)?)?;
        for round in 1..=2 {
            let started = Instant::now();
            let result = engine.RecognizeAsync(&bitmap)?.get()?;
            println!(
                "round {round}: {} ms, {} lines",
                started.elapsed().as_millis(),
                result.Lines()?.Size()?
            );
            if round == 2 {
                for line in result.Lines()? {
                    println!("  {}", line.Text()?);
                }
            }
        }
    }
    Ok(())
}
