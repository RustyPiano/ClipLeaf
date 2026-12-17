use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ranges(Vec<(i64, i64)>);

impl Ranges {
    pub fn up_to(last: i64) -> Self {
        let mut ranges = Self::default();
        if last > 0 {
            ranges.insert(1, last);
        }
        ranges
    }

    pub fn contains(&self, seq: i64) -> bool {
        let next = self.0.partition_point(|&(first, _)| first <= seq);
        next > 0 && self.0[next - 1].1 >= seq
    }

    pub fn insert(&mut self, first: i64, last: i64) {
        let start = self.0.partition_point(|&(_, end)| end < first - 1);
        let end = self.0.partition_point(|&(begin, _)| begin <= last + 1);
        let merged = self.0[start..end]
            .iter()
            .fold((first, last), |(low, high), &(begin, end)| {
                (low.min(begin), high.max(end))
            });
        self.0.splice(start..end, [merged]);
    }

    pub fn extend(&mut self, other: &Self) {
        for &(first, last) in &other.0 {
            self.insert(first, last);
        }
    }

    pub fn without(&self, other: &Self) -> Self {
        let mut kept = Vec::new();
        for &(first, last) in &self.0 {
            let mut next = first;
            for &(begin, end) in other.0.iter().filter(|r| r.1 >= first && r.0 <= last) {
                if begin > next {
                    kept.push((next, begin - 1));
                }
                next = next.max(end + 1);
            }
            if next <= last {
                kept.push((next, last));
            }
        }
        Self(kept)
    }

    pub fn last(&self) -> i64 {
        self.0.last().map_or(0, |range| range.1)
    }

    pub fn is_valid(&self) -> bool {
        self.0
            .iter()
            .all(|&(first, last)| first > 0 && first <= last)
            && self.0.windows(2).all(|pair| pair[0].1 < pair[1].0 - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_merge_and_subtraction_keeps_holes() {
        let mut ranges = Ranges::up_to(3);
        for (first, last) in [(8, 9), (5, 5), (11, 20)] {
            ranges.insert(first, last);
        }
        assert_eq!(ranges.0, [(1, 3), (5, 5), (8, 9), (11, 20)]);
        assert!(ranges.contains(5) && !ranges.contains(4) && !ranges.contains(21));
        ranges.insert(4, 4);
        ranges.insert(10, 10);
        assert_eq!(ranges.0, [(1, 5), (8, 20)]);
        assert!(ranges.is_valid());
        ranges.insert(2, 30);
        assert_eq!(ranges.0, [(1, 30)]);
        assert_eq!(ranges.last(), 30);

        let mut holes = Ranges::default();
        for (first, last) in [(1, 2), (7, 7), (29, 40)] {
            holes.insert(first, last);
        }
        let kept = ranges.without(&holes);
        assert_eq!(kept.0, [(3, 6), (8, 28)]);
        let mut restored = kept;
        restored.extend(&holes);
        assert_eq!(restored.0, [(1, 40)]);
        assert_eq!(Ranges::up_to(0), Ranges::default());
    }
}
