use std::io::Write;
use std::path::Path;

use rusqlite::{params, OptionalExtension, Result};

use super::{
    current_timestamp, hash_bytes, normalize_label, ClipItem, ClipStorage, ContentType,
    ExportedClip, FavoritesFile, FAVORITES_FILE_VERSION,
};

impl FavoritesFile {
    fn encode(items: Vec<ClipItem>) -> Result<Self> {
        use data_encoding::BASE64;

        let items = items
            .into_iter()
            .map(|item| {
                let content = match item.content_type {
                    ContentType::Image => BASE64.encode(&item.content),
                    ContentType::Text | ContentType::Files => String::from_utf8(item.content)
                        .map_err(|e| {
                            rusqlite::Error::FromSqlConversionFailure(
                                1,
                                rusqlite::types::Type::Blob,
                                Box::new(e),
                            )
                        })?,
                };
                Ok(ExportedClip {
                    local_only: item.local_only == Some(true),
                    content_type: item.content_type.as_db_value().to_string(),
                    content,
                    thumbnail: item.thumbnail.map(|bytes| BASE64.encode(&bytes)),
                    label: item.label,
                    html: item.html,
                    original_text: item.original_text,
                    copied_at: item.copied_at,
                    source_url: item.source_url,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            version: FAVORITES_FILE_VERSION,
            items,
        })
    }

    pub(crate) fn write(items: Vec<ClipItem>, path: &Path) -> std::result::Result<(), String> {
        let file = Self::encode(items).map_err(|e| e.to_string())?;
        let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        let file_name = path
            .file_name()
            .ok_or_else(|| format!("{} is not a file path", path.display()))?;
        let mut temp_name = std::ffi::OsString::from(".");
        temp_name.push(file_name);
        temp_name.push(format!(".{}.tmp", uuid::Uuid::new_v4()));
        let temp_path = path.with_file_name(temp_name);
        let written = (|| -> std::io::Result<()> {
            let mut temp = std::fs::File::create_new(&temp_path)?;
            temp.write_all(&json)?;
            temp.sync_all()?;
            std::fs::rename(&temp_path, path)
        })();
        if let Err(error) = written {
            if let Err(cleanup_error) = std::fs::remove_file(&temp_path) {
                if cleanup_error.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("Failed to remove {}: {cleanup_error}", temp_path.display());
                }
            }
            return Err(format!("Failed to write {}: {error}", path.display()));
        }
        Ok(())
    }

    pub(crate) fn decode(self) -> std::result::Result<Vec<(ClipItem, String)>, String> {
        use data_encoding::BASE64;

        if self.version != FAVORITES_FILE_VERSION {
            return Err(format!(
                "Unsupported favorites file version {}",
                self.version
            ));
        }
        self.items
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let invalid = |reason: String| format!("Item {}: {reason}", index + 1);
                if item
                    .source_url
                    .as_deref()
                    .is_some_and(|url| !crate::links::is_source_url(url))
                {
                    return Err(invalid("invalid source URL".into()));
                }
                let label = normalize_label(item.label);
                let local_only = item.local_only
                    || super::sync::private_label(label.as_deref())
                    || (item.content_type != "image"
                        && crate::secrets::contains_secret(
                            &item.content,
                            item.original_text.as_deref(),
                        ));
                let (content_type, content) = match item.content_type.as_str() {
                    "text" => (ContentType::Text, item.content.into_bytes()),
                    "files" => {
                        serde_json::from_str::<Vec<String>>(&item.content).map_err(|e| {
                            invalid(format!("file list is not a JSON string array: {e}"))
                        })?;
                        (ContentType::Files, item.content.into_bytes())
                    }
                    "image" => {
                        let image = BASE64
                            .decode(item.content.as_bytes())
                            .map_err(|e| invalid(format!("image is not valid base64: {e}")))?;
                        image::load_from_memory(&image)
                            .map_err(|e| invalid(format!("image cannot be decoded: {e}")))?;
                        (ContentType::Image, image)
                    }
                    other => return Err(invalid(format!("unknown content type {other}"))),
                };
                let thumbnail = item
                    .thumbnail
                    .map(|value| BASE64.decode(value.as_bytes()))
                    .transpose()
                    .map_err(|e| invalid(format!("thumbnail is not valid base64: {e}")))?;
                if let Some(thumbnail) = &thumbnail {
                    image::load_from_memory(thumbnail)
                        .map_err(|e| invalid(format!("thumbnail cannot be decoded: {e}")))?;
                }
                if item.original_text.is_some()
                    && (content_type != ContentType::Text || item.html.is_some())
                {
                    return Err(invalid(
                        "only cleaned plain text can have an original".into(),
                    ));
                }
                let hash = hash_bytes(&content);
                Ok((
                    ClipItem {
                        annotation: None,
                        id: uuid::Uuid::new_v4().to_string(),
                        content_type,
                        content,
                        thumbnail,
                        timestamp: current_timestamp(),
                        copied_at: item.copied_at,
                        source_url: item.source_url,
                        local_only: Some(local_only),
                        is_pinned: true,
                        pin_order: None,
                        label,
                        source_app: Some("ClipLeaf".into()),
                        html: item.html,
                        original_text: item.original_text,
                    },
                    hash,
                ))
            })
            .collect()
    }
}

impl ClipStorage {
    pub(crate) fn pinned_for_export(&self) -> Result<(Vec<ClipItem>, usize)> {
        let mut stmt = self.conn.prepare(
            "SELECT id, output_image, output_thumbnail, content_type, timestamp, is_pinned,
                    pin_order, label, source_app, html, original_text, copied_at, source_url,
                    local_only, content_type='files' AND remote_files IS NOT NULL
             FROM clip_outputs WHERE is_pinned = 1
             ORDER BY pin_order IS NULL, pin_order, timestamp DESC",
        )?;
        let mut rows = stmt.query([])?;
        let mut items = Vec::new();
        let mut skipped = 0;
        while let Some(row) = rows.next()? {
            if row.get::<_, bool>(14)? {
                skipped += 1;
            } else {
                items.push(Self::raw_item(row)?);
            }
        }
        Ok((items, skipped))
    }

    #[cfg(test)]
    pub fn export_pinned_to(&self, path: &Path) -> std::result::Result<(usize, usize), String> {
        let (items, skipped) = self.pinned_for_export().map_err(|e| e.to_string())?;
        let count = items.len();
        FavoritesFile::write(items, path)?;
        Ok((count, skipped))
    }

    #[cfg(test)]
    pub fn export_pinned(&self) -> Result<FavoritesFile> {
        FavoritesFile::encode(self.pinned_for_export()?.0)
    }

    #[cfg(test)]
    pub fn import_pinned(
        &self,
        file: FavoritesFile,
    ) -> std::result::Result<(usize, usize), String> {
        self.import_items(file.decode()?)
    }

    pub(crate) fn import_items(
        &self,
        decoded: Vec<(ClipItem, String)>,
    ) -> std::result::Result<(usize, usize), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        let mut imported = 0;
        let mut skipped = 0;
        for (mut item, content_hash) in decoded {
            let existing: Option<(String, bool)> = tx
                .query_row(
                    "SELECT id, is_pinned FROM clips
                     WHERE remote_files IS NULL AND content_hash = ?1 AND content_type = ?2
                       AND (label IS ?3 OR (is_pinned = 0 AND label IS NULL))
                       AND (html IS ?4 OR (is_pinned = 0 AND html IS NULL))
                       AND (original_text IS ?5 OR (is_pinned = 0 AND original_text IS NULL))
                     ORDER BY is_pinned DESC, timestamp DESC LIMIT 1",
                    params![
                        content_hash,
                        item.content_type.as_db_value(),
                        item.label,
                        item.html,
                        item.original_text
                    ],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if matches!(existing, Some((_, true))) {
                skipped += 1;
                continue;
            }
            let pin_order = self
                .first_pin_position(&tx, 1, false)
                .map_err(|e| e.to_string())?;
            let imported_id = match existing {
                Some((id, _)) => {
                    tx.execute(
                        "UPDATE clips SET is_pinned = 1, pin_order = ?1, label = COALESCE(label, ?2),
                                original_text = COALESCE(original_text, ?5),
                                html = CASE WHEN COALESCE(original_text, ?5) IS NULL THEN COALESCE(html, ?3) END,
                                thumbnail = COALESCE(thumbnail, ?4),
                                copied_at = COALESCE(?7, copied_at),
                                source_url = COALESCE(?8, source_url),
                                local_only = local_only IS 1 OR ?9
                         WHERE id = ?6",
                        params![
                            pin_order,
                            item.label,
                            item.html,
                            item.thumbnail,
                            item.original_text,
                            id,
                            item.copied_at,
                            item.source_url,
                            item.local_only,
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                    Self::sync_fts_for_clip_id_with_conn(&tx, &id).map_err(|e| e.to_string())?;
                    id
                }
                None => {
                    item.pin_order = Some(pin_order);
                    Self::insert_row(&tx, &item, &content_hash).map_err(|e| e.to_string())?;
                    item.id
                }
            };
            if self.paired {
                super::sync::stamp_local(&tx, &imported_id, super::sync::Change::Create)
                    .map_err(|e| e.to_string())?;
            }
            imported += 1;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok((imported, skipped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::*;
    use std::fs;
    use uuid::Uuid;

    fn tiny_png() -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(2, 2)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn favorites_export_and_import_round_trip_and_skip_duplicates() {
        let source_root = std::env::temp_dir().join(format!("clipleaf-export-{}", Uuid::new_v4()));
        let target_root = std::env::temp_dir().join(format!("clipleaf-import-{}", Uuid::new_v4()));
        fs::create_dir(&source_root).unwrap();
        fs::create_dir(&target_root).unwrap();
        let source = ClipStorage::new(&source_root.join("clipleaf.db")).unwrap();
        let mut first = test_item("saved", b"https://example.org/article", 1, true, Some(1));
        first.original_text = Some("https://example.org/article?utm_source=mail".into());
        first.label = Some("label".into());
        first.local_only = Some(true);
        first.copied_at = Some(0.375);
        first.source_url = Some("https://example.org/posts".into());
        source.insert(&first, 10).unwrap();
        let mut files = test_item("files", br#"["/a.txt","/b c.txt"]"#, 2, true, Some(5));
        files.content_type = ContentType::Files;
        source.insert(&files, 10).unwrap();
        let mut image = test_item("image", &tiny_png(), 3, true, Some(6));
        image.content_type = ContentType::Image;
        image.thumbnail = Some(tiny_png());
        image.local_only = Some(true);
        image.copied_at = Some(2.625);
        image.source_url = first.source_url.clone();
        source.insert(&image, 10).unwrap();
        let mut rich = test_item("rich", b"rich favorite", 4, true, Some(7));
        rich.html = Some("<b>rich favorite</b>".into());
        source.insert(&rich, 10).unwrap();
        source
            .insert(&test_item("history", b"not pinned", 5, false, None), 10)
            .unwrap();

        let export_path = source_root.join("favorites.json");
        fs::write(&export_path, b"previous backup").unwrap();
        assert_eq!((4, 0), source.export_pinned_to(&export_path).unwrap());
        let json = fs::read(&export_path).unwrap();
        let exported: FavoritesFile = serde_json::from_slice(&json).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&json).unwrap()["items"][0]["localOnly"],
            true
        );
        assert_eq!("https://example.org/article", exported.items[0].content);
        assert_eq!(Some("label".to_string()), exported.items[0].label);
        assert!(!fs::read_dir(&source_root).unwrap().any(|entry| entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")));

        let target = ClipStorage::new(&target_root.join("clipleaf.db")).unwrap();
        target
            .insert(
                &test_item("existing", b"https://example.org/article", 1, false, None),
                10,
            )
            .unwrap();
        target
            .insert(&test_item("plain", b"rich favorite", 2, false, None), 10)
            .unwrap();
        let (imported, skipped) = target
            .import_pinned(serde_json::from_slice(&json).unwrap())
            .unwrap();
        assert_eq!((4, 0), (imported, skipped));
        assert_eq!(
            target.get_by_id("existing").unwrap().unwrap().original_text,
            first.original_text
        );
        let pinned = target.get_pinned_clip_previews(10).unwrap();
        assert_eq!(4, pinned.len());
        assert!(pinned.iter().any(|item| item.id == "existing"));
        let restored_image = pinned
            .iter()
            .find(|item| item.content_type == ContentType::Image)
            .unwrap();
        assert_eq!(
            Some(tiny_png()),
            target.output_thumbnail(&restored_image.id).unwrap()
        );
        assert_eq!(restored_image.copied_at, image.copied_at);
        assert_eq!(restored_image.source_url, image.source_url);
        assert_eq!(
            target
                .get_by_id(&restored_image.id)
                .unwrap()
                .unwrap()
                .local_only,
            Some(true)
        );
        let merged = target.get_by_id("existing").unwrap().unwrap();
        assert_eq!(merged.local_only, Some(true));
        assert_eq!(merged.copied_at, first.copied_at);
        assert_eq!(merged.source_url, first.source_url);
        let merged_html: Option<String> = target
            .conn
            .query_row("SELECT html FROM clips WHERE id = 'plain'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(Some("<b>rich favorite</b>".to_string()), merged_html);
        assert_eq!(1, target.search_clip_previews("b c.txt").unwrap().len());

        let (imported, skipped) = target
            .import_pinned(serde_json::from_slice(&json).unwrap())
            .unwrap();
        assert_eq!((0, 4), (imported, skipped));

        drop(source);
        drop(target);
        fs::remove_dir_all(&source_root).unwrap();
        fs::remove_dir_all(&target_root).unwrap();
    }

    #[test]
    fn imports_legacy_favorites_and_rechecks_secrets_even_with_local_only_false() {
        let path = temp_db_path("old_favorites");
        let storage = ClipStorage::new(&path).unwrap();
        let secret = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        let signed_url = format!("https://example.org/?id={secret}");
        let file = serde_json::json!({"version": 1, "items": [
            {"contentType": "text", "content": "old", "html": secret},
            {"contentType": "text", "content": "page", "sourceUrl": signed_url},
            {"contentType": "text", "content": "cleaned", "originalText": secret},
            {"contentType": "text", "content": secret, "localOnly": false}
        ]});
        storage
            .import_pinned(serde_json::from_value(file).unwrap())
            .unwrap();
        let pinned = storage.get_pinned_clip_previews(-1).unwrap();
        assert_eq!(pinned.len(), 4);
        for (preview, local_only) in pinned.iter().zip([false, false, true, true]) {
            let item = storage.get_by_id(&preview.id).unwrap().unwrap();
            assert_eq!(item.copied_at, None);
            assert_eq!(item.local_only, Some(local_only));
        }
        assert!(pinned[0].has_html);
        assert_eq!(pinned[1].source_url.as_deref(), Some(signed_url.as_str()));
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn import_preserves_distinct_favorites_with_identical_text() {
        let path = temp_db_path("favorites_labels");
        let storage = ClipStorage::new(&path).unwrap();
        storage
            .create_pinned_text("hello", Some("A".into()))
            .unwrap();
        storage
            .create_pinned_text("hello", Some("B".into()))
            .unwrap();
        let file = storage.export_pinned().unwrap();
        storage
            .batch_delete(
                &storage
                    .get_pinned_clip_previews(-1)
                    .unwrap()
                    .into_iter()
                    .map(|item| item.id)
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        assert_eq!(storage.import_pinned(file).unwrap(), (2, 0));
        assert_eq!(
            storage
                .import_pinned(storage.export_pinned().unwrap())
                .unwrap(),
            (0, 2)
        );
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn favorites_import_rejects_invalid_files_without_writing() {
        let root = std::env::temp_dir().join(format!("clipleaf-import-bad-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let storage = ClipStorage::new(&root.join("clipleaf.db")).unwrap();
        let file = |content_type: &str, content: &str| FavoritesFile {
            version: FAVORITES_FILE_VERSION,
            items: vec![
                ExportedClip {
                    local_only: false,
                    content_type: "text".into(),
                    content: "valid".into(),
                    thumbnail: None,
                    label: None,
                    html: None,
                    original_text: None,
                    copied_at: None,
                    source_url: None,
                },
                ExportedClip {
                    local_only: false,
                    content_type: content_type.into(),
                    content: content.into(),
                    thumbnail: None,
                    label: None,
                    html: None,
                    original_text: None,
                    copied_at: None,
                    source_url: None,
                },
            ],
        };
        for (content_type, content) in [
            ("files", "/a.txt\n/b.txt"),
            ("image", "not base64!"),
            ("image", "iVBORw=="),
            ("video", "x"),
        ] {
            assert!(storage.import_pinned(file(content_type, content)).is_err());
        }
        assert!(storage
            .import_pinned(FavoritesFile {
                version: FAVORITES_FILE_VERSION + 1,
                items: Vec::new(),
            })
            .is_err());
        assert!(storage.get_pinned_clip_previews(10).unwrap().is_empty());
        drop(storage);
        fs::remove_dir_all(&root).unwrap();
    }
}
