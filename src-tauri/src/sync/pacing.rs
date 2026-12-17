use std::time::Duration;

const MAX_RATE: u32 = 100_000;
const MIN_RATE: u32 = 8_000;
const SAMPLE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Pacer {
    idle: Option<Duration>,
    sample: Duration,
    next: Duration,
    rate: u32,
}

impl Pacer {
    pub fn relayed(&self) -> bool {
        self.idle.is_some()
    }

    pub fn observe(&mut self, now: Duration, direct: bool, rtt: Duration) {
        if direct {
            *self = Self::default();
            return;
        }
        let idle = self.idle.get_or_insert(rtt);
        *idle = (*idle).min(rtt);
        if self.rate == 0 {
            self.rate = MAX_RATE;
            self.sample = now;
        } else if now.saturating_sub(self.sample) >= SAMPLE {
            self.rate = if rtt.saturating_sub(*idle) >= Duration::from_millis(200) {
                (self.rate / 2).max(MIN_RATE)
            } else {
                (self.rate + 4_000).min(MAX_RATE)
            };
            self.sample = now;
        }
    }

    pub fn reserve(&mut self, now: Duration, bytes: usize) -> Duration {
        if self.idle.is_none() {
            return Duration::ZERO;
        }
        let start = now.max(self.next);
        self.next = start + Duration::from_secs_f64(bytes as f64 / f64::from(self.rate));
        start - now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_budget_is_shared_and_direct_paths_reset_it() {
        let ms = Duration::from_millis;
        let mut pacer = Pacer::default();
        pacer.observe(ms(0), false, ms(50));
        assert_eq!(pacer.reserve(ms(0), 5000), ms(0));
        assert_eq!(pacer.reserve(ms(0), 5000), ms(50));
        pacer.observe(ms(500), false, ms(249));
        assert_eq!(pacer.rate, MAX_RATE);
        pacer.observe(ms(1000), false, ms(250));
        pacer.observe(ms(1001), false, ms(300));
        assert_eq!(pacer.reserve(ms(1001), 5000), ms(0));
        assert_eq!(pacer.reserve(ms(1001), 5000), ms(100));
        pacer.observe(ms(1500), false, ms(60));
        assert_eq!(pacer.rate, 54_000);
        for n in 4..20 {
            pacer.observe(ms(n * 500), false, ms(800));
        }
        assert_eq!(pacer.rate, MIN_RATE);
        pacer.reserve(ms(10000), 4096);
        pacer.observe(ms(10001), true, ms(800));
        assert_eq!(pacer.reserve(ms(10001), 4096), ms(0));
        pacer.observe(ms(10002), false, ms(500));
        assert_eq!(pacer.rate, MAX_RATE);
    }
}
