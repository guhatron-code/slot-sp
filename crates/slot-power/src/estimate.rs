/// How long the battery will last, worked out from how fast the gauge has been falling.
///
/// The gauge moves in whole percent and is noisy, so the estimate comes from a straight line fitted
/// through the last half hour of readings, and what it says is eased towards each new fit rather
/// than replaced by it. Nothing is said until the gauge has fallen far enough over long enough to
/// mean something.
const WINDOW_SECS: f64 = 45.0 * 60.0;
/// Readings closer together than this add nothing the line can use.
const SPACING_SECS: f64 = 20.0;
const MIN_SPAN_SECS: f64 = 5.0 * 60.0;
const MIN_FALL: u8 = 2;
/// How much of a new fit is taken in; the rest is what the countdown already said.
const EASE: f64 = 0.2;
/// More than this between two readings means the clock was set, not that time passed.
const MAX_GAP_SECS: f64 = 6.0 * 3600.0;

#[derive(Clone, Debug, Default)]
pub struct Estimator {
    readings: Vec<(f64, u8)>,
    /// The seconds left as last worked out, and when.
    eased: Option<(f64, f64)>,
}

impl Estimator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Notes the gauge at `secs` (any steady clock, in seconds). `on_battery` is false while the
    /// charger is in, which throws the history away: the rate of rise says nothing about the fall.
    pub fn note(&mut self, secs: f64, percent: u8, on_battery: bool) {
        if !on_battery {
            self.forget();
            return;
        }
        if let Some(&(last, was)) = self.readings.last() {
            if secs < last || secs - last > MAX_GAP_SECS || percent > was.saturating_add(1) {
                self.forget();
            } else if secs - last < SPACING_SECS && percent == was {
                return;
            }
        }
        self.readings.push((secs, percent));
        // The newest reading outside the window stays as an anchor, so a long sleep still leaves a span.
        while self.readings.len() > 2 && secs - self.readings[1].0 > WINDOW_SECS {
            self.readings.remove(0);
        }
        let Some(raw) = self.fitted() else {
            self.eased = None;
            return;
        };
        self.eased = Some(match self.eased {
            Some((left, at)) => {
                let counted = (left - (secs - at)).max(0.0);
                (counted * (1.0 - EASE) + raw * EASE, secs)
            }
            None => (raw, secs),
        });
    }

    pub fn forget(&mut self) {
        self.readings.clear();
        self.eased = None;
    }

    /// The seconds left as of the latest reading, if there is enough evidence.
    pub fn seconds_left(&self) -> Option<u64> {
        self.eased.map(|(left, _)| left.round() as u64)
    }

    /// The time left in minutes, rounded to the minute below an hour and to five minutes above.
    pub fn minutes_left(&self) -> Option<u32> {
        let minutes = self.seconds_left()? as f64 / 60.0;
        Some(match minutes < 60.0 {
            true => minutes.round().max(1.0) as u32,
            false => ((minutes / 5.0).round() * 5.0) as u32,
        })
    }

    /// Seconds the gauge has left to fall, from the line through the readings.
    fn fitted(&self) -> Option<f64> {
        let &(first_t, first_p) = self.readings.first()?;
        let &(last_t, last_p) = self.readings.last()?;
        if last_t - first_t < MIN_SPAN_SECS || first_p.saturating_sub(last_p) < MIN_FALL {
            return None;
        }
        let n = self.readings.len() as f64;
        let mean_t = self.readings.iter().map(|r| r.0).sum::<f64>() / n;
        let mean_p = self.readings.iter().map(|r| r.1 as f64).sum::<f64>() / n;
        let covariance: f64 = self
            .readings
            .iter()
            .map(|r| (r.0 - mean_t) * (r.1 as f64 - mean_p))
            .sum();
        let variance: f64 = self.readings.iter().map(|r| (r.0 - mean_t).powi(2)).sum();
        let slope = covariance / variance;
        if slope >= 0.0 || !slope.is_finite() {
            return None;
        }
        Some(last_p as f64 / -slope)
    }
}

/// The time left as the bar prints it: "2 h 40 m" above an hour, "35 m" below.
pub fn clock_words(minutes: u32) -> String {
    match minutes {
        0..=59 => format!("{minutes} m"),
        _ => format!("{} h {} m", minutes / 60, minutes % 60),
    }
}
