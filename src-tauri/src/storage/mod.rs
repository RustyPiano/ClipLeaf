pub(crate) mod annotations;
pub(crate) mod clip_images;
pub(crate) mod ecopaste;
mod edit;
mod favorites;
mod fts;
pub(crate) mod image_cleanup;
mod image_qr;
pub(crate) mod image_queue;
mod maintenance;
#[cfg(any(target_os = "macos", windows))]
pub(crate) mod ocr;
mod outputs;
pub(crate) use outputs::output_extension;
mod query;
pub(crate) use query::PreviousCandidate;
pub(crate) mod received;
mod schema;
mod search;
pub mod sync;
#[cfg(test)]
pub(crate) mod test_support;
mod writes;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

pub(crate) use maintenance::{
    delete_backups_in, is_corrupt_database_error, is_received_backup, quarantine_corrupt_database,
};

pub fn current_timestamp() -> f64 {
    jiff::Timestamp::now().as_microsecond() as f64 / 1_000_000.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ContentType {
    Text,
    Image,
    Files,
}

impl ContentType {
    fn as_db_value(&self) -> &'static str {
        match self {
            ContentType::Text => "text",
            ContentType::Image => "image",
            ContentType::Files => "files",
        }
    }
}

impl FromSql for ContentType {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "text" => Ok(ContentType::Text),
            "image" => Ok(ContentType::Image),
            "files" => Ok(ContentType::Files),
            other => Err(FromSqlError::Other(
                format!("unknown content type: {other}").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyMarker {
    pub hash: String,
    pub content_type: ContentType,
}

impl CopyMarker {
    pub fn from_payload(content_type: ContentType, payload: &[u8]) -> Self {
        Self {
            hash: hash_bytes(payload),
            content_type,
        }
    }

    pub fn from_normalized_image_parts(width: usize, height: usize, rgba_bytes: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update((width as u64).to_le_bytes());
        hasher.update((height as u64).to_le_bytes());
        hasher.update(rgba_bytes);
        Self {
            hash: data_encoding::HEXLOWER.encode(&hasher.finalize()),
            content_type: ContentType::Image,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClipItem {
    pub(crate) annotation: Option<annotations::Annotation>,
    pub id: String,
    pub content: Vec<u8>,
    pub thumbnail: Option<Vec<u8>>,
    pub content_type: ContentType,
    pub timestamp: f64,
    pub copied_at: Option<f64>,
    pub source_url: Option<String>,
    pub local_only: Option<bool>,
    pub is_pinned: bool,
    pub pin_order: Option<i32>,
    pub label: Option<String>,
    pub source_app: Option<String>,
    pub html: Option<String>,
    pub original_text: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClipPreviewItem {
    pub local_files: bool,
    pub from_phone: bool,
    pub has_annotation: bool,
    pub id: String,
    pub preview_content: Vec<u8>,
    pub image_version: Option<String>,
    pub content_type: ContentType,
    pub timestamp: f64,
    pub copied_at: Option<f64>,
    pub source_url: Option<String>,
    pub source_device: Option<String>,
    pub is_pinned: bool,
    pub pin_order: Option<i32>,
    pub label: Option<String>,
    pub source_app: Option<String>,
    pub has_html: bool,
    pub content_bytes: usize,
    pub file_count: usize,
    pub is_link: bool,
    pub highlights: Option<SearchHighlights>,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
    pub has_qr: Option<bool>,
}

#[derive(Debug, Default, Clone, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SearchHighlights {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_excerpt: Option<String>,
    pub title: Vec<(usize, usize)>,
    pub label: Vec<(usize, usize)>,
    pub source_app: Vec<(usize, usize)>,
    pub filenames: Vec<Vec<(usize, usize)>>,
    pub directory: Vec<(usize, usize)>,
}

#[derive(Default, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreviewHighlights {
    pub text_ranges: Vec<(usize, usize)>,
    pub image_ranges: Vec<(usize, usize)>,
}

#[derive(serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CopyHistoryCursor {
    Newer { time: f64, id: String },
    Older { time: f64, id: String },
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecentClipsPage {
    pub items: Vec<FrontendClipItem>,
    pub remaining: usize,
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CopyHistoryPage {
    pub items: Vec<FrontendClipItem>,
    pub has_newer: bool,
    pub has_older: bool,
}

#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ClipItem")]
pub struct FrontendClipItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_version: Option<String>,
    pub id: String,
    pub content: String,
    pub content_type: ContentType,
    pub timestamp: f64,
    pub copied_at: Option<f64>,
    pub source_url: Option<String>,
    pub source_device: Option<String>,
    pub is_pinned: bool,
    pub pin_order: Option<i32>,
    pub label: Option<String>,
    pub source_app: Option<String>,
    pub has_html: bool,
    pub content_bytes: usize,
    pub file_count: usize,
    pub is_link: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub has_annotation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub local_files: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_phone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub highlights: Option<SearchHighlights>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub has_qr: Option<bool>,
}

fn preview_text(bytes: &[u8]) -> Cow<'_, str> {
    let end = match std::str::from_utf8(bytes) {
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        _ => bytes.len(),
    };
    String::from_utf8_lossy(&bytes[..end])
}

impl FrontendClipItem {
    pub fn from_preview(item: ClipPreviewItem) -> Self {
        Self {
            image_version: item.image_version,
            id: item.id,
            content: preview_text(&item.preview_content).into_owned(),
            content_type: item.content_type,
            timestamp: item.timestamp,
            copied_at: item.copied_at,
            source_url: item.source_url,
            source_device: item.source_device,
            is_pinned: item.is_pinned,
            pin_order: item.pin_order,
            label: item.label,
            source_app: item.source_app,
            has_html: item.has_html,
            content_bytes: item.content_bytes,
            file_count: item.file_count,
            is_link: item.is_link,
            has_annotation: item.has_annotation.then_some(true),
            local_files: item.local_files.then_some(true),
            from_phone: item.from_phone.then_some(true),
            highlights: item.highlights,
            image_width: item.image_width,
            image_height: item.image_height,
            has_qr: item.has_qr,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageTextSegment {
    pub start: usize,
    pub end: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageTextLine {
    pub text: String,
    pub segments: Vec<ImageTextSegment>,
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "ClipDetail")]
pub struct FrontendClipDetail {
    pub id: String,
    pub content_type: ContentType,
    pub copied_at: Option<f64>,
    pub source_url: Option<String>,
    pub source_device: Option<String>,
    pub text: String,
    pub file_paths: Vec<String>,
    pub remote_files: Option<Vec<received::RemoteFileInfo>>,
    pub image_version: Option<String>,
    pub image_text: Vec<ImageTextLine>,
    pub qr_text: Option<String>,
    pub qr_unreadable: bool,
    pub qr_pending: bool,
    pub truncated: bool,
    pub original_text: Option<String>,
    pub removed_tracking: Vec<String>,
    pub report_sites: Vec<String>,
    pub report_params: Vec<String>,
    pub cleaned_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub joined_text: Option<String>,
    pub has_photos: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_height: Option<u32>,
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageQrState {
    pub qr_text: Option<String>,
    pub qr_unreadable: bool,
    pub qr_pending: bool,
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StorageUsage {
    pub total: usize,
    pub pinned: usize,
    pub images: usize,
    pub image_bytes: u64,
    pub database_bytes: u64,
    pub received_bytes: u64,
    pub export_bytes: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageCleanup {
    pub older_than_days: u16,
    pub images: usize,
    pub bytes: u64,
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackupFile {
    pub name: String,
    pub bytes: u64,
}

pub const FAVORITES_FILE_VERSION: u32 = 1;

#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoritesFile {
    pub version: u32,
    pub items: Vec<ExportedClip>,
}

#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedClip {
    #[serde(default)]
    pub local_only: bool,
    pub content_type: String,
    pub content: String,
    pub thumbnail: Option<String>,
    pub label: Option<String>,
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copied_at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
}

pub(crate) const UNDO_DURATION: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone)]
pub(crate) struct DeletedClip {
    pub(crate) at: std::time::Instant,
    item: ClipItem,
    had_duplicate: bool,
    origin: Option<sync::Origin>,
}

pub struct ClipStorage {
    metadata: std::cell::RefCell<Option<sync::metadata::Worker>>,
    pub(crate) deleted: Option<DeletedClip>,
    paired: bool,
    conn: Connection,
    data_dir: PathBuf,
    output_root: Option<PathBuf>,
}

impl ClipStorage {
    pub fn is_paired(&self) -> bool {
        self.paired
    }
    pub fn data_directory(&self) -> &Path {
        &self.data_dir
    }
}

pub const MAX_TEXT_DETAIL_BYTES: usize = 1024 * 1024;
pub const MAX_IMAGE_BYTES: u64 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipFilter {
    All,
    Text,
    Image,
    Files,
    Link,
}

impl ClipFilter {
    pub fn from_optional(value: Option<&str>) -> std::result::Result<Self, String> {
        match value {
            None | Some("all") => Ok(Self::All),
            Some("text") => Ok(Self::Text),
            Some("image") => Ok(Self::Image),
            Some("files") => Ok(Self::Files),
            Some("link") => Ok(Self::Link),
            Some(other) => Err(format!("Invalid clip filter '{other}'")),
        }
    }
}

pub(crate) fn hash_bytes(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

pub fn encode_file_paths(paths: &[String]) -> String {
    serde_json::to_string(paths).expect("a list of strings is JSON serializable")
}

pub fn join_file_paths(paths: &[String]) -> String {
    paths.join("\n")
}

pub fn split_file_paths(content: &str) -> Vec<String> {
    serde_json::from_str(content).expect(
        "files clips store a JSON array of paths (legacy rows are converted during upgrade)",
    )
}

pub(crate) fn png_data_url(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        data_encoding::BASE64.encode(bytes)
    )
}

fn normalize_label(label: Option<String>) -> Option<String> {
    label
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn string_to_rusqlite_error(error: String) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other(error)))
}

fn io_to_rusqlite_error(error: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn content_hash_matches_stored_sha256() {
        assert_eq!(
            hash_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn image_marker_includes_dimensions_and_bytes() {
        let bytes = [255, 0, 0, 255];
        let marker_a = CopyMarker::from_normalized_image_parts(1, 1, &bytes);
        let marker_b = CopyMarker::from_normalized_image_parts(2, 1, &bytes);
        let marker_c = CopyMarker::from_normalized_image_parts(1, 1, &[0, 0, 0, 255]);

        assert_eq!(
            marker_a.hash,
            "e1ddd6c1a17a9bbae049108c75fb7a98f28c9de857182875a55511ece9fc2870"
        );
        assert_ne!(marker_a, marker_b);
        assert_ne!(marker_a, marker_c);
    }

    #[test]
    fn preview_encoding_does_not_split_utf8() {
        let db_path = temp_db_path("preview_utf8");
        let storage = ClipStorage::new(&db_path).unwrap();
        let item = test_item("unicode", "中".repeat(2000).as_bytes(), 1, false, None);
        storage.insert(&item, 100).unwrap();
        let preview =
            FrontendClipItem::from_preview(storage.get_preview_by_id("unicode").unwrap().unwrap());
        assert_eq!(preview.content, "中".repeat(1365));
        assert_eq!(preview.content_bytes, 6000);
        drop(storage);
        cleanup_db(&db_path);
    }
}
