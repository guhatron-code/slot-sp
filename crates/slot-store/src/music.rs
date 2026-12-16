//! Music on the card: every folder under `Music/` that directly holds an audio file is one disc.

use std::path::{Path, PathBuf};

pub const DIR: &str = "Music";
pub const LOOSE: &str = "Loose Tracks";
pub const EXTENSIONS: [&str; 6] = ["mp3", "flac", "ogg", "m4a", "wav", "aac"];
/// A playlist file is a disc of its own: the tracks it names, in its order.
pub const PLAYLISTS: [&str; 2] = ["m3u", "m3u8"];
/// A playlist longer than this is cut short, so a runaway file cannot stall the shelf.
const PLAYLIST_MAX: usize = 2000;
/// No more of a playlist file than this is read.
const PLAYLIST_BYTES: u64 = 1 << 20;
const COVER_STEMS: [&str; 2] = ["cover", "folder"];
const COVER_EXTENSIONS: [&str; 3] = ["jpg", "jpeg", "png"];
/// Album folders nest as Artist/Album; anything deeper than this is not walked.
const MAX_DEPTH: usize = 4;

fn has_extension(path: &Path, any: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| any.iter().any(|k| ext.eq_ignore_ascii_case(k)))
}

fn hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_none_or(|n| n.starts_with('.'))
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut all: Vec<PathBuf> = read
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| !hidden(p))
        .collect();
    all.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    all
}

/// Whether the disc at `path` is a playlist file rather than a folder.
pub fn is_playlist(path: &Path) -> bool {
    has_extension(path, &PLAYLISTS) && path.is_file()
}

/// A path with its `.` and `..` steps worked out, or `None` if it climbs above its own start.
fn plain(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    Some(out)
}

/// The tracks a playlist names that are on the card, in its order. A line is a path, taken from the
/// playlist's own folder unless it is whole; `#` lines and tracks that are not there are passed over.
fn playlist_tracks(file: &Path) -> Vec<PathBuf> {
    use std::io::Read;
    let mut bytes = Vec::new();
    let read = std::fs::File::open(file).map(|f| f.take(PLAYLIST_BYTES).read_to_end(&mut bytes));
    if !matches!(read, Ok(Ok(_))) {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let dir = file.parent().unwrap_or(Path::new("."));
    // A playlist names tracks of the card's music, wherever under `Music/` it sits itself.
    let Some(top) = file
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == DIR))
    else {
        return Vec::new();
    };
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .take(PLAYLIST_MAX)
        .filter_map(|line| plain(&dir.join(line.replace('\\', "/"))))
        .filter(|p| p.starts_with(top) && has_extension(p, &EXTENSIONS) && p.is_file())
        .collect()
}

/// The audio files of a disc: a folder's in file-name order, a playlist's in the order it gives.
pub fn tracks(disc: &Path) -> Vec<PathBuf> {
    if is_playlist(disc) {
        return playlist_tracks(disc);
    }
    entries(disc)
        .into_iter()
        .filter(|p| has_extension(p, &EXTENSIONS) && p.is_file())
        .collect()
}

/// `cover.*` or `folder.*` in the disc's folder, in that order; for a playlist, a picture beside it that
/// bears its name.
pub fn cover_file(disc: &Path) -> Option<PathBuf> {
    if is_playlist(disc) {
        return COVER_EXTENSIONS
            .iter()
            .map(|ext| disc.with_extension(ext))
            .find(|p| p.is_file());
    }
    let files = entries(disc);
    COVER_STEMS.iter().find_map(|stem| {
        files
            .iter()
            .find(|p| {
                has_extension(p, &COVER_EXTENSIONS)
                    && p.file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.eq_ignore_ascii_case(stem))
                    && p.is_file()
            })
            .cloned()
    })
}

/// Where the shelf's small covers are kept.
pub fn cover_cache_dir(root: &Path) -> PathBuf {
    root.join("Cache").join(DIR)
}

/// The cached cover of the disc `stem`, whether or not it has been made.
pub fn cached_cover(cache_dir: &Path, stem: &str) -> PathBuf {
    cache_dir.join(format!("{stem}.png"))
}

/// The cached cover of the disc in the folder `disc`, when the folder lies under a card's `Music/` and the
/// cover has been made.
pub fn cached_cover_of(disc: &Path) -> Option<PathBuf> {
    let top = disc
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == DIR))?;
    let under: Vec<String> = disc
        .strip_prefix(top)
        .ok()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let stem = match (is_playlist(disc), under.is_empty()) {
        (true, _) => disc.file_stem()?.to_string_lossy().into_owned(),
        (false, true) => LOOSE.to_string(),
        (false, false) => under.join(" - "),
    };
    let cached = cached_cover(&cover_cache_dir(top.parent()?), &stem);
    cached.is_file().then_some(cached)
}

/// Every disc on the card as (stem, folder). The stem is the path under `Music/` joined with " - ",
/// so two albums of one name under different artists stay apart.
pub fn discs(root: &Path) -> Vec<(String, PathBuf)> {
    let top = root.join(DIR);
    let mut found = Vec::new();
    walk(&top, &mut Vec::new(), &mut found);
    found.sort_by_key(|(stem, _)| crate::scan::sort_key(stem));
    // A folder named like another disc's joined path (or like the loose tracks) takes a number, so no two
    // discs share a place in the slot, a label or a resume state.
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (stem, _) in &mut found {
        let n = seen.entry(stem.to_lowercase()).or_insert(0);
        *n += 1;
        if *n > 1 {
            *stem = format!("{stem} ({n})");
        }
    }
    found
}

fn walk(dir: &Path, under: &mut Vec<String>, found: &mut Vec<(String, PathBuf)>) {
    if !tracks(dir).is_empty() {
        let stem = match under.is_empty() {
            true => LOOSE.to_string(),
            false => under.join(" - "),
        };
        found.push((stem, dir.to_path_buf()));
    }
    for list in entries(dir).into_iter().filter(|p| is_playlist(p)) {
        let named = list
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string);
        if let (Some(stem), false) = (named, tracks(&list).is_empty()) {
            found.push((stem, list));
        }
    }
    if under.len() >= MAX_DEPTH {
        return;
    }
    for sub in entries(dir).into_iter().filter(|p| p.is_dir()) {
        let Some(name) = sub.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        under.push(name.to_string());
        walk(&sub, under, found);
        under.pop();
    }
}
