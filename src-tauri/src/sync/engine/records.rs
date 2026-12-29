use super::*;

use crate::storage::{
    sync::{live_item, tombstone, valid_ranges, validate_numbers},
    MAX_IMAGE_BYTES,
};

#[derive(Clone, Copy)]
pub(super) struct Scope {
    pub since: Option<i64>,
    pub favorites: bool,
}

impl Scope {
    pub(super) fn history(self, time: i64) -> bool {
        self.since.is_some_and(|since| time > since)
    }

    fn allows(self, r: &mut Record) -> bool {
        if self.since == Some(0) {
            return true;
        }
        if let Some(deletion) = &mut r.deleted {
            if !self.history(deletion.stamp.time) {
                if self.favorites && deletion.seen_pin.is_some() {
                    deletion.favorite_only = true;
                } else {
                    r.deleted = None;
                }
            }
        }
        if let Some(alias) = &r.alias {
            return self.history(alias.stamp.time);
        }
        if r.copy.as_ref().is_some_and(|c| self.history(c.stamp.time)) {
            return true;
        }
        if self.favorites && r.pin.as_ref().is_some_and(|p| p.value.is_some()) {
            if let Some(copy) = &mut r.copy {
                copy.value.favorite_only = true;
            }
            return true;
        }
        r.copy = None;
        r.label = None;
        r.inline = None;
        r.files.clear();
        if !self.favorites {
            r.pin = None;
        }
        r.pin.is_some() || r.deleted.is_some()
    }

    fn filter(self, mut changes: Changes) -> Changes {
        changes.records.retain_mut(|r| self.allows(r));
        if self.since.is_none() {
            changes.covers = Ranges::default();
        }
        changes
    }
}

impl Session {
    pub(super) fn skip_current_copy(&mut self, tracker: &Tracker) {
        if let Some((_, seq)) = tracker.current_copy() {
            self.notified = self.notified.max(seq);
        }
    }

    pub(super) fn accepts_live(&self, options: &SyncOptions) -> bool {
        self.clipboard && (options.clipboard == Some(true) || options.history_since.is_some())
    }

    pub(super) fn scope(&self, options: &SyncOptions) -> Scope {
        Scope {
            since: self
                .history_since
                .zip(options.history_since)
                .map(|(a, b)| a.max(b)),
            favorites: self.favorites && options.favorites == Some(true),
        }
    }

    pub(super) fn transmit_history(
        &mut self,
        writers: &mut JoinSet<Sent>,
        all: bool,
        export: impl std::future::Future<Output = Result<Changes, String>> + Send + 'static,
    ) {
        self.sending = true;
        let peer = self.peer.clone();
        let link = self.link.clone();
        let stream = self.stream.take();
        let after = self.version;
        writers.spawn(async move {
            let result = match export.await {
                Ok(changes) => transfer::history(&link, stream, after, changes, all).await,
                Err(e) => Err(e),
            };
            (peer, result)
        });
    }
}

impl Engine {
    pub(super) fn announce(&mut self) -> Result<(), String> {
        if self.baseline || self.peers.is_empty() {
            return Ok(());
        }
        let have = if self.options.history_since.is_some() || self.favorites {
            self.store(|db| db.sync_have())?
        } else {
            Have::new()
        };
        for s in self
            .peers
            .values_mut()
            .filter(|s| s.hello && s.peer.is_current())
        {
            let all_favorites = self.importing
                && s.favorites
                && !s.requests.contains(&true)
                && !s.batches.values().any(|b| b.finish);
            if !all_favorites
                && s.sent
                    .as_ref()
                    .is_some_and(|(previous, f)| previous == &have && *f == self.favorites)
            {
                continue;
            }
            if all_favorites && s.requests.len() >= CONTROL_QUEUE {
                log::warn!("Too many unanswered favorites requests");
                s.link.close();
                continue;
            }
            if let Err(e) = s.send(Message::Have {
                have: have.clone(),
                history_since: self.options.history_since,
                clipboard: self.clipboard.is_some(),
                favorites: self.favorites,
                all_favorites,
            }) {
                log::warn!("{e}");
                continue;
            }
            s.sent = Some((have.clone(), self.favorites));
            if all_favorites {
                s.requests.push_back(true);
            }
        }
        Ok(())
    }

    fn announce_soon(&mut self) {
        self.announce_at
            .get_or_insert_with(|| Instant::now() + Duration::from_millis(50));
    }

    pub(super) fn receive_have(
        &mut self,
        peer: &Peer,
        have: Have,
        history_since: Option<i64>,
        clipboard: bool,
        favorites: bool,
        all: bool,
    ) -> Result<(), String> {
        let id = &peer.device;
        self.store(|db| db.save_peer_have(id, &have, favorites, history_since))?;
        if self.baseline {
            self.store(|db| db.adopt_have(&have))?;
            self.baseline = false;
        }
        let s = self.peers.get_mut(id).unwrap();
        let share = favorites && self.favorites;
        let full = all
            || s.remote.is_none()
            || s.history_since != history_since
            || (share && !s.favorites)
            || s.remote.as_ref().is_some_and(|previous| {
                previous.iter().any(|(author, known)| {
                    known.last() > 0
                        && have
                            .get(author)
                            .is_none_or(|next| known.without(next).last() > 0)
                })
            });
        if s.remote.is_none() || (history_since.is_none() && clipboard && !s.clipboard) {
            s.skip_current_copy(self.host.tracker());
        }
        if s.remote.is_none() {
            for job in self.jobs.values().filter(|j| j.device.as_ref() == Some(id)) {
                job.link.send_replace(Some(s.link.clone()));
            }
        }
        s.remote = Some(have);
        s.history_since = history_since;
        s.clipboard = clipboard;
        s.favorites = favorites;
        if !favorites {
            s.requests.iter_mut().for_each(|request| *request = false);
            for batch in s.batches.values_mut() {
                batch.finish = false;
            }
        }
        if full {
            s.rescan = true;
            if all {
                if s.favorites_due >= CONTROL_QUEUE {
                    return Err("Too many pending favorites requests".into());
                }
                s.favorites_due += 1;
            }
            self.announce()?;
            self.export_history(id)?;
        }
        Ok(())
    }

    fn export_history(&mut self, id: &str) -> Result<(), String> {
        let s = self.peers.get_mut(id).unwrap();
        if s.sending || (!s.rescan && s.favorites_due == 0) {
            return Ok(());
        }
        s.rescan = false;
        let all = s.favorites_due > 0;
        if all {
            s.favorites_due -= 1;
        }
        let favorites = s.favorites;
        let scope = s.scope(&self.options);
        if scope.since.is_none() && !scope.favorites && !all {
            return Ok(());
        }
        let include_all = all && self.favorites && favorites;
        let have = s.remote.clone().unwrap();
        let db = self.db.lock().unwrap();
        if let Some(reader) = db.sync_reader().map_err(error)? {
            reader.sync_session().map_err(error)?;
            s.transmit_history(&mut self.history, all, async move {
                tokio::task::spawn_blocking(move || {
                    reader
                        .export_changes(&have, favorites, include_all)
                        .map(|c| scope.filter(c))
                })
                .await
                .map_err(error)?
                .map_err(error)
            });
        } else {
            let changes = db
                .export_changes(&have, favorites, include_all)
                .map(|c| scope.filter(c))
                .map_err(error)?;
            s.transmit_history(&mut self.history, all, std::future::ready(Ok(changes)));
        }
        Ok(())
    }

    pub(super) fn sent_history(
        &mut self,
        peer: Peer,
        result: Result<iroh::endpoint::SendStream, String>,
    ) -> Result<(), String> {
        let id = &peer.device;
        let Some(s) = self
            .peers
            .get_mut(id)
            .filter(|s| s.peer == peer && peer.is_current())
        else {
            return Ok(());
        };
        s.sending = false;
        match result {
            Ok(stream) => s.stream = Some(stream),
            Err(e) => {
                s.link.close();
                return Err(e);
            }
        }
        self.export_history(id).inspect_err(|_| self.fail(&peer))
    }

    pub(super) fn local_changes(&mut self) -> Result<(), String> {
        let mut keys = self.store(|db| db.take_sync_keys())?;
        if keys.is_empty() {
            return Ok(());
        }
        self.announce_soon();
        if keys.len() > 64 {
            if let Some((current, _)) = self.host.tracker().current_copy() {
                if let Some(index) = keys.iter().position(|key| *key == current) {
                    keys.swap(0, index);
                }
            }
        }
        self.broadcast(&keys, true)
    }

    pub(super) fn broadcast(&mut self, keys: &[String], local: bool) -> Result<(), String> {
        if keys.is_empty() || self.baseline {
            return Ok(());
        }
        for s in self.peers.values_mut().filter(|s| s.peer.is_current()) {
            if s.remote.is_none() {
                continue;
            }
            let scope = s.scope(&self.options);
            let live_only = scope.since.is_none();
            let send_live = s.accepts_live(&self.options);
            if live_only && !scope.favorites && (!local || !send_live) {
                continue;
            }
            for (index, chunk) in keys.chunks(64).enumerate() {
                if s.sending && (!local || index > 0) {
                    s.rescan = true;
                    break;
                }
                let have = s.remote.as_ref().unwrap();
                let mut changes = self
                    .db
                    .lock()
                    .unwrap()
                    .export_selected(have, s.favorites, false, Some(chunk))
                    .map_err(error)?;
                if local && (!live_only || send_live) && !changes.records.is_empty() {
                    let now = self.host.now();
                    let sequence = self.host.sequence();
                    if let Some(index) = changes.records.iter().position(|r| {
                        r.copy.as_ref().is_some_and(|c| {
                            c.stamp.device == self.me
                                && (live_only || scope.history(c.stamp.time))
                                && c.stamp.seq > s.notified
                                && !have.get(&self.me).is_some_and(|h| h.contains(c.stamp.seq))
                        }) && self.host.tracker().fresh(r, sequence, now)
                    }) {
                        let mut record = if live_only {
                            let mut live = changes.records[index].clone();
                            live.pin = None;
                            live.label = None;
                            live.deleted = None;
                            live
                        } else {
                            changes.records.remove(index)
                        };
                        if !live_only {
                            scope.allows(&mut record);
                        }
                        s.notified = record.copy.as_ref().unwrap().stamp.seq;
                        if let Err(e) = s.send(Message::Copied {
                            record: Box::new(record),
                            live_only,
                        }) {
                            log::warn!("{e}");
                            break;
                        }
                    }
                }
                let changes = scope.filter(changes);
                if changes.records.is_empty() {
                    continue;
                }
                if s.sending {
                    s.rescan = true;
                } else {
                    s.transmit_history(&mut self.history, false, std::future::ready(Ok(changes)));
                }
            }
        }
        Ok(())
    }

    pub(super) fn receive_batch(
        &mut self,
        peer: &Peer,
        records: Vec<Record>,
        covers: Option<Ranges>,
        complete: bool,
    ) -> Result<(), String> {
        let id = &peer.device;
        let batch = self.peers[id].batch;
        if covers.as_ref().is_some_and(|ranges| !valid_ranges(ranges)) {
            return Err("Invalid author coverage".into());
        }
        for record in &records {
            validate_numbers(record).map_err(error)?;
        }
        for record in records {
            self.apply(
                Pending {
                    peer: peer.clone(),
                    record,
                    batch: Some(batch),
                    live_only: false,
                },
                None,
            )?;
        }
        if let Some(covers) = covers {
            let s = self.peers.get_mut(id).unwrap();
            let b = s.batches.entry(batch).or_default();
            b.covers = Some(covers);
            b.finish = complete && s.requests.pop_front() == Some(true);
            s.batch += 1;
            self.complete(id, batch)?;
        }
        Ok(())
    }

    fn complete(&mut self, id: &str, batch: u64) -> Result<(), String> {
        let s = self.peers.get_mut(id).unwrap();
        if !s
            .batches
            .get(&batch)
            .is_some_and(|b| b.covers.is_some() && b.pending == 0)
        {
            return Ok(());
        }
        let b = s.batches.remove(&batch).unwrap();
        let covers = b.covers.unwrap();
        if covers.last() > 0 && s.scope(&self.options).since.is_some() {
            self.store(|db| db.confirm_received(id, &covers))?;
            self.announce_soon();
        }
        if b.finish && self.importing && self.favorites && self.peers[id].favorites {
            self.store(|db| db.finish_sync_favorites())?;
            self.importing = false;
            self.refresh_soon();
            self.announce_soon();
        }
        Ok(())
    }

    pub(super) fn apply(
        &mut self,
        mut pending: Pending,
        payload: Option<Downloaded>,
    ) -> Result<(), String> {
        let id = &pending.peer.device;
        let s = self.peers.get_mut(id).ok_or("Disconnected")?;
        let scope = s.scope(&self.options);
        let r = &mut pending.record;
        if pending.batch.is_none() {
            validate_numbers(r).map_err(error)?;
        }
        if !self.favorites || !s.favorites {
            if r.deleted.as_ref().is_some_and(|d| d.favorite_only) {
                r.deleted = None;
            }
            r.label = None;
            r.pin = None;
            if r.copy.as_ref().is_some_and(|c| c.value.favorite_only) {
                r.copy = None;
                r.inline = None;
                r.files.clear();
            }
        }
        if r.content_type == ContentType::Image && r.content_bytes > MAX_IMAGE_BYTES {
            let Some(deleted) = &r.deleted else {
                return Ok(());
            };
            *r = tombstone(r, deleted);
        }
        let fetching = payload.is_some();
        let settings = self.host.settings();
        if pending.batch.is_none() && (pending.live_only || scope.since.is_none()) {
            let Some(copy) = r.copy.as_ref() else {
                return Ok(());
            };
            if self.clipboard.is_none()
                || settings.capture_paused
                || copy.stamp.device != *id
                || copy.value.device != *id
                || copy.value.favorite_only
                || r.content_type == ContentType::Files
                || (r.content_type == ContentType::Text
                    && r.content_bytes > settings.max_text_bytes as u64)
            {
                return Ok(());
            }
            pending.live_only = true;
            let Some(item) = live_item(r, payload).map_err(error)? else {
                return self.request_body(pending, fetching);
            };
            return self.ask_age(id, &r.key, copy.stamp.seq, Some(Arc::new(item)));
        }
        if !scope.allows(r) {
            return Ok(());
        }
        let applied = self
            .store(|db| db.apply_download(r, payload, &settings))
            .inspect_err(|_| self.host.usage(crate::usage::Metric::SyncFailed))?;
        if applied.change == Applied::NeedContent {
            return self.request_body(pending, fetching);
        }
        if applied.change != Applied::Ignored || !applied.trimmed.is_empty() {
            match applied.change {
                Applied::Deleted(id) => self.removed.push(id),
                Applied::Inserted(_) | Applied::Updated(_) => self.added += 1,
                _ => {}
            }
            self.removed.extend(applied.trimmed);
            self.refresh_soon();
        }
        self.announce_soon();
        if self.peers.len() > 1 {
            self.forward.insert(r.key.clone());
            self.forward_at
                .get_or_insert_with(|| Instant::now() + Duration::from_millis(150));
        }
        if pending.batch.is_none()
            && self.clipboard.is_some()
            && r.content_type != ContentType::Files
        {
            if let Some(c) = r.copy.as_ref().filter(|c| {
                c.stamp.device == *id && c.value.device == *id && !c.value.favorite_only
            }) {
                let seq = c.stamp.seq;
                if self.store(|db| db.copied_id(&r.key, id, seq))?.is_some() {
                    return self.ask_age(id, &r.key, seq, None);
                }
            }
        }
        Ok(())
    }

    fn ask_age(
        &mut self,
        id: &str,
        key: &str,
        seq: i64,
        live: Option<Arc<ClipItem>>,
    ) -> Result<(), String> {
        let Some(sequence) = self.host.sequence() else {
            return Ok(());
        };
        let question = Question {
            sequence,
            time: self.host.now(),
        };
        let s = self.peers.get_mut(id).unwrap();
        if live.is_some() {
            if s.questions.keys().any(|(_, pending)| *pending > seq) {
                return Ok(());
            }
            s.questions.clear();
        }
        s.questions
            .insert((key.to_owned(), seq), Asked { question, live });
        s.send(Message::AskAge {
            key: key.to_owned(),
            seq,
        })
    }

    fn request_body(&mut self, pending: Pending, fetching: bool) -> Result<(), String> {
        if fetching {
            return Err("Missing sync payload".into());
        }
        if let Some(batch) = pending.batch {
            let s = self.peers.get_mut(&pending.peer.device).unwrap();
            s.batches.entry(batch).or_default().pending += 1;
        }
        let r = &pending.record;
        let body = (
            r.content_type == ContentType::Image,
            r.hash.clone(),
            r.copy.as_ref().and_then(|c| c.value.html_hash.clone()),
        );
        let waiters = self.pending.entry(body.clone()).or_default();
        waiters.push(pending);
        if waiters.len() == 1 {
            self.fetch_body(body);
        }
        Ok(())
    }

    fn fetch_body(&mut self, body: Body) {
        let source = &self.pending[&body][0];
        let link = self.peers[&source.peer.device].link.clone();
        let record = source.record.clone();
        let slots = self.slots.clone();
        self.transfers.spawn(async move {
            let _slot = slots.acquire_owned().await.unwrap();
            let result = match transfer::fetch(link, record).await {
                Ok(payload) => {
                    tokio::task::spawn_blocking(move || Downloaded::prepare(payload).map_err(error))
                        .await
                        .map_err(error)
                        .and_then(std::convert::identity)
                }
                Err(e) => Err(e),
            };
            (body, result)
        });
    }

    pub(super) fn downloaded(
        &mut self,
        body: Body,
        result: Result<Downloaded, String>,
    ) -> Result<(), String> {
        let Some(mut waiting) = self.pending.remove(&body) else {
            return Ok(());
        };
        let source = waiting[0].peer.clone();
        waiting.retain(|p| {
            p.peer.is_current()
                && self
                    .peers
                    .get(&p.peer.device)
                    .is_some_and(|s| s.peer == p.peer)
        });
        let mut result = match result {
            Ok(payload) => Some(payload),
            Err(e) => {
                self.host.usage(crate::usage::Metric::SyncFailed);
                log::warn!("Sync transfer failed: {e}");
                self.fail(&source);
                waiting.retain(|p| p.peer != source);
                if !waiting.is_empty() {
                    self.pending.insert(body.clone(), waiting);
                    self.fetch_body(body);
                }
                return Ok(());
            }
        };
        let mut waiting = waiting.into_iter().peekable();
        while let Some(pending) = waiting.next() {
            let peer = pending.peer.clone();
            let batch = pending.batch;
            let data = if waiting.peek().is_some() {
                result.as_ref().unwrap().clone()
            } else {
                result.take().unwrap()
            };
            let applied = self.apply(pending, Some(data)).and_then(|_| {
                if let Some(batch) = batch {
                    self.peers
                        .get_mut(&peer.device)
                        .unwrap()
                        .batches
                        .get_mut(&batch)
                        .unwrap()
                        .pending -= 1;
                    self.complete(&peer.device, batch)?;
                }
                Ok(())
            });
            if let Err(e) = applied {
                log::warn!("Sync transfer failed: {e}");
                self.fail(&peer);
            }
        }
        Ok(())
    }
}
