use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::maintenance::remove_sqlite_database_files;
use super::{ClipItem, ContentType};

pub(super) fn temp_db_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("clipleaf_{}_{}.db", name, Uuid::new_v4()))
}

pub(super) fn cleanup_db(path: &Path) {
    let _ = remove_sqlite_database_files(path);
}

pub(crate) fn memory() -> super::ClipStorage {
    let db = super::ClipStorage {
        scanning_qr: None,
        metadata: Default::default(),
        conn: rusqlite::Connection::open_in_memory().unwrap(),
        data_dir: Default::default(),
        output_root: None,
        deleted: None,
        paired: false,
    };
    super::ClipStorage::initialize_schema(&db.conn).unwrap();
    super::ClipStorage::initialize_fts(&db.conn).unwrap();
    db
}

pub(crate) fn set_directory(db: &mut super::ClipStorage, path: &Path) {
    db.data_dir = path.to_owned();
}

pub(crate) fn seed_image_text(db: &super::ClipStorage, id: &str) {
    db.conn.execute(
        "INSERT INTO image_text VALUES(?1,'classified','[{\"text\":\"classified\",\"segments\":[]}]')",
        [id],
    ).unwrap();
    super::ClipStorage::sync_fts_for_clip_id_with_conn(&db.conn, id).unwrap();
    assert_eq!(image_text_counts(db, id), (1, 1));
}

pub(crate) fn image_text_counts(db: &super::ClipStorage, id: &str) -> (usize, usize) {
    db.conn
        .query_row(
            "SELECT (SELECT count(*) FROM image_text WHERE clip_id=?1),
                (SELECT count(*) FROM clips_fts WHERE clip_id=?1 AND clips_fts MATCH 'classified')",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}

pub(crate) fn annotation_body(document: &str, image: &image::RgbaImage) -> Vec<u8> {
    let mut body = Vec::new();
    for n in [document.len() as u32, image.width(), image.height()] {
        body.extend_from_slice(&n.to_be_bytes());
    }
    body.extend_from_slice(document.as_bytes());
    body.extend_from_slice(image.as_raw());
    body
}

pub(crate) fn test_item(
    id: &str,
    content: &[u8],
    timestamp: i64,
    is_pinned: bool,
    pin_order: Option<i32>,
) -> ClipItem {
    ClipItem {
        annotation: None,
        id: id.to_string(),
        content: content.to_vec(),
        thumbnail: None,
        content_type: ContentType::Text,
        timestamp: timestamp as f64,
        copied_at: Some(timestamp as f64),
        source_url: None,
        local_only: Some(false),
        is_pinned,
        pin_order,
        label: None,
        source_app: None,
        html: None,
        original_text: None,
    }
}
