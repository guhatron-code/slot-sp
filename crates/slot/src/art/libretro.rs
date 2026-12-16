//! Super Nintendo art from the libretro thumbnails collection, which names each picture after the game's
//! file. Stock slot's own art server knows only the Game Boy systems.

pub const BASE: &str = "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Super_Nintendo_Entertainment_System/master/";
pub const BOXARTS: &str = "Named_Boxarts";
pub const LOGOS: &str = "Named_Logos";
/// A pointer file names another picture; a real picture is never this small.
const POINTER_MAX: usize = 512;

/// The collection's name for a game: its file name with the characters a file system may refuse swapped out.
pub fn thumb_name(stem: &str) -> String {
    stem.chars()
        .map(|c| match c {
            '&' | '*' | '/' | ':' | '`' | '<' | '>' | '?' | '\\' | '|' | '"' => '_',
            c => c,
        })
        .collect()
}

fn encoded(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len() * 3);
    for b in segment.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Where the picture named `name` (with no `.png`) lives in `folder`.
pub fn url(folder: &str, name: &str) -> String {
    format!("{BASE}{folder}/{}.png", encoded(name))
}

/// The names to try for a game, most exact first: as it is, then without its revision and other trailing
/// notes, keeping its region.
pub fn candidates(stem: &str) -> Vec<String> {
    let exact = thumb_name(stem);
    let mut names = vec![exact.clone()];
    // Square-bracket notes (a translation's credits, a dump's flags) are never part of the collection's name.
    let mut bare = String::with_capacity(exact.len());
    let mut depth = 0u32;
    for c in exact.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    let bare = bare.split_whitespace().collect::<Vec<_>>().join(" ");
    if bare != exact && !bare.is_empty() {
        names.push(bare.clone());
    }
    let exact = bare;
    let mut groups: Vec<&str> = Vec::new();
    let mut rest = exact.as_str().trim_end();
    while rest.ends_with(')') {
        let Some(open) = rest.rfind(" (") else {
            break;
        };
        groups.push(&rest[open..]);
        rest = rest[..open].trim_end();
    }
    if let Some(region) = groups.last() {
        let plain = format!("{rest}{region}");
        if !names.contains(&plain) {
            names.push(plain);
        }
    }
    names
}

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// The picture a pointer file names, when `bytes` is one: a short line of text ending in `.png`, with no
/// folders in it.
pub fn pointed(bytes: &[u8]) -> Option<String> {
    if bytes.len() > POINTER_MAX || is_png(bytes) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    let name = text.strip_suffix(".png")?;
    (!name.is_empty() && !name.contains(['/', '\\', '\n']) && name != "." && name != "..")
        .then(|| name.to_string())
}
