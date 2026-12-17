use super::wire::{Record, Stamp};
use crate::storage::{ClipItem, ContentType};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, Debug)]
pub struct Time {
    pub mono: Instant,
    pub wall: SystemTime,
}

impl Time {
    pub fn now() -> Self {
        Self {
            mono: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    pub(super) fn elapsed(self, now: Self) -> Duration {
        now.mono
            .saturating_duration_since(self.mono)
            .max(now.wall.duration_since(self.wall).unwrap_or_default())
    }
}

#[derive(Clone)]
struct Change {
    time: Time,
    sequence: Option<u64>,
    saved: Option<String>,
    author: Option<(String, Stamp)>,
    own: bool,
    received: Option<(String, i64)>,
}

#[derive(Default)]
pub struct Tracker(Mutex<Option<Change>>);

#[derive(Clone, Copy)]
pub struct Question {
    pub time: Time,
    pub sequence: u64,
}

pub struct Conditions {
    pub origin: (String, i64),
    pub connected: bool,
    pub enabled: bool,
    pub paused: bool,
    pub pasting: bool,
    pub locked: bool,
    pub safe: bool,
    pub sequence: Option<u64>,
}

impl Tracker {
    pub fn observe(&self, sequence: Option<u64>, time: Time) {
        let mut last = self.0.lock().unwrap();
        if sequence.is_some() && last.as_ref().is_some_and(|c| c.sequence == sequence) {
            return;
        }
        *last = Some(Change {
            time,
            sequence,
            saved: None,
            author: None,
            own: false,
            received: None,
        });
    }

    pub fn saved(&self, sequence: u64, id: String, author: Option<(String, Stamp)>) {
        if let Some(change) = self
            .0
            .lock()
            .unwrap()
            .as_mut()
            .filter(|c| c.sequence == Some(sequence))
        {
            change.saved = Some(id);
            change.author = author;
        }
    }

    pub fn rewritten(&self, sequence: Option<u64>, next: Option<u64>) {
        if let Some(change) = self
            .0
            .lock()
            .unwrap()
            .as_mut()
            .filter(|c| c.sequence == sequence)
        {
            change.sequence = next;
        }
    }

    pub fn self_write(&self, sequence: Option<u64>) {
        if let Some(c) = self
            .0
            .lock()
            .unwrap()
            .as_mut()
            .filter(|c| c.sequence == sequence)
        {
            c.own = true;
        }
    }

    pub fn received(&self, sequence: u64) -> bool {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|c| c.received.is_some() && c.sequence == Some(sequence))
    }

    pub fn known(&self, sequence: u64) -> Option<Option<String>> {
        self.0.lock().unwrap().as_ref().and_then(|c| {
            if c.sequence != Some(sequence) {
                Some(None)
            } else if c.own && c.saved.is_none() {
                None
            } else {
                Some(c.saved.clone())
            }
        })
    }

    pub fn age(&self, key: &str, seq: i64, sequence: Option<u64>, now: Time) -> Option<u64> {
        let last = self.0.lock().unwrap();
        let change = last.as_ref()?;
        let (id, stamp) = change.author.as_ref()?;
        if sequence? != change.sequence? || key != id || stamp.seq != seq {
            return None;
        }
        change
            .time
            .elapsed(now)
            .as_nanos()
            .div_ceil(1_000_000)
            .try_into()
            .ok()
    }

    pub fn fresh(&self, r: &Record, sequence: Option<u64>, now: Time) -> bool {
        r.content_type != ContentType::Files
            && r.copy.as_ref().is_some_and(|copy| {
                !copy.value.favorite_only
                    && self
                        .age(&r.key, copy.stamp.seq, sequence, now)
                        .is_some_and(|age| age <= 10_000)
            })
    }

    pub fn install(
        &self,
        item: &ClipItem,
        question: Question,
        millis: u64,
        now: Time,
        conditions: Conditions,
        write: impl FnOnce() -> Result<Option<u64>, String>,
    ) -> Result<(), String> {
        if !conditions.connected
            || !conditions.enabled
            || conditions.paused
            || conditions.pasting
            || conditions.locked
            || !conditions.safe
            || conditions.sequence != Some(question.sequence)
            || item.content_type == ContentType::Files
        {
            return Ok(());
        }
        let age = Duration::from_millis(millis);
        if question.time.elapsed(now).saturating_add(age) > Duration::from_secs(10) {
            return Ok(());
        }
        let Some(earliest) = question.time.mono.checked_sub(age) else {
            return Ok(());
        };
        let mut last = self.0.lock().unwrap();
        if last.as_ref().is_some_and(|c| {
            let later = c.received.as_ref().is_some_and(|(device, seq)| {
                *device == conditions.origin.0 && *seq < conditions.origin.1
            });
            c.sequence != conditions.sequence || (!later && c.time.mono >= earliest)
        }) {
            return Ok(());
        }
        let lower_age = Duration::from_millis(millis.saturating_sub(1));
        let time = Time {
            mono: now.mono - lower_age,
            wall: now.wall - lower_age,
        };
        let sequence = write()?;
        *last = Some(Change {
            sequence,
            time,
            saved: Some(item.id.clone()),
            author: None,
            own: true,
            received: Some(conditions.origin),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::test_item;

    fn ready() -> Conditions {
        Conditions {
            origin: ("peer".into(), 1),
            connected: true,
            enabled: true,
            paused: false,
            pasting: false,
            locked: false,
            safe: true,
            sequence: Some(1),
        }
    }
    fn after(start: Time, ms: u64) -> Time {
        let duration = Duration::from_millis(ms);
        Time {
            mono: start.mono + duration,
            wall: start.wall + duration,
        }
    }

    #[test]
    fn clipboard_guards_are_independent() {
        let item = test_item("remote", b"text", 1, false, None);
        let tracker = Tracker::default();
        let time = Time::now();
        let q = Question { time, sequence: 1 };
        for conditions in [
            Conditions {
                connected: false,
                ..ready()
            },
            Conditions {
                enabled: false,
                ..ready()
            },
            Conditions {
                paused: true,
                ..ready()
            },
            Conditions {
                pasting: true,
                ..ready()
            },
            Conditions {
                locked: true,
                ..ready()
            },
            Conditions {
                safe: false,
                ..ready()
            },
            Conditions {
                sequence: None,
                ..ready()
            },
            Conditions {
                sequence: Some(2),
                ..ready()
            },
        ] {
            tracker
                .install(&item, q, 1, time, conditions, || panic!())
                .unwrap();
        }
        tracker
            .install(&item, q, 1000, after(time, 10000), ready(), || panic!())
            .unwrap();
        tracker
            .install(&item, q, 11000, time, ready(), || panic!())
            .unwrap();
        let wake = Time {
            wall: after(time, 60000).wall,
            ..time
        };
        tracker
            .install(&item, q, 1, wake, ready(), || panic!())
            .unwrap();
        tracker
            .install(&item, q, 9000, time, ready(), || Ok(Some(2)))
            .unwrap();
        assert_eq!(tracker.known(2), Some(Some(item.id.clone())));
        let q = Question {
            time: after(time, 50),
            sequence: 2,
        };
        let same = Conditions {
            sequence: Some(2),
            ..ready()
        };
        tracker
            .install(&item, q, 9100, q.time, same, || panic!())
            .unwrap();
        tracker
            .install(
                &item,
                q,
                8900,
                q.time,
                Conditions {
                    sequence: Some(2),
                    ..ready()
                },
                || Ok(Some(3)),
            )
            .unwrap();
        assert_eq!(tracker.known(3), Some(Some(item.id.clone())));
        let q = Question { sequence: 3, ..q };
        for (device, allowed) in [("other", false), ("peer", true)] {
            let mut written = false;
            let conditions = Conditions {
                origin: (device.into(), 2),
                sequence: Some(3),
                ..ready()
            };
            tracker
                .install(&item, q, 9100, q.time, conditions, || {
                    written = true;
                    Ok(Some(4))
                })
                .unwrap();
            assert_eq!(written, allowed);
        }
    }

    #[test]
    fn newer_or_ambiguous_local_changes_and_changed_author_are_protected() {
        let tracker = Tracker::default();
        let time = Time::now();
        tracker.observe(Some(1), time);
        assert_eq!(tracker.known(1), Some(None));
        tracker.saved(
            1,
            "local".into(),
            Some((
                "key".into(),
                Stamp {
                    seq: 2,
                    time: 1,
                    device: "a".into(),
                },
            )),
        );
        assert_eq!(
            tracker.age("key", 2, Some(1), after(time, 9000)),
            Some(9000)
        );
        assert_eq!(tracker.age("key", 2, Some(2), time), None);
        let wake = Time {
            wall: after(time, 11000).wall,
            ..time
        };
        assert_eq!(tracker.age("key", 2, Some(1), wake), Some(11000));
        let item = test_item("remote", b"other", 1, false, None);
        let q = Question {
            time: after(time, 100),
            sequence: 1,
        };
        for age in [100, 101] {
            tracker
                .install(&item, q, age, after(time, 120), ready(), || panic!())
                .unwrap();
        }
        tracker.observe(Some(2), after(time, 150));
        assert_eq!(tracker.age("key", 2, Some(2), wake), None);
    }
}
