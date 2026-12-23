use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{
    functions::FunctionFlags, params, Connection, OpenFlags, OptionalExtension, Result,
};

use super::maintenance::directory_bytes;
use super::received::{directory, valid_id};
use super::{io_to_rusqlite_error, string_to_rusqlite_error, ClipStorage, ImageCleanup};

const DAYS: [u16; 4] = [7, 30, 90, 0];
const BATCH_IMAGES: usize = 64;
const BATCH_BYTES: u64 = 8 * 1024 * 1024;
const IMAGE_SIZES: &str = "
    SELECT c.id, c.timestamp, c.is_pinned, c.label,
           octet_length(c.content) + coalesce(octet_length(c.thumbnail), 0)
           + coalesce(octet_length(a.document) + octet_length(a.png) + octet_length(a.preview), 0)
           + coalesce(octet_length(t.body) + octet_length(t.lines), 0)
           + coalesce(octet_length(q.body), 0) AS bytes
    FROM clips c
    LEFT JOIN annotations a ON a.clip_id = c.id
    LEFT JOIN image_qr q ON q.clip_id = c.id
    LEFT JOIN image_text t ON t.clip_id = c.id
    WHERE c.content_type = 'image'";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CleanupSelection {
    id: String,
    image_version: String,
    timestamp: String,
    label: Option<String>,
    bytes: u64,
}

#[tauri::command]
pub async fn image_cleanup_previews(
    app: tauri::AppHandle,
    older_than_days: u16,
) -> Result<Vec<CleanupSelection>, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<crate::AppState>();
        let _migration = state.settings_write_lock.lock().unwrap();
        ClipStorage::read(&state.storage, |storage| {
            storage.cleanup_previews(older_than_days, super::current_timestamp())
        })
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn cutoff(days: u16, now: f64) -> Result<Option<f64>> {
    if !DAYS.contains(&days) {
        return Err(string_to_rusqlite_error(
            "Invalid image cleanup period".into(),
        ));
    }
    Ok((days != 0).then(|| now - f64::from(days) * 86400.))
}

fn output_bytes(root: Option<&Path>, id: &str) -> Result<u64> {
    let Some(root) = root.filter(|_| valid_id(id)) else {
        return Ok(0);
    };
    let path = root.join(id);
    if !directory(root).map_err(io_to_rusqlite_error)?
        || !directory(&path).map_err(io_to_rusqlite_error)?
    {
        return Ok(0);
    }
    directory_bytes(&path).map_err(io_to_rusqlite_error)
}

impl ClipStorage {
    fn register_output_bytes(&self) -> Result<()> {
        let root = self.output_root.clone();
        self.conn.create_scalar_function(
            "output_bytes",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DIRECTONLY,
            move |ctx| output_bytes(root.as_deref(), ctx.get_raw(0).as_str()?),
        )
    }

    pub(super) fn image_bytes(&self) -> Result<u64> {
        self.conn.query_row(
            &format!("SELECT coalesce(sum(bytes), 0) FROM ({IMAGE_SIZES})"),
            [],
            |row| row.get(0),
        )
    }

    pub(crate) fn image_cleanup_options(&self, now: f64) -> Result<Vec<ImageCleanup>> {
        self.register_output_bytes()?;
        let mut stmt = self.conn.prepare(&format!(
            "WITH images AS MATERIALIZED (
                SELECT timestamp, bytes + output_bytes(id) AS size
                FROM ({IMAGE_SIZES}) WHERE is_pinned = 0
             )
             SELECT d.value, count(i.size), coalesce(sum(i.size), 0)
             FROM json_each(?1) d LEFT JOIN images i
               ON d.value = 0 OR i.timestamp < ?2 - d.value * 86400
             GROUP BY d.key ORDER BY d.key"
        ))?;
        let rows = stmt.query_map(params![serde_json::to_string(&DAYS).unwrap(), now], |row| {
            Ok(ImageCleanup {
                older_than_days: row.get(0)?,
                images: row.get(1)?,
                bytes: row.get(2)?,
            })
        })?;
        rows.collect()
    }

    pub(crate) fn cleanup_previews(&self, days: u16, now: f64) -> Result<Vec<CleanupSelection>> {
        let cutoff = cutoff(days, now)?;
        super::schema::create_output_view(&self.conn)?;
        self.register_output_bytes()?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT i.id, v.image_version, printf('%!.17g',i.timestamp), i.bytes + output_bytes(i.id), i.label
             FROM ({IMAGE_SIZES}) i JOIN clip_outputs v ON i.id=v.id
             WHERE i.is_pinned=0 AND (?1 IS NULL OR i.timestamp < ?1)
             ORDER BY i.timestamp DESC, i.id DESC"
        ))?;
        let rows = stmt.query_map([cutoff], |row| {
            Ok(CleanupSelection {
                id: row.get(0)?,
                image_version: row.get(1)?,
                timestamp: row.get(2)?,
                bytes: row.get(3)?,
                label: row.get(4)?,
            })
        })?;
        rows.collect()
    }

    pub(crate) fn clean_images(
        storage: &Mutex<Self>,
        older_than_days: u16,
        now: f64,
        removed: &mut Vec<String>,
        selected: &[CleanupSelection],
    ) -> Result<(ImageCleanup, bool)> {
        let cutoff = cutoff(older_than_days, now)?;
        let mut seen = HashSet::new();
        if selected.iter().any(|entry| !seen.insert(&entry.id)) {
            return Err(string_to_rusqlite_error("Duplicate cleanup image".into()));
        }
        let mut bytes = 0;
        let mut ids = selected.iter();
        while !ids.as_slice().is_empty() {
            let db = storage.lock().unwrap();
            bytes += db.clean_image_batch(&mut ids, cutoff, removed)?;
        }
        let path = {
            let db = storage.lock().unwrap();
            if removed.is_empty() {
                db.reclaim_space(true);
            }
            db.conn.path().map(str::to_owned)
        };
        let truncated = if let Some(path) = path.filter(|p| !p.is_empty()) {
            let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            conn.busy_timeout(std::time::Duration::from_millis(100))?;
            Self::truncate_wal(&conn)?
        } else {
            true
        };
        Ok((
            ImageCleanup {
                older_than_days,
                images: removed.len(),
                bytes,
            },
            truncated,
        ))
    }

    fn clean_image_batch(
        &self,
        candidates: &mut std::slice::Iter<'_, CleanupSelection>,
        cutoff: Option<f64>,
        removed: &mut Vec<String>,
    ) -> Result<u64> {
        let tx = self.conn.unchecked_transaction()?;
        let mut batch = Vec::new();
        let mut bytes = 0u64;
        {
            let mut stmt = tx.prepare_cached(&format!(
                "{IMAGE_SIZES} AND c.id=?1 AND c.is_pinned=0 AND (?2 IS NULL OR c.timestamp < ?2)
                 AND printf('%!.17g',c.timestamp)=?3
                 AND (SELECT image_version FROM clip_outputs WHERE id=c.id)=?4 AND c.label IS ?5"
            ))?;
            for item in candidates.take(BATCH_IMAGES) {
                let id = &item.id;
                let size = stmt
                    .query_row(
                        params![id, cutoff, item.timestamp, item.image_version, item.label],
                        |row| row.get::<_, u64>("bytes"),
                    )
                    .optional()?;
                if let Some(size) = size {
                    bytes += size + output_bytes(self.output_root.as_deref(), id)?;
                    batch.push(id.clone());
                    if bytes >= BATCH_BYTES {
                        break;
                    }
                }
            }
        }
        if batch.is_empty() {
            return Ok(0);
        }
        self.clear_local_rows(&tx, &batch)?;
        tx.commit()?;
        let start = removed.len();
        removed.extend(batch);
        self.discard_files();
        self.reclaim_space(true);
        for id in &removed[start..] {
            bytes = bytes
                .checked_sub(output_bytes(self.output_root.as_deref(), id)?)
                .ok_or_else(|| {
                    string_to_rusqlite_error("Image files changed during cleanup".into())
                })?;
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::annotations::Annotation;
    use crate::storage::test_support::*;
    use crate::storage::{ClipItem, ContentType};
    use std::fs;
    use uuid::Uuid;

    const NOW: f64 = 10_000_000.5;

    fn image(id: &str, bytes: &[u8]) -> ClipItem {
        ClipItem {
            content_type: ContentType::Image,
            ..test_item(id, bytes, 1, false, None)
        }
    }

    fn preview(storage: &Mutex<ClipStorage>) -> Vec<CleanupSelection> {
        ClipStorage::read(storage, |db| db.cleanup_previews(0, NOW)).unwrap()
    }

    #[test]
    fn cleanup_respects_selection_and_skips_changed_items() {
        let db = memory();
        for id in ["delete", "keep", "pinned", "used", "edited", "labeled"] {
            db.insert(&image(id, id.as_bytes()), 100).unwrap();
        }
        let mut selected = db.cleanup_previews(0, NOW).unwrap();
        selected.retain(|item| item.id != "keep");
        db.set_clip_label("labeled", Some("important".into()))
            .unwrap();
        db.conn
            .execute("UPDATE clips SET timestamp=timestamp+1 WHERE id='used'", [])
            .unwrap();
        db.conn
            .execute("UPDATE clips SET is_pinned=1 WHERE id='pinned'", [])
            .unwrap();
        db.conn
            .execute(
                "UPDATE clips SET content_hash='changed' WHERE id='edited'",
                [],
            )
            .unwrap();
        db.insert(&image("new", b"new"), 100).unwrap();
        let storage = Mutex::new(db);
        let mut removed = Vec::new();
        ClipStorage::clean_images(&storage, 0, NOW, &mut removed, &selected).unwrap();
        assert_eq!(removed, ["delete"]);
        assert_eq!(storage.lock().unwrap().usage().unwrap().images, 6);
    }

    #[test]
    fn options_and_cleanup_use_strict_last_use_cutoffs_and_keep_other_records() {
        for (days, count) in [(7, 5), (30, 3), (90, 1), (0, 7)] {
            let db = memory();
            for (i, age) in [7., 7.000001, 30., 30.000001, 90., 90.000001, 0.]
                .into_iter()
                .enumerate()
            {
                let id = i.to_string();
                db.insert(&image(&id, id.as_bytes()), 100).unwrap();
                db.touch_timestamps(&[id], NOW - age * 86400.).unwrap();
            }
            let mut favorite = image("favorite", b"pinned");
            favorite.is_pinned = true;
            favorite.pin_order = Some(1);
            db.insert(&favorite, 100).unwrap();
            db.insert(&test_item("text", b"hello", 1, false, None), 100)
                .unwrap();
            db.insert(
                &test_item("link", b"https://example.com", 1, false, None),
                100,
            )
            .unwrap();
            let mut files = test_item("files", br#"["photo.png"]"#, 1, false, None);
            files.content_type = ContentType::Files;
            db.insert(&files, 100).unwrap();

            assert_eq!(db.usage().unwrap().image_bytes, 13);
            let options = db.image_cleanup_options(NOW).unwrap();
            assert_eq!(
                options
                    .iter()
                    .map(|o| (o.older_than_days, o.images, o.bytes))
                    .collect::<Vec<_>>(),
                [(7, 5, 5), (30, 3, 3), (90, 1, 1), (0, 7, 7)]
            );
            let storage = Mutex::new(db);
            let mut removed = Vec::new();
            assert!(
                ClipStorage::clean_images(&storage, 1, NOW, &mut removed, &preview(&storage))
                    .is_err()
            );
            let (result, _) =
                ClipStorage::clean_images(&storage, days, NOW, &mut removed, &preview(&storage))
                    .unwrap();
            assert_eq!(result.images, count);
            assert_eq!(result.bytes, count as u64);
            let db = storage.into_inner().unwrap();
            for id in ["favorite", "text", "link", "files"] {
                assert!(db.get_by_id(id).unwrap().is_some());
            }
            assert_eq!(db.usage().unwrap().images, 8 - count);
            assert_eq!(db.get_by_id("6").unwrap().is_none(), days == 0);
        }
    }

    #[test]
    fn counts_and_removes_image_data_search_rows_and_generated_files() {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        let mut db = ClipStorage::new(&root.join(crate::identity::DATABASE_FILE)).unwrap();
        db.attach_outputs(root.clone()).unwrap();
        let id = Uuid::new_v4().to_string();
        let mut item = image(&id, b"original");
        item.thumbnail = Some(b"thumb".to_vec());
        db.insert(&item, 100).unwrap();
        let document = r#"{"text":"标注"}"#;
        let annotation =
            Annotation::decode(annotation_body(document, &image::RgbaImage::new(1, 1))).unwrap();
        db.update_annotation(&id, Some(&annotation)).unwrap();
        seed_image_text(&db, &id);
        db.conn
            .execute("INSERT INTO image_qr VALUES(?1,'code',0)", [&id])
            .unwrap();
        let file = db.write_output(&id, "image.png", b"export").unwrap();
        db.write_output(&id, "image.jpg", b"jpeg").unwrap();
        let text_id = Uuid::new_v4().to_string();
        db.insert(&test_item(&text_id, b"text", 2, false, None), 100)
            .unwrap();
        db.write_output(&text_id, "text.txt", b"text").unwrap();
        let image_bytes = (b"original".len()
            + b"thumb".len()
            + document.len()
            + annotation.png.len()
            + annotation.thumbnail.len()
            + "code".len()
            + "classified".len()
            + r#"[{"text":"classified","segments":[]}]"#.len()) as u64;
        let bytes = image_bytes + 10;
        let storage = Mutex::new(db);
        let usage = ClipStorage::read(&storage, ClipStorage::usage).unwrap();
        assert_eq!(usage.image_bytes, image_bytes);
        assert_eq!(usage.export_bytes, 14);
        assert_eq!(usage.received_bytes, 0);
        assert!(usage.database_bytes >= image_bytes);
        let options = ClipStorage::read(&storage, |db| db.image_cleanup_options(NOW)).unwrap();
        assert!(options.iter().all(|o| o.images == 1 && o.bytes == bytes));
        let (result, _) =
            ClipStorage::clean_images(&storage, 0, NOW, &mut Vec::new(), &preview(&storage))
                .unwrap();
        assert_eq!(result, options[3]);
        let db = storage.into_inner().unwrap();
        assert!(db.qr_result(&id).unwrap().is_none());
        assert_eq!(image_text_counts(&db, &id), (0, 0));
        assert!(Annotation::load(&db.conn, &id).unwrap().is_none());
        assert!(!file.parent().unwrap().exists());
        assert_eq!(db.usage().unwrap().image_bytes, 0);
        assert_eq!(db.usage().unwrap().export_bytes, 4);
        let empty = db.image_cleanup_options(NOW).unwrap();
        assert_eq!(empty.len(), 4);
        assert!(empty.iter().all(|o| o.images == 0 && o.bytes == 0));
        drop(db);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn busy_wal_can_be_truncated_by_retrying_with_no_images_left() {
        let path = temp_db_path("image_cleanup_busy");
        let db = ClipStorage::new(&path).unwrap();
        db.insert(&image("photo", b"photo"), 100).unwrap();
        let reader = db.read_snapshot().unwrap().unwrap();
        assert_eq!(reader.usage().unwrap().images, 1);
        let storage = Mutex::new(db);
        let (result, truncated) =
            ClipStorage::clean_images(&storage, 0, NOW, &mut Vec::new(), &preview(&storage))
                .unwrap();
        assert_eq!(result.images, 1);
        assert!(!truncated);
        drop(reader);
        let (retry, truncated) =
            ClipStorage::clean_images(&storage, 0, NOW, &mut Vec::new(), &preview(&storage))
                .unwrap();
        assert_eq!(retry.images, 0);
        assert!(truncated);
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn multiple_batches_shrink_the_database_and_truncate_the_wal() {
        let path = temp_db_path("image_cleanup");
        let db = ClipStorage::new(&path).unwrap();
        for i in 0..=BATCH_IMAGES {
            db.insert(&image(&i.to_string(), &vec![i as u8; 32768]), 100)
                .unwrap();
        }
        assert!(ClipStorage::truncate_wal(&db.conn).unwrap());
        let before = fs::metadata(&path).unwrap().len();
        let storage = Mutex::new(db);
        let mut removed = Vec::new();
        let (result, truncated) =
            ClipStorage::clean_images(&storage, 0, NOW, &mut removed, &preview(&storage)).unwrap();
        assert_eq!(result.images, BATCH_IMAGES + 1);
        assert_eq!(result.bytes, (BATCH_IMAGES + 1) as u64 * 32768);
        assert!(truncated);
        assert!(fs::metadata(&path).unwrap().len() < before);
        assert_eq!(
            fs::metadata(path.with_extension("db-wal")).unwrap().len(),
            0
        );
        drop(storage);
        cleanup_db(&path);
    }
}
