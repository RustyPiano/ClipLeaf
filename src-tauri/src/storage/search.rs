use std::collections::HashMap;

use chrono::{Local, TimeZone};
use rusqlite::{params, Result, Row};

use super::query::preview_columns;
use super::{
    split_file_paths, string_to_rusqlite_error, ClipFilter, ClipPreviewItem, ClipStorage,
    ContentType, SearchHighlights,
};
use crate::search::{
    self, allows_pinyin, basename, first_line, highlight, matches_pinyin, Field, Term,
};

const SEARCH_LIMIT: usize = 1001;

struct IndexedTerm {
    term: Term,
    literal: Vec<HashMap<i64, bool>>,
}

impl IndexedTerm {
    fn date_only(&self, id: i64, seconds: f64) -> Result<bool> {
        let Some(dates) = &self.term.dates else {
            return Ok(false);
        };
        if self.literal.iter().all(|hits| hits.contains_key(&id)) {
            return Ok(false);
        }
        let date = Local
            .timestamp_opt(seconds.floor() as i64, 0)
            .single()
            .ok_or_else(|| string_to_rusqlite_error("Invalid copy time".into()))?
            .date_naive();
        Ok(dates.contains(&date))
    }
}

impl ClipStorage {
    fn literal_matches(&self, word: &str) -> Result<HashMap<i64, bool>> {
        let long = word.chars().nth(2).is_some();
        let condition = if long {
            "clips_fts MATCH ?2"
        } else {
            "instr(f.search_text, ?1) OR instr(f.label, ?1) OR instr(f.source_app, ?1)
             OR instr(f.source_url, ?1)"
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT f.rowid, coalesce(instr(f.label, ?1), 0) > 0
             FROM clips_fts f JOIN clips c ON f.rowid = c.rowid AND f.clip_id = c.id
             WHERE {condition}"
        ))?;
        let mut args = vec![word.to_owned()];
        if long {
            args.push(format!("\"{}\"", word.replace('"', "\"\"")));
        }
        let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        rows.collect()
    }

    #[cfg(test)]
    pub fn search_clip_previews(&self, query: &str) -> Result<Vec<ClipPreviewItem>> {
        self.search_clip_previews_filtered(query, ClipFilter::All, None, false)
    }

    pub fn search_clip_previews_filtered(
        &self,
        query: &str,
        filter: ClipFilter,
        source_app: Option<&str>,
        pinned_only: bool,
    ) -> Result<Vec<ClipPreviewItem>> {
        let mut terms = Vec::new();
        for term in search::parse(query, Local::now().date_naive()) {
            let literal = term
                .words
                .iter()
                .map(|word| self.literal_matches(word))
                .collect::<Result<Vec<_>>>()?;
            terms.push(IndexedTerm { term, literal });
        }
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let phonetic = if terms
            .iter()
            .any(|t| t.term.words.iter().any(|word| allows_pinyin(word)))
        {
            "CASE content_type WHEN 'text' THEN substr(content, 1, 800) WHEN 'files' THEN content END"
        } else {
            "NULL"
        };
        let mut candidates = self.conn.prepare(&format!(
            "SELECT rowid, is_pinned, COALESCE(copied_at, timestamp), label, content_type, {phonetic}
             FROM clips WHERE ({}) AND (?1 IS NULL OR source_app = ?1) AND (?2 = 0 OR is_pinned = 1)
             ORDER BY timestamp DESC, id DESC", filter.sql_clause()
        ))?;
        let mut rows = candidates.query(params![source_app, pinned_only])?;
        let mut buckets: [Vec<i64>; 4] = Default::default();
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            if let Some(rank) = rank(row, id, &terms)? {
                if buckets[rank].len() < SEARCH_LIMIT {
                    buckets[rank].push(id);
                }
                if buckets[0].len() == SEARCH_LIMIT {
                    break;
                }
            }
        }
        let columns = preview_columns("content");
        let mut preview = self
            .conn
            .prepare(&format!("SELECT {columns} FROM clips WHERE rowid = ?1"))?;
        let mut words = Vec::new();
        buckets
            .into_iter()
            .flatten()
            .take(SEARCH_LIMIT)
            .map(|id| {
                let mut item = preview.query_row([id], Self::preview_from_row)?;
                words.clear();
                for term in &terms {
                    if !term.date_only(id, item.copied_at.unwrap_or(item.timestamp))? {
                        words.extend(term.term.words.iter().map(String::as_str));
                    }
                }
                item.apply_highlights(&words)?;
                Ok(item)
            })
            .collect()
    }
}

fn rank(row: &Row<'_>, id: i64, terms: &[IndexedTerm]) -> Result<Option<usize>> {
    let pinned = row.get::<_, bool>(1)?;
    let label = row.get_ref(3)?.as_str_or_null()?.unwrap_or_default();
    let mut used_pinyin = false;
    let mut literal_label = false;
    let mut phonetic_label = false;
    for indexed in terms {
        let term = &indexed.term;
        if term.dates.is_some() && indexed.date_only(id, row.get(2)?)? {
            continue;
        }
        for (word, hits) in term.words.iter().zip(&indexed.literal) {
            if let Some(in_label) = hits.get(&id) {
                literal_label |= *in_label;
                if pinned && !literal_label && !phonetic_label {
                    phonetic_label = matches_pinyin(label, word);
                }
                continue;
            }
            if !allows_pinyin(word) {
                return Ok(None);
            }
            if matches_pinyin(label, word) {
                phonetic_label = true;
            } else if !body_matches(row, word)? {
                return Ok(None);
            }
            used_pinyin = true;
        }
    }
    let favorite_label = pinned && (literal_label || used_pinyin && phonetic_label);
    Ok(Some(match (used_pinyin, favorite_label) {
        (false, true) => 0,
        (false, false) => 1,
        (true, true) => 2,
        (true, false) => 3,
    }))
}

fn body_matches(row: &Row<'_>, word: &str) -> Result<bool> {
    let Some(bytes) = row.get_ref(5)?.as_blob_or_null()? else {
        return Ok(false);
    };
    if bytes.is_ascii() {
        return Ok(false);
    }
    match row.get::<_, ContentType>(4)? {
        ContentType::Text => {
            let text = String::from_utf8_lossy(bytes);
            Ok(matches_pinyin(first_line(&text), word))
        }
        ContentType::Files => {
            let paths: Vec<String> = serde_json::from_slice(bytes)
                .map_err(|e| string_to_rusqlite_error(e.to_string()))?;
            Ok(paths
                .iter()
                .any(|path| matches_pinyin(basename(path), word)))
        }
        ContentType::Image => Ok(false),
    }
}

impl ClipPreviewItem {
    fn apply_highlights(&mut self, words: &[&str]) -> Result<()> {
        let mut marks = SearchHighlights::default();
        if let Some(label) = &self.label {
            marks.label = highlight(label, words, Field::Name).1;
        }
        if let Some(app) = &self.source_app {
            marks.source_app = highlight(app, words, Field::Literal).1;
        }
        let content = String::from_utf8_lossy(&self.preview_content).into_owned();
        match self.content_type {
            ContentType::Text => {
                let (window, ranges) = highlight(&content, words, Field::Body);
                marks.title = ranges;
                self.preview_content = content.as_bytes()[window].to_vec();
            }
            ContentType::Files => {
                for path in split_file_paths(&content) {
                    let name = basename(&path);
                    marks.filenames.push(highlight(name, words, Field::Name).1);
                    if self.file_count == 1 {
                        if let Some((directory, _)) =
                            path.trim_end_matches(['/', '\\']).rsplit_once(['/', '\\'])
                        {
                            marks.directory = highlight(directory, words, Field::Literal).1;
                        }
                    }
                }
            }
            ContentType::Image => {}
        }
        self.highlights = Some(marks);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::*;
    use crate::storage::{encode_file_paths, ClipItem};

    #[test]
    fn fields_phrases_special_characters_and_recopies_use_current_index() {
        let path = temp_db_path("search_fields");
        let storage = ClipStorage::new(&path).unwrap();
        let mut item = ClipItem {
            source_app: Some("微 信".into()),
            source_url: Some("https://example.net/reports".into()),
            label: Some("价格".into()),
            ..test_item(
                "id",
                "ＡＢＣ 中文 access denied %_\"*'".as_bytes(),
                1,
                true,
                Some(1),
            )
        };
        storage.insert(&item, 100).unwrap();
        storage
            .insert(&test_item("other", b"denied access", 2, false, None), 100)
            .unwrap();
        let find = |q| storage.search_clip_previews(q).unwrap();
        let result = find("微信 价格 reports abc中文");
        let highlights = result[0].highlights.as_ref().unwrap();
        assert_eq!(highlights.title, [(0, 6)]);
        assert_eq!(highlights.label, [(0, 2)]);
        assert_eq!(highlights.source_app, [(0, 3)]);
        assert!(find("微信 missing").is_empty());
        assert_eq!(find("access denied").len(), 2);
        for query in [
            "\"access denied\"",
            "“access denied”",
            "%",
            "_",
            "\"",
            "*",
            "'",
            "%_\"*'",
        ] {
            assert_eq!(find(query).len(), 1, "{query}");
        }
        item.source_app = Some("Safari".into());
        item.source_url = Some("https://site.org/fresh".into());
        item.copied_at = Some(4.5);
        storage.insert(&item, 100).unwrap();
        assert_eq!(find("safari fresh").len(), 1);
        assert!(find("微信").is_empty());
        assert!(find("reports").is_empty());
        storage.set_clip_label("id", Some("合同".into())).unwrap();
        assert_eq!(find("合同").len(), 1);
        assert!(find("价格").is_empty());
        storage.update_text_content("id", "报价").unwrap();
        assert_eq!(find("safari fresh 合同 报价").len(), 1);
        assert!(find("abc").is_empty());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn literal_and_phonetic_tiers_include_favorites_in_timestamp_order() {
        let path = temp_db_path("search_rank");
        let storage = ClipStorage::new(&path).unwrap();
        for (id, text, label, ts) in [
            ("tag", "one", Some("WJM"), 1),
            ("a", "wjm two", None, 4),
            ("b", "wjm three", None, 4),
            ("pinned", "four", Some("文件名"), 3),
            ("phonetic", "文件名 five", None, 9),
            ("second", "six\n文件名", None, 10),
            ("late", "seven", None, 11),
        ] {
            let mut item = test_item(id, text.as_bytes(), ts, label.is_some(), None);
            item.label = label.map(str::to_owned);
            if id == "late" {
                item.content = format!("{}文件名", "a".repeat(200)).into_bytes();
            }
            storage.insert(&item, 100).unwrap();
        }
        let result = storage.search_clip_previews("wjm").unwrap();
        assert_eq!(
            result.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["tag", "b", "a", "pinned", "phonetic"]
        );
        assert_eq!(result[3].highlights.as_ref().unwrap().label, [(0, 3)]);
        assert_eq!(result[4].highlights.as_ref().unwrap().title, [(0, 3)]);
        let files = encode_file_paths(&["C:\\报价\\文件名.pdf".into()]);
        storage
            .insert(
                &ClipItem {
                    content_type: ContentType::Files,
                    ..test_item("file", files.as_bytes(), 12, false, None)
                },
                100,
            )
            .unwrap();
        let found = storage.search_clip_previews("报价 wenjianm").unwrap();
        assert_eq!(
            found[0].highlights.as_ref().unwrap().filenames,
            [vec![(0, 3)]]
        );
        assert!(storage.search_clip_previews("baojia").unwrap().is_empty());
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn dates_use_copy_time_or_legacy_use_time_and_keep_the_text_alternative() {
        let path = temp_db_path("search_time");
        let storage = ClipStorage::new(&path).unwrap();
        let time = Local
            .with_ymd_and_hms(2026, 12, 16, 23, 59, 59)
            .unwrap()
            .timestamp();
        for (id, text, used, copied) in [
            ("legacy", "denied old", time, None),
            (
                "copy",
                "denied new Dec",
                time + 86400,
                Some(time as f64 + 0.99),
            ),
            ("other", "denied", time, Some(time as f64 + 1.0)),
            ("literal", "16 denied 2026 DEC", 1, Some(1.0)),
            ("missing", "no", time, None),
        ] {
            let mut item = test_item(id, text.as_bytes(), used, false, None);
            item.copied_at = copied;
            storage.insert(&item, 100).unwrap();
        }
        let result = storage.search_clip_previews("denied Dec 16 2026").unwrap();
        assert_eq!(
            result.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["copy", "legacy", "literal"]
        );
        assert_eq!(result[0].highlights.as_ref().unwrap().title, [(0, 6)]);
        assert_eq!(
            storage
                .search_clip_previews("denied 2026-12-16")
                .unwrap()
                .len(),
            2
        );
        drop(storage);
        cleanup_db(&path);
    }
}
