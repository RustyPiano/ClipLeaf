use rusqlite::{params, OptionalExtension, Result, Row};
use std::io::BufReader;

use super::{
    join_file_paths, png_data_url, split_file_paths, string_to_rusqlite_error, ClipFilter,
    ClipItem, ClipPreviewItem, ClipStorage, ContentType, FrontendClipDetail, MAX_TEXT_DETAIL_BYTES,
};
use super::{CopyHistoryCursor, CopyHistoryPage, FrontendClipItem, RecentClipsPage};

#[derive(PartialEq)]
pub(crate) enum PreviousCandidate {
    Content(String),
    Files(String, Vec<String>),
    Received {
        id: String,
        root: std::path::PathBuf,
        names: Vec<String>,
    },
}

type ImageDimensions = (u32, u32);

pub(super) const IMAGE_LIMIT: usize = 16 * 1024 * 1024;
pub(super) const CLIP_COLUMNS: &str =
    "id, content, thumbnail, content_type, timestamp, is_pinned, pin_order, label, source_app, html, original_text, copied_at, source_url, local_only, remote_files IS NOT NULL";
pub(super) const TEXT_HEAD_PREVIEW: &str = "substr(content, 1, 4096)";

pub(super) fn preview_columns(text_preview: &str) -> String {
    format!(
        "id,
     CASE WHEN content_type='text' THEN {text_preview}
       WHEN content_type='files' THEN CAST((SELECT json_group_array(substr(value, 1, 4096))
         FROM json_each(CAST(content AS TEXT)) WHERE key < 2) AS BLOB)
       ELSE x'' END AS preview_content,
     image_version, content_type, timestamp, is_pinned, pin_order, label, source_app,
     (html IS NOT NULL) AS has_html, output_size AS content_bytes,
     CASE WHEN content_type='files' THEN json_array_length(CAST(content AS TEXT)) ELSE 0 END AS file_count,
     CASE WHEN {} THEN 1 ELSE 0 END AS is_link, copied_at, source_url, source_device, annotated,
     content_type='files' AND source_device IS NOT NULL AND remote_files IS NULL,
     source_device_id IS NULL AND remote_files IS NULL",
        ClipFilter::Link.sql_clause()
    )
}

const LABELED_FAVORITES: &str =
    "SELECT id,label FROM clips WHERE is_pinned=1 AND length(trim(label))>0
     ORDER BY pin_order IS NULL, pin_order ASC, sync_key, timestamp DESC LIMIT ?1";

fn pinned_previews_sql() -> String {
    let columns = preview_columns(TEXT_HEAD_PREVIEW);
    format!(
        "SELECT {columns} FROM clip_outputs WHERE is_pinned = 1
         ORDER BY pin_order IS NULL, pin_order ASC, sync_key, timestamp DESC LIMIT ?1"
    )
}

impl ClipFilter {
    fn recent_condition(self) -> String {
        format!(
            "is_pinned = 0 AND ({}) AND (?1 IS NULL OR source_app = ?1)
             AND (timestamp, id) < (?2, ?3)",
            self.sql_clause()
        )
    }

    pub(super) fn sql_clause(self) -> &'static str {
        match self {
            Self::All => "1 = 1",
            Self::Text => "content_type = 'text'",
            Self::Image => "content_type = 'image'",
            Self::Files => "content_type = 'files'",
            Self::Link => {
                "content_type = 'text' \
                 AND (lower(trim(CAST(content AS TEXT), char(9) || char(10) || char(13) || ' ')) LIKE 'http://%' \
                      OR lower(trim(CAST(content AS TEXT), char(9) || char(10) || char(13) || ' ')) LIKE 'https://%') \
                 AND lower(trim(CAST(content AS TEXT), char(9) || char(10) || char(13) || ' ')) NOT IN ('http://', 'https://') \
                 AND trim(CAST(content AS TEXT), char(9) || char(10) || char(13) || ' ') NOT GLOB ('*[' || char(9) || char(10) || char(13) || ' ]*')"
            }
        }
    }
}

impl ClipStorage {
    #[cfg(any(target_os = "macos", windows))]
    pub fn mentions_file(&self, name: &str) -> rusqlite::Result<bool> {
        self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE content_type='files'
                           AND instr(CAST(content AS TEXT),?1)>0)",
            [name],
            |row| row.get(0),
        )
    }

    pub fn recent_source_apps(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT source_app FROM clips
             WHERE source_device IS NULL AND length(trim(source_app)) > 0
             GROUP BY source_app COLLATE NOCASE ORDER BY max(timestamp) DESC LIMIT 12",
        )?;
        let names = stmt.query_map([], |row| row.get(0))?;
        names.collect()
    }

    pub fn get_recent_clip_previews(&self, limit: usize) -> Result<Vec<ClipPreviewItem>> {
        self.get_recent_clip_previews_filtered(limit, None, ClipFilter::All, None)
    }

    fn get_recent_clip_previews_filtered(
        &self,
        limit: usize,
        before: Option<(f64, &str)>,
        filter: ClipFilter,
        source_app: Option<&str>,
    ) -> Result<Vec<ClipPreviewItem>> {
        let columns = preview_columns(TEXT_HEAD_PREVIEW);
        let (time, id) = before.unwrap_or((f64::INFINITY, ""));
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {columns} FROM clip_outputs WHERE {}
             ORDER BY timestamp DESC, id DESC LIMIT ?4",
            filter.recent_condition()
        ))?;
        let mut items = stmt
            .query_map(params![source_app, time, id, limit], Self::preview_from_row)?
            .collect::<Result<Vec<_>>>()?;
        self.fill_image_details(&mut items)?;
        Ok(items)
    }

    pub fn get_recent_clip_previews_page(
        &self,
        limit: usize,
        before: Option<(f64, &str)>,
        filter: ClipFilter,
        source_app: Option<&str>,
    ) -> Result<RecentClipsPage> {
        let items = self.get_recent_clip_previews_filtered(limit, before, filter, source_app)?;
        let remaining = if let Some(last) = items.last().filter(|_| items.len() == limit) {
            self.conn.query_row(
                &format!(
                    "SELECT count(*) FROM clips WHERE {}",
                    filter.recent_condition()
                ),
                params![source_app, last.timestamp, last.id],
                |row| row.get(0),
            )?
        } else {
            0
        };
        Ok(RecentClipsPage {
            items: items
                .into_iter()
                .map(FrontendClipItem::from_preview)
                .collect(),
            remaining,
        })
    }

    pub fn get_labeled_favorites(&self, limit: usize) -> Result<Vec<(String, String)>> {
        let mut statement = self.conn.prepare(LABELED_FAVORITES)?;
        let labels = statement.query_map([limit], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        labels.collect()
    }

    pub fn get_pinned_clip_previews(&self, limit: i64) -> Result<Vec<ClipPreviewItem>> {
        let mut items = {
            let mut stmt = self.conn.prepare(&pinned_previews_sql())?;
            let items = stmt.query_map([limit], Self::preview_from_row)?;
            items.collect::<Result<Vec<_>>>()?
        };
        self.fill_image_details(&mut items)?;
        Ok(items)
    }

    pub fn get_copy_history(
        &self,
        id: &str,
        limit: usize,
        cursor: Option<CopyHistoryCursor>,
    ) -> Result<CopyHistoryPage> {
        let center = self
            .get_preview_by_id(id)?
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let columns = preview_columns(TEXT_HEAD_PREVIEW);
        let page =
            |time: f64, boundary: &str, newer: bool| -> Result<(Vec<FrontendClipItem>, bool)> {
                let (op, order) = if newer { (">", "ASC") } else { ("<", "DESC") };
                let mut previews = {
                    let mut stmt = self.conn.prepare(&format!(
                        "SELECT {columns} FROM clip_outputs
                         WHERE COALESCE(copied_at, timestamp) {op}= ?1
                           AND (COALESCE(copied_at, timestamp), id) {op} (?1, ?2)
                         ORDER BY COALESCE(copied_at, timestamp) {order}, id {order} LIMIT ?3"
                    ))?;
                    let rows =
                        stmt.query_map(params![time, boundary, limit + 1], Self::preview_from_row)?;
                    rows.collect::<Result<Vec<_>>>()?
                };
                self.fill_image_details(&mut previews)?;
                let more = previews.len() > limit;
                previews.truncate(limit);
                let mut items = previews
                    .into_iter()
                    .map(FrontendClipItem::from_preview)
                    .collect::<Vec<_>>();
                if newer {
                    items.reverse();
                }
                Ok((items, more))
            };
        let (items, has_newer, has_older) = match cursor {
            None => {
                let time = center.copied_at.unwrap_or(center.timestamp);
                let (mut items, newer) = page(time, id, true)?;
                let (older_items, older) = page(time, id, false)?;
                items.push(FrontendClipItem::from_preview(center));
                items.extend(older_items);
                (items, newer, older)
            }
            Some(CopyHistoryCursor::Newer { time, id }) => {
                let (items, more) = page(time, &id, true)?;
                (items, more, true)
            }
            Some(CopyHistoryCursor::Older { time, id }) => {
                let (items, more) = page(time, &id, false)?;
                (items, true, more)
            }
        };
        Ok(CopyHistoryPage {
            items,
            has_newer,
            has_older,
        })
    }

    pub(crate) fn previous_candidates(&self) -> Result<Vec<PreviousCandidate>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, remote_files IS NOT NULL,
                    CASE WHEN remote_files IS NOT NULL THEN json_extract(download, '$.names')
                         WHEN content_type='files' THEN CAST(content AS TEXT) END
             FROM clips WHERE remote_files IS NULL OR
                 (download IS NOT NULL AND json_array_length(download, '$.names') = json_array_length(remote_files))
             ORDER BY timestamp DESC, id DESC",
        )?;
        let mut rows = stmt.query([])?;
        let mut candidates = Vec::new();
        let mut non_files = 0;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            if row.get::<_, bool>(1)? {
                candidates.push(PreviousCandidate::Received {
                    id,
                    root: self.data_dir.join("received"),
                    names: split_file_paths(row.get_ref(2)?.as_str()?),
                });
            } else if let Some(content) = row.get_ref(2)?.as_str_or_null()? {
                candidates.push(PreviousCandidate::Files(id, split_file_paths(content)));
            } else {
                candidates.push(PreviousCandidate::Content(id));
                non_files += 1;
                if non_files == 2 {
                    break;
                }
            }
        }
        Ok(candidates)
    }

    pub(crate) fn previous_is_current(&self, candidates: &[PreviousCandidate]) -> Result<bool> {
        Ok(self.previous_candidates()? == candidates)
    }

    pub fn get_by_id(&self, id: &str) -> Result<Option<ClipItem>> {
        let mut item = self.read_item(id, false)?;
        if let Some(image) = item
            .as_mut()
            .filter(|item| item.content_type == ContentType::Image)
        {
            image.annotation = super::annotations::Annotation::load(&self.conn, id)?;
        }
        Ok(item)
    }

    pub(super) fn read_item(&self, id: &str, allow_remote: bool) -> Result<Option<ClipItem>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CLIP_COLUMNS}
             FROM clips
             WHERE id = ?1"
        ))?;

        stmt.query_row([id], |r| self.clip_from_row(r, allow_remote))
            .optional()
    }

    pub fn get_image_text(
        &self,
        id: &str,
    ) -> std::result::Result<Vec<super::ImageTextLine>, String> {
        if !cfg!(any(target_os = "macos", windows)) {
            return Ok(Vec::new());
        }
        let lines: Option<String> = self
            .conn
            .query_row(
                "SELECT lines FROM image_text WHERE clip_id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match lines {
            Some(json) => serde_json::from_str(&json).map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        }
    }

    pub fn get_detail(&self, id: &str) -> std::result::Result<Option<FrontendClipDetail>, String> {
        let result = self
            .conn
            .query_row(
                "SELECT content_type, output_size, CASE
                   WHEN content_type='image' THEN x''
                   WHEN content_type='files' THEN content
                   ELSE substr(content,1,?2) END, substr(original_text,1,?2), copied_at, source_url,
                   source_device, remote_files IS NOT NULL, image_version
                 FROM clip_outputs WHERE id=?1",
                params![id, MAX_TEXT_DETAIL_BYTES],
                |row| {
                    Ok((
                        row.get::<_, ContentType>(0)?,
                        row.get::<_, usize>(1)?,
                        row.get::<_, Vec<u8>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<f64>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, bool>(7)?,
                        row.get::<_, Option<String>>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((
            content_type,
            size,
            bytes,
            original_text,
            copied_at,
            source_url,
            source_device,
            remote,
            image_version,
        )) = result
        else {
            return Ok(None);
        };
        let detail = match content_type {
            ContentType::Image => {
                if size > IMAGE_LIMIT {
                    return Err("Image exceeds the 16 MiB preview limit".into());
                }
                let qr = self.qr_result(id).map_err(|e| e.to_string())?;
                let qr_pending = qr.is_none();
                let (dimensions, _) = self.image_details(id).map_err(|e| e.to_string())?;
                FrontendClipDetail {
                    id: id.into(),
                    content_type,
                    copied_at,
                    source_url,
                    source_device,
                    text: String::new(),
                    file_paths: Vec::new(),
                    remote_files: None,
                    image_version,
                    image_text: self.get_image_text(id)?,
                    qr_pending,
                    qr_unreadable: qr.as_ref().is_some_and(|result| result.unreadable),
                    qr_text: qr.and_then(|result| result.body),
                    truncated: false,
                    original_text: None,
                    removed_tracking: Vec::new(),
                    report_sites: Vec::new(),
                    report_params: Vec::new(),
                    cleaned_text: None,
                    joined_text: None,
                    has_photos: false,
                    image_width: dimensions.map(|size| size.0),
                    image_height: dimensions.map(|size| size.1),
                }
            }
            ContentType::Files => {
                let (paths, remote_files) = if remote {
                    let target = self.file_target(id).map_err(|e| e.to_string())?;
                    (
                        target
                            .ready_paths()
                            .map_err(|e| e.to_string())?
                            .unwrap_or_default(),
                        Some(target.files.into_iter().map(Into::into).collect()),
                    )
                } else {
                    (split_file_paths(&String::from_utf8_lossy(&bytes)), None)
                };
                let total = paths.len();
                let has_photos =
                    !paths.is_empty() && paths.iter().all(|path| crate::photos::is_photo(path));
                let mut file_paths = Vec::new();
                let mut text_bytes = 0;
                for path in paths {
                    let added = usize::from(!file_paths.is_empty()) + path.len();
                    if text_bytes + added > MAX_TEXT_DETAIL_BYTES {
                        break;
                    }
                    text_bytes += added;
                    file_paths.push(path);
                }
                FrontendClipDetail {
                    id: id.into(),
                    content_type,
                    copied_at,
                    source_url,
                    source_device,
                    text: join_file_paths(&file_paths),
                    truncated: file_paths.len() < total,
                    file_paths,
                    remote_files,
                    image_version: None,
                    image_text: Vec::new(),
                    qr_text: None,
                    qr_unreadable: false,
                    qr_pending: false,
                    original_text: None,
                    removed_tracking: Vec::new(),
                    report_sites: Vec::new(),
                    report_params: Vec::new(),
                    cleaned_text: None,
                    joined_text: None,
                    has_photos,
                    image_width: None,
                    image_height: None,
                }
            }
            ContentType::Text => {
                let truncated = size > bytes.len();
                let end = if truncated {
                    std::str::from_utf8(&bytes).map_or_else(|e| e.valid_up_to(), |_| bytes.len())
                } else {
                    bytes.len()
                };
                FrontendClipDetail {
                    id: id.into(),
                    content_type,
                    copied_at,
                    source_url,
                    source_device,
                    text: String::from_utf8_lossy(&bytes[..end]).into_owned(),
                    file_paths: Vec::new(),
                    remote_files: None,
                    image_version: None,
                    image_text: Vec::new(),
                    qr_text: None,
                    qr_unreadable: false,
                    qr_pending: false,
                    truncated,
                    original_text,
                    removed_tracking: Vec::new(),
                    report_sites: Vec::new(),
                    report_params: Vec::new(),
                    cleaned_text: None,
                    joined_text: None,
                    has_photos: false,
                    image_width: None,
                    image_height: None,
                }
            }
        };
        Ok(Some(detail))
    }

    pub fn get_clip_html(&self, id: &str) -> Result<Option<String>> {
        self.conn.query_row(
            "SELECT html FROM clips WHERE id=?1 AND content_type='text'",
            [id],
            |row| row.get(0),
        )
    }

    pub fn get_for_merge(&self, id: &str, budget: usize) -> Result<Option<ClipItem>> {
        let size: Option<usize> = self.conn.query_row(
            "SELECT CASE WHEN content_type='image' THEN 0 ELSE length(content) END FROM clips WHERE id=?1", [id], |row| row.get(0)
        ).optional()?;
        if size.is_some_and(|size| size > budget) {
            return Err(string_to_rusqlite_error(
                "Merge exceeds the 50 MB content limit".into(),
            ));
        }
        self.conn
            .prepare(
                "SELECT id, CASE WHEN content_type = 'image' THEN x'' ELSE content END, NULL,
                        content_type, timestamp, is_pinned, pin_order, NULL, NULL, NULL, NULL, copied_at, source_url, local_only, remote_files IS NOT NULL
                 FROM clips WHERE id = ?1",
            )?
            .query_row([id], |r| self.clip_from_row(r,false))
            .optional()
    }

    pub fn get_preview_by_id(&self, id: &str) -> Result<Option<ClipPreviewItem>> {
        let mut item = {
            let columns = preview_columns(TEXT_HEAD_PREVIEW);
            let mut stmt = self.conn.prepare(&format!(
                "SELECT {columns}
                 FROM clip_outputs
                 WHERE id = ?1"
            ))?;
            stmt.query_row([id], Self::preview_from_row).optional()?
        };
        if let Some(item) = item.as_mut() {
            self.fill_image_details(std::slice::from_mut(item))?;
        }
        Ok(item)
    }

    pub fn app_icon(&self, name: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT png FROM app_icons WHERE name = ?1",
                params![name],
                |row| row.get::<_, Vec<u8>>(0),
            )
            .optional()
            .map(|png| png.as_deref().map(png_data_url))
    }

    fn clip_from_row(&self, row: &Row<'_>, allow_remote: bool) -> Result<ClipItem> {
        let mut item = Self::raw_item(row)?;
        if !allow_remote && row.get::<_, bool>(14)? {
            let paths = self
                .received_paths(&item.id)?
                .ok_or_else(super::sync::remote_file_error)?;
            item.content = super::encode_file_paths(&paths).into_bytes();
        }
        Ok(item)
    }

    pub(super) fn raw_item(row: &Row<'_>) -> Result<ClipItem> {
        Ok(ClipItem {
            annotation: None,
            id: row.get(0)?,
            content: row.get(1)?,
            thumbnail: row.get(2)?,
            content_type: row.get(3)?,
            timestamp: row.get(4)?,
            is_pinned: row.get::<_, i32>(5)? != 0,
            pin_order: row.get(6)?,
            label: row.get(7)?,
            source_app: row.get(8)?,
            html: row.get(9)?,
            original_text: row.get(10)?,
            copied_at: row.get(11)?,
            source_url: row.get(12)?,
            local_only: row.get(13)?,
        })
    }

    pub(super) fn preview_from_row(row: &Row<'_>) -> Result<ClipPreviewItem> {
        let source_device: Option<String> = row.get(15)?;
        Ok(ClipPreviewItem {
            has_annotation: row.get(16)?,
            local_files: row.get(17)?,
            from_phone: source_device
                .as_deref()
                .is_some_and(crate::phone::is_phone_name)
                && row.get(18)?,
            id: row.get(0)?,
            preview_content: row.get(1)?,
            image_version: row.get(2)?,
            content_type: row.get(3)?,
            timestamp: row.get(4)?,
            is_pinned: row.get::<_, i32>(5)? != 0,
            pin_order: row.get(6)?,
            label: row.get(7)?,
            source_app: row.get(8)?,
            has_html: row.get::<_, i32>(9)? != 0,
            content_bytes: row.get(10)?,
            file_count: row.get(11)?,
            is_link: row.get(12)?,
            copied_at: row.get(13)?,
            source_url: row.get(14)?,
            source_device,
            highlights: None,
            image_width: None,
            image_height: None,
            has_qr: None,
        })
    }

    fn blob_dimensions(
        &self,
        table: &'static str,
        column: &'static str,
        rowid: i64,
    ) -> Result<Option<ImageDimensions>> {
        let blob = self
            .conn
            .blob_open(rusqlite::MAIN_DB, table, column, rowid, true)?;
        Ok(crate::output::dimensions_from_reader(BufReader::new(blob)).ok())
    }

    pub(crate) fn output_thumbnail(&self, id: &str) -> Result<Option<Vec<u8>>> {
        self.conn
            .query_row(
                "SELECT output_thumbnail FROM clip_outputs WHERE id=?1 AND content_type='image'",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map(Option::flatten)
    }

    fn image_details(&self, id: &str) -> Result<(Option<ImageDimensions>, Option<bool>)> {
        let (clip_rowid, annotation_rowid, has_qr): (i64, Option<i64>, Option<bool>) =
            self.conn.query_row(
                "SELECT clips.rowid, annotations.rowid,
                 (SELECT body IS NOT NULL FROM image_qr WHERE clip_id = clips.id)
                 FROM clips
                 LEFT JOIN annotations ON annotations.clip_id = clips.id
                 WHERE clips.id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
        let dimensions = match annotation_rowid {
            Some(rowid) => self.blob_dimensions("annotations", "png", rowid)?,
            None => self.blob_dimensions("clips", "content", clip_rowid)?,
        };
        Ok((dimensions, has_qr))
    }

    pub(super) fn fill_image_details(&self, items: &mut [ClipPreviewItem]) -> Result<()> {
        for item in items
            .iter_mut()
            .filter(|item| item.content_type == ContentType::Image)
        {
            let (dimensions, has_qr) = self.image_details(&item.id)?;
            item.has_qr = has_qr;
            if let Some((width, height)) = dimensions {
                item.image_width = Some(width);
                item.image_height = Some(height);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::encode_file_paths;
    use crate::storage::test_support::*;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn json_file_paths_and_bounded_merge_reads_preserve_content() {
        let root = std::env::temp_dir().join(format!("clipleaf-paths-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let storage = ClipStorage::new(&root.join("clipleaf.db")).unwrap();
        let paths = vec![
            "中".repeat(4097),
            "/tmp/one\ntwo.txt".to_string(),
            "/tmp/quote\".txt".into(),
            "/tmp/third.txt".into(),
        ];
        let payload = encode_file_paths(&paths);
        assert_eq!(split_file_paths(&payload), paths);
        let item = ClipItem {
            content_type: ContentType::Files,
            ..test_item("files", payload.as_bytes(), 1, false, None)
        };
        storage.insert(&item, 100).unwrap();
        let preview = storage.get_preview_by_id("files").unwrap().unwrap();
        assert_eq!(preview.file_count, 4);
        assert!(!preview.has_html);
        assert_eq!(
            split_file_paths(std::str::from_utf8(&preview.preview_content).unwrap()),
            vec!["中".repeat(4096), paths[1].clone()]
        );
        assert_eq!(
            storage.get_detail("files").unwrap().unwrap().text,
            join_file_paths(&paths)
        );
        assert_eq!(
            storage.get_detail("files").unwrap().unwrap().file_paths,
            paths
        );
        assert!(!storage.get_detail("files").unwrap().unwrap().truncated);
        assert_eq!(storage.search_clip_previews("two").unwrap().len(), 1);
        assert_eq!(storage.search_clip_previews("tw").unwrap().len(), 1);
        assert!(storage.get_for_merge("files", 1).is_err());
        assert_eq!(
            storage
                .get_for_merge("files", payload.len())
                .unwrap()
                .unwrap()
                .content,
            payload.as_bytes()
        );
        drop(storage);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn photo_action_requires_a_nonempty_list_of_supported_photos() {
        let path = temp_db_path("photo_action");
        let storage = ClipStorage::new(&path).unwrap();
        for (id, paths, expected) in [
            ("empty", vec![], false),
            ("photos", vec!["a.JPEG", "b.webp"], true),
            ("mixed", vec!["a.jpg", "a.mov"], false),
            ("heic", vec!["a.png", "b.heic"], cfg!(target_os = "macos")),
        ] {
            let paths = paths.into_iter().map(String::from).collect::<Vec<_>>();
            let item = ClipItem {
                content_type: ContentType::Files,
                ..test_item(id, encode_file_paths(&paths).as_bytes(), 1, false, None)
            };
            storage.insert(&item, 100).unwrap();
            assert_eq!(
                storage.get_detail(id).unwrap().unwrap().has_photos,
                expected
            );
        }
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn previous_toggles_between_usable_history_and_favorites() {
        let storage = memory();
        storage
            .insert(&test_item("favorite", b"fav", 10, true, Some(1)), 100)
            .unwrap();
        let missing = temp_db_path("missing");
        let files = encode_file_paths(&[missing.to_string_lossy().into_owned()]);
        let mut item = test_item("gone", files.as_bytes(), 30, false, None);
        item.content_type = ContentType::Files;
        storage.insert(&item, 100).unwrap();
        let mut invalid = test_item("invalid", br#"["bad\u0000path"]"#, 70, false, None);
        invalid.content_type = ContentType::Files;
        storage.insert(&invalid, 100).unwrap();
        let previous = || {
            let candidates = storage.previous_candidates().unwrap();
            crate::paste::select_previous(&candidates).map(|(id, _)| id.to_owned())
        };
        assert_eq!(previous(), None);
        storage
            .insert(&test_item("recent", b"new", 20, false, None), 100)
            .unwrap();
        for (time, expected) in [(40.0, "favorite"), (50.0, "recent")] {
            let id = previous().unwrap();
            assert_eq!(id, expected);
            storage.touch_timestamps(&[id], time).unwrap();
        }
        assert_eq!(previous().as_deref(), Some("favorite"));
        fs::write(&missing, b"now present").unwrap();
        storage.touch_timestamps(&["gone".into()], 60.0).unwrap();
        assert_eq!(previous().as_deref(), Some("recent"));
        let candidates = storage.previous_candidates().unwrap();
        storage.batch_delete(&["recent".into()]).unwrap();
        assert!(!storage.previous_is_current(&candidates).unwrap());
        fs::remove_file(missing).unwrap();
    }

    #[test]
    fn reopening_replaces_legacy_index_and_orders_both_favorite_queries_without_sorting() {
        let path = temp_db_path("pinned_index");
        let db = ClipStorage::new(&path).unwrap();
        db.conn
            .execute_batch(
                "DROP INDEX idx_pinned_order_stable;
                 CREATE INDEX idx_pinned_order_stable
                 ON clips(is_pinned, (pin_order IS NULL), pin_order ASC, timestamp DESC);",
            )
            .unwrap();
        drop(db);
        let db = ClipStorage::new(&path).unwrap();
        let version: i64 = db
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 4);
        for sql in [LABELED_FAVORITES.to_owned(), pinned_previews_sql()] {
            let mut stmt = db
                .conn
                .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                .unwrap();
            let plan = stmt
                .query_map([10], |row| row.get::<_, String>(3))
                .unwrap()
                .collect::<Result<Vec<_>>>()
                .unwrap()
                .join("\n");
            assert!(plan.contains("idx_pinned_order_stable"), "{plan}");
            assert!(!plan.contains("TEMP B-TREE"), "{plan}");
        }
        drop(db);
        cleanup_db(&path);
    }

    #[test]
    fn recent_clips_exclude_pinned_and_pinned_clips_keep_pin_order() {
        let db_path = temp_db_path("split_queries");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("recent-old", b"old", 10, false, None), 100)
            .unwrap();
        storage
            .insert(
                &test_item("pinned-later", b"pin later", 40, true, Some(2)),
                100,
            )
            .unwrap();
        storage
            .insert(&test_item("recent-new", b"new", 30, false, None), 100)
            .unwrap();
        storage
            .insert(
                &test_item("pinned-first", b"pin first", 20, true, Some(1)),
                100,
            )
            .unwrap();

        let recent_ids: Vec<String> = storage
            .get_recent_clip_previews(10)
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(vec!["recent-new", "recent-old"], recent_ids);

        let pinned_ids: Vec<String> = storage
            .get_pinned_clip_previews(-1)
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(vec!["pinned-first", "pinned-later"], pinned_ids);
        assert_eq!(storage.get_pinned_clip_previews(1).unwrap().len(), 1);
        assert!(storage.get_labeled_favorites(1).unwrap().is_empty());
        storage
            .conn
            .execute(
                "UPDATE clips SET label='Template' WHERE id='pinned-later'",
                [],
            )
            .unwrap();
        assert_eq!(
            storage.get_labeled_favorites(1).unwrap(),
            vec![("pinned-later".into(), "Template".into())]
        );

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn fractional_seconds_preserve_capture_recopy_and_paste_order_with_legacy_rows() {
        let path = temp_db_path("subsecond_order");
        let storage = ClipStorage::new(&path).unwrap();
        storage
            .insert(&test_item("legacy", b"legacy", 100, false, None), 100)
            .unwrap();
        let mut first = test_item("z-first", b"first", 100, false, None);
        first.timestamp = 100.1;
        let mut next = test_item("a-next", b"next", 100, false, None);
        next.timestamp = 100.2;
        storage.insert(&first, 100).unwrap();
        storage.insert(&next, 100).unwrap();
        let page = storage
            .get_recent_clip_previews_page(1, None, ClipFilter::All, None)
            .unwrap()
            .items;
        assert_eq!(page[0].id, "a-next");
        let rest = storage
            .get_recent_clip_previews_page(
                10,
                Some((page[0].timestamp, &page[0].id)),
                ClipFilter::All,
                None,
            )
            .unwrap()
            .items;
        assert_eq!(
            rest.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["z-first", "legacy"]
        );
        first.timestamp = 100.3;
        storage.insert(&first, 100).unwrap();
        assert_eq!(
            storage.get_recent_clip_previews(1).unwrap()[0].id,
            "z-first"
        );
        storage.touch_timestamps(&[next.id], 100.4).unwrap();
        assert_eq!(storage.get_recent_clip_previews(1).unwrap()[0].id, "a-next");
        drop(storage);
        let reopened = ClipStorage::new(&path).unwrap();
        assert_eq!(
            reopened.get_by_id("legacy").unwrap().unwrap().timestamp,
            100.0
        );
        assert_eq!(
            reopened.get_by_id("a-next").unwrap().unwrap().timestamp,
            100.4
        );
        drop(reopened);
        cleanup_db(&path);
    }

    #[test]
    fn keyset_pagination_covers_duplicate_timestamps_without_loss_or_repeat() {
        let db_path = temp_db_path("keyset_duplicate_timestamps");
        let storage = ClipStorage::new(&db_path).unwrap();

        for id in ["a", "b", "c"] {
            storage
                .insert(&test_item(id, id.as_bytes(), 5, false, None), 100)
                .unwrap();
        }
        storage
            .insert(&test_item("older", b"older", 1, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("newer", b"newer", 9, false, None), 100)
            .unwrap();

        let page_size = 2;
        let mut collected: Vec<String> = Vec::new();
        let mut cursor: Option<(f64, String)> = None;
        loop {
            let before = cursor.as_ref().map(|(ts, id)| (*ts, id.as_str()));
            let page = storage
                .get_recent_clip_previews_page(page_size, before, ClipFilter::All, None)
                .unwrap()
                .items;
            let Some(last) = page.last() else {
                break;
            };
            let short_page = page.len() < page_size;
            cursor = Some((last.timestamp, last.id.clone()));
            collected.extend(page.into_iter().map(|item| item.id));
            if short_page {
                break;
            }
        }

        assert_eq!(vec!["newer", "c", "b", "a", "older"], collected);

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn remaining_counts_only_matching_rows_after_the_page_cursor() {
        let path = temp_db_path("recent_remaining");
        let storage = ClipStorage::new(&path).unwrap();
        for id in ["a", "b", "c", "d", "e", "f"] {
            let content = if id == "a" {
                id.to_string()
            } else {
                format!("https://{id}")
            };
            let mut item = test_item(id, content.as_bytes(), 5, id == "c", None);
            item.source_app = Some(if id == "b" { "Notes" } else { "Safari" }.into());
            storage.insert(&item, 100).unwrap();
        }
        let page = storage
            .get_recent_clip_previews_page(1, Some((5.0, "f")), ClipFilter::Link, Some("Safari"))
            .unwrap();
        assert_eq!(page.items[0].id, "e");
        assert_eq!(page.remaining, 1);
        let last = storage
            .get_recent_clip_previews_page(1, Some((5.0, "e")), ClipFilter::Link, Some("Safari"))
            .unwrap();
        assert_eq!(last.items[0].id, "d");
        assert_eq!(last.remaining, 0);
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn copy_history_pages_both_ways_across_equal_times_and_favorites() {
        let path = temp_db_path("copy_history");
        let storage = ClipStorage::new(&path).unwrap();
        for (id, time) in [
            ("a", 1.0),
            ("b", 2.0),
            ("c", 2.5),
            ("d", 2.5),
            ("e", 2.5),
            ("f", 3.0),
            ("g", 4.0),
        ] {
            let mut item = test_item(
                id,
                id.as_bytes(),
                if id == "f" { 3 } else { 99 },
                id == "e",
                None,
            );
            item.copied_at = (id != "f").then_some(time);
            storage.insert(&item, 100).unwrap();
        }
        let ids = |page: &CopyHistoryPage| {
            page.items
                .iter()
                .map(|item| item.id.clone())
                .collect::<Vec<_>>()
        };
        let middle = storage.get_copy_history("d", 1, None).unwrap();
        assert_eq!(ids(&middle), ["e", "d", "c"]);
        assert!(middle.has_newer && middle.has_older);
        let newer = storage
            .get_copy_history(
                "d",
                2,
                Some(CopyHistoryCursor::Newer {
                    time: 2.5,
                    id: "e".into(),
                }),
            )
            .unwrap();
        assert_eq!(ids(&newer), ["g", "f"]);
        assert!(!newer.has_newer);
        let older = storage
            .get_copy_history(
                "d",
                2,
                Some(CopyHistoryCursor::Older {
                    time: 2.5,
                    id: "c".into(),
                }),
            )
            .unwrap();
        assert_eq!(ids(&older), ["b", "a"]);
        assert!(!older.has_older);
        assert!(storage.get_copy_history("missing", 1, None).is_err());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn recent_clip_previews_do_not_return_full_payloads() {
        let db_path = temp_db_path("recent_previews");
        let storage = ClipStorage::new(&db_path).unwrap();

        let long_text = vec![b'a'; 5000];
        storage
            .insert(
                &ClipItem {
                    content: long_text.clone(),
                    ..test_item("text", b"", 1, false, None)
                },
                100,
            )
            .unwrap();
        storage
            .insert(
                &ClipItem {
                    thumbnail: Some(b"thumbnail".to_vec()),
                    content_type: ContentType::Image,
                    ..test_item("image", b"full image payload", 2, false, None)
                },
                100,
            )
            .unwrap();

        let previews = storage.get_recent_clip_previews(10).unwrap();
        let text_preview = previews.iter().find(|item| item.id == "text").unwrap();
        let image_preview = previews.iter().find(|item| item.id == "image").unwrap();

        assert_eq!(4096, text_preview.preview_content.len());
        assert_eq!(&long_text[..4096], text_preview.preview_content.as_slice());
        assert!(image_preview.preview_content.is_empty());
        assert!(image_preview.image_version.is_some());
        assert_eq!(
            Some(b"thumbnail".to_vec()),
            storage.output_thumbnail("image").unwrap()
        );

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn preview_dimensions_come_from_original_or_annotated_blob_headers() {
        let storage = memory();
        let original = image::DynamicImage::new_rgb8(40, 20);
        let bytes = crate::clipboard::encode_png(&original).unwrap();
        let mut item = test_item("dimensions", &bytes, 1, false, None);
        item.content_type = ContentType::Image;
        item.label = Some("dims".into());
        storage.insert(&item, 10).unwrap();
        let check = |width: u32, height: u32| {
            let single = storage.get_preview_by_id("dimensions").unwrap().unwrap();
            assert_eq!(
                (single.image_width, single.image_height),
                (Some(width), Some(height))
            );
            let recent = storage.get_recent_clip_previews(10).unwrap();
            let listed = recent.iter().find(|item| item.id == "dimensions").unwrap();
            assert_eq!(
                (listed.image_width, listed.image_height),
                (Some(width), Some(height))
            );
            let found = storage.search_clip_previews("dims").unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(
                (found[0].image_width, found[0].image_height),
                (Some(width), Some(height))
            );
            let history = storage.get_copy_history("dimensions", 1, None).unwrap();
            assert_eq!(
                (history.items[0].image_width, history.items[0].image_height),
                (Some(width), Some(height))
            );
        };
        check(40, 20);
        let pixels = image::RgbaImage::new(30, 10);
        let annotation =
            crate::storage::annotations::Annotation::decode(annotation_body("{}", &pixels))
                .unwrap();
        storage
            .update_annotation("dimensions", Some(&annotation))
            .unwrap();
        check(30, 10);
    }

    #[test]
    #[ignore]
    fn search_latency_baseline() {
        let path = temp_db_path("search_latency");
        let storage = ClipStorage::new(&path).unwrap();
        let mut previous = 0;
        let now = crate::storage::current_timestamp();
        for total in [5000, 10_000] {
            let tx = storage.conn.unchecked_transaction().unwrap();
            for count in previous + 1..=total {
                let mut item = test_item(&format!("clip-{count}"), b"", count, false, None);
                item.copied_at = Some(now - (count % 4) as f64 * 86400.0);
                item.content_type = match count % 10 {
                    0 => ContentType::Image,
                    1 => ContentType::Files,
                    _ => ContentType::Text,
                };
                item.content = match item.content_type {
                    ContentType::Image => count.to_le_bytes().repeat(128),
                    ContentType::Files => {
                        encode_file_paths(&[format!("/reports/文件-{count}.txt")]).into_bytes()
                    }
                    ContentType::Text => format!(
                        "文件名{}needle-{count}中文",
                        "x".repeat(if count % 20 == 2 { 65536 } else { 256 })
                    )
                    .into_bytes(),
                };
                storage.insert_with_conn(&tx, &item, 10_000).unwrap();
            }
            tx.commit().unwrap();
            previous = total;
            measure_search(&storage, "original", total);
        }
        drop(storage);
        cleanup_db(&path);

        let path = temp_db_path("search_mixed");
        let storage = ClipStorage::new(&path).unwrap();
        let tx = storage.conn.unchecked_transaction().unwrap();
        for i in 1..=5000 {
            let text = mixed_text(i);
            let mut item = test_item(
                &format!("mixed-{i}"),
                text.as_bytes(),
                i as i64,
                i.is_multiple_of(25),
                None,
            );
            item.copied_at = Some(now - (i % 4) as f64 * 86400.0);
            item.source_app = Some(["微信", "Safari", "终端", "Notes", "Mail"][i % 5].into());
            if i % 5 == 1 {
                item.source_url = Some(format!("https://example.org/docs/{i}"));
            }
            if item.is_pinned {
                item.label = Some(format!("常用回复 {i}"));
            }
            storage.insert_with_conn(&tx, &item, 5000).unwrap();
        }
        tx.commit().unwrap();
        measure_search(&storage, "mixed", 5000);
        drop(storage);
        cleanup_db(&path);
    }

    fn mixed_text(i: usize) -> String {
        let lines = [
            "请确认中文版本的文件名和日期，再发给 Alex。",
            "git push origin main: Permission denied (publickey)\n请检查 SSH 配置。",
            "项目周报已更新，Review comments 在第二页。\n",
            "将 PDF 中的图片另存为 PNG，宽度 1280 px。\n",
            "测试环境返回 HTTP 403，等待管理员确认权限。\n",
            "会议笔记 Meeting notes：明天上午十点讨论交付时间。\n",
            "导出文件名包含客户编号，使用 UTF-8 编码。\n",
            "本月预算已确认，请查收附件 invoice.xlsx。\n",
        ];
        let line = lines[(i + i / 40) % lines.len()];
        let mut text = if i.is_multiple_of(1000) {
            line.repeat(200 * 1024 / line.len())
        } else if i.is_multiple_of(40) {
            line.repeat((5 + (i / 40) % 16) * 1024 / line.len())
        } else {
            line.chars().cycle().take(20 + (i * 137) % 460).collect()
        };
        if i.is_multiple_of(3) {
            text.push_str(&format!(" needle-{i}中文"));
        } else {
            text.push_str(&format!(" #{i}"));
        }
        text
    }

    fn measure_search(storage: &ClipStorage, dataset: &str, count: i64) {
        use std::time::Instant;

        assert_eq!(storage.usage().unwrap().total, count as usize);
        for query in [
            "中",
            "zz",
            "needle-99",
            "missing",
            "needle",
            "needle-99 中文",
            "wjm",
            "wenjianm",
            "昨天",
            "needle yesterday",
        ] {
            let mut total = Vec::new();
            let mut candidates = Vec::new();
            let mut previews = Vec::new();
            for _ in 0..20 {
                let start = Instant::now();
                let found = storage
                    .search_candidates(query, ClipFilter::All, None, false)
                    .unwrap();
                let ranked = start.elapsed();
                let result = storage.search_previews(found).unwrap();
                let elapsed = start.elapsed();
                assert!(result.len() <= 1001);
                total.push(elapsed.as_secs_f64() * 1000.0);
                candidates.push(ranked.as_secs_f64() * 1000.0);
                previews.push((elapsed - ranked).as_secs_f64() * 1000.0);
            }
            for samples in [&mut total, &mut candidates, &mut previews] {
                samples.sort_by(f64::total_cmp);
            }
            println!(
                "dataset={dataset} rows={count} query={query:?} p50={:.2}ms p95={:.2}ms candidates_p50={:.2}ms candidates_p95={:.2}ms previews_p50={:.2}ms previews_p95={:.2}ms",
                total[10], total[18], candidates[10], candidates[18], previews[10], previews[18]
            );
        }
    }

    #[test]
    fn merge_read_omits_original_images_but_keeps_text() {
        let path = temp_db_path("merge_read");
        let storage = ClipStorage::new(&path).unwrap();
        let image = ClipItem {
            content_type: ContentType::Image,
            ..test_item("image", &vec![7; 1_000_000], 1, false, None)
        };
        storage.insert(&image, 100).unwrap();
        storage
            .insert(&test_item("text", b"complete text", 2, false, None), 100)
            .unwrap();
        assert!(storage
            .get_for_merge("image", 100)
            .unwrap()
            .unwrap()
            .content
            .is_empty());
        assert_eq!(
            storage.get_for_merge("text", 100).unwrap().unwrap().content,
            b"complete text"
        );
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn search_returns_excerpt_around_a_late_match() {
        let path = temp_db_path("late_excerpt");
        let storage = ClipStorage::new(&path).unwrap();
        let content = format!("{}needle中", "a".repeat(5000));
        storage
            .insert(&test_item("late", content.as_bytes(), 1, false, None), 100)
            .unwrap();
        for query in ["needle", "中"] {
            let result = storage.search_clip_previews(query).unwrap();
            assert!(String::from_utf8_lossy(&result[0].preview_content).contains(query));
            assert!(result[0].preview_content.len() <= 2048);
            assert_eq!(result[0].content_bytes, content.len());
        }
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn detail_bounds_payloads_without_changing_stored_content() {
        let path = temp_db_path("detail_bounds");
        let storage = ClipStorage::new(&path).unwrap();
        let text = "中".repeat(400_000);
        storage
            .insert(&test_item("text", text.as_bytes(), 1, false, None), 100)
            .unwrap();
        let detail = storage.get_detail("text").unwrap().unwrap();
        assert!(detail.truncated);
        assert_eq!(detail.text.len(), 1024 * 1024 - 1);
        assert!(text.starts_with(&detail.text));
        assert_eq!(
            storage.get_by_id("text").unwrap().unwrap().content,
            text.as_bytes()
        );
        storage
            .insert(&test_item("small", b"complete", 2, false, None), 100)
            .unwrap();
        assert!(!storage.get_detail("small").unwrap().unwrap().truncated);
        assert_eq!(
            storage.get_detail("small").unwrap().unwrap().text,
            "complete"
        );
        let image = ClipItem {
            content_type: ContentType::Image,
            ..test_item("image", b"image bytes", 3, false, None)
        };
        storage.insert(&image, 100).unwrap();
        assert!(storage
            .get_detail("image")
            .unwrap()
            .unwrap()
            .image_version
            .is_some());
        storage
            .conn
            .execute(
                "UPDATE clips SET content = zeroblob(?1) WHERE id = 'image'",
                [16 * 1024 * 1024 + 1],
            )
            .unwrap();
        assert!(storage.get_detail("image").unwrap_err().contains("16 MiB"));
        assert!(storage.get_detail("missing").unwrap().is_none());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn sql_filters_recent_pagination_and_search_by_category() {
        let db_path = temp_db_path("sql_filters");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("t1", b"plain note alpha", 1, false, None), 100)
            .unwrap();
        storage
            .insert(
                &test_item(
                    "url1",
                    b"  https://example.com/alpha?x=1&y=2\n",
                    2,
                    false,
                    None,
                ),
                100,
            )
            .unwrap();
        storage
            .insert(
                &test_item(
                    "url-multi",
                    b"https://example.com extra words",
                    3,
                    false,
                    None,
                ),
                100,
            )
            .unwrap();
        storage
            .insert(&test_item("url-bare", b"https://", 4, false, None), 100)
            .unwrap();
        storage
            .insert(
                &test_item("url2", b"HTTPS://CLIPLEAF.APP/alpha", 5, false, None),
                100,
            )
            .unwrap();
        storage
            .insert(
                &ClipItem {
                    content_type: ContentType::Image,
                    label: Some("alpha shot".into()),
                    ..test_item("img1", b"png", 6, false, None)
                },
                100,
            )
            .unwrap();
        storage
            .insert(
                &ClipItem {
                    content_type: ContentType::Files,
                    ..test_item(
                        "file1",
                        encode_file_paths(&["/tmp/alpha.pdf".into()]).as_bytes(),
                        7,
                        false,
                        None,
                    )
                },
                100,
            )
            .unwrap();

        let page1 = storage
            .get_recent_clip_previews_page(1, None, ClipFilter::Link, None)
            .unwrap()
            .items;
        assert_eq!(page1.len(), 1);
        assert_eq!(page1[0].id, "url2");
        let page2 = storage
            .get_recent_clip_previews_page(
                10,
                Some((page1[0].timestamp, &page1[0].id)),
                ClipFilter::Link,
                None,
            )
            .unwrap()
            .items;
        assert_eq!(
            page2.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["url1"]
        );

        assert_eq!(
            storage
                .get_recent_clip_previews_filtered(10, None, ClipFilter::Image, None)
                .unwrap()
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            vec!["img1"]
        );
        assert_eq!(
            storage
                .get_recent_clip_previews_filtered(10, None, ClipFilter::Files, None)
                .unwrap()
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            vec!["file1"]
        );

        let fts_links = storage
            .search_clip_previews_filtered("alpha", ClipFilter::Link, None, false)
            .unwrap();
        assert_eq!(
            fts_links.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["url2", "url1"]
        );
        let like_images = storage
            .search_clip_previews_filtered("al", ClipFilter::Image, None, false)
            .unwrap();
        assert_eq!(
            like_images
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            vec!["img1"]
        );

        storage
            .conn
            .execute(
                "UPDATE clips SET source_app = 'Safari' WHERE id IN ('url1', 't1')",
                [],
            )
            .unwrap();
        let safari = Some("Safari");
        let recent = storage
            .get_recent_clip_previews_page(1, None, ClipFilter::All, safari)
            .unwrap()
            .items;
        assert_eq!(recent[0].id, "url1");
        let older = storage
            .get_recent_clip_previews_page(
                1,
                Some((recent[0].timestamp, &recent[0].id)),
                ClipFilter::All,
                safari,
            )
            .unwrap()
            .items;
        assert_eq!(older[0].id, "t1");
        for query in ["al", "alpha"] {
            let hits = storage
                .search_clip_previews_filtered(query, ClipFilter::Link, safari, false)
                .unwrap();
            assert_eq!(
                hits.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
                ["url1"]
            );
        }

        let long_url = format!("https://example.com/{}/tailneedle", "segment".repeat(40));
        storage
            .insert(
                &test_item("url-long", long_url.as_bytes(), 8, false, None),
                100,
            )
            .unwrap();
        let tail_hits = storage
            .search_clip_previews_filtered("tailneedle", ClipFilter::All, None, false)
            .unwrap();
        assert_eq!(tail_hits.len(), 1);
        assert!(!tail_hits[0].preview_content.starts_with(b"https://"));
        assert!(tail_hits[0].is_link);
        assert!(!storage
            .search_clip_previews_filtered("alpha", ClipFilter::All, None, false)
            .unwrap()
            .iter()
            .find(|item| item.id == "url-multi" || item.id == "t1")
            .is_some_and(|item| item.is_link));

        storage.batch_update_pin(&["t1".into()], true, 100).unwrap();
        for query in ["al", "alpha"] {
            let matches = storage
                .search_clip_previews_filtered(query, ClipFilter::All, None, true)
                .unwrap();
            assert_eq!(
                matches
                    .iter()
                    .map(|item| item.id.as_str())
                    .collect::<Vec<_>>(),
                ["t1"]
            );
        }
        drop(storage);
        cleanup_db(&db_path);
    }
}
