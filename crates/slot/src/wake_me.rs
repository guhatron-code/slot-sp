//! The wake-me timer: a count down that, when it ends, buzzes the motor and chimes until a button is pressed.
//! Times are on the app's own clock, in milliseconds.

/// The settings the row steps through, in minutes. 0 is off.
pub const MINUTES: [u8; 9] = [0, 5, 10, 15, 20, 30, 45, 60, 90];

/// How long the alarm goes on for if nobody stops it.
pub const RING_MS: f64 = 60_000.0;
/// One round of pulses, then a rest.
pub const ROUND_MS: f64 = 5_000.0;
/// Where each pulse of a round starts.
const PULSE_AT: [f64; 3] = [0.0, 1_000.0, 2_000.0];
/// How long the motor runs for a pulse.
const PULSE_MS: f64 = 400.0;
/// How long after a stop the presses that follow it are still swallowed: a tap is acted on when the button
/// comes up, which is after the press that stopped the alarm.
pub const HUSH_MS: f64 = 400.0;

#[derive(Default)]
pub struct WakeMe {
    /// What the row was set to, in minutes.
    min: u8,
    /// When the count down ends.
    at: Option<f64>,
    /// When the alarm began.
    rang: Option<f64>,
    /// Which round of pulses has been announced, so each is announced once.
    round: i64,
    /// Until when presses are still swallowed after a stop.
    hush_until: f64,
}

impl WakeMe {
    pub fn set(&mut self, minutes: u8, clock: f64) {
        self.min = minutes;
        self.at = (minutes > 0).then_some(clock + minutes as f64 * 60_000.0);
        self.rang = None;
    }

    pub fn minutes(&self) -> u8 {
        self.min
    }

    /// The seconds left, while counting.
    pub fn left(&self, clock: f64) -> Option<u64> {
        Some(((self.at? - clock) / 1000.0).max(0.0).ceil() as u64)
    }

    pub fn counting(&self) -> bool {
        self.at.is_some()
    }

    pub fn ringing(&self) -> bool {
        self.rang.is_some()
    }

    /// Moves on to the next stage: true when the count down has just ended.
    pub fn tick(&mut self, clock: f64) -> bool {
        if self.at.is_some_and(|at| clock >= at) {
            self.at = None;
            self.min = 0;
            self.rang = Some(clock);
            self.round = -1;
            return true;
        }
        if self.rang.is_some_and(|at| clock - at >= RING_MS) {
            self.rang = None;
        }
        false
    }

    /// True once at the start of each round of pulses.
    pub fn round_begins(&mut self, clock: f64) -> bool {
        let Some(at) = self.rang else {
            return false;
        };
        let round = ((clock - at) / ROUND_MS) as i64;
        if round <= self.round {
            return false;
        }
        self.round = round;
        true
    }

    /// The motor is in one of its pulses.
    pub fn motor(&self, clock: f64) -> bool {
        let Some(at) = self.rang else {
            return false;
        };
        let into = (clock - at) % ROUND_MS;
        PULSE_AT.iter().any(|p| into >= *p && into < p + PULSE_MS)
    }

    /// Stops the alarm. A press that follows within a moment is still swallowed.
    pub fn stop(&mut self, clock: f64) {
        self.rang = None;
        self.hush_until = clock + HUSH_MS;
    }

    /// A press right after a stop is still part of it.
    pub fn hushed(&self, clock: f64) -> bool {
        clock < self.hush_until
    }

    /// What the row says: Off, or the time left rounded up to the minute.
    pub fn row_text(&self, clock: f64) -> String {
        match self.left(clock) {
            Some(s) => format!("{} m", s.div_ceil(60).max(1)),
            None => "Off".to_string(),
        }
    }
}
