use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use image::metadata::Orientation;
use img_parts::jpeg::{markers, Jpeg};
use img_parts::png::Png;
use img_parts::webp::{WebP, CHUNK_XMP};
use img_parts::{Bytes, ImageEXIF};

const COPY_DIR: &str = "without-location";
const KEEP_COPIES_FOR: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Jpeg,
    Png,
    WebP,
    #[cfg(target_os = "macos")]
    Heif,
}

fn format_of(path: &str) -> Option<Format> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "jpg" | "jpeg" => Some(Format::Jpeg),
        "png" => Some(Format::Png),
        "webp" => Some(Format::WebP),
        #[cfg(target_os = "macos")]
        "heic" | "heif" => Some(Format::Heif),
        _ => None,
    }
}

pub fn is_photo(path: &str) -> bool {
    format_of(path).is_some()
}

pub(crate) const OUTPUT_ERROR: &str = "Failed to remove photo location";

#[derive(Clone)]
pub(crate) struct FileOutput {
    cache: PathBuf,
    pub(crate) without_location: HashSet<String>,
}

impl FileOutput {
    pub(crate) fn new(cache: PathBuf) -> Self {
        Self {
            cache,
            without_location: HashSet::new(),
        }
    }

    pub(crate) fn paths(&self, id: &str, paths: Vec<String>) -> Result<Vec<String>, String> {
        if self.without_location.contains(id) {
            copies_without_location(&paths, &self.cache).map_err(|_| OUTPUT_ERROR.to_owned())
        } else {
            Ok(paths)
        }
    }
}

pub(crate) fn notify_output_error(app: &tauri::AppHandle) {
    use tauri::Manager;
    let chinese = app.state::<crate::AppState>().settings.get().locale == "zh-CN";
    crate::notify_issue(
        app,
        "ClipLeaf",
        if chinese {
            "无法去掉位置信息。请检查原照片是否可读取。"
        } else {
            "Could not remove location data. Check that the original photos are readable."
        },
    );
}

#[tauri::command]
pub fn set_without_location(
    state: tauri::State<'_, crate::AppState>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    let mut output = state.file_output.lock().unwrap();
    let ids = &mut Arc::make_mut(&mut output).without_location;
    if enabled {
        ids.insert(id);
    } else {
        ids.remove(&id);
    }
    Ok(())
}

fn copies_without_location(paths: &[String], cache_dir: &Path) -> Result<Vec<String>, String> {
    if paths.is_empty() {
        return Err("This clip contains no photos".into());
    }
    let photos = paths
        .iter()
        .map(|path| {
            format_of(path)
                .map(|format| (Path::new(path), format))
                .ok_or_else(|| "Unsupported photo format".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let root = cache_dir.join(COPY_DIR);
    remove_expired_copies(&root);
    photos
        .into_iter()
        .map(|(source, format)| {
            let name = source.file_name().ok_or("Photo path has no file name")?;
            let directory = root.join(uuid::Uuid::new_v4().to_string());
            std::fs::create_dir_all(&directory)
                .map_err(|e| format!("Failed to create the photo copy directory: {}", e.kind()))?;
            let target = directory.join(name);
            write_without_location(format, source, &target)?;
            Ok(target.to_string_lossy().into_owned())
        })
        .collect()
}

fn remove_expired_copies(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let expired = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age > KEEP_COPIES_FOR));
        if expired {
            if let Err(e) = std::fs::remove_dir_all(entry.path()) {
                log::warn!("Failed to remove an old photo copy: {}", e.kind());
            }
        }
    }
}

fn write_without_location(format: Format, source: &Path, target: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if format == Format::Heif {
        return copy_heif_with_orientation_only(source, target);
    }
    let bytes =
        std::fs::read(source).map_err(|e| format!("Failed to read the photo: {}", e.kind()))?;
    let stripped = strip_metadata(format, Bytes::from(bytes))
        .map_err(|e| format!("Failed to decode the photo: {e}"))?;
    std::fs::write(target, stripped)
        .map_err(|e| format!("Failed to write the photo copy: {}", e.kind()))
}

fn strip_metadata(format: Format, bytes: Bytes) -> Result<Bytes, img_parts::Error> {
    Ok(match format {
        Format::Jpeg => {
            let mut jpeg = Jpeg::from_bytes(bytes)?;
            let orientation = orientation_only(jpeg.exif());
            jpeg.segments_mut()
                .retain(|segment| keep_jpeg_segment(segment.marker(), segment.contents()));
            jpeg.set_exif(orientation);
            let sos = jpeg
                .segments()
                .iter()
                .position(|segment| segment.marker() == markers::SOS)
                .ok_or(img_parts::Error::Truncated)?;
            let entropy_start = 2 + jpeg.segments()[..=sos]
                .iter()
                .map(|segment| segment.len())
                .sum::<usize>();
            let bytes = jpeg.encoder().bytes();
            strip_scan_metadata(bytes, entropy_start).ok_or(img_parts::Error::Truncated)?
        }
        Format::Png => {
            let mut png = Png::from_bytes(bytes)?;
            let orientation = orientation_only(png.exif());
            for kind in [*b"tEXt", *b"zTXt", *b"iTXt"] {
                png.remove_chunks_by_type(kind);
            }
            png.set_exif(orientation);
            png.encoder().bytes()
        }
        Format::WebP => {
            let mut webp = WebP::from_bytes(bytes)?;
            let orientation = orientation_only(webp.exif());
            webp.remove_chunks_by_id(CHUNK_XMP);
            webp.set_exif(orientation);
            webp.encoder().bytes()
        }
        #[cfg(target_os = "macos")]
        Format::Heif => unreachable!("HEIF photos are copied through ImageIO"),
    })
}

fn keep_jpeg_segment(marker: u8, data: &[u8]) -> bool {
    match marker {
        markers::APP0 => data.starts_with(b"JFIF\0") && data.len() == 14 && data[12..] == [0, 0],
        markers::APP2 => data.starts_with(b"ICC_PROFILE\0"),
        markers::APP14 => data.starts_with(b"Adobe") && data.len() == 12,
        markers::APP0..=markers::APP15 | markers::COM => false,
        _ => true,
    }
}

fn strip_scan_metadata(scans: Bytes, mut index: usize) -> Option<Bytes> {
    let mut output = Vec::new();
    let mut keep_from = 0;
    while index + 1 < scans.len() {
        if scans[index] != 0xFF {
            index += 1;
            continue;
        }
        match scans[index + 1] {
            markers::EOI => {
                if keep_from == 0 {
                    return Some(scans.slice(..index + 2));
                }
                output.extend_from_slice(&scans[keep_from..index + 2]);
                return Some(output.into());
            }
            0xFF => index += 1,
            0x00 | 0xD0..=0xD7 => index += 2,
            marker => {
                let length = u16::from_be_bytes([*scans.get(index + 2)?, *scans.get(index + 3)?]);
                let end = index + 2 + usize::from(length);
                let data = scans.get(index + 4..end)?;
                if !keep_jpeg_segment(marker, data) {
                    output.extend_from_slice(&scans[keep_from..index]);
                    keep_from = end;
                }
                index = end;
            }
        }
    }
    None
}

fn orientation_only(exif: Option<Bytes>) -> Option<Bytes> {
    let orientation = Orientation::from_exif_chunk(&exif?)?;
    if orientation == Orientation::NoTransforms {
        return None;
    }
    let mut tiff = Vec::with_capacity(26);
    tiff.extend_from_slice(b"MM\0\x2a\0\0\0\x08\0\x01");
    tiff.extend_from_slice(&[0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01]);
    tiff.extend_from_slice(&[0x00, orientation.to_exif(), 0x00, 0x00]);
    tiff.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
    Some(Bytes::from(tiff))
}

#[cfg(target_os = "macos")]
fn copy_heif_with_orientation_only(source: &Path, target: &Path) -> Result<(), String> {
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType, CFURL};
    use objc2_image_io::{
        kCGImageDestinationMergeMetadata, kCGImageDestinationMetadata, CGImageDestination,
        CGImageSource, CGMutableImageMetadata,
    };

    let failed = |step: &str| format!("Failed to {step}");
    let source_url =
        CFURL::from_file_path(source).ok_or_else(|| failed("resolve the photo path"))?;
    let target_url =
        CFURL::from_file_path(target).ok_or_else(|| failed("resolve the copy path"))?;
    unsafe {
        let image =
            CGImageSource::with_url(&source_url, None).ok_or_else(|| failed("open the photo"))?;
        let kind = image
            .r#type()
            .ok_or_else(|| failed("detect the photo format"))?;
        let metadata = CGMutableImageMetadata::new();
        let orientation_path = CFString::from_static_str("tiff:Orientation");
        if let Some(orientation) = image
            .metadata_at_index(0, None)
            .and_then(|original| original.tag_with_path(None, &orientation_path))
        {
            if !metadata.set_tag_with_path(None, &orientation_path, &orientation) {
                return Err(failed("keep the photo orientation"));
            }
        }
        let keys: [&CFString; 2] = [
            kCGImageDestinationMetadata,
            kCGImageDestinationMergeMetadata,
        ];
        let values: [&CFType; 2] = [metadata.as_ref(), CFBoolean::new(false).as_ref()];
        let options = CFDictionary::from_slices(&keys, &values);
        let destination = CGImageDestination::with_url(&target_url, &kind, 1, None)
            .ok_or_else(|| failed("create the copy"))?;
        if !destination.copy_image_source(&image, Some(options.as_opaque()), std::ptr::null_mut()) {
            return Err(failed("copy the photo without metadata"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use img_parts::jpeg::JpegSegment;
    use img_parts::png::PngChunk;
    use img_parts::ImageICC;

    fn exif_with_location(orientation: u8) -> Bytes {
        let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x02".to_vec();
        tiff.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0]);
        tiff.extend_from_slice(&[0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38]);
        tiff.extend_from_slice(&[0, 0, 0, 0]);
        tiff.extend_from_slice(&[0, 1, 0, 1, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0, 0, 0, 0, 0]);
        Bytes::from(tiff)
    }

    fn encoded(format: image::ImageFormat) -> Bytes {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4, 4)
            .write_to(&mut bytes, format)
            .unwrap();
        Bytes::from(bytes.into_inner())
    }

    fn has_location(exif: &Option<Bytes>) -> bool {
        exif.as_ref()
            .is_some_and(|exif| exif.windows(2).any(|pair| pair == [0x88, 0x25]))
    }

    #[test]
    fn jpeg_keeps_pixels_orientation_and_color_profile_only() {
        let mut jpeg = Jpeg::from_bytes(encoded(image::ImageFormat::Jpeg)).unwrap();
        jpeg.set_exif(Some(exif_with_location(6)));
        jpeg.set_icc_profile(Some(Bytes::from_static(b"color profile")));
        jpeg.segments_mut().insert(
            0,
            JpegSegment::new_with_contents(
                markers::APP1,
                Bytes::from_static(b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>"),
            ),
        );
        jpeg.segments_mut().insert(
            0,
            JpegSegment::new_with_contents(markers::APP13, Bytes::from_static(b"iptc")),
        );
        jpeg.segments_mut().insert(
            0,
            JpegSegment::new_with_contents(markers::COM, Bytes::from_static(b"field trip")),
        );

        let mut with_video = jpeg.encoder().bytes().to_vec();
        let eoi = with_video.len() - 2;
        with_video.splice(eoi..eoi, *b"\xff\xfe\x00\x0clate notes");
        with_video.extend_from_slice(b"\0\0\0\x18ftypmp42 embedded motion photo video");
        let stripped = strip_metadata(Format::Jpeg, Bytes::from(with_video)).unwrap();
        assert!(stripped.ends_with(&[0xFF, 0xD9]));
        assert!(!stripped
            .windows(10)
            .any(|part| part == b"late notes" || part == b"field trip"));
        image::load_from_memory(&stripped).unwrap();
        let stripped = Jpeg::from_bytes(stripped).unwrap();
        assert!(!has_location(&stripped.exif()));
        assert_eq!(
            Orientation::from_exif_chunk(&stripped.exif().unwrap()),
            Some(Orientation::Rotate90)
        );
        assert_eq!(
            stripped.icc_profile().as_deref(),
            Some(b"color profile".as_slice())
        );
        assert!(stripped.segments().iter().all(|segment| {
            segment.marker() != markers::APP13
                && !segment.contents().starts_with(b"http://ns.adobe.com/")
        }));
    }

    #[test]
    fn png_and_webp_drop_text_xmp_and_upright_exif() {
        let mut png = Png::from_bytes(encoded(image::ImageFormat::Png)).unwrap();
        png.set_exif(Some(exif_with_location(1)));
        let end = png.chunks().len() - 1;
        png.chunks_mut().insert(
            end,
            PngChunk::new(
                *b"iTXt",
                Bytes::from_static(b"XML:com.adobe.xmp\0\0\0\0\0<x/>"),
            ),
        );
        let stripped = strip_metadata(Format::Png, png.encoder().bytes()).unwrap();
        image::load_from_memory(&stripped).unwrap();
        let stripped = Png::from_bytes(stripped).unwrap();
        assert!(stripped.exif().is_none());
        assert!(stripped.chunks_by_type(*b"iTXt").next().is_none());

        let mut riff = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x0c\0\0\0\x03\0\0\x03\0\0".to_vec();
        riff.extend_from_slice(b"VP8 \x04\0\0\0data");
        riff.extend_from_slice(b"XMP \x04\0\0\0<x/>");
        let size = (riff.len() - 8) as u32;
        riff[4..8].copy_from_slice(&size.to_le_bytes());
        let mut webp = WebP::from_bytes(Bytes::from(riff)).unwrap();
        webp.set_exif(Some(exif_with_location(3)));
        let stripped =
            WebP::from_bytes(strip_metadata(Format::WebP, webp.encoder().bytes()).unwrap())
                .unwrap();
        assert!(!stripped.has_chunk(CHUNK_XMP));
        assert!(!has_location(&stripped.exif()));
        assert_eq!(
            Orientation::from_exif_chunk(&stripped.exif().unwrap()),
            Some(Orientation::Rotate180)
        );
    }

    #[test]
    fn copies_replace_photos_and_reject_mixed_files() {
        let root = std::env::temp_dir().join(format!("clipleaf-photos-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let photo = root.join("Holiday.JPG");
        let mut jpeg = Jpeg::from_bytes(encoded(image::ImageFormat::Jpeg)).unwrap();
        jpeg.set_exif(Some(exif_with_location(1)));
        std::fs::write(&photo, jpeg.encoder().bytes()).unwrap();
        let notes = root.join("notes.txt");
        std::fs::write(&notes, "notes").unwrap();
        let paths = [
            photo.to_string_lossy().into_owned(),
            notes.to_string_lossy().into_owned(),
        ];

        assert!(copies_without_location(&paths, &root.join("cache")).is_err());
        assert!(!root.join("cache").exists());
        let copies = copies_without_location(&paths[..1], &root.join("cache")).unwrap();
        let copy = Path::new(&copies[0]);
        assert_eq!(copy.file_name().unwrap(), "Holiday.JPG");
        assert!(copy.starts_with(root.join("cache").join(COPY_DIR)));
        let copied = Jpeg::from_bytes(Bytes::from(std::fs::read(copy).unwrap())).unwrap();
        assert!(copied.exif().is_none());
        assert!(copies_without_location(&paths[1..], &root.join("cache")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
