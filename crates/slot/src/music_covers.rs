//! Covers for the Music shelf. A disc's cover (its `cover.*` or `folder.*`, else the art inside a track) is
//! turned once into a small PNG under `Cache/Music`, which the scan hands the disc as its label. The work is
//! done off the boot path, so a cover made now is on the shelf from the next start.

use std::path::{Path, PathBuf};

/// A label is drawn far smaller than this; a bigger cache only costs time at the shelf.
const SIDE: u32 = 400;

fn png(rgba: &[u8], side: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, side, side);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

/// What the cached cover was made from: the cover file as it now is, or with none the disc's first track.
/// A copied file keeps an old date, so its name and length count as well as its date.
fn source(disc: &Path) -> String {
    let stamp = |path: &Path| {
        let meta = std::fs::metadata(path).ok();
        let secs = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!("{name}:{}:{secs}", meta.map_or(0, |m| m.len()))
    };
    match slot_store::music::cover_file(disc) {
        Some(file) => format!("file:{}", stamp(&file)),
        None => match slot_store::music::tracks(disc).first() {
            Some(track) => format!("track:{}", stamp(track)),
            None => "empty".into(),
        },
    }
}

/// Makes the cached cover of one disc unless it was already made from what the disc now holds. Returns
/// whether any work was done.
fn prepare_one(stem: &str, disc: &Path, cache_dir: &Path) -> bool {
    let cache = slot_store::music::cached_cover(cache_dir, stem);
    let made_from = cache.with_extension("src");
    let now = source(disc);
    if std::fs::read_to_string(&made_from).is_ok_and(|was| was == now) {
        return false;
    }
    let made = crate::music_core::cover_bytes(disc)
        .and_then(|b| crate::music_core::cover_square(&b, SIDE))
        .and_then(|rgba| png(&rgba, SIDE));
    let written = match made {
        Some(png) => std::fs::write(&cache, png),
        None => match std::fs::remove_file(&cache) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
    .and_then(|()| std::fs::write(&made_from, now));
    if let Err(e) = written {
        eprintln!("slot: music: cover of {stem}: {e}");
    }
    true
}

/// Prepares the cover of every disc that lacks an up-to-date one. Returns how many were worked on.
pub fn prepare(root: &Path, discs: &[(String, PathBuf)]) -> usize {
    if discs.is_empty() {
        return 0;
    }
    let cache_dir = slot_store::music::cover_cache_dir(root);
    if let Err(e) = std::fs::create_dir_all(&cache_dir) {
        eprintln!("slot: music: {}: {e}", cache_dir.display());
        return 0;
    }
    discs
        .iter()
        .filter(|(stem, disc)| prepare_one(stem, disc, &cache_dir))
        .count()
}

/// `prepare` on a thread of its own, so a big library costs the start nothing.
pub fn prepare_in_background(root: PathBuf, discs: Vec<(String, PathBuf)>) {
    if discs.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("slot-music-covers".into())
        .spawn(move || {
            let made = prepare(&root, &discs);
            if made > 0 {
                eprintln!("slot: music: {made} covers made, on the shelf from the next start");
            }
        });
    if let Err(e) = spawned {
        eprintln!("slot: music: no cover thread: {e}");
    }
}
