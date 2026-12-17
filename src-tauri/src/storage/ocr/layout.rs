use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::{ImageTextLine, ImageTextSegment};

static TOKENS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{Latin}\p{Nd}][\p{Latin}\p{Nd}\p{M}]*|\S\p{M}*").unwrap());
static HAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{Han}").unwrap());

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub(super) fn line(
    raw: &str,
    mut bounds: impl FnMut(Range<usize>) -> Result<Rect, &'static str>,
) -> Result<ImageTextLine, &'static str> {
    let mut text = String::with_capacity(raw.len());
    let mut segments = Vec::new();
    let mut last = 0;
    let mut source = 0;
    let mut offset = 0;
    let mut previous_han = false;
    let mut boxes = Vec::new();
    for token in TOKENS.find_iter(raw) {
        let space = &raw[last..token.start()];
        let gap = space.encode_utf16().count();
        let han = HAN.is_match(token.as_str());
        if !(han && previous_han) {
            text.push_str(space);
            offset += gap;
        }
        let len = token.as_str().encode_utf16().count();
        source += gap;
        let rect = bounds(source..source + len)?;
        boxes.push((rect, offset..offset + len));
        text.push_str(token.as_str());
        previous_han = han;
        source += len;
        offset += len;
        last = token.end();
    }
    text.push_str(&raw[last..]);
    for group in boxes.chunk_by(|a, b| a.0 == b.0) {
        let rect = group[0].0;
        let width = rect.width / group.len() as f64;
        for (index, (_, range)) in group.iter().enumerate() {
            let left = rect.x + index as f64 * width;
            let x = left.clamp(0., 1.);
            let y = rect.y.clamp(0., 1.);
            segments.push(ImageTextSegment {
                start: range.start,
                end: range.end,
                x,
                y,
                width: (left + width).clamp(x, 1.) - x,
                height: (rect.y + rect.height).clamp(y, 1.) - y,
            });
        }
    }
    Ok(ImageTextLine { text, segments })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_ranges_follow_cleaned_text_and_native_ranges_keep_spaces() {
        let mut ranges = Vec::new();
        let result = line("𠀀  中　文 A12 café 99", |range| {
            ranges.push(range);
            Ok(Rect {
                x: 0.,
                y: 0.,
                width: 1.,
                height: 1.,
            })
        })
        .unwrap();
        assert_eq!(result.text, "𠀀中文 A12 café 99");
        assert_eq!(ranges, [0..2, 4..5, 6..7, 8..11, 12..16, 17..19]);
        let cleaned: Vec<_> = result.segments.iter().map(|s| s.start..s.end).collect();
        assert_eq!(cleaned, [0..2, 2..3, 3..4, 5..8, 9..13, 14..16]);
        assert!(result.segments[0].x < result.segments[1].x);
    }
}
