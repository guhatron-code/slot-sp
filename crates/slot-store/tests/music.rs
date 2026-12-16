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
fn a_folder_named_like_another_discs_path_or_like_the_loose_tracks_takes_a_number() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/A/B/1.mp3");
    put(d.path(), "Music/A - B/1.mp3");
    put(d.path(), "Music/Loose Tracks/1.mp3");
    put(d.path(), "Music/song.mp3");
    let all = stems(d.path());
    assert_eq!(all.len(), 4);
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 4, "two discs share a name: {all:?}");
    assert!(all.contains(&"A - B (2)".to_string()), "{all:?}");
    assert!(all.contains(&"Loose Tracks (2)".to_string()), "{all:?}");
}

#[test]
fn a_discs_cached_cover_is_found_from_its_folder() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/Radiohead/Kid A/01.flac");
    put(d.path(), "Music/song.mp3");
    let disc = d.path().join("Music/Radiohead/Kid A");
    assert_eq!(slot_store::music::cached_cover_of(&disc), None);
    put(d.path(), "Cache/Music/Radiohead - Kid A.png");
    put(d.path(), "Cache/Music/Loose Tracks.png");
    assert_eq!(
        slot_store::music::cached_cover_of(&disc),
        Some(d.path().join("Cache/Music/Radiohead - Kid A.png"))
    );
    assert_eq!(
        slot_store::music::cached_cover_of(&d.path().join("Music")),
        Some(d.path().join("Cache/Music/Loose Tracks.png"))
    );
    assert_eq!(
        slot_store::music::cached_cover_of(std::path::Path::new("/tmp/x")),
        None
    );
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

#[test]
fn a_playlist_is_a_disc_of_the_tracks_it_names_in_its_own_order() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/Blue/01 so what.mp3");
    put(d.path(), "Music/Blue/02 freddie.mp3");
    put(d.path(), "Music/Kid A/01.flac");
    let list = d.path().join("Music/Playlists/Night Drive.m3u8");
    std::fs::create_dir_all(list.parent().unwrap()).unwrap();
    let whole = d.path().join("Music/Blue/01 so what.mp3");
    std::fs::write(
        &list,
        format!(
            "\u{feff}#EXTM3U\r\n#EXTINF:123,Kid A\r\n../Kid A/01.flac\r\n\r\n..\\Blue\\02 freddie.mp3\r\n../Gone/missing.mp3\r\n../Blue/cover.jpg\r\n{}\r\n",
            whole.display()
        ),
    )
    .unwrap();
    let names: Vec<String> = tracks(&list)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["01.flac", "02 freddie.mp3", "01 so what.mp3"]);
    assert_eq!(stems(d.path()), ["Blue", "Kid A", "Night Drive"]);
    let disc = discs(d.path())
        .into_iter()
        .find(|(stem, _)| stem == "Night Drive")
        .unwrap();
    assert_eq!(disc.1, list);
    assert_eq!(cover_file(&list), None);
    put(d.path(), "Music/Playlists/Night Drive.png");
    assert_eq!(cover_file(&list), Some(list.with_extension("png")));
    put(d.path(), "Cache/Music/Night Drive.png");
    assert_eq!(
        slot_store::music::cached_cover_of(&list),
        Some(d.path().join("Cache/Music/Night Drive.png"))
    );
}

#[test]
fn a_playlist_that_names_nothing_on_the_card_is_not_a_disc() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/Blue/01.mp3");
    std::fs::write(d.path().join("Music/empty.m3u"), "#EXTM3U\n").unwrap();
    std::fs::write(
        d.path().join("Music/lost.m3u"),
        "nowhere/a.mp3\n/etc/passwd\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("Music/binary.m3u"),
        [0xffu8, 0x00, 0xfe, 0x0a, 0x80],
    )
    .unwrap();
    std::fs::create_dir_all(d.path().join("Music/folder.m3u")).unwrap();
    assert_eq!(stems(d.path()), ["Blue"]);
    let mut long = String::new();
    for _ in 0..5000 {
        long.push_str("Blue/01.mp3\n");
    }
    std::fs::write(d.path().join("Music/long.m3u"), long).unwrap();
    assert_eq!(tracks(&d.path().join("Music/long.m3u")).len(), 2000);
}

#[test]
fn a_playlist_cannot_reach_outside_the_cards_music() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Music/Blue/01.mp3");
    put(d.path(), "Elsewhere/secret.mp3");
    put(d.path(), "Games/GBA/sound.wav");
    let outside = d.path().join("Elsewhere/secret.mp3");
    let list = d.path().join("Music/Sneaky.m3u");
    std::fs::write(
        &list,
        format!(
            "../Elsewhere/secret.mp3\n../../../../../../etc/hosts.mp3\n{}\n../Games/GBA/sound.wav\nBlue/../Blue/01.mp3\n",
            outside.display()
        ),
    )
    .unwrap();
    assert_eq!(tracks(&list), [d.path().join("Music/Blue/01.mp3")]);
}
