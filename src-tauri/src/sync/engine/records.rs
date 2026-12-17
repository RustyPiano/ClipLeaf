use super::*;

impl Engine {
    pub(super) fn announce(&mut self) -> Result<(), String> {
        if self.baseline || self.peers.is_empty() {
            return Ok(());
        }
        let have = self.store(|db| db.sync_have())?;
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
            if s.send(Message::Have {
                have: have.clone(),
                favorites: self.favorites,
                all_favorites,
            })
            .is_err()
            {
                s.link.close();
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
        favorites: bool,
        all: bool,
    ) -> Result<(), String> {
        let id = &peer.device;
        self.store(|db| db.save_peer_have(id, &have))?;
        if self.baseline {
            self.store(|db| db.adopt_have(&have))?;
            self.baseline = false;
        }
        let s = self.peers.get_mut(id).unwrap();
        let share = favorites && self.favorites;
        let full = all
            || s.remote.is_none()
            || (share && !s.favorites)
            || s.remote.as_ref().is_some_and(|previous| {
                previous.iter().any(|(author, known)| {
                    known.last() > 0
                        && have
                            .get(author)
                            .is_none_or(|next| known.without(next).last() > 0)
                })
            });
        if s.remote.is_none() {
            for job in self.jobs.values().filter(|j| j.device.as_ref() == Some(id)) {
                job.link.send_replace(Some(s.link.clone()));
            }
        }
        s.remote = Some(have);
        s.favorites = favorites;
        if !favorites {
            s.requests.clear();
        }
        if full {
            self.announce()?;
            let s = &self.peers[id];
            let have = s.remote.as_ref().unwrap();
            let changes = match self.store(|db| db.sync_reader())? {
                Some(reader) => reader
                    .export_changes(have, favorites, all && share)
                    .map_err(error)?,
                None => self.store(|db| db.export_changes(have, favorites, all && share))?,
            };
            for message in transfer::frames(changes, all && share)? {
                s.send(message)?;
            }
        }
        Ok(())
    }

    pub(super) fn local_changes(&mut self) -> Result<(), String> {
        let keys = self.store(|db| db.take_sync_keys())?;
        if keys.is_empty() {
            return Ok(());
        }
        self.announce_soon();
        self.broadcast(&keys, true)
    }

    pub(super) fn broadcast(&mut self, keys: &[String], local: bool) -> Result<(), String> {
        if keys.is_empty() || self.baseline {
            return Ok(());
        }
        let mut notified = self.notified;
        for s in self.peers.values().filter(|s| s.peer.is_current()) {
            let Some(have) = &s.remote else {
                continue;
            };
            for chunk in keys.chunks(64) {
                let mut changes =
                    self.store(|db| db.export_selected(have, s.favorites, false, Some(chunk)))?;
                if local && !changes.records.is_empty() {
                    let now = self.host.now();
                    let sequence = self.host.sequence();
                    if let Some(index) = changes.records.iter().position(|r| {
                        r.copy.as_ref().is_some_and(|c| {
                            c.stamp.device == self.me
                                && c.stamp.seq > self.notified
                                && !have.get(&self.me).is_some_and(|h| h.contains(c.stamp.seq))
                        }) && self.host.tracker().fresh(r, sequence, now)
                    }) {
                        let record = changes.records.remove(index);
                        notified = record.copy.as_ref().unwrap().stamp.seq;
                        if s.send(Message::Copied {
                            record: Box::new(record),
                        })
                        .is_err()
                        {
                            s.link.close();
                            break;
                        }
                    }
                }
                if changes.records.is_empty() {
                    continue;
                }
                for message in transfer::frames(changes, false)? {
                    if s.send(message).is_err() {
                        s.link.close();
                        break;
                    }
                }
            }
        }
        self.notified = notified;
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
        for record in records {
            self.apply(
                Pending {
                    peer: peer.clone(),
                    record,
                    batch: Some(batch),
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
        if covers.last() > 0 {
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
        let r = &mut pending.record;
        if !self.favorites || !s.favorites {
            r.label = None;
            r.pin = None;
            if r.copy.as_ref().is_some_and(|c| c.value.favorite_only) {
                r.copy = None;
                r.inline = None;
                r.files.clear();
            }
        }
        let fetching = payload.is_some();
        let settings = self.host.settings();
        let applied = self.store(|db| db.apply_download(r, payload, &settings))?;
        if applied.change == Applied::NeedContent {
            if fetching {
                return Err("Missing sync payload".into());
            }
            let s = self.peers.get_mut(id).unwrap();
            if let Some(batch) = pending.batch {
                s.batches.entry(batch).or_default().pending += 1;
            }
            let body = (
                r.content_type == ContentType::Image,
                r.hash.clone(),
                r.copy.as_ref().and_then(|c| c.value.html_hash.clone()),
            );
            let waiters = self.pending.entry(body.clone()).or_default();
            if waiters.is_empty() {
                let link = s.link.clone();
                let record = r.clone();
                let slots = self.slots.clone();
                self.transfers.spawn(async move {
                    let _slot = slots.acquire_owned().await.unwrap();
                    let result = match transfer::fetch(link, record).await {
                        Ok(payload) => tokio::task::spawn_blocking(move || {
                            Downloaded::prepare(payload).map_err(error)
                        })
                        .await
                        .map_err(error)
                        .and_then(std::convert::identity),
                        Err(e) => Err(e),
                    };
                    (body, result)
                });
            }
            waiters.push(pending);
            return Ok(());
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
        if pending.batch.is_none() && self.clipboard && r.content_type != ContentType::Files {
            if let Some(c) = r.copy.as_ref().filter(|c| {
                c.stamp.device == *id && c.value.device == *id && !c.value.favorite_only
            }) {
                let seq = c.stamp.seq;
                if self.store(|db| db.copied_id(&r.key, id, seq))?.is_some() {
                    if let Some(sequence) = self.host.sequence() {
                        let s = self.peers.get_mut(id).unwrap();
                        let time = self.host.now();
                        s.questions
                            .insert((r.key.clone(), seq), Question { sequence, time });
                        s.send(Message::AskAge {
                            key: r.key.clone(),
                            seq,
                        })?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn downloaded(
        &mut self,
        body: Body,
        result: Result<Downloaded, String>,
    ) -> Result<(), String> {
        let Some(waiting) = self.pending.remove(&body) else {
            return Ok(());
        };
        let mut result = Some(result);
        let mut waiting = waiting.into_iter().peekable();
        while let Some(pending) = waiting.next() {
            if !pending.peer.is_current()
                || self
                    .peers
                    .get(&pending.peer.device)
                    .is_none_or(|s| s.peer != pending.peer)
            {
                continue;
            }
            let peer = pending.peer.clone();
            let batch = pending.batch;
            let data = if waiting.peek().is_some() {
                result.as_ref().unwrap().clone()
            } else {
                result.take().unwrap()
            };
            let applied = data
                .and_then(|payload| self.apply(pending, Some(payload)))
                .and_then(|_| {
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
