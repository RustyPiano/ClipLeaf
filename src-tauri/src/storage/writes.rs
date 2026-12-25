use rusqlite::{params, Connection, OptionalExtension, Result};

use super::sync::{self, Change};
use super::{
    current_timestamp, hash_bytes, normalize_label, ClipItem, ClipPreviewItem, ClipStorage,
    ContentType, MAX_TEXT_DETAIL_BYTES,
};

impl ClipStorage {
    pub fn insert(
        &self,
        item: &ClipItem,
        max_history_items: usize,
    ) -> Result<(Option<String>, Vec<String>)> {
        let tx = self.conn.unchecked_transaction()?;
        let result = self.insert_with_conn(&tx, item, max_history_items)?;
        tx.commit()?;
        self.discard_files();
        self.reclaim_space(false);
        Ok(result)
    }

    pub(crate) fn insert_from_phone(
        &self,
        item: &ClipItem,
        phone: &str,
        limit: usize,
    ) -> Result<(String, Vec<String>)> {
        let tx = self.conn.unchecked_transaction()?;
        let (duplicate, removed) = self.insert_capture(&tx, item, limit, Some(phone))?;
        let id = duplicate.unwrap_or_else(|| item.id.clone());
        tx.commit()?;
        self.discard_files();
        self.reclaim_space(false);
        Ok((id, removed))
    }

    pub(super) fn insert_with_conn(
        &self,
        conn: &Connection,
        item: &ClipItem,
        max_history_items: usize,
    ) -> Result<(Option<String>, Vec<String>)> {
        self.insert_capture(conn, item, max_history_items, None)
    }

    pub(super) fn find_duplicate<T>(
        conn: &Connection,
        item: &ClipItem,
        content_hash: &str,
        phone: Option<&str>,
        read: impl FnOnce(&rusqlite::Row<'_>) -> Result<T>,
    ) -> Result<Option<T>> {
        conn.prepare_cached(
            "SELECT id, coalesce(copied_at > ?3, 0), source_app, source_url, source_device IS NOT ?4, is_pinned
             FROM clips WHERE remote_files IS NULL AND content_hash = ?1 AND content_type = ?2
             ORDER BY timestamp DESC LIMIT 1",
        )?.query_row(
            params![content_hash, item.content_type.as_db_value(), item.copied_at, phone],
            read,
        ).optional()
    }

    fn insert_capture(
        &self,
        conn: &Connection,
        item: &ClipItem,
        max_history_items: usize,
        phone: Option<&str>,
    ) -> Result<(Option<String>, Vec<String>)> {
        let content_hash = hash_bytes(&item.content);

        let existing = Self::find_duplicate(conn, item, &content_hash, phone, |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, bool>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, bool>(4)?,
            ))
        })?;

        let existing_id = if let Some((id, older, app, url, device_changed)) = existing {
            log::debug!(
                "Duplicate content detected (hash: {}), updating timestamp",
                &content_hash[..8]
            );
            let source_app = if phone.is_some() {
                None
            } else if older {
                app.as_ref()
            } else {
                item.source_app.as_ref().or(app.as_ref())
            };
            let source_url = if older { &url } else { &item.source_url };
            conn.execute(
                "UPDATE clips
                 SET timestamp = max(timestamp, ?1),
                     copied_at = CASE WHEN copied_at > ?6 THEN copied_at ELSE ?6 END,
                     source_url = ?7,
                     local_only = local_only IS 1 OR ?8,
                     html = CASE WHEN ?4 IS NULL AND ?9 IS NULL THEN COALESCE(?2, html) END,
                     source_app = ?3, source_device_id=NULL, source_device=?9, original_text = ?4
                 WHERE id = ?5",
                params![
                    item.timestamp,
                    item.html,
                    source_app,
                    item.original_text,
                    id,
                    item.copied_at,
                    source_url,
                    item.local_only,
                    phone
                ],
            )?;
            if device_changed || source_app != app.as_ref() || source_url != &url {
                Self::sync_fts_for_clip_id_with_conn(conn, &id)?;
            }
            Some(id)
        } else {
            Self::insert_row_with_device(conn, item, &content_hash, phone)?;
            None
        };
        let id = existing_id.as_deref().unwrap_or(&item.id);
        if self.paired {
            sync::stamp_local(conn, id, Change::Capture)?;
        } else if item.content_type == ContentType::Files {
            sync::eligible(conn, id)?;
        }
        let removed = self.prune_history_with_conn(conn, max_history_items, None)?;
        Ok((existing_id, removed))
    }

    pub(super) fn insert_row(conn: &Connection, item: &ClipItem, content_hash: &str) -> Result<()> {
        Self::insert_row_with_device(conn, item, content_hash, None)
    }

    fn insert_row_with_device(
        conn: &Connection,
        item: &ClipItem,
        content_hash: &str,
        phone: Option<&str>,
    ) -> Result<()> {
        conn.execute(
            "INSERT INTO clips (
                id, content, thumbnail, content_hash, content_type, timestamp,
                is_pinned, pin_order, label, source_app, html, original_text, copied_at, source_url, local_only, source_device
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, CASE WHEN ?16 IS NULL THEN ?10 END,
                     CASE WHEN ?16 IS NULL THEN ?11 END, ?12, ?13, ?14, ?15, ?16)",
            params![
                item.id,
                item.content,
                item.thumbnail,
                content_hash,
                item.content_type.as_db_value(),
                item.timestamp,
                item.is_pinned as i32,
                item.pin_order,
                item.label,
                item.source_app,
                item.html,
                item.original_text,
                item.copied_at,
                item.source_url,
                item.local_only,
                phone,
            ],
        )?;

        Self::sync_fts_for_clip_id_with_conn(conn, &item.id)
    }

    pub fn set_clip_label(&self, id: &str, label: Option<String>) -> Result<Option<String>> {
        let tx = self.conn.unchecked_transaction()?;
        let previous: Option<String> =
            tx.query_row("SELECT label FROM clips WHERE id = ?1", [id], |row| {
                row.get(0)
            })?;
        self.write_label(&tx, id, label, previous.as_deref())?;
        tx.commit()?;
        Ok(previous)
    }

    pub fn undo_clip_label(
        &self,
        id: &str,
        label: Option<String>,
        expected: Option<&str>,
    ) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let changed = self.write_label(&tx, id, label, expected)?;
        tx.commit()?;
        Ok(changed)
    }

    pub(super) fn write_label(
        &self,
        conn: &Connection,
        id: &str,
        label: Option<String>,
        expected: Option<&str>,
    ) -> Result<bool> {
        let label = normalize_label(label);
        let changed = conn.execute(
            "UPDATE clips SET label = ?1, local_only=CASE WHEN ?3 THEN 1 ELSE local_only END
             WHERE id = ?2 AND label IS NOT ?1 AND label IS ?4",
            params![label, id, sync::private_label(label.as_deref()), expected],
        )?;
        if changed > 0 {
            if self.paired {
                sync::stamp_local(conn, id, Change::Label)?;
            }
            Self::sync_fts_for_clip_id_with_conn(conn, id)?;
        }
        Ok(changed > 0)
    }

    pub fn update_text_content(&self, id: &str, text: &str) -> std::result::Result<bool, String> {
        let bytes = text.as_bytes();
        let content_hash = hash_bytes(bytes);
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        let existing: Option<(ContentType, usize, bool)> = tx
            .query_row(
                "SELECT content_type, length(content), content = ?2 FROM clips WHERE id = ?1",
                params![id, bytes],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((content_type, existing_bytes, unchanged)) = existing else {
            return Ok(false);
        };
        if content_type != ContentType::Text {
            return Ok(false);
        }
        if existing_bytes > MAX_TEXT_DETAIL_BYTES || bytes.len() > MAX_TEXT_DETAIL_BYTES {
            return Err("Clip exceeds the 1 MiB safe editing limit".to_string());
        }
        if unchanged {
            return Ok(true);
        }
        let local_only = !sync::eligible(&tx, id).map_err(|e| e.to_string())?
            || crate::secrets::detect_secret(text).is_some();
        if self.paired {
            sync::delete_local(&tx, id).map_err(|e| e.to_string())?;
        }
        let updated = tx
            .execute(
                "UPDATE clips SET content = ?1, content_hash = ?2, html = NULL, original_text = NULL, local_only = ?4 WHERE id = ?3 AND content_type = 'text'",
                params![bytes, content_hash, id, local_only],
            )
            .map_err(|e| e.to_string())?;
        if updated > 0 {
            if self.paired {
                sync::stamp_local(&tx, id, Change::Edit).map_err(|e| e.to_string())?;
            }
            Self::sync_fts_for_clip_id_with_conn(&tx, id).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(updated > 0)
    }

    pub fn create_pinned_text(&self, text: &str, label: Option<String>) -> Result<ClipPreviewItem> {
        let id = uuid::Uuid::new_v4().to_string();
        let bytes = text.as_bytes();
        let content_hash = hash_bytes(bytes);
        let timestamp = current_timestamp();
        let label = normalize_label(label);
        let tx = self.conn.unchecked_transaction()?;
        let pin_order = self.first_pin_position(&tx, 1, false)?;
        tx.execute(
            "INSERT INTO clips (
                id, content, thumbnail, content_hash, content_type, timestamp,
                is_pinned, pin_order, label, source_app, html, copied_at, local_only
             )
             VALUES (?1, ?2, NULL, ?3, 'text', ?4, 1, ?5, ?6, 'ClipLeaf', NULL, ?4, ?7)",
            params![
                id,
                bytes,
                content_hash,
                timestamp,
                pin_order,
                label,
                crate::secrets::contains_secret(text, label.as_deref())
            ],
        )?;
        if self.paired {
            sync::stamp_local(&tx, &id, Change::Create)?;
        }
        Self::sync_fts_for_clip_id_with_conn(&tx, &id)?;
        tx.commit()?;
        self.get_preview_by_id(&id)?
            .ok_or(rusqlite::Error::QueryReturnedNoRows)
    }

    pub(super) fn pin_at(&self, db: &Connection, id: &str, position: i32) -> Result<bool> {
        let changed = db
            .prepare_cached(
                "UPDATE clips SET is_pinned = 1, pin_order = ?1 WHERE id = ?2 AND is_pinned = 0",
            )?
            .execute(params![position, id])?
            > 0;
        if changed && self.paired {
            sync::stamp_local(db, id, Change::Pin)?;
        }
        Ok(changed)
    }

    pub fn batch_update_pin(
        &self,
        ids: &[String],
        is_pinned: bool,
        limit: usize,
    ) -> Result<(usize, Vec<String>)> {
        self.update_favorites(ids, is_pinned, limit, None)
    }

    pub(crate) fn update_favorites(
        &self,
        ids: &[String],
        is_pinned: bool,
        limit: usize,
        restore_order: Option<&[String]>,
    ) -> Result<(usize, Vec<String>)> {
        if ids.is_empty() {
            return Ok((0, Vec::new()));
        }
        let tx = self.conn.unchecked_transaction()?;
        let mut removed = Vec::new();
        let changed_total = if is_pinned {
            let mut next_order = self.first_pin_position(&tx, ids.len(), false)?;
            let mut changed = 0;
            for id in ids {
                if self.pin_at(&tx, id, next_order)? {
                    next_order = next_order
                        .checked_add(1)
                        .ok_or(rusqlite::Error::InvalidQuery)?;
                    changed += 1;
                }
            }
            changed
        } else {
            let newest: f64 = tx.query_row(
                "SELECT COALESCE(MAX(timestamp), 0) FROM clips WHERE is_pinned = 0",
                [],
                |row| row.get(0),
            )?;
            let top = current_timestamp().max(newest + ids.len() as f64 * 0.000001);
            let sql="WITH selected AS MATERIALIZED (
                    SELECT id, row_number() OVER (ORDER BY pin_order IS NULL, pin_order, timestamp DESC, id DESC) AS position
                    FROM clips WHERE is_pinned = 1 AND id IN (SELECT value FROM json_each(?1))
                 )
                 UPDATE clips SET is_pinned = 0, pin_order = NULL, timestamp = ?2 - (selected.position - 1) * 0.000001
                 FROM selected WHERE clips.id = selected.id";
            let selected = serde_json::to_string(ids).unwrap();
            let changed = if self.paired {
                let mut stmt = tx.prepare(&format!("{sql} RETURNING id"))?;
                let ids = stmt
                    .query_map(params![selected, top], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>>>()?;
                for id in &ids {
                    if sync::unpin(&tx, id)? {
                        removed.push(id.clone());
                    }
                }
                ids.len()
            } else {
                tx.execute(sql, params![selected, top])?
            };
            if changed > limit {
                return Err(super::string_to_rusqlite_error(
                    "Unpin exceeds history limit".into(),
                ));
            }
            changed
        };
        if let Some(order) = restore_order {
            let positions: std::collections::HashMap<_, _> =
                order.iter().enumerate().map(|(i, id)| (id, i)).collect();
            let mut pinned = Self::pinned_ids(&tx, false)?;
            pinned.sort_by_key(|id| positions.get(id).copied());
            self.write_pin_order(&tx, &pinned)?;
        }
        removed.extend(self.prune_history_with_conn(&tx, limit, None)?);
        tx.commit()?;
        self.discard_files();
        Ok((changed_total, removed))
    }

    pub fn batch_delete(&self, ids: &[String]) -> Result<()> {
        self.delete_batch(ids, None)?;
        self.discard_files();
        Ok(())
    }

    fn delete_batch(&self, ids: &[String], release: Option<&str>) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction()?;
        if let Some(key) = release {
            sync::mark_dirty(&tx, key)?;
        }
        if self.paired {
            for id in ids {
                sync::delete_local(&tx, id)?;
            }
        }
        Self::delete_rows(&tx, ids)?;
        tx.commit()?;
        self.reclaim_space(false);
        Ok(())
    }

    pub(super) fn delete_rows(conn: &Connection, ids: &[String]) -> Result<()> {
        let encoded = serde_json::to_string(ids).unwrap();
        conn.execute(
            "DELETE FROM clips_fts WHERE rowid IN (
            SELECT rowid FROM clips WHERE id IN (SELECT value FROM json_each(?1))
        )",
            [&encoded],
        )?;
        conn.execute(
            "DELETE FROM clips WHERE id IN (SELECT value FROM json_each(?1))",
            [&encoded],
        )?;
        Ok(())
    }

    fn pinned_ids(db: &Connection, skip_pending: bool) -> Result<Vec<String>> {
        let mut stmt = db.prepare(
            "SELECT id FROM clips WHERE is_pinned=1 AND (NOT ?1 OR id NOT IN (SELECT id FROM sync_pending))
             ORDER BY pin_order IS NULL, pin_order, sync_key, timestamp DESC",
        )?;
        let rows = stmt.query_map([skip_pending], |row| row.get(0))?;
        rows.collect()
    }

    fn write_pin_order(&self, db: &Connection, ids: &[String]) -> Result<()> {
        if ids.len() > sync::MAX_PIN_ORDER as usize {
            return Err(super::string_to_rusqlite_error("Too many favorites".into()));
        }
        for (position, id) in (1..=sync::MAX_PIN_ORDER).zip(ids) {
            if db.execute(
                "UPDATE clips SET pin_order = ?1 WHERE id = ?2 AND pin_order IS NOT ?1",
                params![position, id],
            )? > 0
                && self.paired
            {
                sync::stamp_local(db, id, Change::Order)?;
            }
        }
        Ok(())
    }

    pub(super) fn first_pin_position(
        &self,
        db: &Connection,
        count: usize,
        skip_pending: bool,
    ) -> Result<i32> {
        let mut last: i32 = db
            .query_row(
                "SELECT coalesce(pin_order, ?2) FROM clips
                 WHERE is_pinned=1 AND (NOT ?1 OR id NOT IN (SELECT id FROM sync_pending))
                 ORDER BY pin_order IS NULL DESC, pin_order DESC LIMIT 1",
                params![skip_pending, sync::MAX_PIN_ORDER],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let full = || super::string_to_rusqlite_error("Too many favorites".into());
        let count = i32::try_from(count).map_err(|_| full())?;
        if last > sync::MAX_PIN_ORDER - count {
            let ids = Self::pinned_ids(db, skip_pending)?;
            last = i32::try_from(ids.len()).map_err(|_| full())?;
            if last > sync::MAX_PIN_ORDER - count {
                return Err(full());
            }
            self.write_pin_order(db, &ids)?;
        }
        last.checked_add(1).ok_or_else(full)
    }

    pub fn move_pinned(&self, id: &str, after: Option<&str>) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let mut ids = Self::pinned_ids(&tx, false)?;
        let index = ids
            .iter()
            .position(|key| key == id)
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let moved = ids.remove(index);
        let target = match after {
            None => 0,
            Some(anchor) => {
                ids.iter()
                    .position(|key| key == anchor)
                    .ok_or(rusqlite::Error::QueryReturnedNoRows)?
                    + 1
            }
        };
        ids.insert(target, moved);
        self.write_pin_order(&tx, &ids)?;
        tx.commit()
    }

    pub fn reorder_pinned(&self, id: &str, direction: &str) -> Result<()> {
        let move_up = match direction {
            "up" => true,
            "down" => false,
            _ => return Err(rusqlite::Error::InvalidParameterName(direction.to_string())),
        };

        let tx = self.conn.unchecked_transaction()?;
        let mut pinned_ids = Self::pinned_ids(&tx, false)?;

        let Some(index) = pinned_ids.iter().position(|pinned_id| pinned_id == id) else {
            return Ok(());
        };

        let swap_index = if move_up {
            index.checked_sub(1)
        } else {
            (index + 1 < pinned_ids.len()).then_some(index + 1)
        };
        let Some(swap_index) = swap_index else {
            return Ok(());
        };

        pinned_ids.swap(index, swap_index);

        self.write_pin_order(&tx, &pinned_ids)?;
        tx.commit()
    }

    pub fn delete(&mut self, id: &str) -> Result<std::time::Instant> {
        let mut item = self
            .read_item(id, true)?
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        if item.content_type == ContentType::Image {
            item.annotation = super::annotations::Annotation::load(&self.conn, id)?;
        }
        let had_duplicate = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE remote_files IS NULL AND content_hash = ?1 AND content_type = ?2 AND id != ?3)",
            params![hash_bytes(&item.content), item.content_type.as_db_value(), id],
            |row| row.get(0),
        )?;
        let origin = if self.paired || item.content_type == ContentType::Files {
            Some(sync::origin(&self.conn, id)?)
        } else {
            None
        };
        self.delete_batch(&[id.to_owned()], self.held_delete_key())?;
        let deleted_at = std::time::Instant::now();
        self.deleted = Some(super::DeletedClip {
            at: deleted_at,
            item,
            had_duplicate,
            origin,
        });
        self.discard_files();
        Ok(deleted_at)
    }

    pub fn undo_delete(&mut self, id: &str, limit: usize) -> Result<Option<String>> {
        let deleted = self
            .deleted
            .as_ref()
            .filter(|deleted| deleted.item.id == id && deleted.at.elapsed() < super::UNDO_DURATION)
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let item = &deleted.item;
        let hash = hash_bytes(&item.content);
        let tx = self.conn.unchecked_transaction()?;
        let mut recopy: Option<String> = None;
        if !deleted.had_duplicate && !deleted.origin.as_ref().is_some_and(sync::Origin::remote) {
            recopy = tx
                .query_row(
                    "SELECT id FROM clips WHERE remote_files IS NULL AND content_hash = ?1 AND content_type = ?2
                   AND is_pinned = 0 AND label IS NULL
                   AND (html IS NULL OR html IS ?3)
                   AND (original_text IS NULL OR original_text IS ?4)
                   AND NOT EXISTS (SELECT 1 FROM annotations WHERE clip_id = clips.id)
                 ORDER BY timestamp DESC LIMIT 1",
                    params![
                        hash,
                        item.content_type.as_db_value(),
                        item.html,
                        item.original_text
                    ],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = &recopy {
                if self.paired {
                    sync::delete_local(&tx, id)?;
                }
                Self::delete_rows(&tx, std::slice::from_ref(id))?;
            }
        }
        if !item.is_pinned
            && tx.query_row(
                "SELECT COUNT(*) >= ?1 FROM clips WHERE is_pinned = 0",
                [limit],
                |row| row.get::<_, bool>(0),
            )?
        {
            return Err(super::string_to_rusqlite_error(
                "Undo exceeds history limit".into(),
            ));
        }
        Self::insert_row(&tx, item, &hash)?;
        if let Some(annotation) = &item.annotation {
            annotation.write(&tx, id)?;
        }
        if let Some(origin) = &deleted.origin {
            sync::restore(&tx, id, origin, self.paired)?;
        }
        tx.execute("DELETE FROM discarded_files WHERE id=?1", [id])?;
        tx.commit()?;
        self.deleted = None;
        self.discard_files();
        Ok(recopy)
    }

    pub fn clear_non_pinned(&self) -> Result<(Vec<String>, bool)> {
        log::info!("Clearing non-pinned clipboard history");
        let tx = self.conn.unchecked_transaction()?;
        if self.paired {
            sync::clear_history(&tx)?;
        }
        tx.execute(
            "DELETE FROM clips_fts
             WHERE rowid IN (SELECT rowid FROM clips WHERE is_pinned = 0)",
            [],
        )?;
        let removed = tx
            .prepare("DELETE FROM clips WHERE is_pinned = 0 RETURNING id")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>>>()?;
        tx.execute("INSERT INTO clips_fts(clips_fts) VALUES('optimize')", [])?;
        tx.commit()?;
        self.discard_files();
        self.reclaim_space(true);
        Ok((removed, Self::truncate_wal(&self.conn)?))
    }

    pub(super) fn truncate_wal(conn: &Connection) -> Result<bool> {
        let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        Ok(busy == 0)
    }

    pub fn touch_timestamps(&self, ids: &[String], new_timestamp: f64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare("UPDATE clips SET timestamp = ?1 WHERE id = ?2")?;
            for id in ids {
                stmt.execute(params![new_timestamp, id])?;
            }
        }
        tx.commit()?;
        log::debug!("Touched {} item timestamp(s)", ids.len());
        Ok(())
    }

    pub fn save_app_icon(&self, name: &str, png: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO app_icons (name, png) VALUES (?1, ?2)",
            params![name, png],
        )?;
        Ok(())
    }

    pub(super) fn history_cutoff(days: u16) -> Option<f64> {
        (days != 0).then(|| current_timestamp() - f64::from(days) * 86400.0)
    }

    pub fn count_expired(&self, days: u16) -> Result<usize> {
        let Some(cutoff) = Self::history_cutoff(days) else {
            return Ok(0);
        };
        self.conn.query_row(
            "SELECT COUNT(*) FROM clips WHERE is_pinned = 0 AND timestamp < ?1",
            [cutoff],
            |row| row.get(0),
        )
    }

    pub fn trim_history(&self, limit: usize, days: u16) -> Result<Vec<String>> {
        let cutoff = Self::history_cutoff(days);
        let tx = self.conn.unchecked_transaction()?;
        let removed = self.prune_history_with_conn(&tx, limit, cutoff)?;
        tx.commit()?;
        if !removed.is_empty() {
            self.discard_files();
            self.reclaim_space(false);
        }
        Ok(removed)
    }

    pub(super) fn prune_history_with_conn(
        &self,
        conn: &Connection,
        limit: usize,
        cutoff: Option<f64>,
    ) -> Result<Vec<String>> {
        let removed = {
            let mut stmt = conn.prepare(
                "SELECT id FROM clips WHERE is_pinned = 0 AND timestamp < ?1
                 UNION SELECT id FROM (
                    SELECT id FROM clips WHERE is_pinned = 0
                    ORDER BY timestamp DESC, id DESC LIMIT -1 OFFSET ?2
                 )",
            )?;
            let rows = stmt.query_map(params![cutoff, limit], |row| row.get(0))?;
            rows.collect::<Result<Vec<String>>>()?
        };
        if !removed.is_empty() {
            self.clear_local_rows(conn, &removed)?;
        }
        Ok(removed)
    }

    pub(super) fn clear_local_rows(&self, conn: &Connection, ids: &[String]) -> Result<()> {
        if self.paired {
            sync::clear_ids(conn, ids)?;
        }
        Self::delete_rows(conn, ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::*;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn recopy_reindexes_only_when_the_stored_source_changes() {
        let db = memory();
        let mut item = test_item("id", b"report", 1, false, None);
        item.source_app = Some("Editor".into());
        db.insert(&item, 10).unwrap();
        item.source_app = None;
        item.html = Some("<b>report</b>".into());
        item.copied_at = Some(2.5);
        let before = db.conn.total_changes();
        db.insert(&item, 10).unwrap();
        assert_eq!(db.conn.total_changes() - before, 1);
        item.source_app = Some("Browser".into());
        item.copied_at = Some(2.25);
        let before = db.conn.total_changes();
        db.insert(&item, 10).unwrap();
        assert_eq!(db.conn.total_changes() - before, 1);
        assert_eq!(db.search_clip_previews("editor").unwrap().len(), 1);
        item.copied_at = Some(3.0);
        db.insert(&item, 10).unwrap();
        assert!(db.search_clip_previews("editor").unwrap().is_empty());
        assert_eq!(db.search_clip_previews("browser").unwrap().len(), 1);
        item.source_url = Some("https://example.org".into());
        db.insert(&item, 10).unwrap();
        assert_eq!(db.search_clip_previews("example").unwrap().len(), 1);
        db.insert_from_phone(&item, "Phone", 10).unwrap();
        assert!(db.search_clip_previews("browser").unwrap().is_empty());
        assert_eq!(db.search_clip_previews("phone").unwrap().len(), 1);
        let before = db.conn.total_changes();
        db.insert_from_phone(&item, "Phone", 10).unwrap();
        assert_eq!(db.conn.total_changes() - before, 1);
        db.insert_from_phone(&item, "Tablet", 10).unwrap();
        assert!(db.search_clip_previews("phone").unwrap().is_empty());
        assert_eq!(db.search_clip_previews("tablet").unwrap().len(), 1);
    }

    #[test]
    fn expiry_keeps_favorites_and_recently_used_items() {
        let path = temp_db_path("expiry");
        let storage = ClipStorage::new(&path).unwrap();
        let now = current_timestamp() as i64;
        for (id, age, pinned) in [
            ("old", 8, false),
            ("recent", 2, false),
            ("pinned", 10, true),
        ] {
            storage
                .insert(
                    &test_item(id, id.as_bytes(), now - age * 86400, pinned, None),
                    100,
                )
                .unwrap();
        }
        assert_eq!(storage.trim_history(100, 0).unwrap().len(), 0);
        assert_eq!(storage.count_expired(7).unwrap(), 1);
        assert_eq!(storage.trim_history(100, 7).unwrap().len(), 1);
        assert!(storage.search_clip_previews("old").unwrap().is_empty());
        assert!(!storage.fts_needs_rebuild().unwrap());
        assert_eq!(storage.usage().unwrap().total, 2);
        assert_eq!(storage.trim_history(100, 1).unwrap().len(), 1);
        assert_eq!(storage.usage().unwrap().pinned, 1);
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn history_limit_applies_to_recopies_unpins_and_delayed_images() {
        let root = std::env::temp_dir().join(format!("clipleaf-limit-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let storage = ClipStorage::new(&root.join("clipleaf.db")).unwrap();
        for i in 0..3 {
            storage
                .insert(&test_item(&i.to_string(), &[i as u8], i, false, None), 3)
                .unwrap();
        }
        storage
            .insert(&test_item("recopy", &[2], 4, false, None), 1)
            .unwrap();
        assert_eq!(storage.get_recent_clip_previews(10).unwrap().len(), 1);
        storage
            .insert(&test_item("pin", b"pin", 1, true, Some(1)), 1)
            .unwrap();
        let (_, removed) = storage.batch_update_pin(&["pin".into()], false, 1).unwrap();
        assert_eq!(removed, ["2"]);
        let unpinned = storage.get_by_id("pin").unwrap().unwrap();
        assert_eq!(unpinned.copied_at, Some(1.0));
        assert!(unpinned.timestamp > 4.0);
        assert!(storage.get_by_id("2").unwrap().is_none());
        let old_image = ClipItem {
            content_type: ContentType::Image,
            ..test_item("late", b"image", 0, false, None)
        };
        storage.insert(&old_image, 1).unwrap();
        assert!(storage.get_preview_by_id("late").unwrap().is_none());
        assert_eq!(storage.trim_history(0, 0).unwrap().len(), 1);
        assert!(storage.search_clip_previews("").unwrap().is_empty());
        drop(storage);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn original_text_follows_the_latest_copy_and_is_cleared_by_edits() {
        let db_path = temp_db_path("original_text");
        let storage = ClipStorage::new(&db_path).unwrap();
        let cleaned = |id: &str, timestamp| ClipItem {
            original_text: Some("https://a.com/?utm_source=x".to_string()),
            ..test_item(id, b"https://a.com/", timestamp, false, None)
        };

        storage
            .insert(
                &ClipItem {
                    html: Some("<a href=\"https://a.com/?utm_source=x\">https://a.com/</a>".into()),
                    ..test_item("link", b"https://a.com/", 0, false, None)
                },
                100,
            )
            .unwrap();
        storage.insert(&cleaned("link-again", 1), 100).unwrap();
        assert_eq!(storage.get_by_id("link").unwrap().unwrap().html, None);
        assert_eq!(
            storage
                .get_by_id("link")
                .unwrap()
                .unwrap()
                .original_text
                .as_deref(),
            Some("https://a.com/?utm_source=x")
        );
        storage
            .insert(&test_item("plain", b"https://a.com/", 2, false, None), 100)
            .unwrap();
        assert_eq!(
            storage.get_by_id("link").unwrap().unwrap().original_text,
            None
        );
        storage.insert(&cleaned("again", 3), 100).unwrap();
        assert!(storage
            .get_by_id("link")
            .unwrap()
            .unwrap()
            .original_text
            .is_some());
        assert!(storage
            .update_text_content("link", "https://b.com/")
            .unwrap());
        assert_eq!(
            storage.get_by_id("link").unwrap().unwrap().original_text,
            None
        );

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn recopy_and_edit_ignore_secrets_in_retained_metadata() {
        let path = temp_db_path("recopy_privacy");
        let storage = ClipStorage::new(&path).unwrap();
        let secret = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        let mut old = test_item("old", b"hello", 1, false, None);
        old.local_only = None;
        old.html = Some(format!("<b>{secret}</b>"));
        storage.insert(&old, 100).unwrap();
        let mut recopy = test_item("new", b"hello", 2, false, None);
        recopy.source_url = Some(format!("https://example.org/?id={secret}"));
        storage.insert(&recopy, 100).unwrap();
        let saved = storage.get_by_id("old").unwrap().unwrap();
        assert_eq!(saved.html, old.html);
        assert_eq!(saved.local_only, Some(false));
        assert!(storage.update_text_content("old", "edited").unwrap());
        let edited = storage.get_by_id("old").unwrap().unwrap();
        assert_eq!(edited.source_url, recopy.source_url);
        assert_eq!(edited.local_only, Some(false));
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn duplicate_insert_preserves_metadata_and_coalesces_html() {
        let db_path = temp_db_path("duplicate_metadata");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(
                &ClipItem {
                    html: Some("<b>hello</b>".to_string()),
                    source_app: Some("Browser".to_string()),
                    label: Some("favorite".to_string()),
                    source_url: Some("https://example.org/".into()),
                    local_only: Some(true),
                    ..test_item("rich", b"hello", 1, true, Some(2))
                },
                100,
            )
            .unwrap();
        let stored = storage.get_by_id("rich").unwrap().unwrap();
        assert_eq!(Some("<b>hello</b>".to_string()), stored.html);
        assert_eq!(Some("Browser".to_string()), stored.source_app);
        assert!(storage.get_preview_by_id("rich").unwrap().unwrap().has_html);

        let (dup_id, removed) = storage
            .insert(&test_item("plain-dup", b"hello", 2, false, None), 100)
            .unwrap();
        assert!(removed.is_empty());
        assert_eq!(Some("rich".to_string()), dup_id);
        assert!(storage.get_by_id("plain-dup").unwrap().is_none());
        let after_plain = storage.get_by_id("rich").unwrap().unwrap();
        assert_eq!(Some("<b>hello</b>".to_string()), after_plain.html);
        assert_eq!(Some("Browser".to_string()), after_plain.source_app);
        assert_eq!(2.0, after_plain.timestamp);
        assert_eq!(after_plain.copied_at, Some(2.0));
        assert_eq!(after_plain.source_url, None);
        assert_eq!(after_plain.local_only, Some(true));
        assert!(after_plain.is_pinned);
        assert_eq!(Some(2), after_plain.pin_order);
        assert_eq!(Some("favorite".to_string()), after_plain.label);

        storage
            .insert(
                &ClipItem {
                    html: Some("<i>hello</i>".to_string()),
                    source_app: Some("Editor".to_string()),
                    ..test_item("rich-again", b"hello", 3, false, None)
                },
                100,
            )
            .unwrap();
        let after_rich = storage.get_by_id("rich").unwrap().unwrap();
        assert_eq!(Some("<i>hello</i>".to_string()), after_rich.html);
        assert_eq!(Some("Editor".to_string()), after_rich.source_app);

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn touch_timestamps_bumps_all_given_ids_in_one_transaction() {
        let db_path = temp_db_path("touch_batch");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("a", b"a", 10, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("b", b"b", 20, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("c", b"c", 30, false, None), 100)
            .unwrap();

        storage
            .touch_timestamps(
                &["a".to_string(), "b".to_string(), "missing".to_string()],
                99.0,
            )
            .unwrap();

        assert_eq!(storage.get_by_id("a").unwrap().unwrap().timestamp, 99.0);
        assert_eq!(
            storage.get_preview_by_id("a").unwrap().unwrap().copied_at,
            Some(10.0)
        );
        assert_eq!(storage.get_by_id("b").unwrap().unwrap().timestamp, 99.0);
        assert_eq!(storage.get_by_id("c").unwrap().unwrap().timestamp, 30.0);

        let recent_ids: Vec<String> = storage
            .get_recent_clip_previews(10)
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(vec!["b", "a", "c"], recent_ids);

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn failed_delete_preserves_previous_undo() {
        let path = temp_db_path("undo_after_failure");
        let mut storage = ClipStorage::new(&path).unwrap();
        for id in ["a", "b"] {
            storage
                .insert(&test_item(id, id.as_bytes(), 1, false, None), 10)
                .unwrap();
        }
        storage.delete("a").unwrap();
        storage
            .conn
            .execute_batch(
                "CREATE TEMP TRIGGER reject_delete BEFORE DELETE ON clips
                 BEGIN SELECT RAISE(ABORT, 'rejected'); END;",
            )
            .unwrap();
        assert!(storage.delete("b").is_err());
        storage.undo_delete("a", 10).unwrap();
        assert!(storage.get_by_id("a").unwrap().is_some());
        assert!(storage.get_by_id("b").unwrap().is_some());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn undo_reports_only_the_merged_recopy() {
        let path = temp_db_path("undo_merged_id");
        let mut storage = ClipStorage::new(&path).unwrap();
        let original = test_item("a", b"text", 1, false, None);
        storage.insert(&original, 10).unwrap();
        storage.delete("a").unwrap();
        assert_eq!(storage.undo_delete("a", 10).unwrap(), None);
        storage.delete("a").unwrap();
        storage
            .insert(&test_item("b", b"text", 2, false, None), 10)
            .unwrap();
        assert_eq!(storage.undo_delete("a", 10).unwrap().as_deref(), Some("b"));
        assert!(storage.get_by_id("b").unwrap().is_none());
        assert!(storage.get_by_id("a").unwrap().is_some());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn undo_after_recopy_preserves_other_history_and_original_metadata() {
        let path = temp_db_path("undo_recopy");
        let mut storage = ClipStorage::new(&path).unwrap();
        storage
            .insert(&test_item("a", b"alpha", 1, false, None), 2)
            .unwrap();
        let mut b = test_item("b", b"banana", 2, false, None);
        b.label = Some("fruit".into());
        b.html = Some("<b>banana</b>".into());
        storage.insert(&b, 2).unwrap();
        storage.delete("b").unwrap();
        storage
            .insert(&test_item("c", b"banana", 3, false, None), 2)
            .unwrap();
        storage.undo_delete("b", 2).unwrap();
        assert!(storage.get_by_id("a").unwrap().is_some());
        assert_eq!(storage.get_by_id("b").unwrap().unwrap().html, b.html);
        assert_eq!(storage.search_clip_previews("fruit").unwrap().len(), 1);
        assert_eq!(storage.search_clip_previews("banana").unwrap().len(), 1);
        assert!(!storage.fts_needs_rebuild().unwrap());
        storage.delete("b").unwrap();
        storage
            .insert(&test_item("d", b"pear", 4, false, None), 2)
            .unwrap();
        assert!(storage.undo_delete("b", 2).is_err());
        assert!(storage.get_by_id("d").unwrap().is_some());
        assert!(storage.get_by_id("a").unwrap().is_some());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn undo_restores_full_favorite_and_fts_once() {
        let path = temp_db_path("undo");
        let mut storage = ClipStorage::new(&path).unwrap();
        let mut clip = test_item("id", b"hello", 12, true, Some(3));
        clip.html = Some("<b>hello</b>".into());
        clip.label = Some("greeting".into());
        clip.copied_at = Some(10.25);
        clip.source_url = Some("https://example.org/".into());
        clip.local_only = Some(true);
        storage.insert(&clip, 10).unwrap();
        storage.delete("id").unwrap();
        assert!(storage.undo_delete("other", 10).is_err());
        storage.undo_delete("id", 10).unwrap();
        let restored = storage.get_by_id("id").unwrap().unwrap();
        assert_eq!(restored.html, clip.html);
        assert_eq!(restored.local_only, clip.local_only);
        let detail = storage.get_detail("id").unwrap().unwrap();
        assert_eq!(detail.copied_at, clip.copied_at);
        assert_eq!(detail.source_url, clip.source_url);
        assert_eq!(
            storage.search_clip_previews("greeting").unwrap()[0].pin_order,
            Some(3)
        );
        assert!(storage.undo_delete("id", 10).is_err());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn create_and_edit_favorites_check_secrets_without_changing_copy_time() {
        let path = temp_db_path("favorite_privacy");
        let storage = ClipStorage::new(&path).unwrap();
        let secret = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        let item = storage.create_pinned_text(&secret, None).unwrap();
        assert_eq!(item.copied_at, Some(item.timestamp));
        let stored = || storage.get_by_id(&item.id).unwrap().unwrap();
        assert_eq!(stored().local_only, Some(true));
        storage.update_text_content(&item.id, "hello").unwrap();
        assert_eq!(stored().local_only, Some(true));
        storage.update_text_content(&item.id, &secret).unwrap();
        assert_eq!(stored().local_only, Some(true));
        assert_eq!(stored().copied_at, item.copied_at);
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn set_clip_label_trims_empty_labels_and_updates_search_index() {
        let db_path = temp_db_path("label_update");
        let mut storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("clip", b"body text", 1, true, Some(1)), 100)
            .unwrap();

        storage
            .set_clip_label("clip", Some("  work email  ".to_string()))
            .unwrap();

        let item = storage.get_by_id("clip").unwrap().unwrap();
        assert_eq!(Some("work email".to_string()), item.label);

        let search_ids: Vec<String> = storage
            .search_clip_previews("email")
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(vec!["clip"], search_ids);

        assert!(!storage
            .undo_clip_label("clip", None, Some("earlier"))
            .unwrap());
        let previous = storage
            .set_clip_label("clip", Some("   ".to_string()))
            .unwrap();
        assert_eq!(previous.as_deref(), Some("work email"));
        assert!(storage.undo_clip_label("clip", previous, None).unwrap());
        assert!(storage
            .undo_clip_label("clip", None, Some("work email"))
            .unwrap());

        let item = storage.get_by_id("clip").unwrap().unwrap();
        assert_eq!(None, item.label);

        storage.delete("clip").unwrap();
        let fts_count: i64 = storage
            .conn
            .query_row("SELECT COUNT(*) FROM clips_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(0, fts_count);

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn move_pinned_uses_the_preceding_favorite_and_rejects_invalid_ids() {
        let db_path = temp_db_path("move_pinned");
        let storage = ClipStorage::new(&db_path).unwrap();
        for (id, order) in [("a", 10), ("b", 20), ("c", 30)] {
            storage
                .insert(&test_item(id, id.as_bytes(), 1, true, Some(order)), 100)
                .unwrap();
        }
        storage
            .insert(&test_item("recent", b"recent", 2, false, None), 100)
            .unwrap();
        let order = || ClipStorage::pinned_ids(&storage.conn, false).unwrap();
        storage.move_pinned("c", None).unwrap();
        assert_eq!(order(), ["c", "a", "b"]);
        storage.move_pinned("b", Some("c")).unwrap();
        assert_eq!(order(), ["c", "b", "a"]);
        storage.move_pinned("c", Some("a")).unwrap();
        assert_eq!(order(), ["b", "a", "c"]);
        assert!(storage.move_pinned("a", Some("missing")).is_err());
        assert!(storage.move_pinned("recent", None).is_err());
        assert_eq!(order(), ["b", "a", "c"]);
        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn reorder_pinned_swaps_adjacent_items_and_renumbers_slots() {
        let db_path = temp_db_path("reorder_pinned");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("first", b"first", 30, true, Some(10)), 100)
            .unwrap();
        storage
            .insert(&test_item("second", b"second", 20, true, Some(20)), 100)
            .unwrap();
        storage
            .insert(&test_item("third", b"third", 10, true, Some(30)), 100)
            .unwrap();

        storage.reorder_pinned("second", "up").unwrap();

        let pinned: Vec<(String, Option<i32>)> = storage
            .get_pinned_clip_previews(-1)
            .unwrap()
            .into_iter()
            .map(|item| (item.id, item.pin_order))
            .collect();
        assert_eq!(
            vec![
                ("second".to_string(), Some(1)),
                ("first".to_string(), Some(2)),
                ("third".to_string(), Some(3)),
            ],
            pinned
        );

        storage.reorder_pinned("second", "down").unwrap();

        let pinned_ids: Vec<String> = storage
            .get_pinned_clip_previews(-1)
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(vec!["first", "second", "third"], pinned_ids);

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn prune_history_removes_stale_clips_and_fts_rows() {
        let db_path = temp_db_path("prune_atomicity");
        let storage = ClipStorage::new(&db_path).unwrap();

        for index in 0..5 {
            let item = test_item(
                &format!("clip-{index}"),
                format!("clip content {index}").as_bytes(),
                index,
                false,
                None,
            );
            let (_, removed) = storage.insert(&item, 3).unwrap();
            if index < 3 {
                assert!(removed.is_empty());
            } else {
                assert_eq!(removed, [format!("clip-{}", index - 3)]);
            }
        }

        let clip_count: i64 = storage
            .conn
            .query_row(
                "SELECT COUNT(*) FROM clips WHERE is_pinned = 0",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let orphan_fts_count: i64 = storage
            .conn
            .query_row(
                "SELECT COUNT(*)
                 FROM clips_fts
                 LEFT JOIN clips ON clips_fts.clip_id = clips.id
                 WHERE clips.id IS NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(3, clip_count);
        assert_eq!(0, orphan_fts_count);
        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn clear_non_pinned_removes_matching_fts_rows() {
        let db_path = temp_db_path("clear_non_pinned_atomicity");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("recent", b"recent text", 1, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("pinned", b"pinned text", 2, true, Some(1)), 100)
            .unwrap();
        let (removed, truncated) = storage.clear_non_pinned().unwrap();
        assert_eq!(removed, ["recent"]);
        assert!(truncated);

        let blocks_with_cleared_text: i64 = storage
            .conn
            .query_row(
                "SELECT COUNT(*) FROM clips_fts_data WHERE instr(block, 'recent') > 0",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(0, blocks_with_cleared_text);

        let remaining_clip_ids: Vec<String> = storage
            .conn
            .prepare("SELECT clip_id FROM clips_fts ORDER BY clip_id")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>>>()
            .unwrap();

        assert_eq!(vec!["pinned".to_string()], remaining_clip_ids);
        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn clear_non_pinned_reports_a_wal_held_by_another_reader() {
        let db_path = temp_db_path("clear_non_pinned_busy_wal");
        let storage = ClipStorage::new(&db_path).unwrap();
        storage
            .insert(&test_item("recent", b"recent text", 1, false, None), 100)
            .unwrap();

        let reader = Connection::open(&db_path).unwrap();
        reader.execute_batch("BEGIN").unwrap();
        let _: i64 = reader
            .query_row("SELECT COUNT(*) FROM clips", [], |row| row.get(0))
            .unwrap();
        assert!(!storage.clear_non_pinned().unwrap().1);

        reader.execute_batch("COMMIT").unwrap();
        assert!(storage.clear_non_pinned().unwrap().1);
        drop(reader);
        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn update_text_content_and_create_pinned_text_sync_fts() {
        let db_path = temp_db_path("edit_and_create_pinned");
        let storage = ClipStorage::new(&db_path).unwrap();

        let created = storage
            .create_pinned_text("initial prompt template", Some("Prompt".into()))
            .unwrap();
        assert!(created.is_pinned);
        assert_eq!(created.label.as_deref(), Some("Prompt"));
        assert_eq!(storage.search_clip_previews("template").unwrap().len(), 1);

        let updated = storage
            .update_text_content(&created.id, "updated reusable snippet")
            .unwrap();
        assert!(updated);
        assert!(storage.search_clip_previews("template").unwrap().is_empty());
        assert_eq!(storage.search_clip_previews("reusable").unwrap().len(), 1);

        let detail = storage.get_detail(&created.id).unwrap().unwrap();
        assert_eq!(detail.text, "updated reusable snippet");

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn batch_pin_and_batch_delete_are_atomic() {
        let db_path = temp_db_path("batch_ops");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("a", b"alpha", 1, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("b", b"beta", 2, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("c", b"gamma", 3, false, None), 100)
            .unwrap();

        storage
            .batch_update_pin(&["a".into(), "b".into()], true, 100)
            .unwrap();
        let pinned = storage.get_pinned_clip_previews(-1).unwrap();
        assert_eq!(pinned.len(), 2);

        storage.batch_delete(&["a".into(), "c".into()]).unwrap();
        assert!(storage.get_by_id("a").unwrap().is_none());
        assert!(storage.get_by_id("b").unwrap().is_some());
        assert!(storage.get_by_id("c").unwrap().is_none());

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn update_text_content_rejects_non_text_and_oversized_clips() {
        let db_path = temp_db_path("edit_guards");
        let storage = ClipStorage::new(&db_path).unwrap();

        let img = ClipItem {
            content_type: ContentType::Image,
            ..test_item("img-1", b"png-bytes", 1, false, None)
        };
        storage.insert(&img, 100).unwrap();
        assert!(!storage.update_text_content("img-1", "text").unwrap());

        storage
            .insert(&test_item("short", b"unchanged", 2, false, None), 100)
            .unwrap();
        let oversized = vec![b'a'; MAX_TEXT_DETAIL_BYTES + 16];
        assert!(storage
            .update_text_content("short", std::str::from_utf8(&oversized).unwrap())
            .is_err());
        assert_eq!(
            storage.get_by_id("short").unwrap().unwrap().content,
            b"unchanged"
        );
        storage
            .insert(&test_item("big-1", &oversized, 2, false, None), 100)
            .unwrap();
        let err = storage
            .update_text_content("big-1", "truncated draft")
            .unwrap_err();
        assert!(err.contains("1 MiB"));
        assert_eq!(
            storage.get_by_id("big-1").unwrap().unwrap().content.len(),
            MAX_TEXT_DETAIL_BYTES + 16
        );

        drop(storage);
        cleanup_db(&db_path);
    }

    #[test]
    fn batch_pin_preserves_existing_order_and_unpin_enforces_history_limit() {
        let db_path = temp_db_path("batch_pin_order_and_limit");
        let storage = ClipStorage::new(&db_path).unwrap();

        storage
            .insert(&test_item("p1", b"one", 1, true, Some(1)), 100)
            .unwrap();
        storage
            .insert(&test_item("p2", b"two", 2, true, Some(2)), 100)
            .unwrap();
        storage
            .insert(&test_item("r1", b"three", 3, false, None), 100)
            .unwrap();
        storage
            .insert(&test_item("r2", b"four", 4, false, None), 100)
            .unwrap();

        let (changed, removed) = storage
            .batch_update_pin(&["p1".into(), "r1".into()], true, 100)
            .unwrap();
        assert_eq!(changed, 1);
        assert!(removed.is_empty());
        let pinned_ids: Vec<_> = storage
            .get_pinned_clip_previews(-1)
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(pinned_ids, vec!["p1", "p2", "r1"]);

        let ids = ["p2".into(), "p1".into(), "r1".into()];
        assert!(storage.batch_update_pin(&ids, false, 2).is_err());
        assert_eq!(storage.get_pinned_clip_previews(-1).unwrap().len(), 3);
        let (unpinned, removed) = storage.batch_update_pin(&ids, false, 3).unwrap();
        assert_eq!(unpinned, 3);
        assert_eq!(removed, ["r2"]);
        let recent_ids: Vec<_> = storage
            .get_recent_clip_previews(10)
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(recent_ids, vec!["p1", "p2", "r1"]);

        drop(storage);
        cleanup_db(&db_path);
    }
}
