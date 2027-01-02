use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use jiff::{civil::DateTime, tz::TimeZone, Timestamp};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags, Row};
use tauri::{AppHandle, Emitter, Manager};

use super::{
    encode_file_paths, hash_bytes, normalize_label, sync, ClipItem, ClipStorage, ContentType,
    MAX_IMAGE_BYTES,
};
use crate::clipboard::{process_clipboard_image, ProcessedClipboardImage};
use crate::settings::Settings;
use crate::AppState;

#[cfg(test)]
mod tests;

#[derive(Default, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EcoPasteSource {
    total: usize,
    favorites: usize,
    recent: usize,
    limited: bool,
}

#[derive(Default, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EcoPasteResult {
    imported: usize,
    existing: usize,
    skipped: usize,
    unreadable: usize,
    stopped: bool,
}

#[derive(Clone, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EcoPasteProgress {
    completed: usize,
    total: usize,
}

fn custom_root(path: &Path, key: &str) -> Result<Option<PathBuf>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let config: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    if !config.is_object() {
        bail!("Invalid EcoPaste configuration");
    }
    if config.get("environment").is_some_and(|env| env != "prod") {
        return Ok(None);
    }
    let Some(value) = config.pointer(key).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let dir = PathBuf::from(
        value
            .as_str()
            .context("Invalid EcoPaste data directory")?
            .trim(),
    );
    Ok((dir.is_absolute() && !dir.ends_with("dev")).then_some(dir))
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Format {
    Legacy,
    V1,
    V2,
}

impl Format {
    fn detect(db: &Connection, path: &Path) -> Result<Self> {
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if path.ends_with("clipboard.db") {
            let platform = db.column_exists(None, "clipboard_items", "platform")?;
            match (version, platform) {
                (0 | 1, true) => Ok(Self::V1),
                (2, false) => Ok(Self::V2),
                _ => bail!("Unsupported EcoPaste database version {version}"),
            }
        } else if version == 0 && db.table_exists(None, "history")? {
            Ok(Self::Legacy)
        } else {
            bail!("Unsupported EcoPaste database version {version}")
        }
    }

    fn content_sql(self) -> &'static str {
        if self == Self::Legacy {
            "SELECT CASE WHEN type IN ('html','rtf') THEN 'text' ELSE type END,type,value,search,
                    note,NULL,0
             FROM history WHERE rowid=?1"
        } else {
            "SELECT i.kind,i.sub_kind,i.content,i.search_text,i.note,a.name,i.is_sensitive
             FROM clipboard_items i LEFT JOIN clipboard_apps a ON i.source_app_id=a.id
             WHERE i.rowid=?1"
        }
    }
}

struct Candidate {
    path: PathBuf,
    images: Vec<PathBuf>,
    format: Format,
    info: EcoPasteSource,
}

impl Candidate {
    fn inspect(
        path: &Path,
        remaining: usize,
        cutoff: Option<f64>,
        stop: &AtomicBool,
    ) -> Result<Option<Self>> {
        if !path.try_exists()? {
            return Ok(None);
        }
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("BEGIN")?;
        let format = Format::detect(&db, path)?;
        db.prepare(format.content_sql())?;
        let sql = if format == Format::Legacy {
            "SELECT coalesce(favorite,0),createTime FROM history"
        } else {
            "SELECT is_pinned OR is_favorite,updated_at FROM clipboard_items"
        };
        let mut stmt = db.prepare(sql)?;
        let mut rows = stmt.query([])?;
        let mut info = EcoPasteSource::default();
        let mut eligible = 0;
        while let Some(row) = rows.next()? {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            info.total += 1;
            if row.get::<_, bool>(0)? {
                info.favorites += 1;
            } else if eligible <= remaining
                && cutoff.is_none_or(|min| row_time(row, 1, format).is_some_and(|time| time >= min))
            {
                eligible += 1;
            }
        }
        info.recent = remaining.min(eligible);
        info.limited = eligible > remaining;
        Ok((info.total > 0).then(|| Self {
            path: path.to_owned(),
            images: Vec::new(),
            format,
            info,
        }))
    }

    fn rank(&self) -> (usize, Format) {
        (self.info.favorites + self.info.recent, self.format)
    }
}

struct Entry {
    rowid: i64,
    pinned: bool,
    favorite: bool,
    copied: Option<f64>,
    updated: Option<f64>,
}

struct Snapshot {
    db: Connection,
    format: Format,
    images: Vec<PathBuf>,
    entries: Vec<Entry>,
}

fn timestamp(raw: &str, format: Format) -> Option<f64> {
    let raw = raw.trim();
    let time = if format == Format::Legacy {
        TimeZone::system()
            .to_timestamp(DateTime::strptime("%Y-%m-%d %H:%M:%S%.f", raw).ok()?)
            .ok()?
    } else {
        raw.parse::<Timestamp>().ok()?
    };
    Some(time.as_second() as f64 + f64::from(time.subsec_nanosecond()) / 1_000_000_000.0)
}

fn row_time(row: &Row<'_>, index: usize, format: Format) -> Option<f64> {
    timestamp(row.get_ref(index).ok()?.as_str().ok()?, format)
}

impl Snapshot {
    fn open(path: &Path, mut images: Vec<PathBuf>, stop: &AtomicBool) -> Result<Option<Self>> {
        let mut db = Connection::open("")?;
        {
            let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            source.execute_batch("BEGIN")?;
            let backup = Backup::new(&source, &mut db)?;
            let mut retries = 0;
            loop {
                if stop.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                match backup.step(256)? {
                    StepResult::Done => break,
                    StepResult::More => retries = 0,
                    StepResult::Busy | StepResult::Locked if retries < 100 => {
                        retries += 1;
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    _ => bail!("EcoPaste database busy"),
                }
            }
        }
        let format = Format::detect(&db, path)?;
        let parent = path.parent().context("Missing EcoPaste folder")?;
        let (folder, sql) = if format != Format::Legacy {
            (
                parent
                    .parent()
                    .context("Missing EcoPaste data root")?
                    .join("resources/clipboard-images/origin"),
                "SELECT rowid,is_pinned,is_favorite,created_at,updated_at FROM clipboard_items",
            )
        } else {
            (
                parent.join("images"),
                "SELECT rowid,0,coalesce(favorite,0),createTime,createTime FROM history",
            )
        };
        images.insert(0, folder);
        let mut entries = Vec::new();
        {
            let mut stmt = db.prepare(sql)?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                if stop.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                let pinned = row.get(1)?;
                entries.push(Entry {
                    rowid: row.get(0)?,
                    pinned,
                    favorite: pinned || row.get(2)?,
                    copied: row_time(row, 3, format),
                    updated: row_time(row, 4, format),
                });
            }
        }
        entries.sort_unstable_by(|a, b| {
            (b.favorite, b.pinned, b.updated, b.copied, b.rowid)
                .partial_cmp(&(a.favorite, a.pinned, a.updated, a.copied, a.rowid))
                .unwrap()
        });
        Ok(Some(Self {
            db,
            format,
            images,
            entries,
        }))
    }

    fn image(&self, name: &str, max_dimension: u32) -> Option<ProcessedClipboardImage> {
        if Path::new(name).file_name()?.to_str()? != name || name.contains(['/', '\\', ':']) {
            return None;
        }
        let path = self.images.iter().find_map(|folder| {
            let mut dir = folder.clone();
            if self.format != Format::Legacy {
                let shard = name.get(..2)?;
                if shard == ".." || dir.join(shard).is_symlink() {
                    return None;
                }
                dir.push(shard);
            }
            let path = dir.join(name);
            let metadata = path.symlink_metadata().ok()?;
            (metadata.is_file() && metadata.len() <= MAX_IMAGE_BYTES).then_some(path)
        })?;
        let image = image::load_from_memory(&fs::read(path).ok()?)
            .ok()?
            .into_rgba8();
        let (width, height) = image.dimensions();
        process_clipboard_image(
            width as usize,
            height as usize,
            image.into_raw(),
            max_dimension,
        )
        .ok()
    }

    fn convert(&self, entry: &Entry, row: &Row<'_>, max_dimension: u32) -> Option<ClipItem> {
        let kind: String = row.get(0).ok()?;
        let sub: Option<String> = row.get(1).ok()?;
        let raw: String = row.get(2).ok()?;
        let mut html = None;
        let mut thumbnail = None;
        let (content_type, content) = match kind.as_str() {
            "text" => {
                let text = match sub.as_deref() {
                    Some("html") => {
                        html = Some(raw);
                        row.get(3).ok()?
                    }
                    Some("rtf") => row.get(3).ok()?,
                    _ => raw,
                };
                if text.trim().is_empty() {
                    return None;
                }
                (ContentType::Text, text.into_bytes())
            }
            "files" => {
                let paths: Vec<String> = if self.format == Format::Legacy {
                    serde_json::from_str(&raw).ok()?
                } else {
                    raw.lines().map(str::to_owned).collect()
                };
                if paths.is_empty() || paths.iter().any(|p| p.is_empty() || p.contains('\0')) {
                    return None;
                }
                (ContentType::Files, encode_file_paths(&paths).into_bytes())
            }
            "image" => {
                let image = self.image(&raw, max_dimension)?;
                thumbnail = Some(image.thumbnail_png);
                (ContentType::Image, image.content_png)
            }
            _ => return None,
        };
        let label = normalize_label(row.get(4).ok()?);
        let private = row.get(6).ok()?
            || sync::private_label(label.as_deref())
            || (content_type != ContentType::Image
                && crate::secrets::detect_secret(std::str::from_utf8(&content).ok()?).is_some());
        let now = Timestamp::now().as_second() as f64;
        Some(ClipItem {
            id: uuid::Uuid::new_v4().to_string(),
            content_type,
            content,
            thumbnail,
            timestamp: entry.updated?.clamp(0.0, now),
            copied_at: Some(entry.copied?.clamp(0.0, now)),
            source_url: None,
            local_only: private.then_some(true),
            is_pinned: entry.favorite,
            pin_order: None,
            label,
            source_app: row.get(5).ok()?,
            html,
            original_text: None,
            annotation: None,
        })
    }

    fn batches(
        &self,
        max_dimension: impl Fn() -> u32,
        stop: &AtomicBool,
        mut process: impl FnMut(Vec<Option<Prepared>>, usize) -> Result<()>,
    ) -> Result<()> {
        let mut stmt = self.db.prepare(self.format.content_sql())?;
        let mut batch = Vec::new();
        let mut bytes = 0;
        for (index, entry) in self.entries.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let item = stmt.query_row([entry.rowid], |row| {
                Ok(self.convert(entry, row, max_dimension()))
            })?;
            batch.push(item.map(|item| {
                bytes += item.content.len() + item.html.as_ref().map_or(0, String::len);
                let hash = hash_bytes(&item.content);
                let private_html = item
                    .html
                    .as_deref()
                    .and_then(crate::secrets::detect_secret)
                    .is_some();
                Prepared {
                    item,
                    hash,
                    private_html,
                }
            }));
            if batch.len() == 32 || bytes >= 2 * 1024 * 1024 || index + 1 == self.entries.len() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                process(std::mem::take(&mut batch), index + 1)?;
                bytes = 0;
            }
        }
        Ok(())
    }

    fn import(
        &self,
        storage: &Mutex<ClipStorage>,
        settings: impl Fn() -> Settings,
        stop: &AtomicBool,
        mut progress: impl FnMut(EcoPasteProgress),
    ) -> Result<EcoPasteResult> {
        let mut result = EcoPasteResult::default();
        self.batches(
            || settings().max_image_dimension,
            stop,
            |batch, completed| {
                {
                    let storage = storage.lock().unwrap();
                    if stop.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    let settings = settings();
                    let tx = storage.conn.unchecked_transaction()?;
                    let mut count = history_count(&tx)?;
                    let cutoff = ClipStorage::history_cutoff(settings.history_retention_days);
                    for clip in batch {
                        let Some(clip) = clip else {
                            result.skipped += 1;
                            result.unreadable += 1;
                            continue;
                        };
                        if !clip.allowed(&settings, cutoff) {
                            result.skipped += 1;
                            continue;
                        }
                        let existing = clip.existing(&tx)?;
                        let mut item = clip.item;
                        if let Some((id, pinned)) = existing {
                            if item.label.is_some() {
                                storage.write_label(&tx, &id, item.label, None)?;
                            }
                            if item.is_pinned && !pinned {
                                let order = storage.first_pin_position(&tx, 1, false)?;
                                storage.pin_at(&tx, &id, order)?;
                                count = count.saturating_sub(1);
                            }
                            result.existing += 1;
                            continue;
                        }
                        if item.is_pinned {
                            item.pin_order = Some(storage.first_pin_position(&tx, 1, false)?);
                        } else if count >= settings.max_history_items {
                            result.skipped += 1;
                            continue;
                        } else {
                            count += 1;
                        }
                        if settings.skip_secrets && clip.private_html {
                            item.html = None;
                        }
                        ClipStorage::insert_row(&tx, &item, &clip.hash)?;
                        if item.is_pinned && storage.paired {
                            sync::stamp_local(&tx, &item.id, sync::Change::Create)?;
                        }
                        result.imported += 1;
                    }
                    tx.commit()?;
                }
                progress(EcoPasteProgress {
                    completed,
                    total: self.entries.len(),
                });
                Ok(())
            },
        )?;
        result.stopped = stop.load(Ordering::Relaxed);
        Ok(result)
    }
}

fn history_count(db: &Connection) -> rusqlite::Result<usize> {
    db.query_row("SELECT count(*) FROM clips WHERE is_pinned=0", [], |r| {
        r.get(0)
    })
}

struct Prepared {
    item: ClipItem,
    hash: String,
    private_html: bool,
}

impl Prepared {
    fn existing(&self, db: &Connection) -> rusqlite::Result<Option<(String, bool)>> {
        ClipStorage::find_duplicate(db, &self.item, &self.hash, None, |row| {
            Ok((row.get("id")?, row.get("is_pinned")?))
        })
    }

    fn allowed(&self, settings: &Settings, cutoff: Option<f64>) -> bool {
        (!settings.skip_secrets || self.item.local_only != Some(true))
            && (self.item.is_pinned || cutoff.is_none_or(|min| self.item.timestamp >= min))
    }
}

fn select_source(
    data: &Path,
    local: &Path,
    storage: &Mutex<ClipStorage>,
    settings: &Settings,
    stop: &AtomicBool,
) -> Result<Option<Candidate>> {
    let mut error = None;
    let mut record_error = |path: &Path, err: anyhow::Error| {
        log::warn!("EcoPaste {}: {err:#}", path.display());
        error.get_or_insert(err);
    };
    let mut paths = Vec::new();
    let moved_images: Vec<PathBuf> = ["com.ayangweb.EcoPaste", "EcoPaste"]
        .map(|folder| data.join(folder).join("tauri-plugin-clipboard-x/images"))
        .into();
    for (default, legacy) in [
        (local.join("com.ayangweb.eco-paste/prod"), false),
        (data.join("com.ayangweb.EcoPaste"), true),
        (data.join("EcoPaste"), true),
    ] {
        let (manifest, key) = if legacy {
            (".store.json", "/globalStore/env/saveDataDir")
        } else {
            ("storage.json", "/dataDir")
        };
        let config = default.join(manifest);
        let custom = match custom_root(&config, key) {
            Ok(dir) => dir,
            Err(err) => {
                record_error(&config, err);
                None
            }
        };
        for root in std::iter::once(default).chain(custom) {
            if legacy {
                paths.push(root.join("EcoPaste.v2.db"));
                paths.push(root.join("EcoPaste.db"));
            } else {
                paths.push(root.join("db/clipboard.db"));
            }
        }
    }

    let count = history_count(&storage.lock().unwrap().conn)?;
    let remaining = settings.max_history_items.saturating_sub(count);
    let cutoff = ClipStorage::history_cutoff(settings.history_retention_days);
    let mut best: Option<Candidate> = None;
    for (index, path) in paths.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if paths[..index].contains(path) {
            continue;
        }
        match Candidate::inspect(path, remaining, cutoff, stop) {
            Ok(Some(mut candidate))
                if best
                    .as_ref()
                    .is_none_or(|old| candidate.rank() > old.rank()) =>
            {
                if candidate.format == Format::Legacy {
                    candidate.images.clone_from(&moved_images);
                }
                best = Some(candidate);
            }
            Ok(_) => {}
            Err(err) => record_error(path, err),
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(None);
    }
    match (best, error) {
        (None, Some(err)) => Err(err),
        (source, _) => Ok(source),
    }
}

fn discover(state: &AppState, stop: &AtomicBool) -> Result<Option<Candidate>> {
    select_source(
        &dirs::data_dir().context("Missing data directory")?,
        &dirs::data_local_dir().context("Missing local directory")?,
        &state.storage,
        &state.settings.get(),
        stop,
    )
}

#[tauri::command]
pub async fn find_ecopaste(app: AppHandle) -> Result<Option<EcoPasteSource>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        discover(&app.state::<AppState>(), &AtomicBool::new(false))
            .map(|source| source.map(|candidate| candidate.info))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_ecopaste(app: AppHandle) -> Result<EcoPasteResult, String> {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<AppState>();
        let mut active = state.ecopaste_import.lock().unwrap();
        if active.is_some() {
            return Err("EcoPaste import already running".into());
        }
        *active = Some(stop.clone());
    }
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<EcoPasteResult> {
        let state = worker.state::<AppState>();
        let source = discover(&state, &stop)?;
        let snapshot = match source {
            Some(candidate) => Snapshot::open(&candidate.path, candidate.images, &stop)?,
            None if stop.load(Ordering::Relaxed) => None,
            None => bail!("EcoPaste data no longer available"),
        };
        let Some(snapshot) = snapshot else {
            return Ok(EcoPasteResult {
                stopped: true,
                ..Default::default()
            });
        };
        snapshot.import(
            &state.storage,
            || state.settings.get(),
            &stop,
            |progress| {
                if let Err(err) = worker.emit("ecopaste-import-progress", progress) {
                    log::warn!("EcoPaste progress: {err}");
                }
            },
        )
    })
    .await;
    *app.state::<AppState>().ecopaste_import.lock().unwrap() = None;
    crate::tray::update_tray_menu(&app);
    let _ = app.emit("clips-used", ());
    result
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop_ecopaste_import(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let active = state.ecopaste_import.lock().unwrap();
        if let Some(stop) = active.as_ref() {
            stop.store(true, Ordering::Relaxed);
        }
    })
    .await
    .map_err(|e| e.to_string())
}
