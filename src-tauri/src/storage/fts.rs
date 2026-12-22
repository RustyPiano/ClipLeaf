use rusqlite::{functions::FunctionFlags, params, Connection, Result};

use super::ClipStorage;

fn fts_insert_sql(filter: &str) -> String {
    format!(
        "INSERT INTO clips_fts(rowid, clip_id, search_text, label, source_app, source_url)
     SELECT rowid, id,
       CASE content_type
         WHEN 'text' THEN search_normalize(CAST(content AS TEXT))
         WHEN 'image' THEN coalesce((SELECT search_normalize(body) FROM image_text WHERE clip_id=clips.id),'')
         WHEN 'files' THEN (SELECT group_concat(search_normalize(value), char(10))
                            FROM json_each(CAST(content AS TEXT)))
         ELSE '' END,
       search_normalize(label), CASE WHEN source_device IS NULL THEN search_normalize(source_app)
       ELSE coalesce(search_normalize(source_app),'') || char(10) || search_normalize(source_device) END,
       search_normalize(source_url)
     FROM clips {filter}"
    )
}

impl ClipStorage {
    pub(super) fn register_search_normalize(conn: &Connection) -> Result<()> {
        conn.create_scalar_function(
            "search_normalize",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                Ok(ctx
                    .get_raw(0)
                    .as_bytes_or_null()?
                    .map(|text| crate::search::normalize(&String::from_utf8_lossy(text))))
            },
        )
    }

    pub(super) fn initialize_fts(conn: &Connection) -> Result<()> {
        Self::register_search_normalize(conn)?;
        conn.execute(
            "CREATE VIRTUAL TABLE IF NOT EXISTS clips_fts
             USING fts5(clip_id UNINDEXED, search_text, label, source_app, source_url,
                        tokenize='trigram case_sensitive 1')",
            [],
        )?;
        conn.execute(
            "INSERT INTO clips_fts(clips_fts, rank) VALUES('secure-delete', 1)",
            [],
        )?;
        conn.execute_batch(
            "CREATE TEMP TRIGGER IF NOT EXISTS replace_image_text AFTER UPDATE OF content_hash,content_type ON clips
             WHEN OLD.content_type='image' AND (OLD.content_hash IS NOT NEW.content_hash OR NEW.content_type!='image')
             BEGIN
                DELETE FROM annotations WHERE clip_id=OLD.id;
                DELETE FROM image_text WHERE clip_id=OLD.id;
                DELETE FROM image_qr WHERE clip_id=OLD.id;
                UPDATE clips_fts SET search_text='' WHERE rowid=OLD.rowid AND clip_id=OLD.id;
             END;",
        )
    }

    pub(super) fn fts_needs_rebuild(&self) -> Result<bool> {
        self.conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM clips c
                LEFT JOIN clips_fts f ON f.rowid = c.rowid AND f.clip_id = c.id
                WHERE f.rowid IS NULL
             ) OR EXISTS(
                SELECT 1 FROM clips_fts f
                LEFT JOIN clips c ON f.rowid = c.rowid AND f.clip_id = c.id
                WHERE c.rowid IS NULL
             )",
            [],
            |row| row.get(0),
        )
    }

    pub(super) fn rebuild_fts_index(tx: &rusqlite::Transaction<'_>) -> Result<()> {
        tx.execute("DELETE FROM clips_fts", [])?;
        tx.execute(&fts_insert_sql(""), [])?;
        Ok(())
    }

    pub(super) fn delete_fts_entry(conn: &Connection, id: &str) -> Result<()> {
        conn.execute("DELETE FROM clips_fts WHERE rowid = (SELECT rowid FROM clips WHERE id = ?1) AND clip_id = ?1", [id])?;
        Ok(())
    }

    pub(super) fn sync_fts_for_clip_id_with_conn(conn: &Connection, id: &str) -> Result<()> {
        Self::delete_fts_entry(conn, id)?;
        conn.execute(&fts_insert_sql("WHERE id = ?1"), params![id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::*;

    #[test]
    fn current_database_rebuilds_fts_only_when_incomplete() {
        let db_path = temp_db_path("fts_rebuild_check");
        let first_search_text = |storage: &ClipStorage| -> String {
            storage
                .conn
                .query_row(
                    "SELECT search_text FROM clips_fts WHERE clip_id = 'first'",
                    [],
                    |row| row.get(0),
                )
                .unwrap()
        };

        let storage = ClipStorage::new(&db_path).unwrap();
        storage
            .insert(&test_item("first", b"first", 1, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("second", b"second", 2, false, None), 100)
            .unwrap();
        storage
            .conn
            .execute(
                "UPDATE clips_fts SET search_text = 'sentinel' WHERE clip_id = 'first'",
                [],
            )
            .unwrap();
        drop(storage);

        let storage = ClipStorage::new(&db_path).unwrap();
        assert_eq!("sentinel", first_search_text(&storage));
        storage
            .conn
            .execute("DELETE FROM clips_fts WHERE clip_id = 'second'", [])
            .unwrap();
        drop(storage);

        let storage = ClipStorage::new(&db_path).unwrap();
        assert_eq!("first", first_search_text(&storage));
        let indexed: i64 = storage
            .conn
            .query_row("SELECT COUNT(*) FROM clips_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(2, indexed);
        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn fts_search_ignores_rows_with_mismatched_clip_id() {
        let db_path = temp_db_path("fts_mismatch_join");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("first", b"first content", 1, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("second", b"second content", 2, false, None), 100)
            .unwrap();
        storage.conn.execute("DELETE FROM clips_fts", []).unwrap();
        let second_rowid: i64 = storage
            .conn
            .query_row("SELECT rowid FROM clips WHERE id = 'second'", [], |row| {
                row.get(0)
            })
            .unwrap();
        storage
            .conn
            .execute(
                "INSERT INTO clips_fts(rowid, clip_id, search_text, label)
                 VALUES (?1, 'first', 'needle', NULL)",
                params![second_rowid],
            )
            .unwrap();

        let preview_search = storage.search_clip_previews("needle").unwrap();

        assert!(preview_search.is_empty());
        drop(storage);
        cleanup_db(&db_path);
    }
}
