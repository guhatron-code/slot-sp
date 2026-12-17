//! What the list view shows beside a game: its box art and a short synopsis. Both are fetched ahead of time
//! by the `box_art` and `synopsis` example tools and only read here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::Platform;

/// The folder under the card root that holds box art, one folder per system.
pub const BOXART_DIR: &str = "Boxart";
/// The folder under the card root that holds one synopsis file per system.
pub const SYNOPSIS_DIR: &str = "Synopsis";

/// A game's year, genre, developer and synopsis. Any field may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blurb {
    pub year: String,
    pub genre: String,
    pub developer: String,
    pub text: String,
}

/// `Boxart/<platform.dir_name()>/<stem>.png` under the card root, when that file exists.
pub fn box_art(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let path = root
        .join(BOXART_DIR)
        .join(platform.dir_name())
        .join(format!("{stem}.png"));
    path.is_file().then_some(path)
}

fn synopsis_path(root: &Path, platform: Platform) -> PathBuf {
    root.join(SYNOPSIS_DIR)
        .join(format!("{}.tsv", platform.dir_name()))
}

/// Every game of one console that has a synopsis, keyed by file stem. A missing or unreadable file is an
/// empty map and a malformed line is skipped.
pub fn blurbs(root: &Path, platform: Platform) -> HashMap<String, Blurb> {
    let Ok(bytes) = std::fs::read(synopsis_path(root, platform)) else {
        return HashMap::new();
    };
    let mut all = HashMap::new();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [stem, year, genre, developer, text] = fields[..] else {
            continue;
        };
        if stem.is_empty() || text.is_empty() {
            continue;
        }
        all.insert(
            stem.to_string(),
            Blurb {
                year: year.to_string(),
                genre: genre.to_string(),
                developer: developer.to_string(),
                text: text.to_string(),
            },
        );
    }
    all
}

fn plain(field: &str) -> String {
    field.replace(['\t', '\n', '\r'], " ").trim().to_string()
}

/// Writes the synopsis file of one console, sorted by stem, creating the folder. Tabs and newlines in
/// fields become spaces.
pub fn write_blurbs(
    root: &Path,
    platform: Platform,
    all: &HashMap<String, Blurb>,
) -> std::io::Result<()> {
    let mut stems: Vec<&String> = all.keys().collect();
    stems.sort();
    let mut out = String::new();
    for stem in stems {
        let b = &all[stem];
        let line = [stem, &b.year, &b.genre, &b.developer, &b.text].map(|f| plain(f));
        out.push_str(&line.join("\t"));
        out.push('\n');
    }
    let path = synopsis_path(root, platform);
    std::fs::create_dir_all(root.join(SYNOPSIS_DIR))?;
    let mut part = path.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::write(&part, out)?;
    std::fs::rename(&part, &path)
}

/// A game's title as the thing two databases agree on: no `(...)` or `[...]` notes, lower case, a trailing
/// "The" in front where it belongs, and nothing but letters, digits and single spaces.
pub fn normalize_title(title: &str) -> String {
    let mut bare = String::with_capacity(title.len());
    let (mut round, mut square) = (0u32, 0u32);
    for c in title.chars() {
        match c {
            '(' => round += 1,
            ')' => round = round.saturating_sub(1),
            '[' => square += 1,
            ']' => square = square.saturating_sub(1),
            c if round == 0 && square == 0 => bare.push(c),
            _ => {}
        }
    }
    let bare = bare.to_lowercase();
    // "Legend of Zelda, The - A Link to the Past" is "The Legend of Zelda - A Link to the Past".
    let cut = [bare.find(" - "), bare.find(": ")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(bare.len());
    let (head, tail) = bare.split_at(cut);
    let head = head.trim_end();
    let mut moved = None;
    for article in ["the", "a", "an"] {
        if let Some(rest) = head.strip_suffix(&format!(", {article}")) {
            moved = Some(format!("{article} {rest}"));
            break;
        }
    }
    let joined = format!("{}{tail}", moved.as_deref().unwrap_or(head));
    let mut out = String::with_capacity(joined.len());
    let mut gap = true;
    for c in joined.chars() {
        match c {
            '\'' | '\u{2019}' | '.' => {}
            '&' => {
                out.push_str(if gap { "and " } else { " and " });
                gap = true;
            }
            c if c.is_alphanumeric() => {
                out.push(unaccented(c));
                gap = false;
            }
            _ if !gap => {
                out.push(' ');
                gap = true;
            }
            _ => {}
        }
    }
    out.trim_end().to_string()
}

/// A letter without its accent, for the Latin letters game titles use.
fn unaccented(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

/// A normalised title without its leading "the", "a" or "an", for a second try when the first finds nothing.
pub fn without_article(normalized: &str) -> &str {
    for article in ["the ", "an ", "a "] {
        if let Some(rest) = normalized.strip_prefix(article) {
            return rest;
        }
    }
    normalized
}

/// A synopsis on one line, at most `max` characters, ending at a sentence end where there is one.
pub fn trim_synopsis(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max {
        return text;
    }
    let window: Vec<char> = text.chars().take(max).collect();
    let next = text.chars().nth(max);
    let ends = |i: usize| {
        matches!(window[i], '.' | '!' | '?')
            && window
                .get(i + 1)
                .copied()
                .or(next)
                .is_none_or(char::is_whitespace)
    };
    if let Some(i) = (0..window.len()).rev().find(|&i| ends(i)) {
        if i + 1 >= max / 4 {
            return window[..=i].iter().collect();
        }
    }
    let room: Vec<char> = window.iter().copied().take(max.saturating_sub(3)).collect();
    let end = room
        .iter()
        .rposition(|c| c.is_whitespace())
        .unwrap_or(room.len());
    let mut cut: String = room[..end].iter().collect();
    cut = cut.trim_end_matches([',', ';', ':', ' ', '-']).to_string();
    cut.push_str("...");
    cut
}
