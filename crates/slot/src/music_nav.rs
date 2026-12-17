//! The Music console's menu, for the list view: Playlists, Artists, Albums and Songs, each a list that leads
//! down to tracks, with B leading back up. Nothing here draws or plays: it says what rows a level has and
//! what choosing one does. The tracks' names come from a library read off the card once and kept in
//! `Cache/Music/index.tsv`, so the next start does not open every file again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const UNKNOWN_ARTIST: &str = "Unknown artist";
const INDEX_FILE: &str = "index.tsv";

/// One track of the library: the disc it is on, its file there, and what to call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub disc: String,
    pub file: String,
    pub title: String,
    pub artist: String,
    /// Whether the disc is a playlist, which names tracks that are on an album too.
    pub listed: bool,
}

/// A disc as the menu shows it: an album folder or a playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disc {
    pub stem: String,
    pub name: String,
    pub playlist: bool,
    pub cover: Option<PathBuf>,
}

/// Every track on the card, in disc order, with the orders the lists are shown in worked out once.
#[derive(Default, Debug)]
pub struct Library {
    tracks: Vec<Track>,
    by_title: Vec<usize>,
    artists: Vec<(String, Vec<usize>)>,
    of_disc: HashMap<String, Vec<usize>>,
}

fn key(text: &str) -> String {
    let lower = text.trim().to_lowercase();
    lower.strip_prefix("the ").unwrap_or(&lower).to_string()
}

/// A title with the mark of a second copy taken off its end: "Crawling 2", "Crawling (2)" and
/// "Crawling copy" are "Crawling".
fn without_copy_mark(title: &str) -> Option<&str> {
    let t = title.trim_end();
    if let Some(base) = t.strip_suffix(" copy") {
        return Some(base.trim_end());
    }
    let (bare, bracketed) = match t.strip_suffix(')') {
        Some(inner) => (inner, true),
        None => (t, false),
    };
    let digit = bare.chars().last().filter(|c| ('2'..='9').contains(c))?;
    let rest = &bare[..bare.len() - digit.len_utf8()];
    let rest = match bracketed {
        true => rest.strip_suffix('(')?,
        false => rest,
    };
    let base = rest.strip_suffix(' ')?.trim_end();
    (!base.is_empty()).then_some(base)
}

impl Library {
    pub fn new(tracks: Vec<Track>) -> Library {
        // A second copy of a track on the same disc ("Crawling 2" beside "Crawling") is left out of every
        // list: it is the same song twice on the card.
        let mut on_disc: HashMap<&str, std::collections::HashSet<String>> = HashMap::new();
        for t in &tracks {
            on_disc.entry(&t.disc).or_default().insert(key(&t.title));
        }
        let copy: Vec<bool> = tracks
            .iter()
            .map(|t| {
                without_copy_mark(&t.title)
                    .is_some_and(|base| on_disc[t.disc.as_str()].contains(&key(base)))
            })
            .collect();
        let mut by_title: Vec<usize> = (0..tracks.len()).filter(|&i| !copy[i]).collect();
        // A song on an album and on a playlist, or on two albums, is one song in Songs and under its
        // artist: the album's copy is the one kept.
        by_title.sort_by_key(|&i| {
            (
                key(&tracks[i].title),
                key(&tracks[i].artist),
                tracks[i].listed,
            )
        });
        by_title.dedup_by_key(|i| (key(&tracks[*i].title), key(&tracks[*i].artist)));
        let mut by_artist: HashMap<String, (String, Vec<usize>)> = HashMap::new();
        for &i in &by_title {
            let artist = &tracks[i].artist;
            by_artist
                .entry(key(artist))
                .or_insert_with(|| (artist.clone(), Vec::new()))
                .1
                .push(i);
        }
        let mut artists: Vec<(String, Vec<usize>)> = by_artist.into_values().collect();
        // The tracks nobody is named on come last, as one artist.
        artists.sort_by_key(|(name, _)| (name == UNKNOWN_ARTIST, key(name)));
        let mut of_disc: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, t) in tracks.iter().enumerate() {
            if !copy[i] {
                of_disc.entry(t.disc.clone()).or_default().push(i);
            }
        }
        Library {
            tracks,
            by_title,
            artists,
            of_disc,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// How many songs there are, each counted once however many discs it is on.
    pub fn len(&self) -> usize {
        self.by_title.len()
    }

    /// The titles of the tracks on one disc, in its order.
    pub fn titles_of(&self, stem: &str) -> Vec<String> {
        self.disc(stem)
            .iter()
            .map(|&i| self.tracks[i].title.clone())
            .collect()
    }

    fn disc(&self, stem: &str) -> &[usize] {
        self.of_disc.get(stem).map_or(&[], Vec::as_slice)
    }

    fn artist(&self, name: &str) -> &[usize] {
        self.artists
            .iter()
            .find(|(a, _)| a == name)
            .map_or(&[], |(_, t)| t.as_slice())
    }
}

/// A track's file name as a title: no extension, no track number in front, none of the notes a ripper adds
/// on the end.
pub fn clean_name(file: &str) -> String {
    let stem = Path::new(file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.to_string());
    // "Skyfall.mp.mp3" is "Skyfall".
    let stem = stem.strip_suffix(".mp").unwrap_or(&stem).to_string();
    let rest = stem.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = stem.len() - rest.len();
    let after = rest.trim_start_matches([' ', '-', '.', '_', ')']);
    // "01 Waterloo" and "7. Clocks" are numbered; "3 Doors Down" and "99 Red Balloons" are names. A number
    // is a track's when it is set off by more than a space, or is padded with a nought.
    let set_off = rest.trim_start().starts_with(['-', '.', '_', ')']);
    let numbered = (1..=3).contains(&digits)
        && after.len() < rest.len()
        && !after.is_empty()
        && (set_off || (digits >= 2 && stem.starts_with('0')));
    let mut name = match numbered {
        true => after.to_string(),
        false => stem.clone(),
    };
    // Notes in brackets at the end that say how the file was made, not what the song is.
    loop {
        let trimmed = name.trim_end();
        let Some(open) = trimmed.rfind(['(', '[']) else {
            break;
        };
        let note = trimmed[open..].to_lowercase();
        let closed = note.ends_with(')') || note.ends_with(']');
        let noise = [
            "kbit", "official", "lyric", "audio", "video", "hd", "1080p", "720p",
        ]
        .iter()
        .any(|w| note.contains(w));
        if !closed || !noise || open == 0 {
            break;
        }
        name = trimmed[..open].to_string();
    }
    name.trim().to_string()
}

/// The artist and title a file name gives when it is written "Artist - Title".
fn from_name(name: &str) -> (Option<String>, String) {
    match name.split_once(" - ") {
        Some((artist, title)) if !artist.trim().is_empty() && !title.trim().is_empty() => {
            (Some(artist.trim().to_string()), title.trim().to_string())
        }
        _ => (None, name.to_string()),
    }
}

/// A track as the library names it: its tags where it has them, else what its file and disc are called.
/// An album folder kept under its artist's ("Eminem - 2002 - The Eminem Show") names the artist.
pub fn named(
    disc: &str,
    playlist: bool,
    file: &str,
    title: Option<String>,
    artist: Option<String>,
) -> Track {
    let (name_artist, name_title) = from_name(&clean_name(file));
    let folder_artist = match (playlist, disc.split_once(" - ")) {
        (false, Some((first, _))) => Some(first.trim().to_string()),
        _ => None,
    };
    let filled = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    Track {
        disc: disc.to_string(),
        file: file.to_string(),
        listed: playlist,
        title: filled(title).unwrap_or(name_title),
        artist: filled(artist)
            .or(name_artist)
            .or(folder_artist)
            .unwrap_or_else(|| UNKNOWN_ARTIST.to_string()),
    }
}

fn field(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

pub fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let changed = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((meta.len(), changed))
}

/// Gives a file's title and artist tags.
pub type TagReader<'a> = dyn Fn(&Path) -> (Option<String>, Option<String>) + 'a;

/// Reads the library off the card. `discs` are the Music shelf's discs as (stem, path); `tags` gives a
/// file's title and artist tags. A file the index already holds, unchanged in size and date, is not opened
/// again.
pub fn read_library(cache_dir: &Path, discs: &[(String, PathBuf)], tags: &TagReader) -> Library {
    let index = cache_dir.join(INDEX_FILE);
    let mut known: HashMap<(String, String), (u64, u64, String, String)> = HashMap::new();
    if let Ok(text) = std::fs::read_to_string(&index) {
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if let [disc, file, len, changed, title, artist] = f[..] {
                if let (Ok(len), Ok(changed)) = (len.parse(), changed.parse()) {
                    known.insert(
                        (disc.to_string(), file.to_string()),
                        (len, changed, title.to_string(), artist.to_string()),
                    );
                }
            }
        }
    }
    let (mut tracks, mut out, mut opened) = (Vec::new(), String::new(), 0usize);
    for (stem, path) in discs {
        let playlist = slot_store::music::is_playlist(path);
        for track in slot_store::music::tracks(path) {
            let Some(file) = track.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let at = stamp(&track).unwrap_or((0, 0));
            let held = known
                .get(&(stem.clone(), file.clone()))
                .filter(|k| (k.0, k.1) == at);
            let found = match held {
                Some((_, _, title, artist)) => Track {
                    disc: stem.clone(),
                    file: file.clone(),
                    title: title.clone(),
                    artist: artist.clone(),
                    listed: playlist,
                },
                None => {
                    opened += 1;
                    let (title, artist) = tags(&track);
                    named(stem, playlist, &file, title, artist)
                }
            };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                field(stem),
                field(&file),
                at.0,
                at.1,
                field(&found.title),
                field(&found.artist)
            ));
            tracks.push(found);
        }
    }
    if opened > 0 || known.len() != tracks.len() {
        let _ = std::fs::create_dir_all(cache_dir);
        if let Err(e) = slot_store::atomic_write(&index, out.as_bytes()) {
            eprintln!("slot: music: index: {e}");
        }
    }
    eprintln!(
        "slot: music: library of {} tracks, {opened} read afresh",
        tracks.len()
    );
    Library::new(tracks)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Level {
    Root,
    Playlists,
    Artists,
    Albums,
    Songs,
    /// The tracks of one disc, in its order.
    Disc(String),
    /// One artist's tracks, by title.
    Artist(String),
}

/// A row of the menu: what it says, the note beside it on the page, and the disc whose cover goes with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub note: String,
    pub disc: Option<String>,
}

/// What choosing a row asks of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Go {
    /// The menu moved, or there was nothing to choose.
    Stay,
    /// Put this disc in, starting at this track when one is named.
    Play { disc: String, file: Option<String> },
    /// Go back to the disc that is playing.
    NowPlaying,
}

const NOW_PLAYING: &str = "Now playing";

fn count(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {one}s"),
    }
}

/// Where the menu is: the levels opened so far, each with its row in hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nav {
    stack: Vec<(Level, usize)>,
}

impl Default for Nav {
    fn default() -> Self {
        Nav {
            stack: vec![(Level::Root, 0)],
        }
    }
}

impl Nav {
    pub fn level(&self) -> &Level {
        &self.stack[self.stack.len() - 1].0
    }

    pub fn cursor(&self) -> usize {
        self.stack[self.stack.len() - 1].1
    }

    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// The heading over the list.
    pub fn title(&self, discs: &[Disc]) -> String {
        match self.level() {
            Level::Root => "Music".into(),
            Level::Playlists => "Playlists".into(),
            Level::Artists => "Artists".into(),
            Level::Albums => "Albums".into(),
            Level::Songs => "Songs".into(),
            Level::Artist(name) => name.clone(),
            Level::Disc(stem) => discs
                .iter()
                .find(|d| &d.stem == stem)
                .map_or_else(|| stem.clone(), |d| d.name.clone()),
        }
    }

    /// What the rows of this level are, for the count beside the heading: "12 albums".
    pub fn counted(&self, rows: usize) -> String {
        match self.level() {
            Level::Root => String::new(),
            Level::Playlists => count(rows, "playlist"),
            Level::Artists => count(rows, "artist"),
            Level::Albums => count(rows, "album"),
            Level::Songs | Level::Disc(_) | Level::Artist(_) => count(rows, "song"),
        }
    }

    fn track_rows(lib: &Library, which: &[usize], note_artist: bool, discs: &[Disc]) -> Vec<Row> {
        which
            .iter()
            .map(|&i| {
                let t = &lib.tracks[i];
                let album = discs
                    .iter()
                    .find(|d| d.stem == t.disc)
                    .map_or(t.disc.as_str(), |d| d.name.as_str());
                Row {
                    label: t.title.clone(),
                    note: match note_artist {
                        true => t.artist.clone(),
                        false => album.to_string(),
                    },
                    disc: Some(t.disc.clone()),
                }
            })
            .collect()
    }

    fn disc_rows(discs: &[Disc], lib: &Library, playlists: bool) -> Vec<Row> {
        discs
            .iter()
            .filter(|d| d.playlist == playlists)
            .map(|d| Row {
                label: d.name.clone(),
                note: match lib.disc(&d.stem).len() {
                    0 => String::new(),
                    n => count(n, "song"),
                },
                disc: Some(d.stem.clone()),
            })
            .collect()
    }

    /// The rows of the level in hand. `playing` is the disc sounding behind the menu, when one is.
    pub fn rows(&self, discs: &[Disc], lib: &Library, playing: Option<&str>) -> Vec<Row> {
        match self.level() {
            Level::Root => {
                let plain = |label: &str, note: String| Row {
                    label: label.to_string(),
                    note,
                    disc: None,
                };
                let mut rows = Vec::new();
                if let Some(stem) = playing {
                    rows.push(Row {
                        label: NOW_PLAYING.into(),
                        note: discs
                            .iter()
                            .find(|d| d.stem == stem)
                            .map_or_else(String::new, |d| d.name.clone()),
                        disc: Some(stem.to_string()),
                    });
                }
                let lists = discs.iter().filter(|d| d.playlist).count();
                rows.push(plain("Playlists", count(lists, "playlist")));
                rows.push(plain("Artists", count(lib.artists.len(), "artist")));
                rows.push(plain("Albums", count(discs.len() - lists, "album")));
                rows.push(plain("Songs", count(lib.len(), "song")));
                rows
            }
            Level::Playlists => Self::disc_rows(discs, lib, true),
            Level::Albums => Self::disc_rows(discs, lib, false),
            Level::Artists => lib
                .artists
                .iter()
                .map(|(name, tracks)| Row {
                    label: name.clone(),
                    note: count(tracks.len(), "song"),
                    disc: tracks.first().map(|&i| lib.tracks[i].disc.clone()),
                })
                .collect(),
            Level::Songs => Self::track_rows(lib, &lib.by_title, true, discs),
            Level::Disc(stem) => Self::track_rows(lib, lib.disc(stem), true, discs),
            Level::Artist(name) => Self::track_rows(lib, lib.artist(name), false, discs),
        }
    }

    /// Moves the row in hand by `by`, stopping at the ends of a list of `len` rows.
    pub fn move_by(&mut self, by: isize, len: usize) {
        let top = self.stack.len() - 1;
        let to = (self.stack[top].1 as isize + by).clamp(0, len.saturating_sub(1) as isize);
        self.stack[top].1 = to as usize;
    }

    /// Keeps the row in hand inside a list that has grown shorter.
    pub fn settle(&mut self, len: usize) {
        self.move_by(0, len);
    }

    fn open(&mut self, level: Level) -> Go {
        self.stack.push((level, 0));
        Go::Stay
    }

    /// Chooses the row in hand.
    pub fn enter(&mut self, discs: &[Disc], lib: &Library, playing: Option<&str>) -> Go {
        let rows = self.rows(discs, lib, playing);
        let Some(row) = rows.get(self.cursor()) else {
            return Go::Stay;
        };
        let track = |which: &[usize], at: usize| match which.get(at) {
            Some(&i) => Go::Play {
                disc: lib.tracks[i].disc.clone(),
                file: Some(lib.tracks[i].file.clone()),
            },
            None => Go::Stay,
        };
        match self.level().clone() {
            Level::Root => match row.label.as_str() {
                NOW_PLAYING => Go::NowPlaying,
                "Playlists" => self.open(Level::Playlists),
                "Artists" => self.open(Level::Artists),
                "Albums" => self.open(Level::Albums),
                _ => self.open(Level::Songs),
            },
            Level::Playlists | Level::Albums => match row.disc.clone() {
                // Until the library has been read there are no tracks to list: the disc just plays.
                Some(disc) if lib.disc(&disc).is_empty() => Go::Play { disc, file: None },
                Some(disc) => self.open(Level::Disc(disc)),
                None => Go::Stay,
            },
            Level::Artists => self.open(Level::Artist(row.label.clone())),
            Level::Songs => track(&lib.by_title, self.cursor()),
            Level::Disc(stem) => track(lib.disc(&stem), self.cursor()),
            Level::Artist(name) => track(lib.artist(&name), self.cursor()),
        }
    }

    /// Goes up a level. Returns whether there was one to go up to.
    pub fn back(&mut self) -> bool {
        if self.stack.len() <= 1 {
            return false;
        }
        self.stack.pop();
        true
    }
}
