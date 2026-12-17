use std::path::{Path, PathBuf};

use crate::config::CONFIG_DIR;
use crate::platform::Platform;
use crate::scan::listing;

pub const CHEATS_DIR: &str = "Cheats";
pub const CHEAT_SET_FILE: &str = "cheats.txt";

/// More than this in one file is a mistake, or a dump of a whole database; the rest are left out.
pub const MAX_CHEATS: usize = 500;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cheat {
    pub desc: String,
    /// What the core is given: the cheat's lines joined with `+`.
    pub code: String,
    /// What the file says about it being on, used until the owner has chosen.
    pub enabled: bool,
}

pub fn find_cheats(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let dir = root.join(CHEATS_DIR).join(platform.dir_name());
    listing(&dir)
        .get(&format!("{stem}.cht").to_lowercase())
        .map(|name| dir.join(name))
}

pub fn read_cheats(path: &Path) -> std::io::Result<Vec<Cheat>> {
    Ok(parse_cheats(&std::fs::read(path)?))
}

/// Reads a RetroArch `.cht` file as kindly as it can: lines it does not follow are passed over, and a
/// cheat with no code is dropped.
pub fn parse_cheats(bytes: &[u8]) -> Vec<Cheat> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    };
    let mut found: std::collections::BTreeMap<u32, (Option<String>, Option<String>, bool)> =
        Default::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let Some(rest) = key.strip_prefix("cheat") else {
            continue;
        };
        let Some((n, field)) = rest.split_once('_') else {
            continue;
        };
        let Ok(n) = n.parse::<u32>() else {
            continue;
        };
        let value = unquote(value);
        let slot = found.entry(n).or_default();
        match field {
            "desc" => slot.0 = Some(value),
            "code" => slot.1 = Some(value),
            "enable" => slot.2 = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    found
        .into_iter()
        .filter_map(|(n, (desc, code, enabled))| {
            let code = code?
                .split('+')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("+");
            let desc = desc
                .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| format!("Cheat {}", n + 1));
            (!code.is_empty()).then_some(Cheat {
                desc,
                code,
                enabled,
            })
        })
        .take(MAX_CHEATS)
        .collect()
}

fn unquote(value: &str) -> String {
    let v = value.trim();
    match v.strip_prefix('"') {
        Some(inner) => inner.split('"').next().unwrap_or("").to_string(),
        None => v.split(';').next().unwrap_or("").trim().to_string(),
    }
}

fn set_key(platform: Platform, stem: &str) -> String {
    format!("{}/{stem}", platform.dir_name())
}

fn set_file() -> String {
    format!("{CONFIG_DIR}/{CHEAT_SET_FILE}")
}

fn escape(desc: &str) -> String {
    desc.replace('%', "%25").replace('|', "%7C")
}

fn unescape(text: &str) -> String {
    text.replace("%7C", "|").replace("%25", "%")
}

/// The descriptions of the cheats the owner has switched on for a game, or `None` if they have not chosen yet.
pub fn read_cheat_set(root: &Path, platform: Platform, stem: &str) -> Option<Vec<String>> {
    let value = crate::ini::value(root, &set_file(), &set_key(platform, stem))?;
    Some(
        value
            .split('|')
            .filter(|d| !d.trim().is_empty())
            .map(|d| unescape(d.trim()))
            .collect(),
    )
}

pub fn write_cheat_set(
    root: &Path,
    platform: Platform,
    stem: &str,
    on: &[String],
) -> std::io::Result<()> {
    let value = on.iter().map(|d| escape(d)).collect::<Vec<_>>().join("|");
    crate::ini::write(root, &set_file(), &set_key(platform, stem), &value)
}
