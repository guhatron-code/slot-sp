//! Packing the memory card for a trip, on the Mac the night before: everything that needs the internet, a
//! backup of the saves, and a note on the card saying when it was done. The tool only ever adds to the card,
//! apart from rewriting that note.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use slot_store::{scan, Platform};

use crate::art::jobs;
use crate::art::make::{self, Kind};
use crate::packed::{self, Packed};
use crate::update::UpdateFail;

/// Where backups go when the owner names no folder, under the home folder.
pub const BACKUP_FOLDER: &str = "Documents/slot-backups";
/// The folders of the card that hold what cannot be fetched again.
const PRECIOUS: [&str; 2] = ["Saves", "States"];

/// What the steps fetch. The tool uses the internet; tests stand in for it.
pub trait Net: Sync {
    /// A game's box picture, `None` when the collection has none.
    fn box_png(&self, platform: Platform, stem: &str) -> Result<Option<Vec<u8>>, UpdateFail>;
    /// Whatever sits at a web address, for the Super Nintendo labels.
    fn art(&self, url: &str) -> Result<Vec<u8>, UpdateFail>;
    /// The path of the synopsis database, downloaded into `cache` if it is not there yet.
    fn database(&self, cache: &Path) -> Result<PathBuf, String>;
}

/// The internet.
pub struct Online {
    boxes: ureq::Agent,
    art: ureq::Agent,
}

impl Online {
    pub fn new() -> Online {
        Online {
            boxes: jobs::box_agent(),
            art: crate::update::agent(std::time::Duration::from_secs(20)),
        }
    }
}

impl Default for Online {
    fn default() -> Self {
        Online::new()
    }
}

impl Net for Online {
    fn box_png(&self, platform: Platform, stem: &str) -> Result<Option<Vec<u8>>, UpdateFail> {
        jobs::fetch_box_png(&self.boxes, platform, stem)
    }

    fn art(&self, url: &str) -> Result<Vec<u8>, UpdateFail> {
        jobs::fetch_art(&self.art, url)
    }

    fn database(&self, cache: &Path) -> Result<PathBuf, String> {
        crate::synopsis::download(cache)
    }
}

/// How box art went.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BoxArt {
    pub found: usize,
    pub had: usize,
    pub missing: usize,
}

/// Fetches box art for every game with none into `Boxart/<console>/`. Pictures already there are never
/// replaced. `done` is filled in as it goes, so that a failure partway still says what landed.
pub fn fetch_box_art(
    root: &Path,
    net: &dyn Net,
    done: &mut BoxArt,
    said: &mut dyn FnMut(&str),
) -> Result<(), UpdateFail> {
    let carts = scan(root).map_err(|_| UpdateFail::Download)?;
    for cart in carts {
        let (platform, stem) = (cart.platform, cart.stem);
        if is_album(platform) {
            continue;
        }
        let name = format!("{}/{stem}", platform.dir_name());
        if crate::blurb::box_art(root, platform, &stem).is_some() {
            said(&format!("have       {name}"));
            done.had += 1;
            continue;
        }
        let path = root
            .join(crate::blurb::BOXART_DIR)
            .join(platform.dir_name())
            .join(format!("{stem}.png"));
        match net.box_png(platform, &stem)? {
            Some(png) => match make::write_new(&path, &png) {
                Ok(_) => {
                    said(&format!("found      {name}"));
                    done.found += 1;
                }
                Err(e) => {
                    said(&format!("not saved  {name} ({e})"));
                    done.missing += 1;
                }
            },
            None => {
                said(&format!("not found  {name}"));
                done.missing += 1;
            }
        }
    }
    Ok(())
}

fn is_album(platform: Platform) -> bool {
    #[cfg(feature = "music")]
    return platform == Platform::Music;
    #[cfg(not(feature = "music"))]
    {
        let _ = platform;
        false
    }
}

/// What a backup did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Backup {
    /// Files copied because they were new or had changed.
    pub copied: usize,
    /// Files already in a backup, the same.
    pub unchanged: usize,
    /// Files that could not be copied, each with the reason.
    pub failed: Vec<String>,
}

/// Dated backup folders, newest first.
fn dated_folders(backups: &Path) -> Vec<PathBuf> {
    let mut names: Vec<String> = std::fs::read_dir(backups)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| {
            n.len() == 10
                && n.char_indices().all(|(i, c)| match i {
                    4 | 7 => c == '-',
                    _ => c.is_ascii_digit(),
                })
        })
        .collect();
    names.sort_unstable_by(|a, b| b.cmp(a));
    names.into_iter().map(|n| backups.join(n)).collect()
}

fn files_under(dir: &Path, rel: &Path, out: &mut BTreeSet<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let lossy = name.to_string_lossy();
        if lossy == ".DS_Store" || lossy.starts_with("._") {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let rel = rel.join(&name);
        if kind.is_dir() {
            files_under(&entry.path(), &rel, out);
        } else if kind.is_file() {
            out.insert(rel);
        }
    }
}

/// Every save and state file on the card, by its place under the card's root.
pub fn precious_files(root: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    for dir in PRECIOUS {
        files_under(&root.join(dir), Path::new(dir), &mut out);
    }
    out
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    let (Ok(x), Ok(y)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    x.len() == y.len() && matches!((std::fs::read(a), std::fs::read(b)), (Ok(p), Ok(q)) if p == q)
}

/// Copies the card's `Saves` and `States` into `<backups>/<date>/`: what is new, or differs from the newest
/// copy already in any dated folder there. Nothing on the card and nothing in an older folder is touched.
pub fn backup(root: &Path, backups: &Path, date: &str) -> Backup {
    let folders = dated_folders(backups);
    let today = backups.join(date);
    let mut done = Backup::default();
    for rel in precious_files(root) {
        let from = root.join(&rel);
        let kept = folders.iter().map(|f| f.join(&rel)).find(|p| p.is_file());
        if kept.is_some_and(|k| same_bytes(&from, &k)) {
            done.unchanged += 1;
            continue;
        }
        let to = today.join(&rel);
        let copy = to
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::copy(&from, &to).map(|_| ()));
        match copy {
            Ok(()) => done.copied += 1,
            Err(e) => done.failed.push(format!("{}: {e}", rel.display())),
        }
    }
    done
}

/// Free space on the volume holding `path`.
#[cfg(unix)]
pub fn free_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: an all-zero statvfs is a valid value for the call to fill in.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid C string and `st` is writable.
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some(st.f_bavail as u64 * st.f_frsize as u64)
}

#[cfg(not(unix))]
pub fn free_bytes(_path: &Path) -> Option<u64> {
    None
}

/// Seconds to add to UTC for this Mac's clock at `utc`.
#[cfg(unix)]
pub fn local_offset(utc: i64) -> i64 {
    let t = utc as libc::time_t;
    // SAFETY: an all-zero tm is a valid value for the call to fill in.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for the call.
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff as i64
}

#[cfg(not(unix))]
pub fn local_offset(_utc: i64) -> i64 {
    0
}

/// The date and time on a clock `offset` seconds ahead of UTC: ("2026-12-18", "21:04").
pub fn stamp(utc: i64, offset: i64) -> (String, String) {
    let local = utc + offset;
    let (days, secs) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    // Days since 1970 to a calendar date.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60),
    )
}

pub struct Options {
    pub root: PathBuf,
    pub backup: PathBuf,
    pub cache: PathBuf,
    /// Skip every step that needs the internet.
    pub offline: bool,
    /// The time now, in seconds since 1970 UTC.
    pub now: i64,
    /// Seconds this Mac's clock is ahead of UTC.
    pub utc_offset: i64,
}

/// One step: what it did, or why it failed.
pub struct Step {
    pub name: &'static str,
    pub result: Result<String, String>,
}

pub struct Report {
    pub steps: Vec<Step>,
    pub packed: Packed,
    pub when: String,
}

impl Report {
    pub fn failed(&self) -> bool {
        self.steps.iter().any(|s| s.result.is_err())
    }

    /// The short plain summary the tool prints.
    pub fn summary(&self) -> String {
        let mut out = format!("Packed {}\n", self.when);
        for step in &self.steps {
            match &step.result {
                Ok(what) => out.push_str(&format!("  {}: {what}\n", step.name)),
                Err(why) => out.push_str(&format!("  {}: failed, {why}\n", step.name)),
            }
        }
        let p = &self.packed;
        out.push_str(&format!(
            "  On the card: {} games, {} albums\n",
            p.games, p.albums
        ));
        if let Some(free) = p.free_bytes {
            out.push_str(&format!("  Free space: {}\n", packed::size(free)));
        }
        if self.failed() {
            out.push_str("Some steps failed; the rest were done.\n");
        }
        out
    }
}

fn synopsis_count(root: &Path) -> usize {
    Platform::ALL
        .iter()
        .map(|&p| crate::blurb::blurbs(root, p).len())
        .sum()
}

/// Runs every step in order. A step that fails is reported and the next still runs.
pub fn run(opts: &Options, net: &dyn Net, said: &mut dyn FnMut(&str)) -> Report {
    let root = opts.root.as_path();
    let mut steps = Vec::new();
    let skipped = || Ok("skipped, no internet wanted".to_string());

    let mut art = BoxArt::default();
    let result = if opts.offline {
        skipped()
    } else {
        fetch_box_art(root, net, &mut art, said)
            .map(|_| {
                format!(
                    "{} added, {} already there, {} not found",
                    art.found, art.had, art.missing
                )
            })
            .map_err(|e| format!("{e:?}"))
    };
    steps.push(Step {
        name: "Box art",
        result,
    });

    let mut landed = 0;
    let result = if opts.offline {
        skipped()
    } else {
        jobs::fetch_snes_labels_with(root, Kind::Logo, &|url| net.art(url), |stem, ok| {
            landed += usize::from(ok);
            said(&format!("{} {stem}", if ok { "label" } else { "no label" }));
        })
        .map(|(n, missed)| format!("{n} added, {} without one", missed.len()))
        .map_err(|e| format!("{e:?}"))
    };
    steps.push(Step {
        name: "Super Nintendo labels",
        result,
    });

    let before = synopsis_count(root);
    let result = if opts.offline {
        skipped()
    } else {
        crate::synopsis::fill(root, &mut || net.database(&opts.cache), &mut |l| said(l)).map(|d| {
            format!(
                "{} added, {} already there, {} not found",
                d.found, d.kept, d.missed
            )
        })
    };
    let synopses = synopsis_count(root).saturating_sub(before);
    steps.push(Step {
        name: "Synopses",
        result,
    });

    let (date, time) = stamp(opts.now, opts.utc_offset);
    let saved = backup(root, &opts.backup, &date);
    let result = match saved.failed.is_empty() {
        true => Ok(format!(
            "{} copied to {}, {} already safe",
            saved.copied,
            opts.backup.join(&date).display(),
            saved.unchanged
        )),
        false => Err(format!(
            "{} files not copied ({})",
            saved.failed.len(),
            saved.failed.join("; ")
        )),
    };
    steps.push(Step {
        name: "Backup",
        result,
    });

    let carts = scan(root).unwrap_or_default();
    let albums = carts.iter().filter(|c| is_album(c.platform)).count();
    let packed = Packed {
        time: opts.now,
        games: carts.len() - albums,
        albums,
        pictures_added: art.found + landed,
        synopses_added: synopses,
        saves_backed_up: saved.copied,
        free_bytes: free_bytes(root),
    };
    let when = format!("{date} {time}");
    let result = write_note(root, &packed, &when)
        .map(|_| "written".to_string())
        .map_err(|e| e.to_string());
    steps.push(Step {
        name: "Note on the card",
        result,
    });
    Report {
        steps,
        packed,
        when,
    }
}

/// Rewrites `Config/packed.txt`, the one file this tool replaces.
pub fn write_note(root: &Path, packed: &Packed, when: &str) -> std::io::Result<()> {
    let path = root.join(packed::FILE);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("txt.part");
    std::fs::write(&part, packed.text(when))?;
    std::fs::rename(&part, &path)
}
