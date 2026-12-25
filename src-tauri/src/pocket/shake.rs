#[derive(Default)]
pub struct ShakeDetector {
    last: Option<(f64, f64)>,
    headings: Vec<(f64, f64)>,
    turns: Vec<f64>,
    fired_shake_turn: Option<f64>,
}

impl ShakeDetector {
    const STEP: f64 = 20.0;
    const TURNS: usize = 3;
    const WINDOW: f64 = 0.85;
    const TURN_COSINE: f64 = -0.5;

    pub fn feed(&mut self, point: (f64, f64), time: f64) -> bool {
        let Some(from) = self.last else {
            self.last = Some(point);
            return false;
        };
        let (dx, dy) = (point.0 - from.0, point.1 - from.1);
        let length = dx.hypot(dy);
        if length < Self::STEP {
            return false;
        }
        self.last = Some(point);
        let heading = (dx / length, dy / length);
        let turned = self
            .headings
            .iter()
            .any(|old| old.0 * heading.0 + old.1 * heading.1 < Self::TURN_COSINE);
        if turned {
            self.headings.clear();
        } else if self.headings.len() > 1 {
            self.headings.remove(0);
        }
        self.headings.push(heading);
        if !turned {
            return false;
        }
        if self
            .fired_shake_turn
            .is_some_and(|turn| time - turn <= Self::WINDOW)
        {
            self.fired_shake_turn = Some(time);
            return false;
        }
        self.fired_shake_turn = None;
        self.turns.retain(|old| time - old <= Self::WINDOW);
        self.turns.push(time);
        if self.turns.len() < Self::TURNS {
            return false;
        }
        self.turns.clear();
        self.fired_shake_turn = Some(time);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shakes(
        detector: &mut ShakeDetector,
        points: &[(f64, f64)],
        from: f64,
        seconds: f64,
    ) -> usize {
        let mut time = from;
        let mut count = 0;
        for pair in points.windows(2) {
            for step in 1..=8 {
                let part = f64::from(step) / 8.0;
                time += seconds / 8.0;
                count += usize::from(detector.feed(
                    (
                        pair[0].0 + (pair[1].0 - pair[0].0) * part,
                        pair[0].1 + (pair[1].1 - pair[0].1) * part,
                    ),
                    time,
                ));
            }
        }
        count
    }

    fn stroke(points: &[(f64, f64)], seconds: f64) -> bool {
        shakes(&mut ShakeDetector::default(), points, 0.0, seconds) > 0
    }

    #[test]
    fn shaking_works_in_any_direction() {
        for (x, y) in [(200.0, 0.0), (0.0, 200.0), (120.0, 260.0), (-90.0, 90.0)] {
            assert!(stroke(
                &[(0.0, 0.0), (x, y), (0.0, 0.0), (x, y), (0.0, 0.0)],
                0.1
            ));
        }
    }

    #[test]
    fn one_shake_counts_once_until_the_hand_rests() {
        let shaking = [(0.0, 0.0), (300.0, 120.0)].repeat(8);
        let mut detector = ShakeDetector::default();
        assert_eq!(shakes(&mut detector, &shaking, 0.0, 0.1), 1);
        assert_eq!(shakes(&mut detector, &shaking, 1.7, 0.1), 0);
        assert_eq!(shakes(&mut detector, &shaking, 4.5, 0.1), 1);
    }

    #[test]
    fn ordinary_drags_do_not_shake() {
        assert!(!stroke(&[(0.0, 0.0), (900.0, 300.0)], 0.4));
        assert!(!stroke(
            &[(0.0, 0.0), (400.0, 0.0), (400.0, 300.0), (0.0, 300.0)],
            0.2
        ));
        assert!(!stroke(
            &[
                (0.0, 0.0),
                (200.0, 0.0),
                (0.0, 0.0),
                (200.0, 0.0),
                (0.0, 0.0)
            ],
            0.6
        ));
        assert!(!stroke(
            &[(0.0, 0.0), (12.0, 0.0), (0.0, 0.0), (12.0, 0.0), (0.0, 0.0)],
            0.05
        ));
    }
}
