//! Levels the volume from one track to the next. A file that carries a ReplayGain track gain is scaled by
//! it. Any other is measured as it plays and a gain eased towards a common loudness, never boosting by
//! more than 6 dB, with a soft limiter after it so nothing reaches full scale. A measured gain is kept per
//! file under `Cache/Music/levels.tsv`, so the next play starts at the right level.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::music_core::OUT_RATE;

/// The loudness every track is brought to, as a root mean square: -16 dB below full scale.
const TARGET_RMS: f32 = 0.158;
/// The most a track is made louder (6 dB) and the most it is made quieter (20 dB).
const MAX_BOOST: f32 = 1.995;
const MIN_GAIN: f32 = 0.1;
/// How long the loudness estimate looks back, and how long the gain takes to cover most of a gap.
const WINDOW_S: f32 = 3.0;
const EASE_S: f32 = 1.5;
/// Nothing is judged until this much has been heard, and sound below this root mean square is not music.
const SETTLE_FRAMES: u64 = OUT_RATE as u64 / 2;
const SILENT_MS: f32 = 1e-7;
/// A measured gain is kept once this much of the track has played.
const KEEP_AFTER_FRAMES: u64 = OUT_RATE as u64 * 8;
/// Sound under this is left as it is; above it the limiter rounds the peak off short of full scale.
const KNEE: f32 = 0.9;
const MAX_KEPT: usize = 4000;
const FILE: &str = "levels.tsv";

static ON: AtomicBool = AtomicBool::new(true);

/// Whether volume levelling is on, as the System menu has it.
pub fn on() -> bool {
    ON.load(Relaxed)
}

pub fn set_on(on: bool) {
    ON.store(on, Relaxed);
}

/// A gain tag's value in decibels: `-6.54 dB`, `+3`, `0.5`.
pub fn parse_gain_db(text: &str) -> Option<f32> {
    let t = text.trim();
    let t = t
        .get(..t.len().saturating_sub(2))
        .filter(|_| t.to_ascii_lowercase().ends_with("db"))
        .unwrap_or(t);
    let db: f32 = t.trim().trim_start_matches('+').parse().ok()?;
    db.is_finite().then_some(db)
}

/// The gain an R128 tag asks for: its value is in 1/256 dB against -23 LUFS, and ReplayGain 2 sits 5 dB
/// above that.
pub fn r128_gain_db(text: &str) -> Option<f32> {
    let q: i32 = text.trim().parse().ok()?;
    Some(q as f32 / 256.0 + 5.0)
}

fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * ((a - KNEE) / room).tanh()).copysign(x)
}

pub struct Leveller {
    /// The file's cache key and the folder its gain is kept in.
    key: Option<String>,
    cache: Option<PathBuf>,
    /// The gain a tag asks for, as a multiple.
    tagged: Option<f32>,
    looked_up: bool,
    /// A gain that does not move: the tag's, or the one kept from an earlier play.
    fixed: Option<f32>,
    gain: f32,
    /// The recent mean square of the sound, and how many frames it is made of while the window fills.
    recent: f32,
    seen: u64,
    /// Everything heard, for the gain that is kept.
    sum: f64,
    heard: u64,
}

impl Leveller {
    pub fn new(path: &Path, tag_db: Option<f32>, cache: Option<&Path>) -> Leveller {
        let key = crate::music_nav::stamp(path).map(|(len, changed)| {
            let name = path.to_string_lossy().replace(['\t', '\n', '\r'], " ");
            format!("{name}\t{len}\t{changed}")
        });
        Leveller {
            key,
            cache: cache.map(Path::to_path_buf),
            tagged: tag_db.map(|db| 10f32.powf(db.clamp(-40.0, 20.0) / 20.0)),
            looked_up: false,
            fixed: None,
            gain: 1.0,
            recent: 0.0,
            seen: 0,
            sum: 0.0,
            heard: 0,
        }
    }

    fn look_up(&mut self) {
        self.looked_up = true;
        self.fixed = self.tagged.or_else(|| {
            let (dir, key) = (self.cache.as_ref()?, self.key.as_ref()?);
            let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
            text.lines().rev().find_map(|line| {
                let db = line.strip_prefix(key.as_str())?.strip_prefix('\t')?;
                let db: f32 = db.parse().ok()?;
                Some(10f32.powf(db / 20.0).clamp(MIN_GAIN, MAX_BOOST))
            })
        });
        if let Some(g) = self.fixed {
            self.gain = g;
        }
    }

    /// One frame levelled, and held short of full scale.
    pub fn apply(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.looked_up {
            self.look_up();
        }
        if self.fixed.is_none() {
            self.measure(frame);
        }
        [limit(frame[0] * self.gain), limit(frame[1] * self.gain)]
    }

    fn measure(&mut self, [l, r]: [f32; 2]) {
        let power = (l * l + r * r) / 2.0;
        self.seen += 1;
        let window = WINDOW_S * OUT_RATE as f32;
        let k = (1.0 / self.seen as f32).max(1.0 / window);
        self.recent += (power - self.recent) * k;
        if power > SILENT_MS {
            self.sum += power as f64;
            self.heard += 1;
        }
        if self.seen >= SETTLE_FRAMES && self.recent > SILENT_MS {
            let want = (TARGET_RMS / self.recent.sqrt()).clamp(MIN_GAIN, MAX_BOOST);
            self.gain += (want - self.gain) / (EASE_S * OUT_RATE as f32);
        }
    }

    /// The gain this file wants, from everything heard of it so far.
    fn measured_db(&self) -> Option<f32> {
        if self.fixed.is_some() || self.seen < KEEP_AFTER_FRAMES || self.heard == 0 {
            return None;
        }
        let rms = (self.sum / self.heard as f64).sqrt() as f32;
        let gain = (TARGET_RMS / rms).clamp(MIN_GAIN, MAX_BOOST);
        Some(20.0 * gain.log10())
    }

    fn keep(&self) {
        let (Some(dir), Some(key), Some(db)) = (&self.cache, &self.key, self.measured_db()) else {
            return;
        };
        let file = dir.join(FILE);
        let old = std::fs::read_to_string(&file).unwrap_or_default();
        let mut lines: Vec<&str> = old
            .lines()
            .filter(|l| {
                l.strip_prefix(key.as_str())
                    .is_none_or(|r| !r.starts_with('\t'))
            })
            .collect();
        let line = format!("{key}\t{db:.2}");
        lines.push(&line);
        let from = lines.len().saturating_sub(MAX_KEPT);
        let mut text = lines[from..].join("\n");
        text.push('\n');
        let _ = std::fs::create_dir_all(dir);
        if let Err(e) = slot_store::atomic_write(&file, text.as_bytes()) {
            eprintln!("slot: music: levels: {e}");
        }
    }
}

impl Drop for Leveller {
    fn drop(&mut self) {
        self.keep();
    }
}
