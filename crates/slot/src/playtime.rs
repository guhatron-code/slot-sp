//! How long each game has been played, kept in a small file on the card for the Home page.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::Platform;

pub const FILE: &str = "Config/playtime.txt";
/// Time played is written out this often while a game runs, so a crash loses little.
const WRITE_EVERY_S: f32 = 60.0;

#[derive(Default)]
pub struct PlayTime {
    path: Option<PathBuf>,
    secs: HashMap<String, f64>,
    unwritten: f32,
}

pub fn key(platform: Platform, stem: &str) -> String {
    format!("{}/{stem}", platform.dir_name())
}

impl PlayTime {
    /// Reads the card's play times; a missing or unreadable file is an empty one.
    pub fn load(root: &Path) -> PlayTime {
        let path = root.join(FILE);
        // One bad byte must not cost every game its time: what will not read as text is passed over.
        let text = std::fs::read(&path).unwrap_or_default();
        let secs = String::from_utf8_lossy(&text)
            .lines()
            .filter_map(|line| {
                let (key, secs) = line.rsplit_once('\t')?;
                let secs: f64 = secs.trim().parse().ok()?;
                (secs.is_finite() && secs >= 0.0).then(|| (key.to_string(), secs))
            })
            .collect();
        PlayTime {
            path: Some(path),
            secs,
            unwritten: 0.0,
        }
    }

    pub fn add(&mut self, platform: Platform, stem: &str, dt: f32) {
        if !(dt.is_finite() && dt > 0.0) {
            return;
        }
        *self.secs.entry(key(platform, stem)).or_insert(0.0) += dt as f64;
        self.unwritten += dt;
        if self.unwritten >= WRITE_EVERY_S {
            self.flush();
        }
    }

    pub fn of(&self, platform: Platform, stem: &str) -> u64 {
        self.secs.get(&key(platform, stem)).copied().unwrap_or(0.0) as u64
    }

    /// Everything played but for the platform `apart` (music is not a game).
    pub fn total_but(&self, apart: Option<Platform>) -> u64 {
        let skip = apart.map(|p| format!("{}/", p.dir_name()));
        self.secs
            .iter()
            .filter(|(k, _)| skip.as_ref().is_none_or(|s| !k.starts_with(s.as_str())))
            .map(|(_, s)| *s)
            .sum::<f64>() as u64
    }

    pub fn dirty(&self) -> bool {
        self.unwritten > 0.0
    }

    pub fn flush(&mut self) {
        if self.unwritten <= 0.0 {
            return;
        }
        self.unwritten = 0.0;
        let Some(path) = &self.path else {
            return;
        };
        let mut lines: Vec<String> = self
            .secs
            .iter()
            .map(|(k, s)| format!("{k}\t{}\n", *s as u64))
            .collect();
        lines.sort();
        let tmp = path.with_extension("tmp");
        let written =
            std::fs::write(&tmp, lines.concat()).and_then(|()| std::fs::rename(&tmp, path));
        if let Err(e) = written {
            eprintln!("slot: play time: {e}");
        }
    }
}

/// "45 m", "3 h 05 m": how long, for a tile.
pub fn spoken(secs: u64) -> String {
    let m = secs / 60;
    match m / 60 {
        0 => format!("{m} m"),
        h => format!("{h} h {:02} m", m % 60),
    }
}
