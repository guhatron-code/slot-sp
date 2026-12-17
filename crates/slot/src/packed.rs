//! The note the trip tool leaves on the card when it has packed it, and the line Home shows from it.

use std::path::Path;

pub const FILE: &str = "Config/packed.txt";

/// What the tool did on its last run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packed {
    /// When, in seconds since 1970 UTC.
    pub time: i64,
    pub games: usize,
    pub albums: usize,
    pub pictures_added: usize,
    pub synopses_added: usize,
    /// Save and state files copied to the backup this time.
    pub saves_backed_up: usize,
    /// Free space on the card, when the tool could tell.
    pub free_bytes: Option<u64>,
}

impl Packed {
    /// The file's text. `when` is the date and time as the Mac's clock read them, for whoever opens the file.
    pub fn text(&self, when: &str) -> String {
        let mut out = format!("Packed {when}\n");
        let mut put = |key: &str, value: String| out.push_str(&format!("{key}={value}\n"));
        put("time", self.time.to_string());
        put("games", self.games.to_string());
        put("albums", self.albums.to_string());
        put("pictures_added", self.pictures_added.to_string());
        put("synopses_added", self.synopses_added.to_string());
        put("saves_backed_up", self.saves_backed_up.to_string());
        if let Some(free) = self.free_bytes {
            put("free_bytes", free.to_string());
        }
        out
    }

    /// `None` unless the text has a time; the other lines may be missing.
    pub fn parse(text: &str) -> Option<Packed> {
        let mut p = Packed::default();
        let mut timed = false;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "time" => {
                    p.time = value.parse().ok()?;
                    timed = true;
                }
                "games" => p.games = value.parse().ok()?,
                "albums" => p.albums = value.parse().ok()?,
                "pictures_added" => p.pictures_added = value.parse().ok()?,
                "synopses_added" => p.synopses_added = value.parse().ok()?,
                "saves_backed_up" => p.saves_backed_up = value.parse().ok()?,
                "free_bytes" => p.free_bytes = Some(value.parse().ok()?),
                _ => {}
            }
        }
        timed.then_some(p)
    }

    /// The card's note, or `None` when it is missing or cannot be read.
    pub fn load(root: &Path) -> Option<Packed> {
        let bytes = std::fs::read(root.join(FILE)).ok()?;
        Packed::parse(std::str::from_utf8(&bytes).ok()?)
    }

    /// The faint line under Home's play time. `days_ago` is how many calendar days the device's clock says
    /// have passed since the tool ran.
    pub fn line(&self, days_ago: i64) -> String {
        let age = match days_ago {
            ..=0 => "today".to_string(),
            1 => "yesterday".to_string(),
            n => format!("{n} days ago"),
        };
        match self.free_bytes {
            Some(free) => format!("Packed {age} · {} free", size(free)),
            None => format!("Packed {age}"),
        }
    }
}

/// Bytes as the owner reads them: "15 GB", "4.2 GB", "630 MB".
pub fn size(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    match gb {
        g if g >= 10.0 => format!("{g:.0} GB"),
        g if g >= 1.0 => format!("{g:.1} GB"),
        _ => format!("{:.0} MB", bytes as f64 / 1e6),
    }
}
