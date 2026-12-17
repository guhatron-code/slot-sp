//! A log of play sessions on the card, and the hours, streaks and favourites worked out from it.
//!
//! One line is appended when a session ends; the file is never rewritten while the device runs, so a
//! power cut can lose at most the session in progress and never earlier lines.

use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use slot_store::{civil_from_days, Platform, Zone};

pub const FILE: &str = "Config/sessions.tsv";
/// A session shorter than this many seconds is not worth a line.
pub const MIN_SECS: u64 = 30;
/// The most lines kept; past this the oldest are dropped when the device starts.
pub const MAX_LINES: usize = 20_000;
const DAY: i64 = 86_400;
const MUSIC: &str = "Music";

/// One time a game or disc was played: the console's folder name, the game's stem, when it began (UTC
/// seconds) and how many seconds were actually played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub console: String,
    pub stem: String,
    pub start: i64,
    pub secs: u64,
}

impl Session {
    fn line(&self) -> String {
        // A tab or line break in a name would split the line.
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        format!(
            "{}\t{}\t{}\t{}\n",
            clean(&self.console),
            clean(&self.stem),
            self.start,
            self.secs
        )
    }

    fn parse(line: &str) -> Option<Session> {
        let mut f = line.split('\t');
        let (console, stem) = (f.next()?, f.next()?);
        let start: i64 = f.next()?.trim().parse().ok()?;
        let secs: u64 = f.next()?.trim().parse().ok()?;
        if f.next().is_some() || console.is_empty() || stem.is_empty() || start < 0 {
            return None;
        }
        Some(Session {
            console: console.to_string(),
            stem: stem.to_string(),
            start,
            secs,
        })
    }
}

/// Every well-formed line of the log, oldest first; a missing file is an empty log and a broken line is
/// passed over.
pub fn read(root: &Path) -> Vec<Session> {
    let bytes = std::fs::read(root.join(FILE)).unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(Session::parse)
        .collect()
}

/// Appends one line in a single write and syncs it.
fn append(path: &Path, session: &Session) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut line = session.line();
    // A write cut short by a power loss leaves no line break; this line must not join onto it.
    if let Ok(mut old) = std::fs::File::open(path) {
        let mut last = [0u8; 1];
        if old.seek(SeekFrom::End(-1)).is_ok()
            && old.read_exact(&mut last).is_ok()
            && last[0] != b'\n'
        {
            line.insert(0, '\n');
        }
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(line.as_bytes())?;
    file.sync_data()
}

/// Drops the oldest lines when there are more than `MAX_LINES`, through a temporary file so a power cut
/// leaves the old log whole.
fn trim(path: &Path) {
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let lines: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
    if lines.len() <= MAX_LINES {
        return;
    }
    let keep = lines[lines.len() - MAX_LINES..].concat();
    let tmp = path.with_extension("tmp");
    let written = std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(&keep).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = written {
        eprintln!("slot: sessions: {e}");
    }
}

struct Open {
    console: String,
    stem: String,
    start: i64,
    secs: f64,
}

/// The session now going, and where the log is.
#[derive(Default)]
pub struct SessionLog {
    path: Option<PathBuf>,
    open: Option<Open>,
}

impl SessionLog {
    pub fn load(root: &Path) -> SessionLog {
        let path = root.join(FILE);
        trim(&path);
        SessionLog {
            path: Some(path),
            open: None,
        }
    }

    /// Called every frame. `game` is the game or disc that is seated, if any; `counting` is whether it is
    /// being played right now (not paused in a menu, not with the screen dark). A different game, or none,
    /// ends the session going.
    pub fn tick(&mut self, now: i64, game: Option<(Platform, &str)>, counting: bool, dt: f32) {
        let same = |o: &Open, (p, s): (Platform, &str)| o.console == p.dir_name() && o.stem == s;
        if let Some(o) = &self.open {
            if !game.is_some_and(|g| same(o, g)) {
                self.end();
            }
        }
        let Some((platform, stem)) = game.filter(|_| counting && dt.is_finite() && dt > 0.0) else {
            return;
        };
        let open = self.open.get_or_insert_with(|| Open {
            console: platform.dir_name().to_string(),
            stem: stem.to_string(),
            start: now,
            secs: 0.0,
        });
        open.secs += dt as f64;
    }

    /// Writes the session going, if it was long enough, and starts afresh.
    pub fn end(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        let secs = open.secs as u64;
        let Some(path) = self.path.as_ref().filter(|_| secs >= MIN_SECS) else {
            return;
        };
        let session = Session {
            console: open.console,
            stem: open.stem,
            start: open.start,
            secs,
        };
        if let Err(e) = append(path, &session) {
            eprintln!("slot: sessions: {e}");
        }
    }
}

/// One game or album and the seconds played of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Top {
    pub console: String,
    pub stem: String,
    pub secs: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub today: u64,
    pub week: u64,
    pub year: u64,
    /// Days in a row up to today, or up to yesterday when today has no play yet.
    pub streak: u32,
    pub longest: u32,
    /// The five most-played games this year, and the three most-played albums, most first.
    pub games: Vec<Top>,
    pub albums: Vec<Top>,
    /// The first day in the log, as (year, month, day) in the device's time zone.
    pub first: Option<(i64, i64, i64)>,
}

impl Stats {
    pub fn is_empty(&self) -> bool {
        self.first.is_none()
    }
}

const GAMES: usize = 5;
const ALBUMS: usize = 3;

/// A session counts on the day it began, by the clock in `zone`. The week starts on Monday.
pub fn stats(log: &[Session], now: i64, zone: Zone) -> Stats {
    let day_of = |utc: i64| zone.local(utc).div_euclid(DAY);
    let today = day_of(now);
    // 1 January 1970 was a Thursday.
    let week_from = today - (today + 3).rem_euclid(7);
    let year = civil_from_days(today).0;
    let mut out = Stats::default();
    let mut days = BTreeSet::new();
    let mut by_name: HashMap<(&str, &str), u64> = HashMap::new();
    for s in log {
        let day = day_of(s.start);
        days.insert(day);
        if day == today {
            out.today += s.secs;
        }
        if (week_from..week_from + 7).contains(&day) {
            out.week += s.secs;
        }
        if civil_from_days(day).0 == year {
            out.year += s.secs;
            *by_name.entry((&s.console, &s.stem)).or_default() += s.secs;
        }
    }
    out.first = days.first().map(|d| civil_from_days(*d));

    let mut run = 0u32;
    let mut prev = None;
    for d in &days {
        run = match prev {
            Some(p) if *d == p + 1 => run + 1,
            _ => 1,
        };
        out.longest = out.longest.max(run);
        prev = Some(*d);
    }
    let mut at = if days.contains(&today) {
        today
    } else {
        today - 1
    };
    while days.contains(&at) {
        out.streak += 1;
        at -= 1;
    }

    // Most hours first; names in order among equals, so ties never shuffle.
    let mut all: Vec<Top> = by_name
        .into_iter()
        .map(|((console, stem), secs)| Top {
            console: console.to_string(),
            stem: stem.to_string(),
            secs,
        })
        .filter(|t| t.secs > 0)
        .collect();
    all.sort_by(|a, b| (b.secs, &a.stem, &a.console).cmp(&(a.secs, &b.stem, &b.console)));
    let (albums, games): (Vec<Top>, Vec<Top>) = all.into_iter().partition(|t| t.console == MUSIC);
    out.games = games.into_iter().take(GAMES).collect();
    out.albums = albums.into_iter().take(ALBUMS).collect();
    out
}
