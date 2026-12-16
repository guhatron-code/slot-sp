//! Covers for the Music shelf. A disc's cover (its `cover.*` or `folder.*`, else the art inside a track) is
//! turned once into a small PNG under `Cache/Music`, which the scan then hands the disc as its label.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A label is drawn far smaller than this; a bigger cache only costs time at the shelf.
const SIDE: u32 = 400;

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn png(rgba: &[u8], side: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, side, side);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

fn small(bytes: &[u8]) -> Option<Vec<u8>> {
    let source = crate::music_core::cover_png(bytes)?;
    png(&slot_ui::cover_bytes(&source, SIDE, SIDE)?, SIDE)
}

/// Makes the cached cover of one disc if it is missing or older than the disc's cover file. Returns whether
/// any work was done.
fn prepare_one(stem: &str, disc: &Path, cache_dir: &Path) -> bool {
    let cache = slot_store::music::cached_cover(cache_dir, stem);
    let none = cache.with_extension("none");
    let file = slot_store::music::cover_file(disc);
    let fresh = match &file {
        Some(file) => {
            let made = modified(&cache).or_else(|| modified(&none));
            made.is_some() && made >= modified(file)
        }
        None => cache.exists() || none.exists(),
    };
    if fresh {
        return false;
    }
    let _ = std::fs::remove_file(&cache);
    let _ = std::fs::remove_file(&none);
    let made = crate::music_core::cover_bytes(disc).and_then(|b| small(&b));
    let written = match made {
        Some(png) => std::fs::write(&cache, png),
        None => std::fs::write(&none, b""),
    };
    if let Err(e) = written {
        eprintln!("slot: music: cover of {stem}: {e}");
    }
    true
}

/// Prepares covers until every disc has one or `budget` is spent; what is left waits for the next start.
pub fn prepare(root: &Path, budget: Duration) -> usize {
    let discs = slot_store::music::discs(root);
    if discs.is_empty() {
        return 0;
    }
    let cache_dir: PathBuf = slot_store::music::cover_cache_dir(root);
    if let Err(e) = std::fs::create_dir_all(&cache_dir) {
        eprintln!("slot: music: {}: {e}", cache_dir.display());
        return 0;
    }
    let began = Instant::now();
    let mut made = 0;
    for (stem, disc) in &discs {
        if began.elapsed() >= budget {
            break;
        }
        made += usize::from(prepare_one(stem, disc, &cache_dir));
    }
    made
}
