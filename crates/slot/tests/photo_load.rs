#![cfg(feature = "snes")]

mod photo_jpeg;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use photo_jpeg::grey_jpeg;
use slot::photo_load::load;
use slot_store::{PhotoCache, PhotoSize};

const THUMB: (u32, u32) = (162, 112);
const FULL: (u32, u32) = (720, 448);

fn card() -> (tempfile::TempDir, PhotoCache, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let photos = d.path().join("Photos");
    fs::create_dir_all(&photos).unwrap();
    let cache = PhotoCache::new(d.path());
    (d, cache, photos)
}

fn stamp(path: &Path, secs: u64) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

fn copies(cache: &PhotoCache) -> usize {
    fs::read_dir(cache.dir()).map_or(0, |d| d.count())
}

fn grey_at(rgba: &[u8], w: u32, x: u32, y: u32) -> u8 {
    rgba[((y * w + x) * 4) as usize]
}

#[test]
fn a_twelve_megapixel_photo_is_reduced_to_fit_and_kept_once() {
    let (_d, cache, photos) = card();
    let path = photos.join("big.jpg");
    fs::write(
        &path,
        grey_jpeg(4000, 3000, None, |x, _| (x % 200) as u8 + 20),
    )
    .unwrap();
    stamp(&path, 1_000);
    let (rgba, w, h) = load(&cache, &path, PhotoSize::Full, FULL);
    assert!(
        w <= FULL.0 && h <= FULL.1 && (w == FULL.0 || h == FULL.1),
        "{w}x{h}"
    );
    assert_eq!(rgba.len(), (w * h * 4) as usize);
    assert!((w as f32 / h as f32 - 4.0 / 3.0).abs() < 0.02, "{w}x{h}");
    assert_eq!(copies(&cache), 1);
    let (_, tw, th) = load(&cache, &path, PhotoSize::Thumb, THUMB);
    assert!(tw <= THUMB.0 && th <= THUMB.1);
    assert_eq!(copies(&cache), 2, "a thumbnail and a full-size copy");

    // The picture is swapped for rubbish with the same size and date, so only the kept copy can answer.
    let len = fs::metadata(&path).unwrap().len() as usize;
    fs::write(&path, vec![7u8; len]).unwrap();
    stamp(&path, 1_000);
    let (again, aw, ah) = load(&cache, &path, PhotoSize::Full, FULL);
    assert_eq!((aw, ah), (w, h));
    assert_eq!(again, rgba, "the kept copy was not read");
    assert_eq!(copies(&cache), 2);
}

#[test]
fn a_changed_photo_is_reduced_again() {
    let (_d, cache, photos) = card();
    let path = photos.join("a.jpg");
    fs::write(&path, grey_jpeg(800, 600, None, |_, _| 40)).unwrap();
    stamp(&path, 1_000);
    let (before, ..) = load(&cache, &path, PhotoSize::Thumb, THUMB);
    fs::write(&path, grey_jpeg(800, 600, None, |_, _| 220)).unwrap();
    stamp(&path, 2_000);
    let (after, ..) = load(&cache, &path, PhotoSize::Thumb, THUMB);
    assert!(before[0] < 60, "{}", before[0]);
    assert!(after[0] > 200, "{}", after[0]);
    assert_eq!(
        copies(&cache),
        2,
        "the old copy stays until the next pruning"
    );
}

#[test]
fn a_photo_that_will_not_open_gives_a_panel_with_its_name() {
    let (_d, cache, photos) = card();
    let path = photos.join("broken name.jpg");
    fs::write(&path, b"this is not a picture").unwrap();
    let (rgba, w, h) = load(&cache, &path, PhotoSize::Full, FULL);
    assert_eq!((w, h), FULL);
    assert_eq!(&rgba[..4], &[29, 30, 37, 255], "the panel colour");
    let lit = rgba.chunks_exact(4).filter(|p| p[0] > 100).count();
    assert!(lit > 50, "no name was drawn");
    assert_eq!(copies(&cache), 0, "a panel must not be kept as the picture");

    let gone = photos.join("gone.png");
    let (rgba, w, h) = load(&cache, &gone, PhotoSize::Thumb, THUMB);
    assert_eq!((w, h), THUMB);
    assert_eq!(&rgba[..4], &[29, 30, 37, 255]);
}

#[test]
fn a_photo_is_turned_upright_from_its_orientation() {
    let (_d, cache, photos) = card();
    // Dark on the left, light on the right; orientation 6 means the camera was turned a quarter clockwise.
    let jpeg = |o| grey_jpeg(800, 400, o, |x, _| if x < 50 { 30 } else { 230 });
    let plain = photos.join("plain.jpg");
    fs::write(&plain, jpeg(None)).unwrap();
    let (rgba, w, h) = load(&cache, &plain, PhotoSize::Full, FULL);
    assert!(w > h);
    assert!(grey_at(&rgba, w, 2, h / 2) < 100 && grey_at(&rgba, w, w - 3, h / 2) > 150);

    let turned = photos.join("turned.jpg");
    fs::write(&turned, jpeg(Some(6))).unwrap();
    let (rgba, w, h) = load(&cache, &turned, PhotoSize::Full, FULL);
    assert!(h > w, "{w}x{h} is not upright");
    assert!(
        grey_at(&rgba, w, w / 2, 2) < 100,
        "the dark side should be on top"
    );
    assert!(grey_at(&rgba, w, w / 2, h - 3) > 150);

    let flipped = photos.join("flipped.jpg");
    fs::write(&flipped, jpeg(Some(2))).unwrap();
    let (rgba, w, h) = load(&cache, &flipped, PhotoSize::Full, FULL);
    assert!(w > h);
    assert!(grey_at(&rgba, w, 2, h / 2) > 150 && grey_at(&rgba, w, w - 3, h / 2) < 100);
}

#[test]
fn a_png_photo_is_read_and_kept_too() {
    let (_d, cache, photos) = card();
    let path = photos.join("p.png");
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 1600, 900);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .unwrap()
        .write_image_data(&vec![90u8; 1600 * 900 * 3])
        .unwrap();
    fs::write(&path, out).unwrap();
    let (rgba, w, h) = load(&cache, &path, PhotoSize::Full, FULL);
    assert_eq!((w, h), (720, 405));
    assert_eq!(rgba[0], 90);
    assert_eq!(copies(&cache), 1);
}
