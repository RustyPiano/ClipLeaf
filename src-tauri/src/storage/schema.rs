use rusqlite::{Connection, Result};
use std::fs;
use std::path::Path;

use super::maintenance::backup_connection;
use super::{
    io_to_rusqlite_error, is_corrupt_database_error, string_to_rusqlite_error, ClipFilter,
    ClipStorage,
};

pub(super) fn create_output_view(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TEMP VIEW IF NOT EXISTS clip_outputs AS
             SELECT clips.rowid AS clip_rowid, clips.*, a.clip_id IS NOT NULL AS annotated,
                    CASE WHEN clips.content_type='image' THEN
                      coalesce(a.revision, substr(nullif(clips.content_hash,''),1,24), printf('row-%d',clips.rowid))
                    END AS image_version,
                    coalesce(a.png,clips.content) AS output_image,
                    coalesce(a.preview,clips.thumbnail) AS output_thumbnail,
                    coalesce(length(a.png),length(clips.content)) AS output_size
             FROM clips LEFT JOIN annotations a ON a.clip_id=clips.id;",
    )
}

impl ClipStorage {
    fn schema_version(conn: &Connection) -> Result<i64> {
        let version = conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?;
        if version > crate::migration::CURRENT_DB_USER_VERSION {
            return Err(string_to_rusqlite_error(format!(
                "Database format {version} is newer than this app supports"
            )));
        }
        Ok(version)
    }

    pub fn validate_existing(db_path: &Path) -> Result<()> {
        let conn =
            Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Self::schema_version(&conn)?;
        conn.prepare(
            "SELECT id,content_type,content,timestamp,is_pinned,pin_order FROM clips LIMIT 0",
        )?;
        Ok(())
    }

    pub fn new(db_path: &Path) -> Result<Self> {
        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "secure_delete", "ON")?;
        let data_dir = fs::canonicalize(db_path)
            .map_err(io_to_rusqlite_error)?
            .parent()
            .unwrap()
            .to_path_buf();
        let version = Self::schema_version(&conn)?;
        let existing: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='clips')",
            [],
            |row| row.get(0),
        )?;
        let upgrading = version < crate::migration::CURRENT_DB_USER_VERSION;
        let legacy_key = data_dir.join(".clipman.key");
        let encrypted =
            existing && version < 1 && legacy_key.try_exists().map_err(io_to_rusqlite_error)?;
        if existing && upgrading {
            let backup_path = data_dir.join(format!("clipleaf.pre-v4-{}.db", uuid::Uuid::new_v4()));
            backup_connection(&conn, &backup_path)?;
            if encrypted {
                fs::copy(&legacy_key, backup_path.with_extension("key"))
                    .map_err(io_to_rusqlite_error)?;
            }
            log::info!(
                "Saved pre-upgrade database backup at {}",
                backup_path.display()
            );
        }
        let storage = Self {
            metadata: Default::default(),
            conn,
            data_dir,
            output_root: None,
            deleted: None,
            paired: false,
        };
        storage
            .initialize(version, existing, encrypted)
            .map_err(|error| {
                if upgrading && existing && !is_corrupt_database_error(&error) {
                    string_to_rusqlite_error(format!(
                        "Failed to upgrade database from v{version}: {error}"
                    ))
                } else {
                    error
                }
            })?;
        if encrypted {
            fs::remove_file(legacy_key).map_err(io_to_rusqlite_error)?;
        }
        storage.reclaim_space(true);
        Ok(storage)
    }

    fn initialize(&self, version: i64, existing: bool, encrypted: bool) -> Result<()> {
        self.conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::ensure_incremental_auto_vacuum(&self.conn)?;

        let upgrading = version < crate::migration::CURRENT_DB_USER_VERSION;
        let tx = self.conn.unchecked_transaction()?;
        Self::initialize_schema(&tx)?;
        if existing && upgrading {
            crate::migration::upgrade_clip_database_to_current(&tx, version, encrypted)?;
            tx.execute("DROP TABLE IF EXISTS clips_fts", [])?;
        }
        Self::initialize_fts(&tx)?;
        if upgrading || self.fts_needs_rebuild()? {
            Self::rebuild_fts_index(&tx)?;
        }
        if upgrading {
            tx.pragma_update(
                None,
                "user_version",
                crate::migration::CURRENT_DB_USER_VERSION,
            )?;
        }
        tx.commit()
    }

    pub(super) fn initialize_schema(conn: &Connection) -> Result<()> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS clips (
                id TEXT PRIMARY KEY,
                content BLOB NOT NULL,
                thumbnail BLOB,
                content_hash TEXT,
                content_type TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                is_pinned INTEGER DEFAULT 0,
                pin_order INTEGER,
                label TEXT,
                source_app TEXT,
                html TEXT,
                original_text TEXT,
                copied_at REAL,
                source_url TEXT,
                local_only INTEGER
            )",
            [],
        )?;

        Self::add_column_if_missing(conn, "content_hash", "TEXT")?;
        Self::add_column_if_missing(conn, "thumbnail", "BLOB")?;
        Self::add_column_if_missing(conn, "label", "TEXT")?;
        Self::add_column_if_missing(conn, "source_app", "TEXT")?;
        Self::add_column_if_missing(conn, "html", "TEXT")?;
        Self::add_column_if_missing(conn, "original_text", "TEXT")?;
        Self::add_column_if_missing(conn, "copied_at", "REAL")?;
        Self::add_column_if_missing(conn, "source_url", "TEXT")?;
        Self::add_column_if_missing(conn, "local_only", "INTEGER")?;
        for column in [
            "sync_key",
            "source_device_id",
            "source_device",
            "remote_files",
            "download",
        ] {
            Self::add_column_if_missing(conn, column, "TEXT")?;
        }
        super::sync::initialize(conn)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS annotations(
                clip_id TEXT PRIMARY KEY, revision TEXT NOT NULL, document TEXT NOT NULL,
                png BLOB NOT NULL, preview BLOB NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS delete_annotation AFTER DELETE ON clips
             WHEN OLD.content_type='image' BEGIN
                DELETE FROM annotations WHERE clip_id=OLD.id;
             END;
             CREATE TABLE IF NOT EXISTS image_qr(
                clip_id TEXT PRIMARY KEY, body TEXT, unreadable INTEGER NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS delete_image_qr AFTER DELETE ON clips
             WHEN OLD.content_type='image' BEGIN
                DELETE FROM image_qr WHERE clip_id=OLD.id;
             END;
             CREATE TABLE IF NOT EXISTS image_text(
                clip_id TEXT PRIMARY KEY, body TEXT NOT NULL, lines TEXT NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS delete_image_text AFTER DELETE ON clips
             WHEN OLD.content_type='image' BEGIN
                DELETE FROM image_text WHERE clip_id=OLD.id;
             END;",
        )?;
        create_output_view(conn)?;
        conn.execute_batch("CREATE TEMP TABLE IF NOT EXISTS discarded_files(id TEXT PRIMARY KEY);
            CREATE TEMP TRIGGER IF NOT EXISTS discard_files AFTER DELETE ON clips WHEN OLD.remote_files IS NOT NULL
            BEGIN INSERT OR IGNORE INTO discarded_files VALUES(OLD.id); END;")?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_icons (name TEXT PRIMARY KEY, png BLOB NOT NULL)",
            [],
        )?;

        conn.execute("DROP INDEX IF EXISTS idx_timestamp", [])?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_timestamp_id ON clips(timestamp DESC, id DESC)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_copy_history
             ON clips(COALESCE(copied_at, timestamp) DESC, id DESC)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_pinned ON clips(is_pinned, pin_order)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_content_hash ON clips(content_hash, content_type)",
            [],
        )?;
        conn.execute("DROP INDEX IF EXISTS idx_recent_unpinned_timestamp", [])?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_recent_unpinned_ts_id
             ON clips(is_pinned, timestamp DESC, id DESC)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_recent_type
             ON clips(is_pinned, content_type, timestamp DESC, id DESC)",
            [],
        )?;
        conn.execute(
            &format!(
                "CREATE INDEX IF NOT EXISTS idx_recent_link
                 ON clips(is_pinned, content_type, timestamp DESC, id DESC) WHERE {}",
                ClipFilter::Link.sql_clause()
            ),
            [],
        )?;
        let stable_order: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_index_info('idx_pinned_order_stable')
             WHERE seqno=3 AND name='sync_key')",
            [],
            |row| row.get(0),
        )?;
        if !stable_order {
            conn.execute_batch(
                "DROP INDEX IF EXISTS idx_pinned_order_stable;
                 CREATE INDEX idx_pinned_order_stable
                 ON clips(is_pinned, (pin_order IS NULL), pin_order ASC, sync_key, timestamp DESC);",
            )?;
        }

        Ok(())
    }

    fn add_column_if_missing(conn: &Connection, name: &str, column_type: &str) -> Result<()> {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('clips') WHERE name = ?1)",
            [name],
            |row| row.get(0),
        )?;
        if !exists {
            log::info!("Migrating database: adding {} column", name);
            conn.execute(
                &format!("ALTER TABLE clips ADD COLUMN {name} {column_type}"),
                [],
            )?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::*;
    use crate::storage::{encode_file_paths, join_file_paths};
    use uuid::Uuid;

    fn legacy_database(path: &Path, version: i64) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE clips (
            id TEXT PRIMARY KEY, content BLOB NOT NULL, content_type TEXT NOT NULL,
            timestamp INTEGER NOT NULL, is_pinned INTEGER DEFAULT 0, pin_order INTEGER,
            content_hash TEXT, thumbnail BLOB
        )",
        )
        .unwrap();
        conn.execute("INSERT INTO clips(id,content,content_type,timestamp,is_pinned) VALUES('legacy',?1,'files',1.25,1)", [b"/first.txt\n/second.txt".as_slice()]).unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
    }

    #[test]
    fn failed_index_rebuild_rolls_back_schema_conversion_and_version() {
        let root = std::env::temp_dir().join(format!("clipleaf-rollback-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let path = root.join("clipleaf.db");
        legacy_database(&path, 2);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE clips_fts_data(value TEXT)")
            .unwrap();
        drop(conn);
        let error = ClipStorage::new(&path).err().unwrap();
        assert!(error
            .to_string()
            .contains("Failed to upgrade database from v2"));
        let conn = Connection::open(&path).unwrap();
        assert_eq!(ClipStorage::schema_version(&conn).unwrap(), 2);
        assert!(conn.prepare("SELECT copied_at FROM clips").is_err());
        let content: Vec<u8> = conn
            .query_row(
                "SELECT content FROM clips WHERE content_hash IS NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(content, b"/first.txt\n/second.txt");
        assert!(conn.prepare("SELECT rowid FROM clips_fts").is_err());
        drop(conn);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn v3_file_list_upgrade_preserves_database_corruption() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("clipleaf.db");
        legacy_database(&path, 3);
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE VIRTUAL TABLE clips_fts USING fts5(content, content='clips');
                 CREATE TRIGGER check_fts AFTER UPDATE OF content ON clips BEGIN
                     INSERT INTO clips_fts(clips_fts, rank) VALUES('integrity-check', 1);
                 END;",
            )
            .unwrap();
        let error = ClipStorage::new(&path).err().unwrap();
        assert!(is_corrupt_database_error(&error));
    }

    #[test]
    fn v3_upgrades_old_and_json_lists_but_v4_never_reconverts() {
        let root = std::env::temp_dir().join(format!("clipleaf-v3-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let path = root.join("clipleaf.db");
        legacy_database(&path, 3);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE VIRTUAL TABLE clips_fts USING fts5(clip_id UNINDEXED, search_text, label, tokenize='trigram');
             INSERT INTO clips_fts(clip_id,search_text) VALUES ('legacy','stale');
             ALTER TABLE clips ADD COLUMN source_app TEXT;
             UPDATE clips SET source_app='Ｓａｆａｒｉ';"
        ).unwrap();
        let json = encode_file_paths(&["/one\ntwo".into()]);
        conn.execute(
            "INSERT INTO clips(id,content,content_type,timestamp) VALUES('json',?1,'files',2)",
            [json.as_bytes()],
        )
        .unwrap();
        drop(conn);
        let storage = ClipStorage::new(&path).unwrap();
        assert_eq!(ClipStorage::schema_version(&storage.conn).unwrap(), 4);
        let old = storage.get_by_id("legacy").unwrap().unwrap();
        assert_eq!(old.timestamp, 1.25);
        assert_eq!(
            (old.copied_at, old.source_url, old.local_only),
            (None, None, None)
        );
        assert_eq!(
            storage.get_by_id("json").unwrap().unwrap().content,
            json.as_bytes()
        );
        assert_eq!(storage.search_clip_previews("second.txt").unwrap().len(), 1);
        assert_eq!(
            storage.search_clip_previews("safari second").unwrap().len(),
            1
        );
        assert!(storage.search_clip_previews("stale").unwrap().is_empty());
        storage
            .conn
            .execute(
                "UPDATE clips SET content=?1 WHERE id='legacy'",
                [b"/unchanged".as_slice()],
            )
            .unwrap();
        drop(storage);
        let reopened = ClipStorage::new(&path).unwrap();
        assert_eq!(
            reopened.get_by_id("legacy").unwrap().unwrap().content,
            b"/unchanged"
        );
        drop(reopened);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn v2_upgrade_backs_up_then_converts_files_once_and_rejects_newer_formats() {
        let root = std::env::temp_dir().join(format!("clipleaf-upgrade-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let path = root.join("clipleaf.db");
        legacy_database(&path, 2);
        let storage = ClipStorage::new(&path).unwrap();
        let backups = fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| {
                let p = e.unwrap().path();
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("clipleaf.pre-v4-")
                    .then_some(p)
            })
            .collect::<Vec<_>>();
        assert_eq!(backups.len(), 1);
        let backup = Connection::open(&backups[0]).unwrap();
        assert_eq!(
            backup
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        let old: Vec<u8> = backup
            .query_row("SELECT content FROM clips WHERE id='legacy'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(old, b"/first.txt\n/second.txt");
        let paths = vec!["/first.txt".to_string(), "/second.txt".to_string()];
        assert_eq!(
            storage.get_by_id("legacy").unwrap().unwrap().content,
            encode_file_paths(&paths).as_bytes()
        );
        assert_eq!(
            storage.get_detail("legacy").unwrap().unwrap().text,
            join_file_paths(&paths)
        );
        drop(backup);
        drop(storage);
        let reopened = ClipStorage::new(&path).unwrap();
        assert_eq!(
            reopened.search_clip_previews("second.txt").unwrap().len(),
            1
        );
        assert_eq!(
            fs::read_dir(&root)
                .unwrap()
                .filter(|e| e
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("clipleaf.pre-v4-"))
                .count(),
            1
        );
        reopened
            .conn
            .pragma_update(None, "user_version", 99)
            .unwrap();
        drop(reopened);
        assert!(ClipStorage::new(&path).is_err());
        assert_eq!(
            Connection::open(&path)
                .unwrap()
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            99
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn active_data_directory_follows_the_opened_database_symlink() {
        let root = std::env::temp_dir().join(format!("clipleaf-active-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let actual = root.join("actual");
        fs::create_dir(&actual).unwrap();
        drop(ClipStorage::new(&actual.join("clipleaf.db")).unwrap());
        let alias = root.join("alias.db");
        std::os::unix::fs::symlink(actual.join("clipleaf.db"), &alias).unwrap();
        let storage = ClipStorage::new(&alias).unwrap();
        assert_eq!(storage.data_directory(), fs::canonicalize(&actual).unwrap());
        drop(storage);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn new_database_uses_wal_current_version_and_incremental_vacuum() {
        let db_path = temp_db_path("schema");
        let storage = ClipStorage::new(&db_path).unwrap();

        let journal_mode: String = storage
            .conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!("wal", journal_mode);

        let user_version: i64 = storage
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(crate::migration::CURRENT_DB_USER_VERSION, user_version);

        let auto_vacuum: i64 = storage
            .conn
            .query_row("PRAGMA auto_vacuum", [], |row| row.get(0))
            .unwrap();
        assert_eq!(2, auto_vacuum);

        drop(storage);
        cleanup_db(&db_path);
    }
}
