//! The owner's own pictures: the Photos folder on the card, its albums, and the small copies kept for them.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const PHOTOS_DIR: &str = "Photos";

/// Where the reduced copies of the pictures are kept, below the card's Cache folder.
const CACHE_DIR: &str = "Photos";

const PICTURE_EXT: [&str; 3] = ["jpg", "jpeg", "png"];

/// How many folders down an album may sit before the walk gives up on it.
const MAX_DEPTH: usize = 4;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PhotoEntry {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    /// When the file was last changed, in milliseconds since 1970.
    pub modified: i64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PhotoAlbum {
    pub name: String,
    pub photos: Vec<PhotoEntry>,
}

pub fn photos_dir(root: &Path) -> PathBuf {
    root.join(PHOTOS_DIR)
}

/// Whether a file is a picture the gallery can show: a JPEG or a PNG that is not a hidden file.
pub fn is_picture(path: &Path) -> bool {
    !crate::is_hidden(path)
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| PICTURE_EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A picture's size and date as they stand now; none when it is not a file.
pub fn photo_entry(path: PathBuf) -> Option<PhotoEntry> {
    let meta = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some(PhotoEntry {
        path,
        name,
        size: meta.len(),
        modified,
    })
}

fn children(dir: &Path) -> Vec<(PathBuf, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| !crate::is_hidden(&e.path()))
        .filter_map(|e| {
            let ft = e.file_type().ok().filter(|t| !t.is_symlink())?;
            Some((e.path(), ft.is_dir()))
        })
        .collect()
}

/// Whether the Photos folder holds a picture anywhere in it; it stops at the first one it finds.
pub fn any_photo(root: &Path) -> bool {
    fn look(dir: &Path, depth: usize) -> bool {
        children(dir).into_iter().any(|(p, is_dir)| match is_dir {
            true => depth < MAX_DEPTH && look(&p, depth + 1),
            false => is_picture(&p),
        })
    }
    look(&photos_dir(root), 0)
}

/// The albums in the Photos folder: the pictures lying loose in it first, under the folder's own name,
/// then each sub-folder that holds any, by name. Within an album the newest picture comes first.
pub fn photo_albums(root: &Path) -> Vec<PhotoAlbum> {
    fn gather(dir: &Path, name: &str, depth: usize, out: &mut Vec<PhotoAlbum>) {
        let mut photos = Vec::new();
        let mut folders = Vec::new();
        for (path, is_dir) in children(dir) {
            match is_dir {
                true => folders.push(path),
                false if is_picture(&path) => photos.extend(photo_entry(path)),
                false => {}
            }
        }
        photos.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        if !photos.is_empty() {
            out.push(PhotoAlbum {
                name: name.to_string(),
                photos,
            });
        }
        if depth >= MAX_DEPTH {
            return;
        }
        for folder in folders {
            let Some(leaf) = folder.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let full = match depth {
                0 => leaf,
                _ => format!("{name} / {leaf}"),
            };
            gather(&folder, &full, depth + 1, out);
        }
    }
    let mut albums = Vec::new();
    gather(&photos_dir(root), PHOTOS_DIR, 0, &mut albums);
    let loose = albums.first().is_some_and(|a| a.name == PHOTOS_DIR);
    let from = usize::from(loose);
    albums[from..].sort_by_key(|a| a.name.to_lowercase());
    albums
}

/// How much of a picture a reduced copy shows.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PhotoSize {
    Thumb,
    Full,
}

/// The reduced copies of the pictures, one file for each picture, size and date, so a picture is read once.
#[derive(Clone, Debug)]
pub struct PhotoCache {
    dir: PathBuf,
}

impl PhotoCache {
    pub fn new(root: &Path) -> Self {
        PhotoCache {
            dir: root.join("Cache").join(CACHE_DIR),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// What names a picture as it stands: its place, its size and its date.
    pub fn key(path: &Path, size: u64, modified: i64) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |bytes: &[u8]| {
            for b in bytes {
                h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        eat(path.to_string_lossy().as_bytes());
        eat(&[0]);
        eat(&size.to_le_bytes());
        eat(&modified.to_le_bytes());
        h
    }

    /// The file holding the picture reduced to fit inside `w` by `h`; it may not have been made yet.
    pub fn file(&self, key: u64, size: PhotoSize, w: u32, h: u32) -> PathBuf {
        let kind = match size {
            PhotoSize::Thumb => 't',
            PhotoSize::Full => 'f',
        };
        self.dir.join(format!("{key:016x}-{kind}{w}x{h}.png"))
    }

    /// Removes the copies of pictures that have gone or changed.
    pub fn prune(&self, albums: &[PhotoAlbum]) {
        let live: HashSet<String> = albums
            .iter()
            .flat_map(|a| &a.photos)
            .map(|p| format!("{:016x}", Self::key(&p.path, p.size, p.modified)))
            .collect();
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let stale = name.get(..16).is_none_or(|k| !live.contains(k));
            if stale && !name.starts_with('.') {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}
