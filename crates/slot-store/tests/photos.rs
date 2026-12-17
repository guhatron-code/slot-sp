#![cfg(feature = "snes")]

use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use slot_store::{any_photo, is_picture, photo_albums, PhotoCache, PhotoSize, PHOTOS_DIR};

fn put(root: &Path, rel: &str, secs: u64) {
    let path = root.join(PHOTOS_DIR).join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"x").unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

fn names(root: &Path) -> Vec<(String, Vec<String>)> {
    photo_albums(root)
        .into_iter()
        .map(|a| (a.name, a.photos.into_iter().map(|p| p.name).collect()))
        .collect()
}

#[test]
fn a_card_with_no_photos_folder_or_an_empty_one_has_no_albums() {
    let d = tempfile::tempdir().unwrap();
    assert!(!any_photo(d.path()));
    assert!(photo_albums(d.path()).is_empty());
    fs::create_dir_all(d.path().join(PHOTOS_DIR).join("Trip")).unwrap();
    assert!(!any_photo(d.path()));
    assert!(photo_albums(d.path()).is_empty());
}

#[test]
fn pictures_lying_loose_make_one_album_named_for_the_folder_newest_first() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "old.jpg", 100);
    put(d.path(), "new.PNG", 300);
    put(d.path(), "mid.jpeg", 200);
    assert!(any_photo(d.path()));
    assert_eq!(
        names(d.path()),
        [(
            "Photos".to_string(),
            vec!["new.PNG".into(), "mid.jpeg".into(), "old.jpg".into()]
        )]
    );
}

#[test]
fn each_sub_folder_with_pictures_is_an_album_after_the_loose_ones_by_name() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Trip/b.jpg", 20);
    put(d.path(), "Trip/a.jpg", 20);
    put(d.path(), "Family/x.png", 5);
    put(d.path(), "loose.jpg", 1);
    put(d.path(), "Trip/Day 2/c.jpg", 9);
    fs::create_dir_all(d.path().join(PHOTOS_DIR).join("Empty")).unwrap();
    assert_eq!(
        names(d.path()),
        [
            ("Photos".to_string(), vec!["loose.jpg".to_string()]),
            ("Family".to_string(), vec!["x.png".to_string()]),
            (
                "Trip".to_string(),
                vec!["a.jpg".to_string(), "b.jpg".to_string()]
            ),
            ("Trip / Day 2".to_string(), vec!["c.jpg".to_string()]),
        ]
    );
}

#[test]
fn files_that_are_not_pictures_and_hidden_ones_are_left_out() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "notes.txt", 1);
    put(d.path(), "movie.mp4", 1);
    put(d.path(), "._real.jpg", 1);
    put(d.path(), ".hidden/p.jpg", 1);
    assert!(!any_photo(d.path()));
    assert!(photo_albums(d.path()).is_empty());
    put(d.path(), "real.jpg", 1);
    assert!(any_photo(d.path()));
    assert_eq!(
        names(d.path()),
        [("Photos".to_string(), vec!["real.jpg".to_string()])]
    );
    assert!(is_picture(Path::new("a/B.JPG")));
    assert!(!is_picture(Path::new("a/b.gif")));
    assert!(!is_picture(Path::new("a/.b.jpg")));
}

#[test]
fn a_copy_is_named_for_the_picture_its_size_and_its_date() {
    let d = tempfile::tempdir().unwrap();
    let cache = PhotoCache::new(d.path());
    let p = Path::new("Photos/a.jpg");
    let key = PhotoCache::key(p, 10, 1000);
    assert_eq!(key, PhotoCache::key(p, 10, 1000));
    assert_ne!(key, PhotoCache::key(p, 11, 1000));
    assert_ne!(key, PhotoCache::key(p, 10, 1001));
    assert_ne!(key, PhotoCache::key(Path::new("Photos/b.jpg"), 10, 1000));
    let thumb = cache.file(key, PhotoSize::Thumb, 162, 112);
    assert!(thumb.starts_with(d.path().join("Cache").join("Photos")));
    assert_ne!(thumb, cache.file(key, PhotoSize::Full, 162, 112));
    assert_ne!(thumb, cache.file(key, PhotoSize::Thumb, 160, 112));
}

#[test]
fn pruning_keeps_copies_of_pictures_that_stand_and_drops_the_rest() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "a.jpg", 1);
    let albums = photo_albums(d.path());
    let cache = PhotoCache::new(d.path());
    let p = &albums[0].photos[0];
    let key = PhotoCache::key(&p.path, p.size, p.modified);
    let kept = cache.file(key, PhotoSize::Thumb, 10, 10);
    let gone = cache.file(
        PhotoCache::key(&p.path, p.size + 1, p.modified),
        PhotoSize::Thumb,
        10,
        10,
    );
    fs::create_dir_all(cache.dir()).unwrap();
    fs::write(&kept, b"k").unwrap();
    fs::write(&gone, b"g").unwrap();
    cache.prune(&albums);
    assert!(kept.exists());
    assert!(!gone.exists());
}
