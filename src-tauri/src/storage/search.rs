use std::collections::HashMap;

use jiff::{tz::TimeZone, Timestamp, ZonedDateTime};
use memchr::memmem::Finder;
use rusqlite::{params, Result, Row};

use super::query::preview_columns;
use super::{
    split_file_paths, string_to_rusqlite_error, ClipFilter, ClipPreviewItem, ClipStorage,
    ContentType, PreviewHighlights, SearchHighlights,
};
use crate::search::{
    self, basename, first_line, highlight, highlight_normalized, matches_pinyin, Field, Term, Word,
};

const SEARCH_LIMIT: usize = 1001;
const IMAGE_TEXT: bool = cfg!(any(target_os = "macos", windows));

pub(super) struct SearchCandidates {
    terms: Vec<IndexedTerm>,
    ids: Vec<i64>,
}

struct IndexedTerm {
    term: Term,
    literal: Vec<HashMap<i64, bool>>,
}

impl IndexedTerm {
    fn date_only(&self, id: i64, seconds: f64) -> Result<bool> {
        self.term.date_only(seconds, || {
            self.literal.iter().all(|hits| hits.contains_key(&id))
        })
    }
}

impl Term {
    fn date_only(&self, seconds: f64, all_literal: impl FnOnce() -> bool) -> Result<bool> {
        let Some(dates) = &self.dates else {
            return Ok(false);
        };
        if all_literal() {
            return Ok(false);
        }
        let timestamp = Timestamp::from_second(seconds.floor() as i64)
            .map_err(|_| string_to_rusqlite_error("Invalid copy time".into()))?;
        let date = TimeZone::system().to_datetime(timestamp).date();
        Ok(dates.contains(&date))
    }
}

impl ClipStorage {
    pub fn get_preview_highlights(&self, id: &str, query: &str) -> Result<PreviewHighlights> {
        let terms = search::parse(query, ZonedDateTime::now().date());
        self.conn.query_row(
            "SELECT c.content_type, coalesce(c.copied_at, c.timestamp),
                    CASE WHEN c.content_type='text' THEN c.content END,
                    CASE WHEN ?2 AND c.content_type='image' THEN
                        (SELECT body FROM image_text WHERE clip_id=c.id) END,
                    CASE WHEN c.content_type='text' OR ?2 THEN f.search_text END,
                    f.label, f.source_app, f.source_url
             FROM clips c JOIN clips_fts f ON f.rowid=c.rowid AND f.clip_id=c.id
             WHERE c.id=?1",
            params![id, IMAGE_TEXT],
            |row| {
                let mut result = PreviewHighlights::default();
                let kind = row.get::<_, ContentType>(0)?;
                let Some(indexed) = row.get_ref(4)?.as_str_or_null()? else {
                    return Ok(result);
                };
                let fields = [
                    Some(indexed),
                    row.get_ref(5)?.as_str_or_null()?,
                    row.get_ref(6)?.as_str_or_null()?,
                    row.get_ref(7)?.as_str_or_null()?,
                ];
                let seconds = row.get(1)?;
                let mut words = Vec::new();
                for term in &terms {
                    if !term.date_only(seconds, || {
                        term.words.iter().all(|word| {
                            fields
                                .iter()
                                .flatten()
                                .any(|field| field.contains(word.as_str()))
                        })
                    })? {
                        words.extend(term.matches());
                    }
                }
                match kind {
                    ContentType::Text => {
                        let text = String::from_utf8_lossy(row.get_ref(2)?.as_blob()?);
                        result.text_ranges =
                            highlight_normalized(&text, Some(indexed), &words, Field::Body).1;
                    }
                    ContentType::Image => {
                        if let Some(text) = row.get_ref(3)?.as_str_or_null()? {
                            result.image_ranges =
                                highlight_normalized(text, Some(indexed), &words, Field::Literal).1;
                        }
                    }
                    ContentType::Files => {}
                }
                Ok(result)
            },
        )
    }

    fn literal_matches(&self, word: &str) -> Result<HashMap<i64, bool>> {
        if word.chars().nth(2).is_some() {
            let restriction = if IMAGE_TEXT {
                ""
            } else {
                "AND (c.content_type!='image' OR instr(f.label,?1) OR instr(f.source_app,?1) OR instr(f.source_url,?1))"
            };
            let mut stmt = self.conn.prepare(&format!(
                "SELECT f.rowid, coalesce(instr(f.label, ?1), 0) > 0
                 FROM clips_fts f JOIN clips c ON f.rowid = c.rowid AND f.clip_id = c.id
                 WHERE clips_fts MATCH ?2 {restriction}",
            ))?;
            let phrase = format!("\"{}\"", word.replace('"', "\"\""));
            let rows = stmt.query_map(params![word, phrase], |r| Ok((r.get(0)?, r.get(1)?)))?;
            return rows.collect();
        }
        let finder = Finder::new(word);
        let body = if IMAGE_TEXT {
            "f.search_text"
        } else {
            "CASE WHEN c.content_type!='image' THEN f.search_text END"
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT f.rowid, f.label, {body}, f.source_app, f.source_url
             FROM clips_fts f JOIN clips c ON f.rowid = c.rowid AND f.clip_id = c.id",
        ))?;
        let mut rows = stmt.query([])?;
        let mut matches = HashMap::new();
        while let Some(row) = rows.next()? {
            let contains = |col: usize| -> Result<bool> {
                Ok(row
                    .get_ref(col)?
                    .as_bytes_or_null()?
                    .is_some_and(|bytes| finder.find(bytes).is_some()))
            };
            let label = contains(1)?;
            if label || contains(2)? || contains(3)? || contains(4)? {
                matches.insert(row.get(0)?, label);
            }
        }
        Ok(matches)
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
        let candidates = self.search_candidates(query, filter, source_app, pinned_only)?;
        self.search_previews(candidates)
    }

    pub(super) fn search_candidates(
        &self,
        query: &str,
        filter: ClipFilter,
        source_app: Option<&str>,
        pinned_only: bool,
    ) -> Result<SearchCandidates> {
        let mut terms = Vec::new();
        for term in search::parse(query, ZonedDateTime::now().date()) {
            let literal = term
                .words
                .iter()
                .map(|word| self.literal_matches(word))
                .collect::<Result<Vec<_>>>()?;
            terms.push(IndexedTerm { term, literal });
        }
        if terms.is_empty() {
            return Ok(SearchCandidates {
                terms,
                ids: Vec::new(),
            });
        }
        let phonetic = if terms
            .iter()
            .any(|t| t.term.matches().any(|word| word.pinyin))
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
            let pinned = row.get::<_, bool>(1)?;
            let literal_count = buckets[0].len() + buckets[1].len();
            if !pinned && literal_count >= SEARCH_LIMIT {
                continue;
            }
            let need_pinyin = if pinned {
                literal_count + buckets[2].len() < SEARCH_LIMIT
            } else {
                literal_count + buckets[2].len() + buckets[3].len() < SEARCH_LIMIT
            };
            let id = row.get(0)?;
            if let Some(rank) = rank(row, id, &terms, pinned, need_pinyin)? {
                if buckets[rank].len() < SEARCH_LIMIT {
                    buckets[rank].push(id);
                }
                if buckets[0].len() == SEARCH_LIMIT {
                    break;
                }
            }
        }
        let ids = buckets.into_iter().flatten().take(SEARCH_LIMIT).collect();
        Ok(SearchCandidates { terms, ids })
    }

    pub(super) fn search_previews(
        &self,
        candidates: SearchCandidates,
    ) -> Result<Vec<ClipPreviewItem>> {
        let SearchCandidates { terms, ids } = candidates;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let columns = preview_columns(
            "CASE WHEN ?2 THEN content ELSE substr(content, 1, 4 * (200 + 512)) END",
        );
        let mut items = {
            let mut preview = self.conn.prepare(&format!(
                "SELECT {columns},
                        CASE WHEN ?2 AND (content_type='text' OR ({IMAGE_TEXT} AND content_type='image')) THEN
                          (SELECT search_text FROM clips_fts WHERE rowid = clips.clip_rowid AND clip_id = clips.id)
                        END,
                        CASE WHEN {IMAGE_TEXT} AND ?2 AND content_type = 'image' THEN
                          (SELECT body FROM image_text WHERE clip_id = clips.id)
                        END
                 FROM clip_outputs clips WHERE clip_rowid = ?1"
            ))?;
            let mut words = Vec::new();
            ids.into_iter()
                .map(|id| {
                    let literal = terms
                        .iter()
                        .any(|t| t.literal.iter().any(|hits| hits.contains_key(&id)));
                    preview.query_row(params![id, literal], |row| {
                        let mut item = Self::preview_from_row(row)?;
                        words.clear();
                        for term in &terms {
                            if !term.date_only(id, item.copied_at.unwrap_or(item.timestamp))? {
                                words.extend(term.term.matches());
                            }
                        }
                        item.apply_highlights(
                            &words,
                            row.get_ref(19)?.as_str_or_null()?,
                            row.get_ref(20)?.as_str_or_null()?,
                        );
                        Ok(item)
                    })
                })
                .collect::<Result<Vec<_>>>()?
        };
        self.fill_image_details(&mut items)?;
        Ok(items)
    }
}

fn rank(
    row: &Row<'_>,
    id: i64,
    terms: &[IndexedTerm],
    pinned: bool,
    need_pinyin: bool,
) -> Result<Option<usize>> {
    let label = row.get_ref(3)?.as_str_or_null()?.unwrap_or_default();
    let mut used_pinyin = false;
    let mut label_hit = false;
    for indexed in terms {
        let term = &indexed.term;
        if term.dates.is_some() && indexed.date_only(id, row.get(2)?)? {
            continue;
        }
        for (word, hits) in term.matches().zip(&indexed.literal) {
            if let Some(in_label) = hits.get(&id) {
                label_hit |= *in_label;
                continue;
            }
            if !need_pinyin || !word.pinyin {
                return Ok(None);
            }
            if matches_pinyin(label, word.text) {
                label_hit = true;
            } else if !body_matches(row, word.text)? {
                return Ok(None);
            }
            used_pinyin = true;
        }
    }
    if pinned && used_pinyin && !label_hit {
        for indexed in terms {
            if indexed.date_only(id, row.get(2)?)? {
                continue;
            }
            if indexed
                .term
                .matches()
                .zip(&indexed.literal)
                .any(|(word, hits)| {
                    word.pinyin && hits.contains_key(&id) && matches_pinyin(label, word.text)
                })
            {
                label_hit = true;
                break;
            }
        }
    }
    Ok(Some(match (used_pinyin, pinned && label_hit) {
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
    fn apply_highlights(
        &mut self,
        words: &[Word<'_>],
        indexed: Option<&str>,
        image_text: Option<&str>,
    ) {
        let mut marks = SearchHighlights::default();
        if let Some(label) = &self.label {
            marks.label = highlight(label, words, Field::Name).1;
        }
        if let Some(app) = &self.source_app {
            marks.source_app = highlight(app, words, Field::Literal).1;
        }
        let content = super::preview_text(&self.preview_content);
        match self.content_type {
            ContentType::Text => {
                let (window, ranges) =
                    highlight_normalized(&content, indexed, words, Field::Excerpt);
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
            ContentType::Image => {
                if let Some(text) = image_text {
                    let (window, ranges) = highlight_normalized(text, indexed, words, Field::Image);
                    if !ranges.is_empty() {
                        marks.image_excerpt = Some(text[window].to_owned());
                        marks.title = ranges;
                    }
                }
            }
        }
        self.highlights = Some(marks);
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
    fn quoted_words_do_not_match_or_highlight_pinyin() {
        let db = memory();
        for (id, body, label, time) in [
            ("pinyin", "北京", None, 3),
            ("tag", "bj 文件", Some("北京"), 1),
            ("other", "bj 北京 文件", None, 2),
        ] {
            let mut item = test_item(id, body.as_bytes(), time, label.is_some(), None);
            item.label = label.map(str::to_owned);
            db.insert(&item, 10).unwrap();
        }
        assert_eq!(db.search_clip_previews("bj").unwrap().len(), 3);
        for query in ["\"bj\"", "“bj”", "bj \"bj\""] {
            assert_eq!(db.search_clip_previews(query).unwrap().len(), 2);
        }
        let result = db.search_clip_previews("\"bj\" wj").unwrap();
        assert_eq!(result[0].id, "other");
        assert_eq!(
            result[0].highlights.as_ref().unwrap().title,
            [(0, 2), (6, 8)]
        );
        assert!(result[1].highlights.as_ref().unwrap().label.is_empty());
        assert_eq!(
            db.get_preview_highlights("other", "\"bj\" wj")
                .unwrap()
                .text_ranges,
            [(0, 2), (6, 8)]
        );
    }

    #[test]
    fn earlier_literal_and_pinned_matches_displace_a_full_phonetic_page() {
        let path = temp_db_path("search_full_page");
        let storage = ClipStorage::new(&path).unwrap();
        let tx = storage.conn.unchecked_transaction().unwrap();
        for i in 0..SEARCH_LIMIT {
            let id = format!("clip-{i}");
            let text = format!("文件名 {i}");
            let item = test_item(&id, text.as_bytes(), i as i64 + 10, false, None);
            storage.insert_with_conn(&tx, &item, 5000).unwrap();
        }
        for (id, text, label, time) in [
            ("phonetic", "a", Some("文件名"), 3),
            ("literal", "wjm", None, 2),
            ("tag", "b", Some("wjm"), 1),
        ] {
            let mut item = test_item(id, text.as_bytes(), time, label.is_some(), None);
            item.label = label.map(str::to_owned);
            storage.insert_with_conn(&tx, &item, 5000).unwrap();
        }
        tx.commit().unwrap();
        let result = storage.search_clip_previews("wjm").unwrap();
        assert_eq!(result.len(), SEARCH_LIMIT);
        assert_eq!(result[0].id, "tag");
        assert_eq!(result[1].id, "literal");
        assert_eq!(result[2].id, "phonetic");
        assert_eq!(result.last().unwrap().id, "clip-3");
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn bounded_and_indexed_previews_keep_original_offsets_in_lossy_text() {
        let path = temp_db_path("search_lossy");
        let storage = ClipStorage::new(&path).unwrap();
        let mut bytes = vec![0xff];
        bytes.extend_from_slice(format!("文 件名{}ＡＢＣ 中文", "𠮷".repeat(2000)).as_bytes());
        storage
            .insert(&test_item("id", &bytes, 1, false, None), 10)
            .unwrap();
        let pinyin = storage.search_clip_previews("wjm").unwrap();
        let excerpt = std::str::from_utf8(&pinyin[0].preview_content).unwrap();
        assert!(excerpt.starts_with("�文 件名"));
        assert_eq!(excerpt.chars().count(), 512);
        assert_eq!(pinyin[0].highlights.as_ref().unwrap().title, [(1, 5)]);
        let literal = storage.search_clip_previews("abc中文").unwrap();
        let excerpt = std::str::from_utf8(&literal[0].preview_content).unwrap();
        assert!(excerpt.ends_with("ＡＢＣ 中文"));
        assert_eq!(literal[0].highlights.as_ref().unwrap().title, [(128, 134)]);
        let mixed = storage.search_clip_previews("abc中文 wjm").unwrap();
        assert_eq!(mixed[0].highlights.as_ref().unwrap().title, [(128, 134)]);
        let json = serde_json::to_value(crate::storage::FrontendClipItem::from_preview(
            mixed[0].clone(),
        ))
        .unwrap();
        assert!(json["highlights"].get("textRanges").is_none());
        assert!(json["highlights"].get("imageRanges").is_none());
        assert_eq!(
            storage
                .get_preview_highlights("id", "abc中文 wjm")
                .unwrap()
                .text_ranges,
            [(1, 5), (4005, 4011)]
        );
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn dates_use_copy_time_or_legacy_use_time_and_keep_the_text_alternative() {
        let path = temp_db_path("search_time");
        let storage = ClipStorage::new(&path).unwrap();
        let time = TimeZone::system()
            .to_timestamp(jiff::civil::date(2026, 12, 16).at(23, 59, 59, 0))
            .unwrap()
            .as_second();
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
                .get_preview_highlights("copy", "denied Dec 16 2026")
                .unwrap()
                .text_ranges,
            [(0, 6)]
        );
        storage
            .set_clip_label("copy", Some("16 2026".into()))
            .unwrap();
        assert_eq!(
            storage
                .get_preview_highlights("copy", "denied Dec 16 2026")
                .unwrap()
                .text_ranges,
            [(0, 6), (11, 14)]
        );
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
