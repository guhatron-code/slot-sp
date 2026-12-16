//! Music on the card: every folder under `Music/` that directly holds an audio file is one disc.

use std::path::{Path, PathBuf};

pub const DIR: &str = "Music";
pub const LOOSE: &str = "Loose Tracks";
pub const EXTENSIONS: [&str; 6] = ["mp3", "flac", "ogg", "m4a", "wav", "aac"];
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

/// The audio files of a disc, in file-name order.
pub fn tracks(disc: &Path) -> Vec<PathBuf> {
    entries(disc)
        .into_iter()
        .filter(|p| has_extension(p, &EXTENSIONS) && p.is_file())
        .collect()
}

/// `cover.*` or `folder.*` in the disc's folder, in that order.
pub fn cover_file(disc: &Path) -> Option<PathBuf> {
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

/// Every disc on the card as (stem, folder). The stem is the path under `Music/` joined with " - ",
/// so two albums of one name under different artists stay apart.
pub fn discs(root: &Path) -> Vec<(String, PathBuf)> {
    let top = root.join(DIR);
    let mut found = Vec::new();
    walk(&top, &mut Vec::new(), &mut found);
    found.sort_by_key(|(stem, _)| crate::scan::sort_key(stem));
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
