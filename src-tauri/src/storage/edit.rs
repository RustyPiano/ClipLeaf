use super::{current_timestamp, hash_bytes, sync, ClipStorage, ContentType, MAX_TEXT_DETAIL_BYTES};
use rusqlite::{params, Result};

impl ClipStorage {
    pub(crate) fn save_plain_copy(
        &self,
        source: &str,
        text: &str,
        limit: usize,
    ) -> Result<(String, Vec<String>)> {
        let tx = self.conn.unchecked_transaction()?;
        let mut copy = self
            .get_by_id(source)?
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        if copy.content_type != ContentType::Text
            || copy.content.len() > MAX_TEXT_DETAIL_BYTES
            || (copy.html.is_none() && copy.original_text.is_none())
        {
            return Err(super::string_to_rusqlite_error(
                "Expected a complete formatted text clip".into(),
            ));
        }
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.local_only = Some(
            !sync::eligible(&tx, source)?
                || copy.content == text.as_bytes()
                || crate::secrets::contains_secret(text, copy.label.as_deref()),
        );
        copy.content = text.as_bytes().to_vec();
        copy.html = None;
        copy.original_text = None;
        copy.timestamp = current_timestamp();
        copy.copied_at = Some(copy.timestamp);
        if copy.is_pinned {
            copy.pin_order = Some(self.first_pin_position(&tx, 1, false)?);
        }
        Self::insert_row(&tx, &copy, &hash_bytes(&copy.content))?;
        if self.paired {
            sync::stamp_local(&tx, &copy.id, sync::Change::Create)?;
        }
        let removed = if copy.is_pinned {
            Vec::new()
        } else {
            let mut stmt = tx.prepare(
                "SELECT id FROM clips WHERE is_pinned=0 AND id NOT IN (?1,?2)
                ORDER BY timestamp DESC,id DESC LIMIT -1 OFFSET ?3",
            )?;
            let rows = stmt.query_map(
                params![
                    source,
                    copy.id,
                    limit
                        .checked_sub(2)
                        .ok_or_else(|| super::string_to_rusqlite_error(
                            "History limit cannot keep both records".into()
                        ))?
                ],
                |row| row.get(0),
            )?;
            rows.collect::<Result<Vec<String>>>()?
        };
        if !removed.is_empty() {
            self.clear_local_rows(&tx, &removed)?;
        }
        tx.commit()?;
        if !removed.is_empty() {
            self.discard_files();
            self.reclaim_space(false);
        }
        Ok((copy.id, removed))
    }

    pub(crate) fn undo_text_edit(
        &self,
        id: &str,
        expected: &str,
        previous: Option<&str>,
        pinned: bool,
        label: Option<&str>,
    ) -> std::result::Result<(), String> {
        let matches: bool = self
            .conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM clips WHERE id=?1 AND content_type='text'
             AND content=?2 AND html IS NULL AND original_text IS NULL
             AND (?3 OR (is_pinned=?4 AND label IS ?5)))",
                params![id, expected.as_bytes(), previous.is_some(), pinned, label],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !matches {
            return Err("Clip changed since editing".into());
        }
        if let Some(text) = previous {
            if !self.update_text_content(id, text)? {
                return Err("Clip not found".into());
            }
        } else {
            self.batch_delete(&[id.to_owned()])
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{memory, test_item};
    #[test]
    fn saving_a_plain_copy_never_overwrites_a_rich_clip() {
        let db = memory();
        let mut item = test_item("source", b"before", 1, false, None);
        item.html = Some("<strong>before</strong>".into());
        item.label = Some("Label".into());
        item.local_only = Some(true);
        db.insert(&item, 2).unwrap();
        db.insert(&test_item("other", b"other", 2, false, None), 2)
            .unwrap();
        let (id, removed) = db.save_plain_copy("source", "after", 2).unwrap();
        assert_eq!(removed, ["other"]);
        let original = db.get_by_id("source").unwrap().unwrap();
        assert_eq!(original.html, item.html);
        assert_eq!(original.content, item.content);
        let saved = db.get_by_id(&id).unwrap().unwrap();
        assert!(saved.html.is_none());
        assert_eq!(saved.label, item.label);
        assert_eq!(saved.local_only, Some(true));
        assert!(db
            .undo_text_edit(&id, "wrong", None, false, Some("Label"))
            .is_err());
        assert!(db.undo_text_edit(&id, "after", None, false, None).is_err());
        assert!(db
            .undo_text_edit(&id, "after", None, true, Some("Label"))
            .is_err());
        db.undo_text_edit(&id, "after", None, false, Some("Label"))
            .unwrap();
        assert!(db.get_by_id(&id).unwrap().is_none());
        assert!(db.deleted.is_none());
    }
}
