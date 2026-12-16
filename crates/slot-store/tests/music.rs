#![cfg(feature = "music")]

use std::path::Path;

use slot_store::music::{cover_file, discs, tracks, LOOSE};
use slot_store::{scan, Core, Platform};

fn put(root: &Path, file: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn stems(root: &Path) -> Vec<String> {
    discs(root).into_iter().map(|(stem, _)| stem).collect()
}

#[test]
fn music_is_a_platform_with_a_core_of_its_own() {
    assert_eq!(Platform::Music.name(), "Music");
    assert_eq!(Platform::Music.dir_name(), "Music");
    assert_eq!(Platform::Music.picture(), (320, 240));
    assert_eq!(Platform::ALL.last(), Some(&Platform::Music));
    assert_eq!(Core::pair(Platform::Music), [Core::Music, Core::Music]);
    assert!(Core::Music.runs(Platform::Music));
    assert!(!Core::Music.runs(Platform::Gba));
    assert!(!Core::Mgba.runs(Platform::Music));
    assert_eq!(Core::parse("music"), Some(Core::Music));
}

#[test]
fn every_platform_and_core_is_listed_once() {
    for (i, a) in Platform::ALL.iter().enumerate() {
        for b in &Platform::ALL[i + 1..] {
            assert_ne!(a, b);
            assert_ne!(a.dir_name(), b.dir_name());
        }
    }
    for (i, a) in Core::ALL.iter().enumerate() {
        assert_eq!(a.index(), i, "{a:?} is out of place in Core::ALL");
    }
}

#[test]
fn a_folder_that_holds_tracks_is_a_disc_at_any_depth() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/Blue/01 so what.mp3");
    put(d.path(), "Music/Radiohead/Kid A/01.flac");
    put(d.path(), "Music/Radiohead/Amnesiac/01.ogg");
    put(d.path(), "Music/Radiohead/notes.txt");
    assert_eq!(
        stems(d.path()),
        ["Blue", "Radiohead - Amnesiac", "Radiohead - Kid A"]
    );
}

#[test]
fn loose_files_make_one_disc_and_an_empty_folder_makes_none() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/song.wav");
    put(d.path(), "Music/Empty/readme.txt");
    put(d.path(), "Music/.hidden/01.mp3");
    put(d.path(), "Music/Album/._01.mp3");
    assert_eq!(stems(d.path()), [LOOSE]);
}

#[test]
fn two_albums_of_one_name_stay_apart() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/A/Greatest Hits/1.mp3");
    put(d.path(), "Music/B/Greatest Hits/1.mp3");
    assert_eq!(stems(d.path()), ["A - Greatest Hits", "B - Greatest Hits"]);
}

#[test]
fn tracks_come_in_file_name_order_whatever_their_case_or_kind() {
    let d = tempfile::tempdir().unwrap();
    for f in [
        "02 b.FLAC",
        "01 a.mp3",
        "10 j.m4a",
        "03 c.Ogg",
        "cover.jpg",
        "x.txt",
    ] {
        put(d.path(), &format!("Music/Al/{f}"));
    }
    let names: Vec<String> = tracks(&d.path().join("Music/Al"))
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["01 a.mp3", "02 b.FLAC", "03 c.Ogg", "10 j.m4a"]);
}

#[test]
fn the_cover_is_cover_then_folder_then_nothing() {
    let d = tempfile::tempdir().unwrap();
    let al = d.path().join("Music/Al");
    put(d.path(), "Music/Al/1.mp3");
    put(d.path(), "Music/Al/back.jpg");
    assert_eq!(cover_file(&al), None);
    put(d.path(), "Music/Al/Folder.PNG");
    assert_eq!(cover_file(&al), Some(al.join("Folder.PNG")));
    put(d.path(), "Music/Al/cover.jpeg");
    assert_eq!(cover_file(&al), Some(al.join("cover.jpeg")));
}

#[test]
fn the_scan_lists_discs_as_music_carts_with_their_labels() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/Blue/01.mp3");
    put(d.path(), "Labels/Music/Blue.png");
    put(d.path(), "Games/GBA/Emerald.gba");
    let carts = scan(d.path()).unwrap();
    let disc = carts
        .iter()
        .find(|c| c.platform == Platform::Music)
        .unwrap();
    assert_eq!(disc.stem, "Blue");
    assert_eq!(disc.rom, d.path().join("Music/Blue"));
    assert_eq!(disc.label, Some(d.path().join("Labels/Music/Blue.png")));
    assert_eq!(carts.len(), 2);
    assert_eq!(carts.last().unwrap().platform, Platform::Music);
}

#[test]
fn a_card_with_no_music_folder_scans_as_before() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Games/GBA/Emerald.gba");
    assert_eq!(scan(d.path()).unwrap().len(), 1);
}
