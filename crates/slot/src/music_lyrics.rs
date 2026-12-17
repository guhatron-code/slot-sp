//! Timed lyrics from a `.lrc` file kept beside a track: `[mm:ss.xx] words`, with one or more stamps a
//! line. The whole file is read when the track opens and the lines are looked up by playing time.

use std::path::Path;

/// A lyrics file bigger than this is not read.
const MAX_BYTES: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics {
    /// Each line with the millisecond it is sung from, earliest first.
    lines: Vec<(u64, String)>,
}

/// A stamp such as `01:23.45`, `1:23` or `01:23:45`, in milliseconds. `None` for anything else, so tags
/// such as `ar:` or `ti:` are not mistaken for one.
fn stamp(text: &str) -> Option<u64> {
    let (min, rest) = text.split_once(':')?;
    let minutes: u64 = min.trim().parse().ok()?;
    let (sec, frac) = match rest.split_once(['.', ':']) {
        Some((sec, frac)) => (sec, Some(frac)),
        None => (rest, None),
    };
    let seconds: u64 = sec.trim().parse().ok()?;
    if seconds >= 60 || !sec.trim().chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let ms = match frac {
        None => 0,
        Some(f) if !f.is_empty() && f.len() <= 3 && f.chars().all(|c| c.is_ascii_digit()) => {
            let n: u64 = f.parse().ok()?;
            n * 10u64.pow(3 - f.len() as u32)
        }
        Some(_) => return None,
    };
    Some(minutes * 60_000 + seconds * 1000 + ms)
}

/// A line's words with any `<mm:ss.xx>` word stamps taken out.
fn words(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        match rest[open..].find('>') {
            Some(close) if stamp(&rest[open + 1..open + close]).is_some() => {
                out.push_str(&rest[..open]);
                rest = &rest[open + close + 1..];
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Lyrics {
    /// Reads the lines of an `.lrc` text. Lines that are not timed, and tags other than `offset`, are
    /// ignored.
    pub fn parse(text: &str) -> Lyrics {
        let text = text.trim_start_matches('\u{feff}');
        let mut offset: i64 = 0;
        let mut lines: Vec<(i64, String)> = Vec::new();
        for raw in text.lines() {
            let mut rest = raw.trim();
            let mut stamps = Vec::new();
            while let Some(inner) = rest.strip_prefix('[') {
                let Some(close) = inner.find(']') else { break };
                let tag = &inner[..close];
                match stamp(tag) {
                    Some(ms) => stamps.push(ms as i64),
                    None => {
                        if stamps.is_empty() {
                            if let Some((name, value)) = tag.split_once(':') {
                                if name.trim().eq_ignore_ascii_case("offset") {
                                    offset = value.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                        break;
                    }
                }
                rest = inner[close + 1..].trim_start();
            }
            if stamps.is_empty() {
                continue;
            }
            let line = words(rest);
            lines.extend(stamps.into_iter().map(|ms| (ms, line.clone())));
        }
        // A positive offset brings the words forward, as players of the format do.
        let mut lines: Vec<(u64, String)> = lines
            .into_iter()
            .map(|(ms, line)| ((ms - offset).max(0) as u64, line))
            .collect();
        lines.sort_by_key(|l| l.0);
        Lyrics { lines }
    }

    /// The lyrics beside `track`: the same name with `.lrc` for an extension. `None` when there is no such
    /// file or it holds no timed line.
    pub fn beside(track: &Path) -> Option<Lyrics> {
        ["lrc", "LRC"].iter().find_map(|ext| {
            let file = track.with_extension(ext);
            if std::fs::metadata(&file).ok()?.len() > MAX_BYTES {
                return None;
            }
            let bytes = std::fs::read(&file).ok()?;
            let lyrics = Lyrics::parse(&String::from_utf8_lossy(&bytes));
            (!lyrics.is_empty()).then_some(lyrics)
        })
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// How many lines have begun by `ms`: 0 before the first, `len()` once the last has begun.
    pub fn begun(&self, ms: u64) -> usize {
        self.lines.partition_point(|l| l.0 <= ms)
    }

    /// The line being sung at `ms` and the next one with words in it. Either is `None` when there is none:
    /// before the first line, in a gap, or after the last.
    pub fn at(&self, ms: u64) -> (Option<&str>, Option<&str>) {
        let begun = self.begun(ms);
        let now = begun
            .checked_sub(1)
            .map(|i| self.lines[i].1.as_str())
            .filter(|l| !l.is_empty());
        let next = self.lines[begun..]
            .iter()
            .map(|l| l.1.as_str())
            .find(|l| !l.is_empty());
        (now, next)
    }
}
