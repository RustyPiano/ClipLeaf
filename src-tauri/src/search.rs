use std::borrow::Cow;
use std::ops::{ControlFlow, Range};
use std::sync::LazyLock;

use chrono::{Datelike, Days, Months, NaiveDate};
use icu_normalizer::ComposingNormalizer;
use memchr::memmem;
use pinyin::ToPinyinMulti;
use regex::Regex;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, PartialEq, Eq)]
pub struct Term {
    pub words: Vec<String>,
    pub quoted: bool,
    pub dates: Option<Range<NaiveDate>>,
}

fn cjk(ch: char) -> bool {
    matches!(ch as u32, 0x1100..=0x11ff | 0x3040..=0x30ff | 0x3100..=0x318f |
        0x31a0..=0x31bf | 0x31f0..=0x31ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff |
        0xac00..=0xd7af | 0xf900..=0xfaff | 0x20000..=0x323af)
}

pub fn normalize(text: &str) -> String {
    let normalized = ComposingNormalizer::new_nfkc().normalize(text);
    if !normalized.contains(char::is_whitespace) {
        return normalized.chars().flat_map(char::to_lowercase).collect();
    }
    let mut out = String::with_capacity(normalized.len());
    let _ = fold(&normalized, |ch, _| {
        out.push(ch);
        ControlFlow::Continue(())
    });
    out
}

fn direct_nfkc(ch: char) -> Option<char> {
    match ch {
        '\0'..='\u{7f}'
        | '\u{c0}'..='\u{ff}'
        | '\u{400}'..='\u{45f}'
        | '\u{3041}'..='\u{3096}'
        | '\u{30a1}'..='\u{30fa}'
        | '\u{30fc}'
        | '\u{ac00}'..='\u{d7a3}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{20000}'..='\u{2ee5f}'
        | '\u{30000}'..='\u{3347f}'
        | '\u{3001}'..='\u{3003}'
        | '\u{3008}'..='\u{301f}'
        | '‘'
        | '’'
        | '“'
        | '”'
        | '—'
        | '·' => Some(ch),
        '\u{3000}' => Some(' '),
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(ch as u32 - 0xfee0),
        _ => None,
    }
}

fn normalized_prefix(text: &str) -> (usize, Cow<'_, str>) {
    let nfkc = ComposingNormalizer::new_nfkc();
    for (start, cluster) in text.grapheme_indices(true) {
        let end = start + cluster.len();
        let part = nfkc.normalize(&text[..end]);
        if text[end..]
            .chars()
            .next()
            .is_none_or(|ch| direct_nfkc(ch).is_some())
        {
            return (end, part);
        }
        let mut stream = nfkc.normalize_iter(text.chars());
        if part.chars().all(|ch| stream.next() == Some(ch)) {
            return (end, part);
        }
    }
    unreachable!()
}

fn fold(
    text: &str,
    mut emit: impl FnMut(char, Range<usize>) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let mut space = None;
    let mut previous_cjk = false;
    let mut push = |ch: char, original: Range<usize>| {
        if ch.is_whitespace() {
            space.get_or_insert(original.clone()).end = original.end;
            return ControlFlow::Continue(());
        }
        let next_cjk = cjk(ch);
        if let Some(range) = space.take().filter(|_| !previous_cjk && !next_cjk) {
            emit(' ', range)?;
        }
        previous_cjk = next_cjk;
        if ch.is_ascii() || next_cjk {
            return emit(ch.to_ascii_lowercase(), original);
        }
        for lower in ch.to_lowercase() {
            emit(lower, original.clone())?;
        }
        ControlFlow::Continue(())
    };
    let mut start = 0;
    while start < text.len() {
        let rest = &text[start..];
        let mut chars = rest.chars();
        let ch = chars.next().unwrap();
        if let Some(mapped) = direct_nfkc(ch) {
            if chars.next().is_none_or(|next| direct_nfkc(next).is_some()) {
                let end = start + ch.len_utf8();
                push(mapped, start..end)?;
                start = end;
                continue;
            }
        }
        let (len, part) = normalized_prefix(rest);
        for ch in part.chars() {
            push(ch, start..start + len)?;
        }
        start += len;
    }
    if let Some(range) = space.filter(|_| !previous_cjk) {
        emit(' ', range)?;
    }
    ControlFlow::Continue(())
}

fn tokenize(input: &str) -> Vec<(String, bool)> {
    static QUOTES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*"|“[^”]*”"#).unwrap());
    let ordinary = |s: &str| {
        s.split_whitespace()
            .map(|word| (normalize(word), false))
            .collect::<Vec<_>>()
    };
    let mut tokens = Vec::new();
    let mut start = 0;
    for quoted in QUOTES.find_iter(input) {
        tokens.extend(ordinary(&input[start..quoted.start()]));
        let mut phrase = quoted.as_str().chars();
        phrase.next();
        phrase.next_back();
        if !phrase.as_str().trim().is_empty() {
            tokens.push((normalize(phrase.as_str()), true));
        }
        start = quoted.end();
    }
    tokens.extend(ordinary(&input[start..]));
    tokens
}

pub fn parse(input: &str, today: NaiveDate) -> Vec<Term> {
    let tokens = tokenize(input);
    let mut rest = tokens.as_slice();
    let mut terms = Vec::new();
    while !rest.is_empty() {
        let mut count = 1;
        let mut dates = None;
        for size in (1..=rest.len().min(3)).rev() {
            let group = &rest[..size];
            if group.iter().any(|(_, quoted)| *quoted) {
                continue;
            }
            let phrase = group
                .iter()
                .map(|(word, _)| word.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if let Some(range) = date_range(&phrase, today) {
                dates = Some(range);
                count = size;
                break;
            }
        }
        let words = rest[..count].iter().map(|(word, _)| word.clone()).collect();
        let term = Term {
            words,
            dates,
            quoted: rest[0].1,
        };
        if !terms.contains(&term) {
            terms.push(term);
        }
        rest = &rest[count..];
    }
    terms
}

fn date_range(text: &str, today: NaiveDate) -> Option<Range<NaiveDate>> {
    let monday = today - Days::new(today.weekday().num_days_from_monday().into());
    let first = today.with_day(1)?;
    let day = match text {
        "今天" | "today" => today,
        "昨天" | "yesterday" => today.pred_opt()?,
        "前天" => today - Days::new(2),
        "本周" | "this week" => return Some(monday..monday + Days::new(7)),
        "上周" | "last week" => return Some(monday - Days::new(7)..monday),
        "本月" | "this month" => return Some(first..first + Months::new(1)),
        "上月" | "last month" => return Some(first - Months::new(1)..first),
        _ => calendar_day(text, today)?,
    };
    Some(day..day.succ_opt()?)
}

fn calendar_day(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    static NUMERIC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:([0-9]{4})-)?([0-9]{1,2})-([0-9]{1,2})$").unwrap());
    static CHINESE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:([0-9]{4})年)?([0-9]{1,2})月([0-9]{1,2})[日号]$").unwrap()
    });
    static ENGLISH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([a-z]+) ([0-9]{1,2})(?:,? ([0-9]{4}))?$").unwrap());
    if let Some(c) = ENGLISH.captures(text) {
        let month = c[1].parse::<chrono::Month>().ok()?.number_from_month();
        return resolve_day(
            c.get(3).map(|m| m.as_str()),
            month,
            c[2].parse().ok()?,
            today,
        );
    }
    let numeric = text.replace('/', "-");
    let c = CHINESE
        .captures(text)
        .or_else(|| NUMERIC.captures(&numeric))?;
    resolve_day(
        c.get(1).map(|m| m.as_str()),
        c[2].parse().ok()?,
        c[3].parse().ok()?,
        today,
    )
}

fn resolve_day(year: Option<&str>, month: u32, day: u32, today: NaiveDate) -> Option<NaiveDate> {
    if let Some(year) = year {
        return NaiveDate::from_ymd_opt(year.parse().ok()?, month, day);
    }
    (today.year() - 8..=today.year())
        .rev()
        .filter_map(|year| NaiveDate::from_ymd_opt(year, month, day))
        .find(|date| *date <= today)
}

pub fn allows_pinyin(word: &str) -> bool {
    word.len() >= 2 && word.bytes().all(|b| b.is_ascii_alphabetic())
}

pub fn first_line(text: &str) -> &str {
    let end = text
        .char_indices()
        .enumerate()
        .find(|(n, (_, ch))| *n == 200 || matches!(ch, '\r' | '\n'))
        .map_or(text.len(), |(_, (i, _))| i);
    &text[..end]
}

pub fn basename(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap()
}

pub fn matches_pinyin(text: &str, word: &str) -> bool {
    if text.is_ascii() || !allows_pinyin(word) {
        return false;
    }
    let normalized = ComposingNormalizer::new_nfkc().normalize(text);
    let mut matches = pinyin_ranges(&normalized, word);
    matches.next().is_some()
}

fn pinyin_ranges<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
    let mut current = Vec::new();
    let mut next = Vec::new();
    text.char_indices().filter_map(move |(start, first)| {
        if first.is_ascii()
            || !first
                .to_pinyin_multi()?
                .into_iter()
                .any(|reading| reading.plain().as_bytes()[0] == word.as_bytes()[0])
        {
            return None;
        }
        current.clear();
        current.push(0usize);
        let mut initials = true;
        for (index, (offset, ch)) in text[start..]
            .char_indices()
            .filter(|(_, ch)| !ch.is_whitespace())
            .enumerate()
        {
            let readings = ch.to_pinyin_multi()?;
            let mut initial_match = false;
            next.clear();
            for reading in readings {
                let syllable = reading.plain();
                let end = start + offset + ch.len_utf8();
                if initials && word.as_bytes()[index] == syllable.as_bytes()[0] {
                    if index + 1 == word.len() {
                        return Some(start..end);
                    }
                    initial_match = true;
                }
                for &used in &current {
                    let rest: &str = &word[used..];
                    if syllable.starts_with(rest) {
                        return Some(start..end);
                    }
                    let consumed = used + syllable.len();
                    if rest.starts_with(syllable) && !next.contains(&consumed) {
                        next.push(consumed);
                    }
                }
            }
            initials = initial_match;
            if !initials && next.is_empty() {
                return None;
            }
            std::mem::swap(&mut current, &mut next);
        }
        None
    })
}

pub type Ranges = Vec<(usize, usize)>;

const EXCERPT_CHARS: usize = 512;
const EXCERPT_BYTES: usize = EXCERPT_CHARS * 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Body,
    Excerpt,
    Image,
    Name,
    Literal,
}

#[derive(Clone, Copy)]
pub struct Word<'a> {
    pub text: &'a str,
    pub pinyin: bool,
}

impl Term {
    pub fn matches(&self) -> impl Iterator<Item = Word<'_>> {
        self.words.iter().map(move |word| Word {
            text: word,
            pinyin: !self.quoted && allows_pinyin(word),
        })
    }
}

pub fn highlight(text: &str, words: &[Word<'_>], field: Field) -> (Range<usize>, Ranges) {
    highlight_normalized(text, Some(&normalize(text)), words, field)
}

pub fn highlight_normalized(
    text: &str,
    indexed: Option<&str>,
    words: &[Word<'_>],
    field: Field,
) -> (Range<usize>, Ranges) {
    highlight_window(text, indexed, words, field, EXCERPT_BYTES)
}

fn highlight_window(
    text: &str,
    indexed: Option<&str>,
    words: &[Word<'_>],
    field: Field,
    radius: usize,
) -> (Range<usize>, Ranges) {
    let normalized = indexed.unwrap_or_default();
    let line = match field {
        Field::Literal | Field::Image => "",
        Field::Name => text,
        Field::Body | Field::Excerpt if words.iter().any(|w| w.pinyin) => first_line(text),
        Field::Body | Field::Excerpt => "",
    };
    let folded_line;
    let prefix = if line.is_ascii() {
        ""
    } else if field == Field::Name {
        normalized
    } else if normalized.starts_with(line)
        || (indexed.is_none() && line.chars().all(|ch| direct_nfkc(ch).is_some()))
    {
        line
    } else {
        folded_line = normalize(line);
        folded_line.as_str()
    };
    let mut hits = Vec::new();
    let mut anchor: Option<usize> = None;
    let excerpt = matches!(field, Field::Excerpt | Field::Image);
    for &Word { text: word, pinyin } in words {
        let mut chars = word.chars();
        let Some(first) = chars.next() else {
            continue;
        };
        let finder = memmem::Finder::new(word);
        let mut from = match anchor {
            Some(at) if excerpt && !chars.as_str().contains(first) => {
                at.saturating_sub(radius + word.len() - 1)
            }
            _ => 0,
        };
        while from < normalized.len() {
            let limit = match anchor {
                Some(at) if excerpt => normalized.len().min(at + radius + word.len() - 1),
                _ => normalized.len(),
            };
            if from >= limit {
                break;
            }
            let Some(offset) = finder.find(&normalized.as_bytes()[from..limit]) else {
                break;
            };
            let start = from + offset;
            let at = *anchor.get_or_insert(start);
            from = start + word.len();
            if !excerpt || from + radius >= at {
                hits.push(start..from);
            }
        }
        if !prefix.is_empty() && pinyin {
            for hit in pinyin_ranges(prefix, word) {
                anchor.get_or_insert(hit.start);
                hits.push(hit);
            }
        }
    }
    hits.sort_unstable_by_key(|hit| hit.start);
    let (source_text, folded_text) = if indexed.is_some() {
        (text, normalized)
    } else {
        (line, prefix)
    };
    let last_end = hits.iter().map(|hit| hit.end).max().unwrap_or(0);
    let same_offsets = source_text.len() <= last_end + EXCERPT_BYTES
        && (source_text == folded_text || source_text.eq_ignore_ascii_case(folded_text));
    let mut window = 0..text.len();
    if let Some(at) = anchor.filter(|_| !same_offsets) {
        let mut covered = 0..text.len();
        let left = at.saturating_sub(radius);
        let right = at + radius;
        let check_end = field == Field::Excerpt && right < normalized.len();
        let mut starts = 0;
        let mut ends: Vec<_> = (0..hits.len()).collect();
        ends.sort_unstable_by_key(|&i| hits[i].end);
        let mut ends = ends.into_iter().peekable();
        let mut offset = 0;
        let _ = fold(source_text, |ch, source| {
            if offset < left {
                covered.start = source.end;
            }
            let past_end = offset >= right;
            if past_end {
                covered.end = covered.end.min(source.start);
            }
            if excerpt && offset == at {
                window = excerpt_window(text, source.start, field);
            }
            while starts < hits.len() && hits[starts].start == offset {
                hits[starts].start = source.start;
                starts += 1;
            }
            offset += ch.len_utf8();
            while let Some(i) = ends.next_if(|&i| hits[i].end == offset) {
                hits[i].end = source.end;
            }
            if ends.peek().is_none() && (!check_end || past_end || source.start >= window.end) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        if field == Field::Excerpt && (window.start < covered.start || window.end > covered.end) {
            return highlight_window(text, indexed, words, field, radius * 2);
        }
    } else if excerpt {
        window = excerpt_window(text, anchor.unwrap_or(0), field);
    }
    let mut ranges: Ranges = Vec::new();
    let mut cursor = window.start;
    let mut units = 0;
    for hit in hits {
        let start = hit.start.max(window.start);
        let end = hit.end.min(window.end);
        if end <= cursor || start >= end {
            continue;
        }
        if start > cursor || ranges.is_empty() {
            units += text[cursor..start].encode_utf16().count();
            ranges.push((units, units));
            cursor = start;
        }
        units += text[cursor..end].encode_utf16().count();
        ranges.last_mut().unwrap().1 = units;
        cursor = end;
    }
    (window, ranges)
}

fn excerpt_window(text: &str, at: usize, field: Field) -> Range<usize> {
    let start = text[..at]
        .char_indices()
        .rev()
        .nth(63)
        .map_or(0, |(i, _)| i);
    let end = text[start..]
        .char_indices()
        .nth(EXCERPT_CHARS)
        .map_or(text.len(), |(i, _)| start + i);
    if field == Field::Image {
        let start = text[start..at].rfind('\n').map_or(start, |i| start + i + 1);
        let end = text[at..end].find('\n').map_or(end, |i| at + i);
        start..end
    } else {
        start..end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn fold_matches_whole_string_nfkc_with_monotone_source_ranges() {
        let whitespace = Regex::new(r"\s+").unwrap();
        let nfkc = ComposingNormalizer::new_nfkc();
        for text in [
            "ＡＢＣ，中文。：！？（）【摘要】　《报价》、＃１！",
            "A\u{30a} Ｅ\u{301} e\u{301}\u{323} ＡＢＣ！",
            "兼容\u{f900}字 \u{2f800} 𠮷與神、ﬃ…",
            "한글 ㄱㅏ 한 ㄱㅏㄴㄷㅏ Ａ",
            "开发👩\u{200d}💻，家族👨\u{200d}👩\u{200d}👧 １\u{fe0f}\u{20e3}",
            "半角 ｶﾞｯﾂﾎﾟｰｽﾞ カ\u{3099} Ｃｌｉｐ",
            " \t中文\t  text \n　日  본　Ａ  B\r\n ",
            "Ａ\u{600} \u{fe0f}\u{200d}\u{301}B",
            "Привет и\u{306} мир，École e\u{301}té が カ\u{3099}ー 한국어 가\u{11a8}",
            "Ｘ，e\u{301}中文　ㄱㅏ👨\u{200d}💻ｶﾞ\u{f900}Ａ。",
        ] {
            let lower = nfkc.normalize(text).to_lowercase();
            let expected = whitespace.replace_all(&lower, |caps: &regex::Captures<'_>| {
                let space = caps.get(0).unwrap();
                let left = lower[..space.start()].chars().next_back();
                let right = lower[space.end()..].chars().next();
                if left.is_some_and(cjk) || right.is_some_and(cjk) {
                    ""
                } else {
                    " "
                }
            });
            let mut output = String::new();
            let mut previous = 0..0;
            let result = fold(text, |ch, source| {
                assert!(text.is_char_boundary(source.start) && text.is_char_boundary(source.end));
                assert!(source.start < source.end);
                assert!(
                    previous.start <= source.start && previous.end <= source.end,
                    "{text:?}"
                );
                previous = source;
                output.push(ch);
                ControlFlow::Continue(())
            });
            assert!(result.is_continue());
            assert_eq!(output.as_bytes(), expected.as_bytes(), "{text:?}");
            assert_eq!(normalize(text), output);
        }
        assert!(normalize("ΟΔΟΣ ΑΒΓ").contains(&normalize("ΟΔΟΣ")));
    }

    #[test]
    fn quotes_whitespace_and_normalized_duplicates() {
        let today = day(2026, 12, 17);
        let terms = parse(
            " Foo\tＦＯＯ \"denied  here\" “微信 APP”\n\"unfinished part",
            today,
        );
        let words: Vec<_> = terms.iter().map(|t| t.words[0].as_str()).collect();
        assert_eq!(
            words,
            ["foo", "denied here", "微信app", "\"unfinished", "part"]
        );
        assert_eq!(parse("a\"b", today)[0].words, ["a\"b"]);
        assert_eq!(parse("“last week”", today)[0].dates, None);
        assert_eq!(normalize("ＡＢ　中 文 \tＡ  bc"), "ab中文a bc");
        assert_eq!(normalize("Ａ  日 か 한 字 İ"), "a日か한字i\u{307}");
        assert_eq!(normalize("e\u{301} ｶﾞ"), "éガ");
        assert_eq!(normalize("ㄱㅏ"), "가");
    }

    #[test]
    fn local_calendar_boundaries_and_english_groups() {
        let today = day(2024, 1, 1);
        let range = |s| date_range(s, today).unwrap();
        assert_eq!(range("本周"), today..day(2024, 1, 8));
        assert_eq!(range("last week"), day(2023, 12, 25)..today);
        assert_eq!(range("上月"), day(2023, 12, 1)..today);
        assert_eq!(range("this month"), today..day(2024, 2, 1));
        assert_eq!(range("yesterday").start, day(2023, 12, 31));
        assert_eq!(range("前天").start, day(2023, 12, 30));
        assert_eq!(range("2/29").start, day(2020, 2, 29));
        assert!(date_range("2023-02-29", today).is_none());
        for text in [
            "12月16日",
            "12月16号",
            "12/16",
            "12-16",
            "Dec 16",
            "December 16",
        ] {
            assert_eq!(
                parse(text, today)[0].dates.as_ref().unwrap().start,
                day(2023, 12, 16)
            );
        }
        for text in [
            "2026年12月16日",
            "2026-12-16",
            "DEC 16 2026",
            "December 16, 2026",
        ] {
            assert_eq!(
                parse(text, today)[0].dates.as_ref().unwrap().start,
                day(2026, 12, 16)
            );
        }
        let terms = parse("denied THIS\tWeek", today);
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[1].words, ["this", "week"]);
        assert_eq!(terms[1].dates, Some(range("本周")));
    }

    #[test]
    fn initials_full_partial_and_multiple_readings_start_at_character_boundaries() {
        for word in ["wjm", "wenjianming", "wenjianm", "jianm", "we"] {
            assert!(matches_pinyin("文件名", word), "{word}");
        }
        for word in ["w", "enjian", "w-j", "w1", "wen件"] {
            assert!(!matches_pinyin("文件名", word), "{word}");
        }
        assert!(!matches_pinyin("报价单", "baod"));
        assert!(matches_pinyin("重庆", "chongqing"));
        assert!(matches_pinyin("重庆", "zhongq"));
        assert!(matches_pinyin("重庆", "cq"));
        assert!(!matches_pinyin("文-件", "wj"));
    }

    #[test]
    fn highlight_uses_original_utf16_offsets_and_merges_overlaps() {
        fn highlight(text: &str, words: &[&str], field: Field) -> (Range<usize>, Ranges) {
            let terms = words
                .iter()
                .map(|word| Word {
                    text: word,
                    pinyin: allows_pinyin(word),
                })
                .collect::<Vec<_>>();
            super::highlight(text, &terms, field)
        }
        let text = "𠮷Ａ 中文和文件名";
        let (_, hits) = highlight(text, &["a中", "中文", "wjm"], Field::Body);
        assert_eq!(hits, [(2, 6), (7, 10)]);
        assert_eq!(highlight("ㄱㅏ", &["가"], Field::Body).1, [(0, 2)]);
        assert_eq!(
            highlight("e\u{301}ﬃ", &["é", "fi"], Field::Name).1,
            [(0, 3)]
        );
        assert!(highlight("微信", &["wx"], Field::Literal).1.is_empty());
        assert!(highlight("abc\n文件名", &["wjm"], Field::Body).1.is_empty());
        let expanded = format!("a{}z{}", "㍿".repeat(400), "z".repeat(2000));
        assert_eq!(
            highlight(&expanded, &["a", "z"], Field::Excerpt).1,
            [(0, 1), (401, 512)]
        );
    }
}
