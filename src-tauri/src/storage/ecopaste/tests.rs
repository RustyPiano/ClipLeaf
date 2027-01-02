use super::*;
use crate::storage::test_support::{memory, test_item};

fn legacy(path: &Path) -> Result<Connection> {
    fs::create_dir_all(path.parent().unwrap())?;
    let db = Connection::open(path)?;
    db.execute_batch(
        "CREATE TABLE history(type TEXT, value TEXT, favorite INTEGER, createTime TEXT,
                              note TEXT, width INTEGER, height INTEGER, search TEXT);",
    )?;
    Ok(db)
}

fn modern(path: &Path, version: Format) -> Result<Connection> {
    fs::create_dir_all(path.parent().unwrap())?;
    let db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA wal_autocheckpoint=0;
         CREATE TABLE clipboard_apps(id TEXT PRIMARY KEY, name TEXT);
         INSERT INTO clipboard_apps VALUES('editor', 'Notes');
         CREATE TABLE clipboard_items(
             kind TEXT, sub_kind TEXT, content TEXT, search_text TEXT, source_app_id TEXT,
             note TEXT, is_pinned INTEGER, is_favorite INTEGER, created_at TEXT, updated_at TEXT,
             is_sensitive INTEGER NOT NULL DEFAULT 0
         );",
    )?;
    if version == Format::V1 {
        db.execute_batch("ALTER TABLE clipboard_items ADD COLUMN platform TEXT DEFAULT 'macos'")?;
    } else {
        db.execute_batch("PRAGMA user_version=2")?;
    }
    Ok(db)
}

fn read(path: &Path) -> Result<Snapshot> {
    Snapshot::open(path, Vec::new(), &AtomicBool::new(false))?.context("No snapshot")
}

fn find(root: &Path, storage: &Mutex<ClipStorage>, settings: &Settings) -> Result<Sources> {
    select_source(root, root, storage, settings, &AtomicBool::new(false))?.context("No source")
}

impl Sources {
    fn paths(&self) -> Vec<&Path> {
        self.candidates
            .iter()
            .map(|source| source.path.as_path())
            .collect()
    }
}

impl EcoPasteResult {
    fn skipped(&self) -> usize {
        self.unreadable + self.secrets + self.ignored + self.expired + self.full
    }
}

fn run(
    snapshot: &Snapshot,
    storage: &Mutex<ClipStorage>,
    settings: &Settings,
) -> Result<EcoPasteResult> {
    snapshot.import(
        storage,
        || settings.clone(),
        &AtomicBool::new(false),
        |_| {},
    )
}

#[test]
fn legacy_favorites_promote_without_touching_times_or_overwriting_labels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("EcoPaste/EcoPaste.v2.db");
    let db = legacy(&path)?;
    db.execute_batch(
        r#"INSERT INTO history(type,value,favorite,createTime,note,width,height) VALUES
           ('text','keep',1,'2026-01-01 10:00:01','  hello  ',NULL,NULL),
           ('text','local',0,'2026-01-01 10:00:02','overwrite',NULL,NULL),
           ('files','["/a","/b"]',0,'2026-01-01 10:00:03',NULL,NULL,NULL),
           ('text','old',0,'2026-01-01 10:00:00',NULL,NULL,NULL);"#,
    )?;
    drop(db);
    let original = fs::read(&path)?;
    let snapshot = read(&path)?;
    let storage = Mutex::new(memory());
    {
        let db = storage.lock().unwrap();
        db.insert(&test_item("a", b"keep", 1, false, None), 2)?;
        let mut local = test_item("b", b"local", 2, false, None);
        local.label = Some("mine".into());
        db.insert(&local, 2)?;
    }
    let settings = Settings {
        max_history_items: 2,
        ..Default::default()
    };
    let info = find(dir.path(), &storage, &settings)?.info;
    assert_eq!((info.total, info.favorites, info.recent), (4, 1, 0));
    assert!(info.limited);
    let result = run(&snapshot, &storage, &settings)?;
    assert_eq!(
        (result.imported, result.existing, result.skipped()),
        (1, 2, 1)
    );
    let again = run(&snapshot, &storage, &settings)?;
    assert_eq!((again.imported, again.existing, again.skipped()), (0, 3, 1));
    let db = storage.lock().unwrap();
    let item = db.get_by_id("a")?.unwrap();
    assert_eq!((item.timestamp, item.copied_at), (1.0, Some(1.0)));
    assert!(item.is_pinned);
    assert_eq!(item.label.as_deref(), Some("hello"));
    assert_eq!(db.get_by_id("b")?.unwrap().label.as_deref(), Some("mine"));
    let recent = db.get_recent_clip_previews(10)?;
    assert_eq!(recent.len(), 2);
    let files = db.get_by_id(&recent[0].id)?.unwrap();
    assert_eq!(files.content, br#"["/a","/b"]"#);
    assert_eq!(files.local_only, None);
    assert_eq!(
        files.copied_at,
        timestamp("2026-01-01 10:00:03", Format::Legacy)
    );
    assert_eq!(
        db.conn.query_row(
            "SELECT count(*) FROM clips_fts WHERE clips_fts MATCH 'hello'",
            [],
            |r| r.get::<_, usize>(0)
        )?,
        1
    );
    assert_eq!(fs::read(path)?, original);
    Ok(())
}

#[test]
fn v1_reads_live_wal_and_preserves_full_text_and_favorite_order() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir
        .path()
        .join("com.ayangweb.eco-paste/prod/db/clipboard.db");
    let db = modern(&path, Format::V1)?;
    let plain = "正文".repeat(300);
    db.execute("INSERT INTO clipboard_items
        (kind,sub_kind,content,search_text,source_app_id,note,is_pinned,is_favorite,created_at,updated_at)
        VALUES('text','html',?1,?2,'editor',' rich ',0,1,'2026-01-02T08:00:01.300023+08:00','2026-01-03T00:00:02.456Z')",
        rusqlite::params![format!("<p>{plain}</p>"),plain])?;
    db.execute_batch(
        "INSERT INTO clipboard_items(kind,sub_kind,content,search_text,source_app_id,note,is_pinned,is_favorite,created_at,updated_at,platform) VALUES
        ('text','rtf','{rtf}','plain',NULL,NULL,1,0,'2025-12-01T00:00:00Z','2025-12-02T00:00:00Z','macos');"
    )?;
    let wal = path.with_file_name("clipboard.db-wal");
    let original = (fs::read(&path)?, fs::read(&wal)?);
    assert!(!original.1.is_empty());
    let storage = Mutex::new(memory());
    {
        let target = storage.lock().unwrap();
        target.insert(&test_item("first", b"first", 1, true, Some(5)), 10)?;
        target.insert(&test_item("last", b"last", 2, true, None), 10)?;
    }
    let source = find(dir.path(), &storage, &Settings::default())?;
    assert_eq!((source.info.favorites, source.info.recent), (2, 0));
    let snapshot = read(&source.candidates[0].path)?;
    let result = run(&snapshot, &storage, &Settings::default())?;
    assert_eq!(result.imported, 2);
    let target = storage.lock().unwrap();
    let pinned = target.get_pinned_clip_previews(10)?;
    assert_eq!(pinned.len(), 4);
    assert_eq!(pinned[0].id, "first");
    assert_eq!(pinned[1].id, "last");
    let rtf = target.get_by_id(&pinned[2].id)?.unwrap();
    assert_eq!(rtf.content, b"plain");
    assert_eq!(rtf.html, None);
    let html = target.get_by_id(&pinned[3].id)?.unwrap();
    assert_eq!(html.content, plain.as_bytes());
    assert_eq!(html.html, Some(format!("<p>{plain}</p>")));
    assert_eq!(html.label.as_deref(), Some("rich"));
    assert_eq!(html.source_app.as_deref(), Some("Notes"));
    assert_eq!(html.copied_at, Some(1767312001.300023));
    assert_eq!(html.timestamp, 1767398402.456);
    assert_eq!((fs::read(path)?, fs::read(wal)?), original);
    drop(db);
    Ok(())
}

#[test]
fn v2_converts_files_and_sharded_images_and_skips_missing_images() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("com.ayangweb.eco-paste/prod");
    let custom = dir.path().join("EcoPasteData/prod");
    fs::create_dir_all(&root)?;
    fs::write(
        root.join("storage.json"),
        serde_json::to_vec(&serde_json::json!({"dataDir":custom,"environment":"prod"}))?,
    )?;
    let path = custom.join("db/clipboard.db");
    let db = modern(&path, Format::V2)?;
    let image_dir = custom.join("resources/clipboard-images/origin/ab");
    fs::create_dir_all(&image_dir)?;
    let png = crate::clipboard::encode_png(&image::DynamicImage::new_rgba8(3, 2)).unwrap();
    fs::write(image_dir.join("ab12.png"), &png)?;
    db.execute_batch(
        "INSERT INTO clipboard_items(kind,sub_kind,content,search_text,source_app_id,note,is_pinned,is_favorite,created_at,updated_at) VALUES
         ('image',NULL,'ab12.png',NULL,NULL,NULL,0,1,'2026-01-01T00:00:00Z','2026-01-02T00:00:00Z'),
         ('image',NULL,'gone.png',NULL,NULL,NULL,0,0,'2026-01-01T00:00:00Z','2026-01-02T00:00:00Z'),
         ('files',NULL,'/a'||char(10)||'/b',NULL,NULL,NULL,0,0,'2026-01-01T00:00:00Z','2026-01-02T00:00:00Z');"
    )?;
    let other = dir.path().join("EcoPaste/EcoPaste.db");
    let old = legacy(&other)?;
    old.execute_batch(
        "INSERT INTO history(type,value,favorite,createTime,note,width,height) VALUES
         ('text','a',0,'2025-01-01 00:00:00',NULL,NULL,NULL),
         ('text','b',0,'2025-01-02 00:00:00',NULL,NULL,NULL),
         ('image','missing',0,'2025-01-03 00:00:00',NULL,NULL,NULL),
         ('image','missing2',0,'2025-01-04 00:00:00',NULL,NULL,NULL);",
    )?;
    fs::create_dir_all(root.with_file_name("dev").join("db"))?;
    fs::write(root.with_file_name("dev").join("db/clipboard.db"), b"dev")?;
    let storage = Mutex::new(memory());
    let mut settings = Settings::default();
    let both = find(dir.path(), &storage, &settings)?;
    assert_eq!(both.paths(), [&path, &other]);
    let info = both.info;
    assert_eq!((info.total, info.favorites, info.recent), (7, 1, 6));
    assert!(!info.limited && !info.incomplete);
    settings.max_history_items = 1;
    let limited = find(dir.path(), &storage, &settings)?.info;
    assert_eq!(limited.recent, 1);
    assert!(limited.limited);
    let snapshot = read(&path)?;
    let result = run(&snapshot, &storage, &settings)?;
    assert_eq!(
        (result.imported, result.unreadable, result.skipped()),
        (2, 1, 1)
    );
    let target = storage.lock().unwrap();
    let pinned = target.get_pinned_clip_previews(1)?;
    let image = target.get_by_id(&pinned[0].id)?.unwrap();
    assert_eq!(image.content, png);
    assert_eq!(image.thumbnail, Some(png));
    let recent = target.get_recent_clip_previews(1)?;
    assert_eq!(
        target.get_by_id(&recent[0].id)?.unwrap().content,
        br#"["/a","/b"]"#
    );
    drop(target);
    db.execute_batch("PRAGMA user_version=3")?;
    let remaining = find(dir.path(), &storage, &settings)?;
    assert_eq!(remaining.paths(), [&other]);
    assert!(remaining.info.incomplete);
    assert!(read(&path)
        .err()
        .unwrap()
        .to_string()
        .contains("Unsupported EcoPaste"));
    Ok(())
}

#[test]
fn discovery_counts_images_even_when_the_image_directory_is_unreadable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("EcoPaste");
    let db = legacy(&root.join("EcoPaste.db"))?;
    db.execute_batch(
        "INSERT INTO history(type,value,favorite,createTime,note,width,height) VALUES
         ('image','a.png',1,'2026-01-01 00:00:00',NULL,NULL,NULL),
         ('image','b.png',0,'2026-01-02 00:00:00',NULL,NULL,NULL),
         ('image','b.png',0,'2026-01-03 00:00:00',NULL,NULL,NULL);",
    )?;
    fs::write(root.join("images"), b"not a directory")?;
    assert!(fs::read_dir(root.join("images")).is_err());
    let settings = Settings {
        max_history_items: 2,
        ..Default::default()
    };
    let info = find(dir.path(), &Mutex::new(memory()), &settings)?.info;
    assert_eq!((info.total, info.favorites, info.recent), (3, 1, 2));
    assert!(!info.limited);
    Ok(())
}

#[test]
fn discovery_skips_broken_databases_and_configs_but_reports_errors_without_a_source() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("EcoPaste");
    fs::create_dir_all(&root)?;
    let storage = Mutex::new(memory());
    let settings = Settings::default();
    let discover = || {
        select_source(
            dir.path(),
            dir.path(),
            &storage,
            &settings,
            &AtomicBool::new(false),
        )
    };
    assert!(discover()?.is_none());
    fs::write(root.join(".store.json"), b"{")?;
    assert!(discover().is_err());
    fs::write(root.join(".store.json"), b"{}")?;
    fs::write(root.join("EcoPaste.v2.db"), b"broken database")?;
    assert!(discover().is_err());
    let path = root.join("EcoPaste.db");
    let db = legacy(&path)?;
    db.execute_batch(
        "INSERT INTO history(type,value,favorite,createTime,note,width,height) VALUES ('text','ok',0,'2026-01-01 00:00:00',NULL,NULL,NULL)",
    )?;
    assert_eq!(discover()?.unwrap().paths(), [&path]);
    fs::write(root.join(".store.json"), b"{")?;
    let source = discover()?.unwrap();
    assert_eq!(source.paths(), [&path]);
    assert_eq!(run(&read(&path)?, &storage, &settings)?.imported, 1);
    Ok(())
}

#[test]
fn stop_keeps_commits_and_releases_storage_for_capture() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("EcoPaste.db");
    let db = legacy(&path)?;
    db.execute_batch(
        "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<90)
        INSERT INTO history(type,value,favorite,createTime,note,width,height) SELECT 'text','entry'||x,0,'2026-01-01 12:00:00',NULL,NULL,NULL FROM n",
    )?;
    let snapshot = read(&path)?;
    let storage = Mutex::new(memory());
    let stop = AtomicBool::new(false);
    let result = snapshot.import(&storage, Settings::default, &stop, |progress| {
        assert_eq!(progress.total, 90);
        assert!(progress.completed < progress.total);
        let db = storage.try_lock().unwrap();
        assert_eq!(history_count(&db.conn).unwrap(), progress.completed);
        db.insert(&test_item("new", b"fresh", 1, false, None), 100)
            .unwrap();
        stop.store(true, Ordering::Relaxed);
    })?;
    assert!(result.stopped && result.imported > 0);
    assert_eq!(
        history_count(&storage.lock().unwrap().conn)?,
        result.imported + 1
    );
    let settings = Settings {
        max_history_items: result.imported + 2,
        ..Default::default()
    };
    let resumed = run(&snapshot, &storage, &settings)?;
    assert_eq!((resumed.imported, resumed.existing), (1, result.imported));
    assert!(storage.lock().unwrap().get_by_id("new")?.is_some());
    Ok(())
}

#[test]
fn expiry_exempts_favorites_and_secrets_follow_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("EcoPaste/EcoPaste.db");
    let db = legacy(&path)?;
    let secret = format!("ghp_{}", "z".repeat(36));
    db.execute(
        "INSERT INTO history(type,value,favorite,createTime,note,width,height) VALUES
        ('text','expired',0,'2000-01-01 00:00:00',NULL,NULL,NULL),
        ('text','safe',1,'2000-01-01 00:00:00',NULL,NULL,NULL),
        ('text','private',1,'2000-01-01 00:00:00',?1,NULL,NULL),
        ('text',?1,1,'2000-01-01 00:00:00',NULL,NULL,NULL)",
        [secret],
    )?;
    let snapshot = read(&path)?;
    let storage = Mutex::new(memory());
    let mut settings = Settings {
        history_retention_days: 1,
        skip_secrets: true,
        ..Default::default()
    };
    let info = find(dir.path(), &storage, &settings)?.info;
    assert_eq!((info.total, info.favorites, info.recent), (4, 3, 0));
    assert!(!info.limited);
    let first = run(&snapshot, &storage, &settings)?;
    assert_eq!((first.imported, first.skipped()), (1, 3));
    settings.skip_secrets = false;
    let next = run(&snapshot, &storage, &settings)?;
    assert_eq!((next.imported, next.existing, next.skipped()), (2, 1, 1));
    let target = storage.lock().unwrap();
    assert_eq!(
        target.conn.query_row(
            "SELECT count(*) FROM clips WHERE local_only=1 AND is_pinned=1 AND sync_key IS NULL",
            [],
            |r| r.get::<_, usize>(0)
        )?,
        2
    );
    Ok(())
}

#[test]
fn legacy_rich_text_and_moved_images_are_readable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("com.ayangweb.EcoPaste");
    let db = legacy(&root.join("EcoPaste.db"))?;
    db.execute_batch(
        "INSERT INTO history(type,value,search,favorite,createTime) VALUES
         ('html','<b>粗体</b>','粗体',1,'2026-01-01 10:00:00'),
         ('rtf','{\\rtf1 plain}','plain',1,'2026-01-01 10:00:01'),
         ('image','a.png',NULL,1,'2026-01-01 10:00:02');",
    )?;
    let moved = root.join("tauri-plugin-clipboard-x/images");
    fs::create_dir_all(&moved)?;
    let png = crate::clipboard::encode_png(&image::DynamicImage::new_rgb8(3, 2)).unwrap();
    fs::write(moved.join("a.png"), &png)?;
    let storage = Mutex::new(memory());
    let source = find(dir.path(), &storage, &Settings::default())?
        .candidates
        .remove(0);
    let snapshot = Snapshot::open(&source.path, source.images, &AtomicBool::new(false))?
        .context("Snapshot")?;
    let result = run(&snapshot, &storage, &Settings::default())?;
    assert_eq!((result.imported, result.unreadable), (3, 0));
    let target = storage.lock().unwrap();
    let pinned = target.get_pinned_clip_previews(10)?;
    let clip = |index: usize| target.get_by_id(&pinned[index].id).unwrap().unwrap();
    let captured = process_clipboard_image(3, 2, [0, 0, 0, 255].repeat(6), 0).unwrap();
    assert_eq!(clip(0).content, captured.content_png);
    assert_eq!((clip(1).content, clip(1).html), (b"plain".to_vec(), None));
    assert_eq!(clip(2).content, "粗体".as_bytes());
    assert_eq!(clip(2).html.as_deref(), Some("<b>粗体</b>"));
    Ok(())
}

#[test]
fn sensitive_entries_follow_secret_rules_and_odd_times_are_clamped() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir
        .path()
        .join("com.ayangweb.eco-paste/prod/db/clipboard.db");
    let db = modern(&path, Format::V2)?;
    db.execute_batch(
        "INSERT INTO clipboard_items(kind,content,is_pinned,is_favorite,created_at,updated_at,is_sensitive) VALUES
         ('text','masked',0,1,'2026-01-01T00:00:00Z','2026-01-01T00:00:00Z',1),
         ('text','early',0,1,'1969-12-30T00:00:00Z','2999-01-01T00:00:00Z',0);",
    )?;
    let snapshot = read(&path)?;
    let storage = Mutex::new(memory());
    let mut settings = Settings::default();
    let first = run(&snapshot, &storage, &settings)?;
    assert_eq!((first.imported, first.skipped()), (1, 1));
    settings.skip_secrets = false;
    assert_eq!(run(&snapshot, &storage, &settings)?.imported, 1);
    let target = storage.lock().unwrap();
    for preview in target.get_pinned_clip_previews(10)? {
        let item = target.get_by_id(&preview.id)?.unwrap();
        if item.content == b"masked" {
            assert_eq!(item.local_only, Some(true));
        } else {
            assert_eq!(item.copied_at, Some(0.0));
            assert!(item.timestamp <= Timestamp::now().as_second() as f64);
        }
    }
    Ok(())
}

#[test]
fn both_generations_import_once_and_skips_say_why() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let current = modern(
        &dir.path()
            .join("com.ayangweb.eco-paste/prod/db/clipboard.db"),
        Format::V2,
    )?;
    current.execute_batch(
        "INSERT INTO clipboard_apps VALUES('vault','1Password');
         INSERT INTO clipboard_items(kind,content,source_app_id,is_pinned,is_favorite,created_at,updated_at,is_sensitive) VALUES
         ('text','shared','editor',0,0,'2026-08-01T00:00:00Z','2026-08-01T00:00:00Z',0),
         ('text','hunter2','vault',0,1,'2026-08-01T00:00:00Z','2026-08-01T00:00:00Z',0),
         ('text','masked','editor',0,1,'2026-08-01T00:00:00Z','2026-08-01T00:00:00Z',1),
         ('image','gone.png',NULL,0,0,'2000-01-01T00:00:00Z','2000-01-01T00:00:00Z',0);",
    )?;
    legacy(&dir.path().join("EcoPaste/EcoPaste.db"))?.execute_batch(
        "INSERT INTO history(type,value,search,favorite,createTime) VALUES
         ('text','  shared\n',NULL,1,'2026-01-01 10:00:00'),
         ('html','<i>old</i>','old',1,'2026-01-01 10:00:01'),
         ('text','more',NULL,0,'2026-01-01 10:00:02');",
    )?;
    let storage = Mutex::new(memory());
    let settings = Settings {
        ignored_apps: vec!["1password".into()],
        history_retention_days: 3650,
        max_history_items: 1,
        ..Default::default()
    };
    let snapshots = find(dir.path(), &storage, &settings)?
        .candidates
        .into_iter()
        .map(|source| read(&source.path))
        .collect::<Result<Vec<_>>>()?;
    let mut steps = Vec::new();
    let result = import_all(
        &snapshots,
        &storage,
        || settings.clone(),
        &AtomicBool::new(false),
        |step| steps.push((step.completed, step.total)),
    )?;
    assert_eq!(steps, [(4, 7), (7, 7)]);
    assert_eq!((result.imported, result.existing), (3, 1));
    assert_eq!((result.ignored, result.secrets, result.expired), (1, 1, 1));
    assert_eq!((result.unreadable, result.full), (0, 0));
    let target = storage.lock().unwrap();
    assert_eq!(target.get_pinned_clip_previews(10)?.len(), 2);
    Ok(())
}
