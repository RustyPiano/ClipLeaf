use std::fs;
use std::io::{Cursor, ErrorKind};
use std::path::Path;

use tauri::{AppHandle, Manager};

use crate::storage::ClipStorage;
use crate::tray::update_tray_menu;
use crate::AppState;

const DATA_FILES: [&str; 4] = [
    "clipleaf.db",
    "clipleaf.db-shm",
    "clipleaf.db-wal",
    "clipleaf.db-journal",
];
pub const CURRENT_DB_USER_VERSION: i64 = 4;
const THUMBNAIL_SIZE: u32 = 256;
const BACKFILL_BATCH_SIZE: i64 = 100;

pub fn upgrade_clip_database_to_current(
    conn: &rusqlite::Transaction<'_>,
    version: i64,
    encrypted: bool,
) -> Result<(), String> {
    if encrypted {
        log::warn!("Legacy encrypted database detected; resetting clipboard history for v1 plaintext storage");
        conn.execute("DELETE FROM clips", [])
            .map_err(|e| format!("Failed to reset clipboard history: {e}"))?;
    }
    if version < 2 {
        backfill_content_hashes(conn)?;
        backfill_image_thumbnails(conn)?;
    }
    if version < 4 {
        convert_legacy_file_lists(conn)?;
    }
    Ok(())
}

fn convert_legacy_file_lists(conn: &rusqlite::Connection) -> Result<(), String> {
    loop {
        let rows = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, content FROM clips
                     WHERE content_type = 'files' AND NOT json_valid(CAST(content AS TEXT))
                     LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([BACKFILL_BATCH_SIZE], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        };
        if rows.is_empty() {
            break;
        }
        for (id, content) in rows {
            let paths: Vec<String> = String::from_utf8_lossy(&content)
                .split('\n')
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect();
            let encoded = crate::storage::encode_file_paths(&paths);
            conn.execute(
                "UPDATE clips SET content = ?1, content_hash = ?2 WHERE id = ?3",
                rusqlite::params![
                    encoded.as_bytes(),
                    crate::storage::hash_bytes(encoded.as_bytes()),
                    id
                ],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn backfill_content_hashes(conn: &rusqlite::Connection) -> Result<(), String> {
    loop {
        let rows = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, content
                     FROM clips
                     WHERE content_hash IS NULL OR content_hash = ''
                     ORDER BY rowid ASC
                     LIMIT ?1",
                )
                .map_err(|e| format!("Failed to prepare content hash backfill: {}", e))?;
            let rows = stmt
                .query_map([BACKFILL_BATCH_SIZE], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
                })
                .map_err(|e| format!("Failed to read rows for content hash backfill: {}", e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Failed to collect rows for content hash backfill: {}", e))?
        };

        if rows.is_empty() {
            break;
        }

        for (id, content) in rows {
            conn.execute(
                "UPDATE clips SET content_hash = ?1 WHERE id = ?2",
                rusqlite::params![crate::storage::hash_bytes(&content), &id],
            )
            .map_err(|e| format!("Failed to backfill content hash: {}", e))?;
        }
    }

    Ok(())
}

fn backfill_image_thumbnails(conn: &rusqlite::Connection) -> Result<(), String> {
    loop {
        let rows = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, content
                     FROM clips
                     WHERE content_type = 'image' AND thumbnail IS NULL
                     ORDER BY rowid ASC
                     LIMIT ?1",
                )
                .map_err(|e| format!("Failed to prepare thumbnail backfill: {}", e))?;
            let rows = stmt
                .query_map([BACKFILL_BATCH_SIZE], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
                })
                .map_err(|e| format!("Failed to read rows for thumbnail backfill: {}", e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Failed to collect rows for thumbnail backfill: {}", e))?
        };

        if rows.is_empty() {
            break;
        }

        for (id, content) in rows {
            let thumbnail = thumbnail_png(&content).unwrap_or_else(|error| {
                log::warn!("Failed to generate thumbnail for clip {id}: {error}");
                Vec::new()
            });
            conn.execute(
                "UPDATE clips SET thumbnail = ?1 WHERE id = ?2",
                rusqlite::params![thumbnail, &id],
            )
            .map_err(|e| format!("Failed to backfill image thumbnail: {}", e))?;
        }
    }

    Ok(())
}

fn thumbnail_png(image_bytes: &[u8]) -> image::ImageResult<Vec<u8>> {
    let image = image::load_from_memory(image_bytes)?;
    if image.width() <= THUMBNAIL_SIZE && image.height() <= THUMBNAIL_SIZE {
        return Ok(image_bytes.to_vec());
    }
    let thumbnail = image.thumbnail(THUMBNAIL_SIZE, THUMBNAIL_SIZE);
    let mut cursor = Cursor::new(Vec::new());
    thumbnail.write_to(&mut cursor, image::ImageFormat::Png)?;
    Ok(cursor.into_inner())
}

pub fn prepare_destination_directory(from: &Path, to: &Path) -> Result<(), String> {
    if !from.exists() {
        return Err(format!("Source directory does not exist: {:?}", from));
    }

    fs::create_dir_all(to).map_err(|e| format!("Failed to create destination directory: {}", e))?;

    let canonical_from = fs::canonicalize(from)
        .map_err(|e| format!("Failed to canonicalize source directory: {}", e))?;
    let canonical_to = fs::canonicalize(to)
        .map_err(|e| format!("Failed to canonicalize destination directory: {}", e))?;
    let nested_in_backup = canonical_to
        .strip_prefix(&canonical_from)
        .ok()
        .and_then(|path| path.iter().next())
        .and_then(|name| name.to_str())
        .is_some_and(crate::storage::is_received_backup);
    if canonical_from == canonical_to
        || canonical_to.starts_with(canonical_from.join("received"))
        || nested_in_backup
    {
        return Err("Source and destination are the same".to_string());
    }

    for filename in DATA_FILES.into_iter().chain(["clipman.db", "received"]) {
        match to.join(filename).symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
            Ok(_) => return Err(format!(
                "Destination already contains ClipLeaf data ({filename}); choose an empty destination"
            )),
        }
    }

    let test_file = to.join(format!(".clipleaf_test_{}", uuid::Uuid::new_v4()));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&test_file)
        .map_err(|e| format!("Destination directory is not writable: {}", e))?;
    fs::remove_file(&test_file).map_err(|e| format!("Failed to remove test file: {}", e))?;
    Ok(())
}

fn copy_tree(source: &Path, dest: &Path) -> std::io::Result<()> {
    let meta = source.symlink_metadata()?;
    if meta.is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(fs::read_link(source)?, dest);
        #[cfg(windows)]
        return Err(ErrorKind::InvalidData.into());
    }
    if meta.is_dir() {
        fs::create_dir(dest)?;
        for child in source.read_dir()? {
            let child = child?;
            copy_tree(&child.path(), &dest.join(child.file_name()))?;
        }
    } else if meta.is_file() {
        fs::copy(source, dest)?;
    } else {
        return Err(ErrorKind::InvalidData.into());
    }
    crate::sync::files::set_modified(dest, meta.modified()?)
}

pub(crate) fn migrate_received(from: &Path, to: &Path) -> std::io::Result<()> {
    let source = from.join("received");
    if !crate::storage::received::directory(&source)? {
        return Ok(());
    }
    let dest = to.join("received");
    fs::create_dir(&dest)?;
    for entry in source.read_dir()? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name.to_str() else { continue };
        if crate::storage::received::valid_id(id.strip_suffix(".part").unwrap_or(id))
            && entry.file_type()?.is_dir()
        {
            copy_tree(&entry.path(), &dest.join(name))?;
        }
    }
    Ok(())
}

fn remove_received(dir: &Path) -> std::io::Result<()> {
    let root = dir.join("received");
    if !crate::storage::received::directory(&root)? {
        return Ok(());
    }
    for entry in root.read_dir()? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name.to_str() else { continue };
        if crate::storage::received::valid_id(id.strip_suffix(".part").unwrap_or(id))
            && entry.file_type()?.is_dir()
        {
            fs::remove_dir_all(entry.path())?;
        }
    }
    match fs::remove_dir(root) {
        Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => Ok(()),
        result => result,
    }
}

fn remove_data_files(dir: &Path, delete_backups: bool) -> Result<(), String> {
    let mut failures = Vec::new();
    if delete_backups {
        if let Err(e) = crate::storage::delete_backups_in(dir) {
            failures.push(e.to_string());
        }
    }
    if let Err(e) = remove_received(dir) {
        failures.push(e.to_string());
    }
    for filename in DATA_FILES {
        let path = dir.join(filename);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => failures.push(format!("{}: {}", path.display(), error)),
        }
    }

    if delete_backups {
        match fs::remove_dir(dir) {
            Ok(()) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty
                ) => {}
            Err(error) => log::warn!(
                "Could not remove old directory {}: {}",
                dir.display(),
                error
            ),
        }
    }

    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

fn write_destination(
    from: &Path,
    to: &Path,
    write: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    prepare_destination_directory(from, to)?;
    write().inspect_err(|_| {
        if let Err(error) = remove_data_files(to, false) {
            log::error!("Failed to clean incomplete migration: {error}");
        }
    })
}

pub fn migrate_data_location(
    app: &AppHandle,
    state: &AppState,
    source_path: String,
    new_path: String,
    delete_old: bool,
) -> Result<Option<String>, String> {
    log::info!(
        "Starting data migration to: {}, delete_old: {}",
        new_path,
        delete_old
    );

    let _settings_write_guard = state.settings_write_lock.lock().unwrap();
    let old_path = state.storage.lock().unwrap().data_directory().to_path_buf();
    if old_path != Path::new(&source_path) {
        return Err("Data location changed".into());
    }
    let new_path_buf = std::path::PathBuf::from(&new_path);
    let new_db_path = new_path_buf.join(crate::identity::DATABASE_FILE);

    write_destination(&old_path, &new_path_buf, || {
        let mut queries = state.query_reader.lock().unwrap();
        let mut storage = state.storage.lock().unwrap();
        migrate_received(&old_path, &new_path_buf).map_err(|e| e.to_string())?;
        storage
            .backup_to_path(&new_db_path)
            .map_err(|e| format!("Failed to back up database: {}", e))?;
        let mut new_storage = ClipStorage::new(&new_db_path).map_err(|e| e.to_string())?;
        app.state::<crate::storage::image_queue::Queue>()
            .attach(&new_storage)
            .map_err(|e| e.to_string())?;
        new_storage.clean_received().map_err(|e| e.to_string())?;
        new_storage.attach_outputs(app.path().app_cache_dir().map_err(|e| e.to_string())?)?;
        new_storage
            .verify_sync_identity(&app.config().identifier)
            .map_err(|e| e.to_string())?;

        let new_queries = new_storage.open_query_reader().map_err(|e| e.to_string())?;
        let reader = new_storage
            .open_output_reader()
            .map_err(|e| e.to_string())?;
        let mut new_settings = state.settings.get();
        new_settings.custom_data_path = Some(new_path.clone());
        state
            .settings
            .save(app, &new_settings)
            .map_err(|e| format!("Failed to save settings: {}", e))?;

        let images = app.state::<crate::storage::clip_images::ImageReader>();
        images.replace(reader);
        *queries = new_queries;
        *storage = new_storage;
        state.settings.set(new_settings);
        Ok(())
    })?;

    let warning = delete_old
        .then(|| remove_data_files(&old_path, true).err())
        .flatten()
        .map(|e| format!("Data migration completed, but failed to remove old data: {e}"));

    if let Some(warning) = &warning {
        log::warn!("{warning}");
    } else {
        log::info!("Data migration completed successfully");
    }
    if let Err(e) = tauri::Emitter::emit(app, "received-moved", ()) {
        log::error!("Notify data migration: {e}");
    }
    update_tray_menu(app);
    Ok(warning)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat, Rgba};
    use std::io::Cursor;

    #[test]
    fn prepare_destination_rejects_same_path() {
        let test_dir =
            std::env::temp_dir().join(format!("clipleaf_prepare_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&test_dir).unwrap();

        let result = prepare_destination_directory(&test_dir, &test_dir);

        assert!(result.unwrap_err().contains("same"));
        let _ = std::fs::remove_dir_all(&test_dir);
    }

    #[cfg(unix)]
    #[test]
    fn prepare_destination_rejects_symlink_to_source() {
        let test_root =
            std::env::temp_dir().join(format!("clipleaf_prepare_symlink_{}", uuid::Uuid::new_v4()));
        let source = test_root.join("source");
        let link = test_root.join("link");
        std::fs::create_dir_all(&source).unwrap();
        std::os::unix::fs::symlink(&source, &link).unwrap();

        let result = prepare_destination_directory(&source, &link);

        assert!(result.unwrap_err().contains("same"));
        let _ = std::fs::remove_dir_all(&test_root);
    }

    #[test]
    fn prepare_destination_rejects_existing_database_files() {
        let test_root = std::env::temp_dir().join(format!(
            "clipleaf_prepare_existing_{}",
            uuid::Uuid::new_v4()
        ));
        let source = test_root.join("source");
        std::fs::create_dir_all(&source).unwrap();

        for (index, filename) in DATA_FILES.iter().enumerate() {
            let destination = test_root.join(format!("destination-{index}"));
            std::fs::create_dir_all(&destination).unwrap();
            std::fs::write(destination.join(filename), b"existing").unwrap();

            let error = prepare_destination_directory(&source, &destination).unwrap_err();
            assert!(error.contains("already contains ClipLeaf data"));
        }

        let _ = std::fs::remove_dir_all(&test_root);
    }

    #[test]
    fn failed_migration_preserves_destination_files_and_allows_retry() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let source = root.join("source");
        let dest = root.join("dest");
        let id = uuid::Uuid::new_v4();
        let partial = format!("received/{id}.part");
        fs::create_dir_all(source.join(&partial)).unwrap();
        fs::write(source.join(&partial).join("chunk"), b"partial").unwrap();
        fs::create_dir(&dest).unwrap();
        let backup = dest.join(format!("clipleaf.pre-v4-{id}.db"));
        fs::write(&backup, b"keep").unwrap();
        fs::write(dest.join("notes"), b"keep").unwrap();
        let result = write_destination(&source, &dest, || {
            migrate_received(&source, &dest).unwrap();
            for name in DATA_FILES {
                fs::write(dest.join(name), b"incomplete").unwrap();
            }
            Err("settings failed".into())
        });
        assert_eq!(result.unwrap_err(), "settings failed");
        assert_eq!(fs::read(backup).unwrap(), b"keep");
        assert_eq!(fs::read(dest.join("notes")).unwrap(), b"keep");
        write_destination(&source, &dest, || {
            migrate_received(&source, &dest).map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(write_destination(&source, &dest, || Ok(())).is_err());
        assert!(dest.join(partial).join("chunk").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn deleting_old_location_includes_only_recognized_backups() {
        let id = uuid::Uuid::new_v4();
        let root = std::env::temp_dir().join(id.to_string());
        let received = root.join(format!("clipleaf.db.corrupt-{id}.received"));
        fs::create_dir_all(&received).unwrap();
        fs::write(received.join("file"), b"private").unwrap();
        assert!(prepare_destination_directory(&root, &received).is_err());
        for name in [
            format!("clipleaf.pre-v4-{id}.db"),
            format!("clipleaf.pre-v4-{id}.key"),
            format!("clipleaf.db.corrupt-{id}-wal"),
            format!("clipman.db.corrupt-{id}"),
        ] {
            fs::write(root.join(name), b"private").unwrap();
        }
        fs::write(root.join("clipleaf.pre-v4-personal.key"), b"keep").unwrap();
        remove_data_files(&root, true).unwrap();
        assert_eq!(root.read_dir().unwrap().count(), 1);
        assert_eq!(
            fs::read(root.join("clipleaf.pre-v4-personal.key")).unwrap(),
            b"keep"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remove_data_files_reports_failed_deletions() {
        let test_dir =
            std::env::temp_dir().join(format!("clipleaf_remove_failure_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(test_dir.join("clipleaf.db")).unwrap();

        let error = remove_data_files(&test_dir, true).unwrap_err();

        assert!(error.contains("clipleaf.db"));
        assert!(test_dir.join("clipleaf.db").is_dir());
        let _ = std::fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn upgrade_database_to_current_removes_legacy_key_and_resets_encrypted_rows() {
        let test_dir =
            std::env::temp_dir().join(format!("clipleaf_migration_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&test_dir).unwrap();
        let db_path = test_dir.join("clipleaf.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE clips (
                id TEXT PRIMARY KEY,
                content BLOB NOT NULL,
                thumbnail BLOB,
                content_hash TEXT,
                content_type TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                is_pinned INTEGER DEFAULT 0,
                pin_order INTEGER
            )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO clips (id, content, content_type, timestamp, is_pinned, pin_order)
             VALUES ('legacy', x'001122', 'text', 1, 0, NULL)",
            [],
        )
        .unwrap();
        std::fs::write(test_dir.join(".clipman.key"), [7u8; 32]).unwrap();

        drop(conn);
        drop(ClipStorage::new(&db_path).unwrap());
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        let row_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM clips", [], |row| row.get(0))
            .unwrap();
        assert_eq!(0, row_count);
        assert!(!test_dir.join(".clipman.key").exists());

        let user_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(CURRENT_DB_USER_VERSION, user_version);

        drop(conn);
        let _ = std::fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn upgrade_database_to_current_backfills_v2_search_columns() {
        let test_dir =
            std::env::temp_dir().join(format!("clipleaf_migration_v2_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&test_dir).unwrap();
        let db_path = test_dir.join("clipleaf.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE clips (
                id TEXT PRIMARY KEY,
                content BLOB NOT NULL,
                thumbnail BLOB,
                content_hash TEXT,
                content_type TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                is_pinned INTEGER DEFAULT 0,
                pin_order INTEGER,
                label TEXT,
                group_name TEXT
            )",
            [],
        )
        .unwrap();

        let mut image_bytes = Cursor::new(Vec::new());
        let image = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_pixel(1, 1, Rgba([255, 0, 0, 255]));
        image.write_to(&mut image_bytes, ImageFormat::Png).unwrap();
        let image_bytes = image_bytes.into_inner();

        conn.execute(
            "INSERT INTO clips (id, content, thumbnail, content_hash, content_type, timestamp, is_pinned, pin_order, label, group_name)
             VALUES ('text', x'68656c6c6f', NULL, NULL, 'text', 1, 0, NULL, NULL, NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO clips (id, content, thumbnail, content_hash, content_type, timestamp, is_pinned, pin_order, label, group_name)
             VALUES ('image', ?1, NULL, NULL, 'image', 2, 0, NULL, NULL, NULL)",
            [image_bytes],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO clips (id, content, content_type, timestamp)
             VALUES ('bad_image', x'ff00', 'image', 3), ('files', ?1, 'files', 4)",
            [b"/bad-\xff\n/good".as_slice()],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();

        drop(conn);
        let storage = ClipStorage::new(&db_path).unwrap();
        let bad_image = storage.get_by_id("bad_image").unwrap().unwrap();
        assert_eq!(bad_image.content, [0xff, 0]);
        assert_eq!(bad_image.thumbnail, Some(Vec::new()));
        let files = storage.get_detail("files").unwrap().unwrap();
        assert_eq!(files.file_paths, ["/bad-\u{fffd}", "/good"]);
        drop(storage);
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        let missing_hashes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM clips WHERE content_hash IS NULL OR content_hash = ''",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let image_thumbnail: Vec<u8> = conn
            .query_row(
                "SELECT thumbnail FROM clips WHERE id = 'image'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let user_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();

        assert_eq!(0, missing_hashes);
        assert!(!image_thumbnail.is_empty());
        assert_eq!(CURRENT_DB_USER_VERSION, user_version);

        drop(conn);
        let _ = std::fs::remove_dir_all(&test_dir);
    }
}
