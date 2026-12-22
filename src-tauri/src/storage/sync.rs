use super::{
    current_timestamp, hash_bytes, string_to_rusqlite_error, ClipItem, ClipStorage, ContentType,
};
use crate::settings::Settings;
use crate::sync::{
    ranges::Ranges,
    wire::{
        Content, CopyInfo, Deletion, Group, Have, Record, RemoteFile, Stamp, Stamped, INLINE_BYTES,
    },
};
use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::borrow::Cow;

mod keys;
pub(super) mod metadata;

const MAX_SEQUENCE: i64 = (1 << 53) - 1;
pub(super) const MAX_PIN_ORDER: i32 = 1_000_000_000;
const CLOCK_SCALE: i64 = 1 << 16;
const MAX_CLOCK: i64 = (1 << 62) - 1;
const MAX_REMOTE_CLOCK: i64 = MAX_CLOCK / 2;

fn valid_clock(time: i64) -> bool {
    (0..=MAX_REMOTE_CLOCK).contains(&time)
}

fn next_sequence(seq: i64) -> Result<i64> {
    seq.checked_add(1)
        .filter(|n| (1..=MAX_SEQUENCE).contains(n))
        .ok_or_else(|| error("Sync sequence exhausted"))
}

pub(super) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("
        CREATE UNIQUE INDEX IF NOT EXISTS idx_sync_key ON clips(sync_key) WHERE sync_key IS NOT NULL;
        CREATE TABLE IF NOT EXISTS sync_identity(
            singleton INTEGER PRIMARY KEY CHECK(singleton=1), binding TEXT NOT NULL,
            secret BLOB NOT NULL, device TEXT, clock INTEGER NOT NULL DEFAULT 0,
            seq INTEGER NOT NULL DEFAULT 0, clipboard INTEGER, favorites INTEGER,
            membership TEXT, received TEXT NOT NULL DEFAULT '{}', excluded TEXT NOT NULL DEFAULT '[]',missing TEXT NOT NULL DEFAULT '[]'
        );
        CREATE TABLE IF NOT EXISTS sync_stamps(key TEXT PRIMARY KEY, state TEXT NOT NULL, authored TEXT NOT NULL DEFAULT '[]');
        CREATE INDEX IF NOT EXISTS idx_sync_unpinned_hash ON sync_stamps(json_extract(state,'$.hash'))
            WHERE json_extract(state,'$.copy') IS NULL;
        CREATE INDEX IF NOT EXISTS idx_sync_favorites ON sync_stamps(key)
            WHERE json_extract(state,'$.pin') IS NOT NULL OR json_extract(state,'$.label') IS NOT NULL
            OR json_extract(state,'$.copy.value.favoriteOnly')=1;
        CREATE TABLE IF NOT EXISTS sync_aliases(alias TEXT PRIMARY KEY, key TEXT NOT NULL, state TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS idx_sync_aliases_key ON sync_aliases(key);
        CREATE TABLE IF NOT EXISTS sync_deleted(author TEXT,seq INTEGER,state TEXT NOT NULL,PRIMARY KEY(author,seq));
        CREATE TABLE IF NOT EXISTS sync_cleared(key TEXT PRIMARY KEY,state TEXT NOT NULL,updated INTEGER NOT NULL DEFAULT (unixepoch()));
        DELETE FROM sync_cleared WHERE updated<unixepoch()-15552000;
        CREATE INDEX IF NOT EXISTS idx_sync_labels ON sync_cleared(key) WHERE json_extract(state,'$.label') IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_sync_recheck ON sync_cleared(key) WHERE json_extract(state,'$.recheck') IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_sync_deleted_key ON sync_deleted(json_extract(state,'$.key'));
        CREATE TABLE IF NOT EXISTS sync_seen(device TEXT PRIMARY KEY, time REAL NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_session(singleton INTEGER PRIMARY KEY CHECK(singleton=1),
            baseline INTEGER NOT NULL DEFAULT 0, importing INTEGER NOT NULL DEFAULT 0);
        CREATE TEMP TABLE IF NOT EXISTS sync_dirty(key TEXT PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS sync_pending(id TEXT PRIMARY KEY,position INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_peers(device TEXT PRIMARY KEY,received TEXT NOT NULL,favorites INTEGER NOT NULL);
    ")
}

fn error(e: impl ToString) -> rusqlite::Error {
    string_to_rusqlite_error(e.to_string())
}

pub(super) fn remote_file_error() -> rusqlite::Error {
    error("remote_files_not_ready")
}

fn json<T: Serialize + ?Sized>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(error)
}

fn parse<T: DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(error)
}

fn binding(hardware: &str, identifier: &str) -> Result<String> {
    if hardware.trim().is_empty() || identifier.is_empty() {
        return Err(error("Missing machine or application identifier"));
    }
    Ok(hash_bytes(json(&(hardware, identifier))?.as_bytes()))
}

fn reset(db: &Connection) -> Result<()> {
    db.execute_batch(
        "DELETE FROM sync_session; DELETE FROM sync_dirty; DELETE FROM sync_seen; DELETE FROM sync_identity; DELETE FROM sync_stamps; DELETE FROM sync_deleted;
        DELETE FROM sync_cleared; DELETE FROM sync_peers; DELETE FROM sync_pending; DELETE FROM sync_aliases;
        UPDATE clips SET sync_key=NULL, source_device_id=NULL WHERE sync_key IS NOT NULL OR source_device_id IS NOT NULL;",
    )
}

fn device(db: &Connection) -> Result<String> {
    db.query_row(
        "SELECT device FROM sync_identity WHERE device IS NOT NULL",
        [],
        |r| r.get(0),
    )
}

fn favorites(db: &Connection) -> Result<bool> {
    db.query_row("SELECT favorites IS 1 FROM sync_identity", [], |r| r.get(0))
}

fn tick(db: &Connection, allocate: bool) -> Result<Stamp> {
    let (clock, device, seq): (i64, String, i64) = db.query_row(
        "SELECT clock,device,seq FROM sync_identity WHERE device IS NOT NULL",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let now = chrono::Utc::now()
        .timestamp_millis()
        .checked_mul(CLOCK_SCALE)
        .ok_or_else(|| error("Invalid system time"))?;
    let time = clock
        .checked_add(1)
        .map(|t| t.max(now))
        .filter(|&t| (1..=MAX_CLOCK).contains(&t))
        .ok_or_else(|| error("Sync clock exhausted"))?;
    let seq = if allocate { next_sequence(seq)? } else { seq };
    db.execute(
        "UPDATE sync_identity SET clock=?1,seq=?2",
        params![time, seq],
    )?;
    Ok(Stamp { time, device, seq })
}

fn observe(db: &Connection, time: i64) -> Result<()> {
    if !valid_clock(time) {
        return Err(error("Invalid sync clock"));
    }
    db.execute("UPDATE sync_identity SET clock=max(clock,?1)", [time])?;
    Ok(())
}

fn group(db: &Connection) -> Result<Option<Group>> {
    let data: Option<String> = db
        .query_row("SELECT membership FROM sync_identity", [], |r| r.get(0))
        .optional()?
        .flatten();
    data.as_deref().map(parse).transpose()
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SyncOptions {
    pub clipboard: Option<bool>,
    pub favorites: Option<bool>,
}

impl ClipStorage {
    pub fn watch_sync(&self, signal: std::sync::Arc<tokio::sync::Notify>) -> Result<()> {
        let mut worker = self.metadata.borrow_mut();
        if worker
            .as_ref()
            .is_none_or(|w| !std::sync::Arc::ptr_eq(&w.signal, &signal))
        {
            *worker = Some(metadata::Worker::new(signal.clone()));
            self.conn.execute_batch(
                "INSERT OR IGNORE INTO sync_dirty SELECT s.key FROM sync_stamps s
                 JOIN clips c ON c.sync_key=s.key WHERE c.content_type='files'
                 AND c.remote_files IS NULL AND json_array_length(s.state,'$.files')=0",
            )?;
        }
        self.conn.create_scalar_function(
            "sync_notify",
            0,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8,
            move |_| {
                signal.notify_one();
                Ok(0)
            },
        )?;
        self.conn.execute_batch("CREATE TEMP TRIGGER IF NOT EXISTS sync_notify_dirty AFTER INSERT ON sync_dirty BEGIN SELECT sync_notify(); END;")
    }

    pub fn take_sync_keys(&self) -> Result<Vec<String>> {
        if let Some(worker) = self.metadata.borrow().as_ref() {
            worker.poll(&self.conn)?;
        }
        let mut stmt = self.conn.prepare("DELETE FROM sync_dirty RETURNING key")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect()
    }

    pub fn sync_session(&self) -> Result<(bool, bool)> {
        self.conn
            .query_row("SELECT baseline,importing FROM sync_session", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map(Option::unwrap_or_default)
    }

    pub fn saved_identity(&self) -> Result<([u8; 32], String)> {
        self.conn
            .query_row("SELECT secret,device FROM sync_identity", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
    }

    pub fn seen(&self, id: &str) -> Result<Option<f64>> {
        self.conn
            .query_row("SELECT time FROM sync_seen WHERE device=?1", [id], |r| {
                r.get(0)
            })
            .optional()
    }

    pub fn mark_seen(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO sync_seen(device,time) VALUES(?1,?2)",
            params![id, current_timestamp()],
        )?;
        Ok(())
    }

    pub fn favorite_counts(&self) -> Result<(usize, usize)> {
        if self.paired {
            let mut stmt = self.conn.prepare(
                "SELECT id FROM clips WHERE is_pinned=1 AND (local_only IS NULL
                    OR (local_only=0 AND sync_key IS NULL AND (label IS NOT NULL OR content_type='files')))",
            )?;
            let ids = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>>>()?;
            for id in ids {
                eligible(&self.conn, &id)?;
            }
        }
        self.conn.query_row(
            "SELECT count(*),count(*) FILTER(WHERE local_only=1) FROM clips WHERE is_pinned=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    pub(super) fn shares_clip(&self, id: &str) -> Result<bool> {
        let Some(group) = self.sync_group()? else {
            return Ok(false);
        };
        let me = device(&self.conn)?;
        if !group.members.iter().any(|m| !m.removed && m.device != me) {
            return Ok(false);
        }
        self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips c JOIN sync_stamps s ON c.sync_key=s.key
             WHERE c.id=?1 AND c.local_only=0 AND json_extract(s.state,'$.copy') IS NOT NULL
             AND (json_extract(s.state,'$.copy.value.favoriteOnly')=0 OR
                  (?2 AND EXISTS(SELECT 1 FROM sync_peers WHERE favorites=1))))",
            params![id, favorites(&self.conn)?],
            |row| row.get(0),
        )
    }

    pub fn captured_stamp(&self, id: &str) -> Result<Option<(String, Stamp)>> {
        Ok(origin(&self.conn, id)?
            .snapshot
            .and_then(|r| r.copy.map(|c| (r.key, c.stamp))))
    }

    pub fn copied_id(&self, key: &str, author: &str, seq: i64) -> Result<Option<String>> {
        let key = keys::resolve(&self.conn, key)?;
        self.conn.query_row("SELECT id FROM clips JOIN sync_stamps ON sync_key=key
            WHERE key=?1 AND local_only=0 AND content_type!='files' AND json_extract(state,'$.copy.stamp.device')=?2
            AND json_extract(state,'$.copy.stamp.seq')=?3 AND json_extract(state,'$.copy.value.favoriteOnly')=0",
            params![key,author,seq],|r|r.get(0)).optional()
    }

    pub(crate) fn copied_item(
        &self,
        key: &str,
        author: &str,
        seq: i64,
    ) -> Result<Option<ClipItem>> {
        let Some(id) = self.copied_id(key, author, seq)? else {
            return Ok(None);
        };
        self.read_item(&id, true)
    }

    pub fn matches_history(
        &self,
        marker: &super::CopyMarker,
        remote: bool,
    ) -> Result<Option<String>> {
        self.conn.query_row("SELECT id FROM clips WHERE content_type=?1 AND content_hash=?2 AND remote_files IS NULL
            AND (NOT ?3 OR source_device_id IS NOT NULL) ORDER BY timestamp DESC LIMIT 1",
            params![marker.content_type.as_db_value(),marker.hash,remote],|r|r.get(0)).optional()
    }

    pub fn verify_sync_identity(&mut self, identifier: &str) -> Result<()> {
        if let Some(grouped) = self
            .conn
            .query_row(
                "SELECT membership IS NOT NULL FROM sync_identity",
                [],
                |r| r.get::<_, bool>(0),
            )
            .optional()?
        {
            if !grouped {
                return self.leave_group();
            }
            self.check_sync_machine(
                &crate::sync::machine::hardware_id().map_err(error)?,
                identifier,
            )?;
        }
        Ok(())
    }

    pub fn check_sync_machine(&mut self, hardware: &str, identifier: &str) -> Result<()> {
        let expected = binding(hardware, identifier)?;
        let stored: Option<String> = self
            .conn
            .query_row("SELECT binding FROM sync_identity", [], |r| r.get(0))
            .optional()?;
        if stored.is_some_and(|v| v != expected) {
            return self.leave_group();
        }
        self.paired = group(&self.conn)?.is_some();
        Ok(())
    }

    pub fn sync_secret(&mut self, hardware: &str, identifier: &str) -> Result<[u8; 32]> {
        self.check_sync_machine(hardware, identifier)?;
        let tx = self.conn.unchecked_transaction()?;
        let stored: Option<Vec<u8>> = tx
            .query_row("SELECT secret FROM sync_identity", [], |r| r.get(0))
            .optional()?;
        if let Some(secret) = stored {
            return secret
                .try_into()
                .map_err(|_| error("Invalid sync key length"));
        }
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(error)?;
        tx.execute(
            "INSERT INTO sync_identity(singleton,binding,secret) VALUES(1,?1,?2)",
            params![binding(hardware, identifier)?, secret.as_slice()],
        )?;
        tx.commit()?;
        Ok(secret)
    }

    pub fn save_device_id(&self, id: &str) -> Result<()> {
        if id.is_empty()
            || self.conn.execute(
                "UPDATE sync_identity SET device=?1 WHERE device IS NULL OR device=?1",
                [id],
            )? != 1
        {
            return Err(error("Missing key or conflicting device identifier"));
        }
        Ok(())
    }

    pub fn leave_group(&mut self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        reset(&tx)?;
        tx.commit()?;
        self.paired = false;
        self.metadata.take();
        if let Some(deleted) = &mut self.deleted {
            if let Some(origin) = &mut deleted.origin {
                origin.key = None;
                origin.device = None;
                origin.snapshot = None;
            }
        }
        Ok(())
    }

    pub fn sync_group(&self) -> Result<Option<Group>> {
        group(&self.conn)
    }

    pub fn sync_time(&self) -> Result<i64> {
        let tx = self.conn.unchecked_transaction()?;
        let time = tick(&tx, false)?.time;
        tx.commit()?;
        Ok(time)
    }

    pub fn merge_group(&mut self, incoming: &Group) -> Result<Option<Group>> {
        self.save_group(incoming, false)
    }

    pub fn save_group(&mut self, incoming: &Group, joining: bool) -> Result<Option<Group>> {
        let tx = self.conn.unchecked_transaction()?;
        let me = device(&tx)?;
        let mut merged = group(&tx)?.unwrap_or_else(|| Group {
            relay: incoming.relay.clone(),
            relay_changed: incoming.relay_changed,
            members: vec![],
        });
        observe(&tx, incoming.relay_changed)?;
        if (incoming.relay_changed, &incoming.relay) > (merged.relay_changed, &merged.relay) {
            merged.relay_changed = incoming.relay_changed;
            merged.relay.clone_from(&incoming.relay);
        }
        for member in &incoming.members {
            observe(&tx, member.changed)?;
            if member.name.trim().is_empty() || member.device.is_empty() {
                return Err(error("Invalid group member"));
            }
            if let Some(old) = merged
                .members
                .iter_mut()
                .find(|m| m.device == member.device)
            {
                if (old.removed, old.changed, &old.name, &old.platform)
                    >= (
                        member.removed,
                        member.changed,
                        &member.name,
                        &member.platform,
                    )
                {
                    continue;
                }
                old.clone_from(member);
            } else {
                merged.members.push(member.clone());
            }
            let mut stmt = tx.prepare(
                "UPDATE clips SET source_device=?1
                 WHERE source_device_id=?2 AND source_device IS NOT ?1 RETURNING id",
            )?;
            let ids = stmt
                .query_map(params![member.name, member.device], |r| {
                    r.get::<_, String>(0)
                })?
                .collect::<Result<Vec<_>>>()?;
            for id in ids {
                Self::sync_fts_for_clip_id_with_conn(&tx, &id)?;
            }
            if member.removed {
                tx.execute("DELETE FROM sync_peers WHERE device=?1", [&member.device])?;
            }
        }
        merged.members.sort_by(|a, b| a.device.cmp(&b.device));
        let own = merged
            .members
            .iter()
            .find(|m| m.device == me)
            .ok_or_else(|| error("Missing local group member"))?;
        if own.removed {
            drop(tx);
            self.leave_group()?;
            return Ok(None);
        }
        tx.execute("UPDATE sync_identity SET membership=?1", [json(&merged)?])?;
        tx.execute(
            "INSERT OR IGNORE INTO sync_session(singleton,baseline) VALUES(1,?1)",
            [joining],
        )?;
        if !merged.members.iter().any(|m| !m.removed && m.device != me)
            && merged.members.iter().any(|m| m.removed)
        {
            tx.execute("UPDATE sync_session SET importing=0,baseline=0", [])?;
            tx.execute("UPDATE sync_identity SET clipboard=NULL,favorites=NULL", [])?;
            tx.execute("DELETE FROM sync_pending", [])?;
        }
        collect_deletions(&tx, &merged, &me)?;
        tx.commit()?;
        self.paired = true;
        Ok(Some(merged))
    }

    pub fn sync_options(&self) -> Result<SyncOptions> {
        Ok(self
            .conn
            .query_row("SELECT clipboard,favorites FROM sync_identity", [], |r| {
                Ok(SyncOptions {
                    clipboard: r.get(0)?,
                    favorites: r.get(1)?,
                })
            })
            .optional()?
            .unwrap_or_default())
    }

    pub fn set_sync_clipboard(&self, enabled: bool) -> Result<()> {
        if self
            .conn
            .execute("UPDATE sync_identity SET clipboard=?1", [enabled])?
            != 1
        {
            return Err(error("Missing sync identity"));
        }
        Ok(())
    }

    pub fn begin_sync_favorites(&self) -> Result<usize> {
        if !self.paired {
            return Err(error("Missing group"));
        }
        let tx = self.conn.unchecked_transaction()?;
        if !favorites(&tx)? {
            tx.execute("UPDATE sync_identity SET favorites=1", [])?;
            tx.execute("UPDATE sync_session SET importing=1", [])?;
            tx.execute(
                "INSERT OR IGNORE INTO sync_dirty SELECT key FROM sync_stamps
                 WHERE json_extract(state,'$.pin') IS NOT NULL OR json_extract(state,'$.label') IS NOT NULL",[]
            )?;
            tx.execute(
                "INSERT INTO sync_pending(id,position)
                 SELECT id,row_number() OVER (ORDER BY pin_order IS NULL,pin_order,timestamp DESC,id)
                 FROM clips c LEFT JOIN sync_stamps s ON s.key=c.sync_key
                 WHERE is_pinned=1 AND json_extract(s.state,'$.pin.value') IS NULL",[]
            )?;
        }
        let mut private = 0;
        {
            let mut stmt = tx.prepare("SELECT id FROM sync_pending JOIN clips USING(id)")?;
            let ids = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>>>()?;
            for id in ids {
                if !eligible(&tx, &id)? {
                    private += 1;
                }
            }
        }
        tx.commit()?;
        Ok(private)
    }

    pub fn finish_sync_favorites(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "SELECT id FROM sync_pending JOIN clips USING(id)
                 WHERE is_pinned=1 ORDER BY position",
            )?;
            let ids = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>>>()?;
            let start = self.first_pin_position(&tx, ids.len(), true)?;
            for (order, id) in (start..=MAX_PIN_ORDER).zip(ids) {
                tx.execute(
                    "UPDATE clips SET pin_order=?1 WHERE id=?2",
                    params![order, id],
                )?;
                stamp_local(&tx, &id, Change::Start)?;
            }
        }
        tx.execute("DELETE FROM sync_pending", [])?;
        tx.execute("UPDATE sync_session SET importing=0", [])?;
        tx.commit()
    }

    pub fn set_sync_favorites(&self, enabled: bool) -> Result<usize> {
        if enabled {
            let private = self.begin_sync_favorites()?;
            self.finish_sync_favorites()?;
            Ok(private)
        } else {
            if !self.paired {
                return Err(error("Missing group"));
            }
            let tx = self.conn.unchecked_transaction()?;
            tx.execute("UPDATE sync_identity SET favorites=0", [])?;
            tx.execute("UPDATE sync_session SET importing=0", [])?;
            tx.execute("DELETE FROM sync_pending", [])?;
            tx.commit()?;
            Ok(0)
        }
    }
}

pub(super) fn private_label(label: Option<&str>) -> bool {
    label.and_then(crate::secrets::detect_secret).is_some()
}

pub(super) fn eligible(db: &Connection, id: &str) -> Result<bool> {
    let (local, restricted): (Option<bool>, bool) = db.query_row(
        "SELECT local_only,label,
            CASE WHEN content_type='files' AND remote_files IS NULL AND local_only IS NOT 1 THEN content END
         FROM clips WHERE id=?1",
        [id],
        |r| {
            let restricted = private_label(r.get_ref(1)?.as_str_or_null()?)
                || match r.get_ref(2)?.as_blob_or_null()? {
                    Some(bytes) => !metadata::syncable(bytes)?,
                    None => false,
                };
            Ok((r.get(0)?, restricted))
        },
    )?;
    if restricted && local != Some(true) {
        db.execute("UPDATE clips SET local_only=1 WHERE id=?1", [id])?;
        return Ok(false);
    }
    if let Some(local) = local {
        return Ok(!local);
    }
    let private = db.query_row(
        "SELECT content_type,content,original_text FROM clips WHERE id=?1",
        [id],
        |r| {
            Ok(r.get::<_, ContentType>(0)? != ContentType::Image
                && crate::secrets::contains_secret(
                    std::str::from_utf8(r.get_ref(1)?.as_blob()?).map_err(error)?,
                    r.get_ref(2)?.as_str_or_null()?,
                ))
        },
    )?;
    db.execute(
        "UPDATE clips SET local_only=?1 WHERE id=?2",
        params![private, id],
    )?;
    Ok(!private)
}

#[derive(Debug, Clone)]
pub(super) struct Origin {
    pub key: Option<String>,
    device: Option<String>,
    name: Option<String>,
    files: Option<String>,
    snapshot: Option<Record>,
    download: Option<String>,
}

impl Origin {
    pub(super) fn remote(&self) -> bool {
        self.files.is_some()
    }
}

pub(super) fn origin(db: &Connection, id: &str) -> Result<Origin> {
    db.query_row(
        "SELECT sync_key,source_device_id,source_device,remote_files,s.state,download
         FROM clips c LEFT JOIN sync_stamps s ON c.sync_key=s.key WHERE id=?1",
        [id],
        |r| {
            Ok(Origin {
                key: r.get(0)?,
                device: r.get(1)?,
                name: r.get(2)?,
                files: r.get(3)?,
                download: r.get(5)?,
                snapshot: r.get_ref(4)?.as_str_or_null()?.map(parse).transpose()?,
            })
        },
    )
}

pub(super) fn restore(db: &Connection, id: &str, origin: &Origin, paired: bool) -> Result<()> {
    let key = origin
        .key
        .as_deref()
        .map(|key| keys::resolve(db, key))
        .transpose()?;
    db.execute(
        "UPDATE clips SET sync_key=?1,source_device_id=?2,source_device=?3,remote_files=?4,download=?6 WHERE id=?5",
        params![key,origin.device,origin.name,origin.files,id,origin.download])?;
    if let Some(key) = key.filter(|_| paired) {
        if let Some(record) = &origin.snapshot {
            let mut record = record.clone();
            record.key = key;
            save(db, &record)?;
        }
        stamp_local(db, id, Change::Undo)?;
    }
    ClipStorage::sync_fts_for_clip_id_with_conn(db, id)
}

fn safe(value: Option<String>) -> Option<String> {
    value.filter(|v| crate::secrets::detect_secret(v).is_none())
}

fn valid_filename(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', '\0'])
}

fn filenames(files: &[RemoteFile]) -> Result<Vec<u8>> {
    let names = files
        .iter()
        .map(|file| file.name.as_str())
        .collect::<Vec<_>>();
    if names.is_empty() || names.iter().any(|name| !valid_filename(name)) {
        return Err(error("Invalid remote file name"));
    }
    Ok(json(&names)?.into_bytes())
}

fn state(db: &Connection, key: &str) -> Result<Option<Record>> {
    db.query_row("SELECT state FROM sync_stamps WHERE key=?1", [key], |r| {
        parse(r.get_ref(0)?.as_str()?)
    })
    .optional()
}

fn save(db: &Connection, record: &Record) -> Result<()> {
    db.execute(
        "INSERT INTO sync_stamps(key,state) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET state=excluded.state",
        params![record.key, json(record)?],
    )?;
    Ok(())
}

fn stamp<T>(value: &Option<Stamped<T>>) -> Option<&Stamp> {
    value.as_ref().map(|v| &v.stamp)
}

fn stamps(record: &Record) -> impl Iterator<Item = &Stamp> {
    [
        stamp(&record.alias),
        stamp(&record.copy),
        stamp(&record.label),
        stamp(&record.pin),
        record.deleted.as_ref().map(|d| &d.stamp),
    ]
    .into_iter()
    .flatten()
}

fn pinned(record: &Record) -> bool {
    record.pin.as_ref().is_some_and(|p| p.value.is_some())
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) enum Change {
    Capture,
    Pin,
    Label,
    Create,
    Edit,
    Undo,
    Order,
    Start,
}

pub(super) fn stamp_local(db: &Connection, id: &str, change: Change) -> Result<()> {
    let row = db.query_row(
        "SELECT sync_key,content_type,content_hash,length(content),label,pin_order,is_pinned,
         remote_files IS NOT NULL FROM clips WHERE id=?1",
        [id],
        |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, ContentType>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, u64>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<i32>>(5)?,
                r.get::<_, bool>(6)?,
                r.get::<_, bool>(7)?,
            ))
        },
    )?;
    let (key, kind, hash, bytes, label, pin, is_pin, remote) = row;
    if remote && key.is_none() {
        return Ok(());
    }
    if !eligible(db, id)? {
        if key.is_some() {
            clear_one(db, id)?;
            db.execute("UPDATE clips SET sync_key=NULL WHERE id=?1", [id])?;
        }
        return Ok(());
    }
    if key.is_none() && !is_pin && matches!(change, Change::Label | Change::Pin) {
        return Ok(());
    }
    let author = tick(db, true)?;
    let seq = author.seq;
    let key = if let Some(key) = key {
        key
    } else {
        let file_device = (kind == ContentType::Files).then_some(author.device.as_str());
        let initial_label = if is_pin { label.as_deref() } else { None };
        let initial = keys::initial(&kind, &hash, file_device, initial_label)?;
        let mut key = keys::resolve(db, &initial)?;
        if db.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE sync_key=?1)",
            [&key],
            |r| r.get::<_, bool>(0),
        )? {
            key = hash_bytes(uuid::Uuid::new_v4().as_bytes());
        } else if change == Change::Capture && !is_pin && kind != ContentType::Files {
            key = keys::recopy(db, key, &kind, &hash)?;
        }
        db.execute("UPDATE clips SET sync_key=?1 WHERE id=?2", params![key, id])?;
        key
    };
    let mut record = state(db, &key)?.unwrap_or(Record {
        key,
        alias: None,
        content_type: kind,
        hash,
        copy: None,
        label: None,
        pin: None,
        deleted: None,
        content_bytes: bytes,
        inline: None,
        files: vec![],
    });
    let fresh = record.copy.is_none();
    let rewrite = matches!(change, Change::Create | Change::Edit | Change::Undo);
    if fresh || rewrite || change == Change::Capture {
        let favorite_only = match change {
            Change::Capture => false,
            Change::Undo => record.copy.as_ref().is_some_and(|c| c.value.favorite_only),
            _ => is_pin,
        };
        let info = db.query_row(
            "SELECT copied_at,source_app,source_url,html,source_device_id FROM clips WHERE id=?1",
            [id],
            |r| {
                let html = safe(r.get(3)?);
                Ok(CopyInfo {
                    copied_at: r.get::<_, Option<f64>>(0)?.unwrap_or(0.0),
                    source_app: r.get(1)?,
                    source_url: safe(r.get(2)?),
                    has_html: html.is_some(),
                    html_hash: html.map(|s| hash_bytes(s.as_bytes())),
                    device: r
                        .get::<_, Option<String>>(4)?
                        .unwrap_or_else(|| author.device.clone()),
                    favorite_only,
                })
            },
        )?;
        if record.content_type == ContentType::Files
            && !remote
            && (fresh || change == Change::Capture)
        {
            let names = db.query_row("SELECT content FROM clips WHERE id=?1", [id], |r| {
                filenames(&metadata::entries(r.get_ref(0)?.as_blob()?)?.1)
            })?;
            record.files.clear();
            record.content_bytes = names.len() as u64;
            record.hash = hash_bytes(&names);
        }
        record.copy = Some(Stamped {
            stamp: author.clone(),
            value: info,
        });
    }
    if rewrite || change == Change::Label || change == Change::Start || (fresh && label.is_some()) {
        record.label = Some(Stamped {
            stamp: author.clone(),
            value: label,
        });
    }
    if change == Change::Pin
        || (is_pin && (fresh || rewrite || matches!(change, Change::Order | Change::Start)))
    {
        record.pin = Some(Stamped {
            stamp: author,
            value: is_pin.then_some(pin.unwrap_or(0)),
        });
    }
    save(db, &record)?;
    remember_sequence(db, &record.key, seq)
}

fn remember_sequence(db: &Connection, key: &str, seq: i64) -> Result<()> {
    let mut authored: Ranges = db.query_row(
        "SELECT authored FROM sync_stamps WHERE key=?1",
        [key],
        |r| parse(r.get_ref(0)?.as_str()?),
    )?;
    authored.insert(seq, seq);
    db.execute(
        "UPDATE sync_stamps SET authored=?1 WHERE key=?2",
        params![json(&authored)?, key],
    )?;
    mark_dirty(db, key)?;
    Ok(())
}

#[derive(Default, Serialize, Deserialize)]
struct Floor {
    copy: Option<Stamp>,
    label: Option<Stamp>,
    pin: Option<Stamp>,
    deletion: Option<Stamp>,
    seen_pin: Option<Stamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recheck: Option<Stamp>,
}

impl Floor {
    fn load(db: &Connection, key: &str) -> Result<Self> {
        Ok(db
            .query_row("SELECT state FROM sync_cleared WHERE key=?1", [key], |r| {
                parse(r.get_ref(0)?.as_str()?)
            })
            .optional()?
            .unwrap_or_default())
    }

    fn save(&self, db: &Connection, key: &str) -> Result<()> {
        db.execute(
            "INSERT OR REPLACE INTO sync_cleared(key,state) VALUES(?1,?2)",
            params![key, json(self)?],
        )?;
        Ok(())
    }

    fn delete(&mut self, d: &Deletion) {
        if self.deletion.as_ref() < Some(&d.stamp) {
            self.deletion = Some(d.stamp.clone());
        }
        if self.seen_pin < d.seen_pin {
            self.seen_pin.clone_from(&d.seen_pin);
            self.recheck = None;
        }
    }

    fn clear(&mut self, r: &Record) {
        self.copy = self.copy.take().max(stamp(&r.copy).cloned());
        self.label = self.label.take().max(stamp(&r.label).cloned());
        self.pin = self.pin.take().max(stamp(&r.pin).cloned());
    }
}

fn mark_dirty(db: &Connection, key: &str) -> Result<()> {
    db.execute("INSERT OR IGNORE INTO sync_dirty(key) VALUES(?1)", [key])?;
    Ok(())
}

fn exclude(db: &Connection, r: &Record) -> Result<()> {
    let me = device(db)?;
    let mut excluded: Ranges = db.query_row("SELECT excluded FROM sync_identity", [], |r| {
        parse(r.get_ref(0)?.as_str()?)
    })?;
    let authored: Ranges = db.query_row(
        "SELECT authored FROM sync_stamps WHERE key=?1",
        [&r.key],
        |row| parse(row.get_ref(0)?.as_str()?),
    )?;
    excluded.extend(&authored);
    for s in stamps(r).filter(|s| s.device == me) {
        excluded.insert(s.seq, s.seq);
    }
    db.execute("UPDATE sync_identity SET excluded=?1", [json(&excluded)?])?;
    Ok(())
}

fn clear_one(db: &Connection, id: &str) -> Result<()> {
    let Some(mut r) = origin(db, id)?.snapshot else {
        return Ok(());
    };
    let mut floor = Floor::load(db, &r.key)?;
    floor.clear(&r);
    floor.save(db, &r.key)?;
    exclude(db, &r)?;
    if r.pin.is_some() && !pinned(&r) && stamp(&r.pin) != stamp(&r.copy) {
        r.copy = None;
        r.label = None;
        r.files.clear();
        save(db, &r)?;
    } else {
        db.execute("DELETE FROM sync_stamps WHERE key=?1", [r.key])?;
    }
    Ok(())
}

pub(super) fn clear_ids(db: &Connection, ids: &[String]) -> Result<()> {
    for id in ids {
        clear_one(db, id)?;
    }
    Ok(())
}

pub(super) fn clear_history(db: &Connection) -> Result<()> {
    let mut stmt = db.prepare("SELECT id FROM clips WHERE is_pinned=0 AND sync_key IS NOT NULL")?;
    let ids = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<_>>>()?;
    clear_ids(db, &ids)
}

pub(super) fn unpin(db: &Connection, id: &str) -> Result<bool> {
    stamp_local(db, id, Change::Pin)?;
    let Some(r) = origin(db, id)?.snapshot else {
        return Ok(false);
    };
    let floor = Floor::load(db, &r.key)?;
    if !pinned(&r) && stamp(&r.copy) <= floor.copy.as_ref().max(floor.deletion.as_ref()) {
        clear_one(db, id)?;
        ClipStorage::delete_rows(db, &[id.to_owned()])?;
        return Ok(true);
    }
    Ok(false)
}

pub(crate) fn tombstone(r: &Record, d: &Deletion) -> Record {
    Record {
        key: r.key.clone(),
        alias: None,
        hash: r.hash.clone(),
        content_type: r.content_type.clone(),
        content_bytes: 0,
        copy: None,
        pin: None,
        label: None,
        files: vec![],
        inline: None,
        deleted: Some(d.clone()),
    }
}

fn remember_delete(db: &Connection, r: &Record, d: &Deletion) -> Result<()> {
    db.execute(
        "INSERT INTO sync_deleted(author,seq,state) VALUES(?1,?2,?3)
         ON CONFLICT(author,seq) DO NOTHING",
        params![d.stamp.device, d.stamp.seq, json(&tombstone(r, d))?],
    )?;
    Ok(())
}

pub(super) fn delete_local(db: &Connection, id: &str) -> Result<()> {
    let Some(r) = origin(db, id).optional()?.and_then(|o| o.snapshot) else {
        return Ok(());
    };
    let mut floor = Floor::load(db, &r.key)?;
    let d = Deletion {
        stamp: tick(db, true)?,
        seen_pin: stamp(&r.pin).cloned().max(floor.seen_pin.clone()),
        favorite_only: r.copy.as_ref().is_some_and(|c| c.value.favorite_only),
    };
    floor.label = floor.label.take().max(stamp(&r.label).cloned());
    if d.favorite_only {
        floor.copy = floor.copy.take().max(stamp(&r.copy).cloned());
    }
    floor.delete(&d);
    floor.save(db, &r.key)?;
    remember_delete(db, &r, &d)?;
    mark_dirty(db, &r.key)?;
    db.execute("DELETE FROM sync_stamps WHERE key=?1", [r.key])?;
    db.execute("UPDATE clips SET sync_key=NULL WHERE id=?1", [id])?;
    Ok(())
}

pub(crate) fn valid_ranges(ranges: &Ranges) -> bool {
    ranges.is_valid() && ranges.last() <= MAX_SEQUENCE
}

fn valid(have: &Have) -> Result<()> {
    if !have.values().all(valid_ranges) {
        return Err(error("Invalid sync intervals"));
    }
    Ok(())
}

fn knows(have: &Have, s: &Stamp) -> bool {
    have.get(&s.device).is_some_and(|r| r.contains(s.seq))
}

fn received(db: &Connection) -> Result<Have> {
    db.query_row("SELECT received FROM sync_identity", [], |r| {
        parse(r.get_ref(0)?.as_str()?)
    })
}

fn store_received(db: &Connection, have: &Have) -> Result<()> {
    db.execute("UPDATE sync_identity SET received=?1", [json(have)?])?;
    Ok(())
}

fn deletions(db: &Connection) -> Result<Vec<Record>> {
    let mut stmt = db.prepare("SELECT state FROM sync_deleted")?;
    let rows = stmt.query_map([], |r| parse(r.get_ref(0)?.as_str()?))?;
    rows.collect()
}

fn collect_deletions(db: &Connection, members: &Group, me: &str) -> Result<()> {
    let mut peers = Vec::<(Have, bool)>::new();
    for member in members
        .members
        .iter()
        .filter(|m| !m.removed && m.device != me)
    {
        let Some(have) = db
            .query_row(
                "SELECT received,favorites FROM sync_peers WHERE device=?1",
                [&member.device],
                |r| Ok((parse(r.get_ref(0)?.as_str()?)?, r.get(1)?)),
            )
            .optional()?
        else {
            return Ok(());
        };
        peers.push(have);
    }
    let mut withheld = Ranges::default();
    for record in deletions(db)? {
        let d = record.deleted.unwrap();
        if peers
            .iter()
            .all(|(h, share)| (d.favorite_only && !share) || knows(h, &d.stamp))
        {
            if d.favorite_only {
                if d.stamp.device == me {
                    withheld.insert(d.stamp.seq, d.stamp.seq);
                }
                let mut floor = Floor::load(db, &record.key)?;
                if d.seen_pin.is_some() && d.seen_pin == floor.seen_pin {
                    let recheck = peers.iter().any(|(h, share)| !share && !knows(h, &d.stamp));
                    floor.recheck = recheck.then_some(d.stamp.clone());
                    floor.save(db, &record.key)?;
                }
            }
            db.execute(
                "DELETE FROM sync_deleted WHERE author=?1 AND seq=?2",
                params![d.stamp.device, d.stamp.seq],
            )?;
        }
    }
    if withheld.last() > 0 {
        let mut excluded: Ranges =
            db.query_row("SELECT excluded FROM sync_identity", [], |row| {
                parse(row.get_ref(0)?.as_str()?)
            })?;
        excluded.extend(&withheld);
        db.execute("UPDATE sync_identity SET excluded=?1", [json(&excluded)?])?;
    }
    Ok(())
}

fn repair_counter(db: &Connection, peer: &Have) -> Result<()> {
    let me = device(db)?;
    let Some(high) = peer.get(&me).map(Ranges::last) else {
        return Ok(());
    };
    let seq: i64 = db.query_row("SELECT seq FROM sync_identity", [], |r| r.get(0))?;
    if high <= seq {
        return Ok(());
    }
    if high > MAX_SEQUENCE / 2 {
        return Err(error("Invalid restored sync sequence"));
    }
    let mut stmt = db.prepare("SELECT state FROM sync_stamps")?;
    let mut records = stmt
        .query_map([], |r| parse::<Record>(r.get_ref(0)?.as_str()?))?
        .collect::<Result<Vec<_>>>()?;
    let mut deleted = deletions(db)?;
    let mut stmt = db.prepare(
        "SELECT alias,state FROM sync_aliases WHERE json_extract(state,'$.alias.stamp.device')=?1",
    )?;
    let links = stmt
        .query_map([&me], |row| {
            Ok((
                row.get::<_, String>(0)?,
                parse::<Record>(row.get_ref(1)?.as_str()?)?,
            ))
        })?
        .collect::<Result<Vec<_>>>()?;
    let mut ids = std::collections::BTreeMap::new();
    for s in records
        .iter()
        .chain(&deleted)
        .chain(links.iter().map(|(_, r)| r))
        .flat_map(stamps)
        .filter(|s| s.device == me)
    {
        ids.insert(s.seq, 0);
    }
    let mut next = high;
    for value in ids.values_mut() {
        next = next_sequence(next)?;
        *value = next;
    }
    let mut excluded: Ranges = db.query_row("SELECT excluded FROM sync_identity", [], |r| {
        parse(r.get_ref(0)?.as_str()?)
    })?;
    let mut missing: Ranges = db.query_row("SELECT missing FROM sync_identity", [], |r| {
        parse(r.get_ref(0)?.as_str()?)
    })?;
    missing.insert(next_sequence(seq)?, high);
    excluded.extend(&missing);
    db.execute(
        "UPDATE sync_identity SET seq=?1,excluded=?2,missing=?3",
        params![next, json(&excluded)?, json(&missing)?],
    )?;
    for r in &mut records {
        for s in [
            r.copy.as_mut().map(|c| &mut c.stamp),
            r.pin.as_mut().map(|p| &mut p.stamp),
            r.label.as_mut().map(|l| &mut l.stamp),
        ]
        .into_iter()
        .flatten()
        {
            if s.device == me {
                s.seq = ids[&s.seq];
            }
        }
        save(db, r)?;
    }
    for (alias, mut link) in links {
        let stamp = &mut link.alias.as_mut().unwrap().stamp;
        stamp.seq = ids[&stamp.seq];
        db.execute(
            "UPDATE sync_aliases SET state=?1 WHERE alias=?2",
            params![json(&link)?, alias],
        )?;
    }
    db.execute("DELETE FROM sync_deleted WHERE author=?1", [&me])?;
    for r in &mut deleted {
        let mut d = r.deleted.take().unwrap();
        if d.stamp.device == me {
            d.stamp.seq = ids[&d.stamp.seq];
            remember_delete(db, r, &d)?;
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct Changes {
    pub records: Vec<Record>,
    pub covers: Ranges,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Text(Content),
    Image(Vec<u8>),
}

impl ClipStorage {
    pub fn sync_have(&self) -> Result<Have> {
        let mut have = self.known_sequences()?;
        if !favorites(&self.conn)? {
            let me = device(&self.conn)?;
            let mut hidden = Ranges::default();
            let mut stmt = self.conn.prepare(
                "SELECT state FROM sync_stamps WHERE json_extract(state,'$.pin') IS NOT NULL
                 OR json_extract(state,'$.label') IS NOT NULL OR json_extract(state,'$.copy.value.favoriteOnly')=1"
            )?;
            let records = stmt.query_map([], |row| parse::<Record>(row.get_ref(0)?.as_str()?))?;
            for record in records {
                omit_favorite_stamps(&record?, &me, &mut hidden);
            }
            if let Some(local) = have.get_mut(&me) {
                *local = local.without(&hidden);
            }
        }
        let mut missing = Have::new();
        let mut stmt = self.conn.prepare(
            "SELECT state FROM sync_cleared
             WHERE json_extract(state,'$.recheck') IS NOT NULL",
        )?;
        let floors = stmt.query_map([], |row| parse::<Floor>(row.get_ref(0)?.as_str()?))?;
        for floor in floors {
            let floor = floor?;
            let deleted_copy = floor.copy.filter(|s| Some(s) <= floor.recheck.as_ref());
            for s in deleted_copy.into_iter().chain(floor.seen_pin) {
                missing.entry(s.device).or_default().insert(s.seq, s.seq);
            }
        }
        let mut stmt = self.conn.prepare(
            "SELECT c.state,s.state FROM sync_cleared c JOIN sync_stamps s ON s.key=c.key
             WHERE json_extract(s.state,'$.copy') IS NOT NULL AND json_extract(c.state,'$.label') IS NOT NULL"
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let floor: Floor = parse(row.get_ref(0)?.as_str()?)?;
            let current: Record = parse(row.get_ref(1)?.as_str()?)?;
            if let Some(label) = floor.label {
                if Some(&label) > stamp(&current.label)
                    && (pinned(&current) || Some(&label) > floor.deletion.as_ref())
                {
                    missing
                        .entry(label.device)
                        .or_default()
                        .insert(label.seq, label.seq);
                }
            }
        }
        for (author, lost) in missing {
            if let Some(known) = have.get_mut(&author) {
                *known = known.without(&lost);
            }
        }
        Ok(have)
    }

    fn known_sequences(&self) -> Result<Have> {
        let mut have = received(&self.conn)?;
        let (me, seq, holes): (String, i64, Ranges) =
            self.conn
                .query_row("SELECT device,seq,missing FROM sync_identity", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, parse(r.get_ref(2)?.as_str()?)?))
                })?;
        have.entry(me)
            .or_default()
            .extend(&Ranges::up_to(seq).without(&holes));
        Ok(have)
    }

    pub fn adopt_have(&self, baseline: &Have) -> Result<()> {
        valid(baseline)?;
        let tx = self.conn.unchecked_transaction()?;
        let mut have = received(&tx)?;
        let me = device(&tx)?;
        for (author, ranges) in baseline {
            if author != &me {
                have.entry(author.clone()).or_default().extend(ranges);
            }
        }
        store_received(&tx, &have)?;
        tx.execute("UPDATE sync_session SET baseline=0", [])?;
        tx.commit()
    }

    pub fn confirm_received(&self, author: &str, covers: &Ranges) -> Result<()> {
        if !valid_ranges(covers) || device(&self.conn)? == author {
            return Err(error("Invalid author coverage"));
        }
        let tx = self.conn.unchecked_transaction()?;
        let mut have = received(&tx)?;
        have.entry(author.to_owned()).or_default().extend(covers);
        store_received(&tx, &have)?;
        tx.commit()
    }

    pub fn save_peer_have(&self, peer: &str, have: &Have, peer_favorites: bool) -> Result<()> {
        valid(have)?;
        let tx = self.conn.unchecked_transaction()?;
        let members = group(&tx)?.ok_or_else(|| error("Missing group"))?;
        let me = device(&tx)?;
        if me == peer
            || !members
                .members
                .iter()
                .any(|m| m.device == peer && !m.removed)
        {
            return Err(error("Not a current peer"));
        }
        repair_counter(&tx, have)?;
        tx.execute(
            "INSERT OR REPLACE INTO sync_peers(device,received,favorites) VALUES(?1,?2,?3)",
            params![peer, json(have)?, peer_favorites],
        )?;
        collect_deletions(&tx, &members, &me)?;
        tx.commit()
    }

    #[cfg(test)]
    pub fn sync_record(&self, id: &str, peer_favorites: bool) -> Result<Option<Record>> {
        let mut record = origin(&self.conn, id)?.snapshot;
        if let Some(r) = &mut record {
            if !peer_favorites || !favorites(&self.conn)? {
                if r.copy.as_ref().is_some_and(|c| c.value.favorite_only) {
                    return Ok(None);
                }
                r.pin = None;
                r.label = None;
            }
            self.inline_record(r)?;
        }
        Ok(record)
    }

    pub fn sync_payload(&self, key: &str, hash: &str, peer_favorites: bool) -> Result<Payload> {
        let key = keys::resolve(&self.conn, key)?;
        if !peer_favorites || !favorites(&self.conn)? {
            let current = state(&self.conn, &key)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            if current.copy.is_none_or(|c| c.value.favorite_only) {
                return Err(error("Favorite sharing is disabled"));
            }
        }
        self.read_payload(&key, hash)
    }

    fn read_payload(&self, key: &str, hash: &str) -> Result<Payload> {
        self.conn.query_row(
            "SELECT content_type,content,html FROM clips
             WHERE sync_key=?1 AND content_hash=?2 AND local_only=0",
            params![key, hash],
            |r| {
                let bytes = r.get::<_, Vec<u8>>(1)?;
                match r.get::<_, ContentType>(0)? {
                    ContentType::Text => Ok(Payload::Text(Content {
                        text: String::from_utf8(bytes).map_err(error)?,
                        html: safe(r.get(2)?),
                    })),
                    ContentType::Image => Ok(Payload::Image(bytes)),
                    ContentType::Files => Err(remote_file_error()),
                }
            },
        )
    }

    fn inline_record(&self, r: &mut Record) -> Result<()> {
        if r.copy.is_some()
            && r.content_type == ContentType::Text
            && r.content_bytes <= INLINE_BYTES as u64
        {
            if let Payload::Text(content) = self.read_payload(&r.key, &r.hash)? {
                if content.text.len() + content.html.as_ref().map_or(0, String::len) <= INLINE_BYTES
                {
                    r.inline = Some(content);
                }
            }
        }
        Ok(())
    }

    pub fn sync_reader(&self) -> Result<Option<Self>> {
        let mut reader = self.read_snapshot()?;
        if let Some(reader) = &mut reader {
            reader.deleted = self
                .deleted
                .as_ref()
                .filter(|d| d.origin.as_ref().is_some_and(Origin::remote))
                .cloned();
        }
        Ok(reader)
    }

    pub fn export_changes(
        &self,
        peer: &Have,
        peer_favorites: bool,
        all_favorites: bool,
    ) -> Result<Changes> {
        self.export_selected(peer, peer_favorites, all_favorites, None)
    }

    pub fn export_selected(
        &self,
        peer: &Have,
        peer_favorites: bool,
        all_favorites: bool,
        keys: Option<&[String]>,
    ) -> Result<Changes> {
        valid(peer)?;
        let me = device(&self.conn)?;
        let share = peer_favorites && favorites(&self.conn)?;
        let (seq, mut omitted): (i64, Ranges) =
            self.conn
                .query_row("SELECT seq,excluded FROM sync_identity", [], |r| {
                    Ok((r.get(0)?, parse(r.get_ref(1)?.as_str()?)?))
                })?;
        let mut records = vec![];
        let keys = keys
            .map(|keys| {
                let resolved = keys
                    .iter()
                    .map(|key| keys::resolve(&self.conn, key))
                    .collect::<Result<Vec<_>>>()?;
                json(&resolved)
            })
            .transpose()?;
        let selection = if keys.is_some() {
            "s.key IN (SELECT value FROM json_each(?1))"
        } else {
            "?1 IS NULL"
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT s.state, CASE WHEN c.is_pinned THEN json_extract(s.authored,'$[#-1][1]') END
             FROM sync_stamps s LEFT JOIN clips c ON c.sync_key=s.key
             WHERE {selection} AND (c.local_only=0 OR (c.id IS NULL AND json_extract(s.state,'$.copy') IS NULL))"
        ))?;
        let rows = stmt.query_map([&keys], |r| {
            Ok((
                parse::<Record>(r.get_ref(0)?.as_str()?)?,
                r.get::<_, Option<i64>>(1)?,
            ))
        })?;
        for row in rows {
            let (mut r, latest) = row?;
            if r.content_type == ContentType::Files && r.copy.is_some() && r.files.is_empty() {
                for s in stamps(&r).filter(|s| s.device == me) {
                    omitted.insert(s.seq, s.seq);
                }
                continue;
            }
            let pending = latest.filter(|&seq| {
                pinned(&r)
                    && r.label.is_some()
                    && !omitted.contains(seq)
                    && !peer.get(&me).is_some_and(|known| known.contains(seq))
            });
            if !share {
                if let Some(seq) = pending {
                    omitted.insert(seq, seq);
                }
                let hidden = r.copy.as_ref().is_some_and(|c| c.value.favorite_only);
                omit_favorite_stamps(&r, &me, &mut omitted);
                if hidden {
                    continue;
                }
                r.label = None;
                r.pin = None;
            }
            if (share && (pending.is_some() || (all_favorites && pinned(&r))))
                || stamps(&r).any(|s| !knows(peer, s))
            {
                self.inline_record(&mut r)?;
                records.push(r);
            }
        }
        let deleted = if let Some(keys) = &keys {
            let mut stmt=self.conn.prepare("SELECT state FROM sync_deleted WHERE json_extract(state,'$.key') IN (SELECT value FROM json_each(?1))")?;
            let rows = stmt.query_map([keys], |r| parse::<Record>(r.get_ref(0)?.as_str()?))?;
            rows.collect::<Result<Vec<_>>>()?
        } else {
            deletions(&self.conn)?
        };
        let held = self
            .deleted
            .as_ref()
            .and_then(|d| d.origin.as_ref())
            .filter(|o| o.remote())
            .and_then(|o| o.key.as_ref());
        for tombstone in deleted {
            let d = tombstone.deleted.as_ref().unwrap();
            if d.favorite_only && !share {
                if d.stamp.device == me {
                    omitted.insert(d.stamp.seq, d.stamp.seq);
                }
                continue;
            }
            if held == Some(&tombstone.key) && d.stamp.device == me {
                omitted.insert(d.stamp.seq, d.stamp.seq);
                continue;
            }
            if all_favorites || !knows(peer, &d.stamp) {
                if let Some(live) = records
                    .iter_mut()
                    .find(|r| r.key == tombstone.key && r.deleted.is_none())
                {
                    live.deleted = tombstone.deleted;
                } else {
                    records.push(tombstone);
                }
            }
        }
        let mut aliases = self.conn.prepare(&format!(
            "SELECT s.state FROM sync_aliases s WHERE {selection}"
        ))?;
        let links = aliases.query_map([&keys], |row| parse::<Record>(row.get_ref(0)?.as_str()?))?;
        for link in links {
            let link = link?;
            if all_favorites || !knows(peer, stamp(&link.alias).unwrap()) {
                records.push(link);
            }
        }
        records.sort_by_cached_key(|r| {
            (
                r.alias.is_none(),
                std::cmp::Reverse(stamps(r).max().cloned()),
            )
        });
        Ok(Changes {
            records,
            covers: if keys.is_none() {
                Ranges::up_to(seq).without(&omitted)
            } else {
                Ranges::default()
            },
        })
    }

    pub fn expire_delete(&mut self) -> Result<()> {
        if let Some(key) = self
            .deleted
            .as_ref()
            .and_then(|d| d.origin.as_ref())
            .filter(|o| o.remote())
            .and_then(|o| o.key.as_deref())
        {
            mark_dirty(&self.conn, key)?;
        }
        self.deleted = None;
        self.discard_files();
        Ok(())
    }

    pub(crate) fn source_paths(
        &self,
        key: &str,
        share: bool,
        list: bool,
    ) -> Result<Option<Vec<std::path::PathBuf>>> {
        self.conn.query_row(
            "SELECT CASE WHEN ?3 THEN content END FROM clips c JOIN sync_stamps s ON c.sync_key=s.key JOIN sync_identity i ON i.singleton=1
             WHERE c.sync_key=?1 AND content_type='files' AND local_only=0 AND source_device_id IS NULL AND remote_files IS NULL
             AND json_extract(s.state,'$.copy.value.device')=i.device
             AND ((?2 AND i.favorites=1) OR json_extract(s.state,'$.copy.value.favoriteOnly')=0)",
            params![key,share,list],
            |r| if list {serde_json::from_slice(r.get_ref(0)?.as_blob()?).map_err(error)}else{Ok(vec![])},
        ).optional()
    }

    pub fn remote_files(&self, id: &str) -> Result<Option<Vec<RemoteFile>>> {
        self.conn
            .query_row("SELECT remote_files FROM clips WHERE id=?1", [id], |r| {
                r.get_ref(0)?.as_str_or_null()?.map(parse).transpose()
            })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    NeedContent,
    Inserted(String),
    Updated(String),
    Deleted(String),
    Ignored,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ApplyResult {
    pub change: Applied,
    pub trimmed: Vec<String>,
}

fn omit_favorite_stamps(r: &Record, me: &str, omitted: &mut Ranges) {
    let hidden = r.copy.as_ref().is_some_and(|c| c.value.favorite_only);
    for s in [
        stamp(&r.label),
        stamp(&r.pin),
        stamp(&r.copy).filter(|_| hidden),
    ]
    .into_iter()
    .flatten()
    .filter(|s| s.device == me)
    {
        omitted.insert(s.seq, s.seq);
    }
}

pub(crate) fn validate_numbers(record: &Record) -> Result<()> {
    for s in stamps(record).chain(record.deleted.iter().filter_map(|d| d.seen_pin.as_ref())) {
        if s.device.is_empty()
            || !(1..=MAX_SEQUENCE).contains(&s.seq)
            || s.time == 0
            || !valid_clock(s.time)
        {
            return Err(error("Invalid stamp"));
        }
    }
    if record
        .pin
        .as_ref()
        .and_then(|p| p.value)
        .is_some_and(|n| !(0..=MAX_PIN_ORDER).contains(&n))
    {
        return Err(error("Invalid favorite position"));
    }
    if record
        .copy
        .as_ref()
        .is_some_and(|c| !(0.0..=((1_u64 << 53) as f64 / 1000.0)).contains(&c.value.copied_at))
    {
        return Err(error("Invalid copy time"));
    }
    Ok(())
}

fn validate(record: &Record) -> Result<Option<Cow<'_, Record>>> {
    validate_numbers(record)?;
    if let Some(alias) = &record.alias {
        if alias.value.len() != 64
            || !alias.value.bytes().all(|b| b.is_ascii_hexdigit())
            || alias.value == record.key
            || record.content_type == ContentType::Files
            || record.copy.is_some()
            || record.pin.is_some()
            || record.label.is_some()
            || record.deleted.is_some()
            || record.inline.is_some()
            || record.content_bytes != 0
        {
            return Err(error("Invalid sync key alias"));
        }
    }
    if record.key.len() != 64
        || record.hash.len() != 64
        || !record
            .key
            .bytes()
            .chain(record.hash.bytes())
            .all(|b| b.is_ascii_hexdigit())
    {
        return Err(error("Invalid sync key or hash"));
    }
    if record.content_type == ContentType::Image && record.content_bytes > super::MAX_IMAGE_BYTES {
        return Ok(record
            .deleted
            .as_ref()
            .map(|d| Cow::Owned(tombstone(record, d))));
    }
    if let Some(copy) = &record.copy {
        let info = &copy.value;
        if info.has_html != info.html_hash.is_some()
            || info
                .source_url
                .as_deref()
                .is_some_and(|v| !crate::links::is_source_url(v))
        {
            return Err(error("Invalid copy information"));
        }
    }
    if record.copy.is_some() && record.content_type == ContentType::Files {
        check_bytes(record, &filenames(&record.files)?)?;
    }
    if record.content_type != ContentType::Files && !record.files.is_empty() {
        return Err(error("Unexpected remote files"));
    }
    if let Some(c) = &record.inline {
        check_bytes(record, c.text.as_bytes())?;
        if record.content_type != ContentType::Text
            || c.text.len() + c.html.as_ref().map_or(0, String::len) > INLINE_BYTES
        {
            return Err(error("Invalid inline content"));
        }
    }
    Ok(Some(Cow::Borrowed(record)))
}

fn newer<T: Clone>(local: &mut Option<Stamped<T>>, remote: &Option<Stamped<T>>) {
    if stamp(remote) > stamp(local) {
        local.clone_from(remote);
    }
}

fn merged_record(
    old: Option<&Record>,
    incoming: &Record,
    share: bool,
    floor: &Floor,
) -> Result<Record> {
    let mut result = if let Some(old) = old {
        if old.hash != incoming.hash || old.content_type != incoming.content_type {
            return Err(error("Sync key has conflicting content"));
        }
        if old.content_type == ContentType::Files
            && old
                .copy
                .as_ref()
                .zip(incoming.copy.as_ref())
                .is_some_and(|(a, b)| a.value.device != b.value.device)
        {
            return Err(error("Remote file origin cannot change"));
        }
        old.clone()
    } else {
        Record {
            key: incoming.key.clone(),
            alias: None,
            content_type: incoming.content_type.clone(),
            hash: incoming.hash.clone(),
            copy: None,
            label: None,
            pin: None,
            deleted: None,
            content_bytes: incoming.content_bytes,
            inline: None,
            files: vec![],
        }
    };
    if stamp(&incoming.copy) > stamp(&result.copy)
        && incoming
            .copy
            .as_ref()
            .is_some_and(|c| share || !c.value.favorite_only)
    {
        result.copy.clone_from(&incoming.copy);
        result.files.clone_from(&incoming.files);
        result.content_bytes = incoming.content_bytes;
    }
    if share {
        newer(&mut result.pin, &incoming.pin);
        newer(&mut result.label, &incoming.label);
    }
    if stamp(&result.pin) <= floor.seen_pin.as_ref()
        || (pinned(&result) && stamp(&result.pin) <= floor.pin.as_ref())
    {
        result.pin = None;
    }
    if stamp(&result.label) <= floor.deletion.as_ref() && !pinned(&result) {
        result.label = None;
    }
    Ok(result)
}

fn matching_row(db: &Connection, r: &Record, share: bool) -> Result<Option<String>> {
    if r.copy.is_none() || r.content_type == ContentType::Files {
        return Ok(None);
    }
    let label = r.label.as_ref().and_then(|l| l.value.as_deref());
    db.query_row(
        "SELECT id FROM clips WHERE content_type=?1 AND content_hash=?2
         AND ((?3 AND ((is_pinned=0 AND label IS NULL) OR (is_pinned=1 AND label IS ?4 AND sync_key IS NULL)))
           OR (NOT ?3 AND (is_pinned=0 OR ?5 OR sync_key IS NULL)))
         ORDER BY is_pinned=?3 DESC,timestamp DESC,id LIMIT 1",
        params![r.content_type.as_db_value(),r.hash,share && pinned(r),label,!share || (r.pin.is_none() && r.label.is_none())],
        |row|row.get(0)
    ).optional()
}

fn too_old(db: &Connection, id: &str, time: f64, settings: &Settings) -> Result<bool> {
    if settings.history_retention_days != 0
        && time < current_timestamp() - f64::from(settings.history_retention_days) * 86400.0
    {
        return Ok(true);
    }
    db.query_row("SELECT EXISTS(SELECT 1 FROM clips WHERE is_pinned=0 AND (timestamp,id)>(?1,?2) LIMIT 1 OFFSET ?3)",
        params![time,id,settings.max_history_items.saturating_sub(1)],|r|r.get(0))
}

fn check_bytes(r: &Record, bytes: &[u8]) -> Result<()> {
    if bytes.len() as u64 != r.content_bytes || hash_bytes(bytes) != r.hash {
        return Err(error("Sync content length or SHA-256 mismatch"));
    }
    Ok(())
}

#[derive(Clone)]
pub struct Downloaded {
    payload: Payload,
    thumbnail: Option<Vec<u8>>,
}

impl Downloaded {
    pub fn prepare(payload: Payload) -> Result<Self> {
        let thumbnail = if let Payload::Image(bytes) = &payload {
            Some(match image::load_from_memory(bytes) {
                Ok(image) => crate::clipboard::image_thumbnail(&image, bytes).map_err(error)?,
                Err(e) => {
                    log::warn!("Cannot decode received image for thumbnail: {e}");
                    Vec::new()
                }
            })
        } else {
            None
        };
        Ok(Self { payload, thumbnail })
    }
}

fn load_payload(
    r: &Record,
    payload: Option<Downloaded>,
    item: &mut ClipItem,
    existing: bool,
) -> Result<bool> {
    let info = &r.copy.as_ref().unwrap().value;
    if r.content_type == ContentType::Files {
        if payload.is_some() {
            return Err(error("Unexpected remote file content"));
        }
        let names = filenames(&r.files)?;
        check_bytes(r, &names)?;
        if !existing {
            item.content = names;
        }
        return Ok(true);
    }
    match payload {
        None if existing => {
            check_bytes(r, &item.content)?;
            if !info.has_html {
                item.html = None;
            }
            if info.html_hash != item.html.as_ref().map(|html| hash_bytes(html.as_bytes())) {
                return Ok(false);
            }
        }
        None => return Ok(false),
        Some(Downloaded {
            payload: Payload::Image(bytes),
            thumbnail,
        }) if r.content_type == ContentType::Image => {
            check_bytes(r, &bytes)?;
            item.thumbnail = thumbnail;
            item.content = bytes;
        }
        Some(Downloaded {
            payload: Payload::Text(content),
            ..
        }) if r.content_type == ContentType::Text => {
            check_bytes(r, content.text.as_bytes())?;
            if info.html_hash
                != content
                    .html
                    .as_ref()
                    .map(|html| hash_bytes(html.as_bytes()))
            {
                return Err(error("Invalid sync text"));
            }
            item.content = content.text.into_bytes();
            item.html = content.html;
        }
        _ => return Err(error("Wrong sync payload type")),
    }
    Ok(true)
}

fn write_item(db: &Connection, item: &ClipItem, r: &Record, existing: bool) -> Result<()> {
    let info = &r.copy.as_ref().unwrap().value;
    let me = device(db)?;
    let source = if me == info.device {
        None
    } else {
        let members = group(db)?.ok_or_else(|| error("Missing group"))?;
        Some(
            members
                .members
                .into_iter()
                .find(|m| m.device == info.device)
                .ok_or_else(|| error("Unknown source device"))?,
        )
    };
    let remote = if item.content_type == ContentType::Files && source.is_some() {
        Some(json(&r.files)?)
    } else {
        None
    };
    if existing {
        db.execute(
            "UPDATE clips SET timestamp=?2,copied_at=?3,source_app=?4,source_url=?5,html=?6,
             original_text=?7,label=?8,is_pinned=?9,pin_order=?10,local_only=0 WHERE id=?1",
            params![
                item.id,
                item.timestamp,
                item.copied_at,
                item.source_app,
                item.source_url,
                item.html,
                item.original_text,
                item.label,
                item.is_pinned,
                item.pin_order
            ],
        )?;
    } else {
        ClipStorage::insert_row(db, item, &r.hash)?;
    }
    db.execute(
        "UPDATE clips SET sync_key=?2,source_device_id=?3,source_device=?4,remote_files=?5
         WHERE id=?1",
        params![
            item.id,
            r.key,
            source.as_ref().map(|m| &m.device),
            source.as_ref().map(|m| &m.name),
            remote
        ],
    )?;
    if pinned(r) {
        db.execute("DELETE FROM sync_pending WHERE id=?1", [&item.id])?;
    }
    ClipStorage::sync_fts_for_clip_id_with_conn(db, &item.id)?;
    save(db, r)
}

impl ClipStorage {
    #[cfg(test)]
    pub fn apply_record(
        &self,
        incoming: &Record,
        payload: Option<Payload>,
        settings: &Settings,
    ) -> Result<ApplyResult> {
        self.apply_download(
            incoming,
            payload.map(Downloaded::prepare).transpose()?,
            settings,
        )
    }

    pub fn apply_download(
        &self,
        incoming: &Record,
        payload: Option<Downloaded>,
        settings: &Settings,
    ) -> Result<ApplyResult> {
        if !self.paired {
            return Err(error("Missing sync group"));
        }
        let Some(mut validated) = validate(incoming)? else {
            return Ok(ApplyResult {
                change: Applied::Ignored,
                trimmed: vec![],
            });
        };
        let incoming = validated.as_ref();
        let tx = self.conn.unchecked_transaction()?;
        let mut have = self.known_sequences()?;
        let oversized = incoming.content_type == ContentType::Text
            && incoming.content_bytes > settings.max_text_bytes as u64
            && incoming.copy.is_some();
        let share = favorites(&tx)?;
        let mut trimmed = vec![];
        let extra = if incoming.alias.is_some() {
            keys::unite(&tx, incoming, &mut trimmed)?
        } else {
            None
        };
        let key = keys::resolve(&tx, &incoming.key)?;
        if key != incoming.key {
            validated.to_mut().key = key;
        }
        let incoming = validated.as_ref();
        let mut floor = Floor::load(&tx, &incoming.key)?;
        let mut old = state(&tx, &incoming.key)?;
        if share
            && incoming
                .copy
                .as_ref()
                .is_some_and(|c| c.value.favorite_only)
            && stamp(&incoming.pin) <= floor.seen_pin.as_ref()
        {
            if let Some(stamp) = &floor.recheck {
                remember_delete(
                    &tx,
                    incoming,
                    &Deletion {
                        stamp: stamp.clone(),
                        seen_pin: floor.seen_pin.clone(),
                        favorite_only: true,
                    },
                )?;
                mark_dirty(&tx, &incoming.key)?;
            }
        }
        if let Some(d) = &incoming.deleted {
            if !knows(&have, &d.stamp) || floor.deletion.is_none() {
                remember_delete(&tx, incoming, d)?;
            }
            if d.favorite_only {
                if let Some(copy) = old
                    .as_ref()
                    .and_then(|r| stamp(&r.copy))
                    .filter(|s| *s <= &d.stamp)
                {
                    floor.copy = floor.copy.take().max(Some(copy.clone()));
                }
            }
            floor.delete(d);
            floor.save(&tx, &incoming.key)?;
        }
        let mut r = merged_record(old.as_ref(), incoming, share, &floor)?;
        if let Some(extra) = extra {
            r = merged_record(Some(&r), &extra, true, &floor)?;
        }
        let mut id = tx
            .query_row("SELECT id FROM clips WHERE sync_key=?1", [&r.key], |row| {
                row.get::<_, String>(0)
            })
            .optional()?;
        let threshold = floor.deletion.as_ref().max(floor.copy.as_ref());
        let wants_copy = stamp(&r.copy).is_some_and(|s| Some(s) > threshold && !knows(&have, s));
        let wants_pin = pinned(&r) && stamp(&r.pin) > floor.pin.as_ref();
        if id.is_none() && !oversized && (wants_copy || wants_pin) {
            id = matching_row(&tx, &r, share)?;
            if let Some(local_id) = &id {
                if let Some(previous) = origin(&tx, local_id)?.snapshot {
                    let link = keys::link(&tx, &r, &previous.key)?;
                    keys::unite(&tx, &link, &mut trimmed)?;
                    floor = Floor::load(&tx, &link.key)?;
                    old = state(&tx, &link.key)?;
                    r = merged_record(old.as_ref(), &r, share, &floor)?;
                }
            }
        }
        let existing = id.is_some();
        let id = id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let copy = stamp(&r.copy);
        let alive = copy > floor.deletion.as_ref().max(floor.copy.as_ref()) || pinned(&r);
        let mut change = Applied::Ignored;
        let private = existing && !eligible(&tx, &id)?;
        if !private && !alive && existing && old.is_some() {
            let keep_local = !share
                && tx.query_row("SELECT is_pinned FROM clips WHERE id=?1", [&id], |row| {
                    row.get::<_, bool>(0)
                })?;
            if keep_local {
                tx.execute("UPDATE clips SET sync_key=NULL WHERE id=?1", [&id])?;
            } else {
                Self::delete_rows(&tx, std::slice::from_ref(&id))?;
                change = Applied::Deleted(id.clone());
            }
            tx.execute("DELETE FROM sync_stamps WHERE key=?1", [&r.key])?;
        } else if !private
            && alive
            && (existing || wants_pin || wants_copy)
            && old.as_ref() != Some(&r)
        {
            let info = &r
                .copy
                .as_ref()
                .ok_or_else(|| error("Missing copy metadata"))?
                .value;
            let now = current_timestamp();
            let time = if info.copied_at == 0.0 {
                (copy.unwrap().time >> 16) as f64 / 1000.0
            } else {
                info.copied_at
            }
            .min(now);
            let skip = oversized
                || (!existing && !pinned(&r) && too_old(&tx, &id, time, settings)?)
                || (!existing
                    && r.content_type == ContentType::Files
                    && info.device == device(&tx)?);
            if skip {
                if !existing {
                    floor.clear(&r);
                    floor.save(&tx, &r.key)?;
                }
            } else {
                let mut item = if existing {
                    self.read_item(&id, true)?
                        .ok_or(rusqlite::Error::QueryReturnedNoRows)?
                } else {
                    ClipItem {
                        annotation: None,
                        id: id.clone(),
                        content: vec![],
                        thumbnail: None,
                        content_type: r.content_type.clone(),
                        timestamp: time,
                        copied_at: None,
                        source_url: None,
                        local_only: Some(false),
                        is_pinned: false,
                        pin_order: None,
                        label: None,
                        source_app: None,
                        html: None,
                        original_text: None,
                    }
                };
                if copy != old.as_ref().and_then(|v| stamp(&v.copy)) {
                    let payload = payload.or_else(|| {
                        incoming.inline.clone().map(|content| Downloaded {
                            payload: Payload::Text(content),
                            thumbnail: None,
                        })
                    });
                    if !load_payload(&r, payload, &mut item, existing)? {
                        return Ok(ApplyResult {
                            change: Applied::NeedContent,
                            trimmed,
                        });
                    }
                    item.copied_at = (info.copied_at != 0.0).then_some(time);
                    item.timestamp = item.timestamp.max(time);
                    item.source_url.clone_from(&info.source_url);
                    item.source_app.clone_from(&info.source_app);
                    item.original_text = None;
                }
                if share {
                    if r.label.is_some() || old.as_ref().is_some_and(|o| o.label.is_some()) {
                        item.label = r.label.as_ref().and_then(|label| label.value.clone());
                    }
                    if r.pin.is_some() || old.as_ref().is_some_and(pinned) {
                        item.pin_order = r.pin.as_ref().and_then(|p| p.value);
                        item.is_pinned = item.pin_order.is_some();
                    }
                }
                if existing
                    && r.content_type == ContentType::Files
                    && info.device != device(&tx)?
                    && copy != old.as_ref().and_then(|v| stamp(&v.copy))
                {
                    tx.execute("UPDATE clips SET download=NULL WHERE id=?1", [&id])?;
                    tx.execute("INSERT OR IGNORE INTO discarded_files VALUES(?1)", [&id])?;
                }
                write_item(&tx, &item, &r, existing)?;
                if share && pinned(&r) && r.label.is_some() {
                    let same_pair = |other: &Record| r.pin == other.pin && r.label == other.label;
                    if !same_pair(incoming) && !old.as_ref().is_some_and(same_pair) {
                        remember_sequence(&tx, &r.key, tick(&tx, true)?.seq)?;
                    }
                }
                change = if existing {
                    Applied::Updated(id.clone())
                } else {
                    Applied::Inserted(id.clone())
                };
                if !item.is_pinned {
                    trimmed.extend(self.prune_history_with_conn(
                        &tx,
                        settings.max_history_items,
                        None,
                    )?);
                }
            }
        }
        if (!existing || !alive)
            && matches!(change, Applied::Deleted(_) | Applied::Ignored)
            && (r.label.is_some()
                || incoming.label.is_some()
                || old.as_ref().is_some_and(|o| o.label.is_some()))
        {
            floor.label = floor
                .label
                .take()
                .max(stamp(&r.label).cloned())
                .max(stamp(&incoming.label).cloned())
                .max(old.as_ref().and_then(|o| stamp(&o.label)).cloned());
            floor.save(&tx, &r.key)?;
        }
        if (!existing || !alive)
            && matches!(change, Applied::Deleted(_) | Applied::Ignored)
            && r.pin.is_some()
            && !pinned(&r)
            && stamp(&r.pin) != stamp(&r.copy)
        {
            r.copy = None;
            r.files.clear();
            r.label = None;
            save(&tx, &r)?;
        }
        for s in stamps(incoming) {
            observe(&tx, s.time)?;
            have.entry(s.device.clone())
                .or_default()
                .insert(s.seq, s.seq);
        }
        store_received(&tx, &have)?;
        tx.commit()?;
        self.discard_files();
        Ok(ApplyResult { change, trimmed })
    }
}

#[cfg(test)]
mod tests;
