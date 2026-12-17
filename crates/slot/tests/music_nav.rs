#![cfg(feature = "music")]

use std::cell::Cell;
use std::path::{Path, PathBuf};

use slot::music_nav::{
    clean_name, named, read_library, Disc, Go, Level, Library, Nav, Track, UNKNOWN_ARTIST,
};

fn track(disc: &str, file: &str, title: &str, artist: &str) -> Track {
    Track {
        disc: disc.into(),
        file: file.into(),
        title: title.into(),
        artist: artist.into(),
        listed: false,
    }
}

fn disc(stem: &str, name: &str, playlist: bool) -> Disc {
    Disc {
        stem: stem.into(),
        name: name.into(),
        playlist,
        cover: None,
    }
}

fn library() -> (Vec<Disc>, Library) {
    let discs = vec![
        disc("Abba Gold", "Abba Gold", false),
        disc("Eminem - 2002 - The Eminem Show", "The Eminem Show", false),
        disc("Road trip", "Road trip", true),
    ];
    let lib = Library::new(vec![
        track("Abba Gold", "01 Waterloo.mp3", "Waterloo", "ABBA"),
        track("Abba Gold", "02 SOS.mp3", "SOS", "ABBA"),
        track(
            "Eminem - 2002 - The Eminem Show",
            "01.mp3",
            "White America",
            "Eminem",
        ),
        track(
            "Eminem - 2002 - The Eminem Show",
            "02.mp3",
            "Business",
            "Eminem",
        ),
        track("Road trip", "x.mp3", "The Chain", "Fleetwood Mac"),
        track("Road trip", "y.mp3", "Mystery", UNKNOWN_ARTIST),
    ]);
    (discs, lib)
}

fn labels(nav: &Nav, discs: &[Disc], lib: &Library, playing: Option<&str>) -> Vec<String> {
    nav.rows(discs, lib, playing)
        .into_iter()
        .map(|r| r.label)
        .collect()
}

#[test]
fn a_file_name_is_cleaned_into_a_title() {
    for (file, want) in [
        ("01 - Lose Yourself.flac", "Lose Yourself"),
        ("07. Clocks.mp3", "Clocks"),
        ("Adele - Skyfall.mp.mp3", "Adele - Skyfall"),
        (
            "3 Doors Down - Kryptonite (Official Video) (128kbit_AAC).aac",
            "3 Doors Down - Kryptonite",
        ),
        ("99 Red Balloons (128kbit_AAC).aac", "99 Red Balloons"),
        (
            "1985 (Radio Disney Version) (128kbit_AAC).aac",
            "1985 (Radio Disney Version)",
        ),
        ("Clocks.mp3", "Clocks"),
        ("(Intro).mp3", "(Intro)"),
    ] {
        assert_eq!(clean_name(file), want, "{file}");
    }
}

#[test]
fn a_track_is_named_by_its_tags_then_its_file_then_its_folder() {
    let tagged = named(
        "Abba Gold",
        false,
        "01.mp3",
        Some("Waterloo".into()),
        Some("ABBA".into()),
    );
    assert_eq!(
        (tagged.title.as_str(), tagged.artist.as_str()),
        ("Waterloo", "ABBA")
    );
    let by_file = named(
        "Jazz",
        false,
        "Nina Simone - Sinnerman (128kbit_AAC).aac",
        None,
        None,
    );
    assert_eq!(
        (by_file.title.as_str(), by_file.artist.as_str()),
        ("Sinnerman", "Nina Simone")
    );
    let by_folder = named(
        "Eminem - 2002 - The Eminem Show",
        false,
        "03 Business.mp3",
        None,
        None,
    );
    assert_eq!(
        (by_folder.title.as_str(), by_folder.artist.as_str()),
        ("Business", "Eminem")
    );
    let blank = named("Jazz", false, "Rain Window.aac", Some("  ".into()), None);
    assert_eq!(
        (blank.title.as_str(), blank.artist.as_str()),
        ("Rain Window", UNKNOWN_ARTIST)
    );
    // A playlist's name says nothing of who plays on it.
    let listed = named("Mix - Summer", true, "Song.mp3", None, None);
    assert_eq!(listed.artist, UNKNOWN_ARTIST);
}

#[test]
fn the_menu_opens_on_the_four_lists_and_now_playing_joins_them() {
    let (discs, lib) = library();
    let nav = Nav::default();
    assert_eq!(
        labels(&nav, &discs, &lib, None),
        ["Playlists", "Artists", "Albums", "Songs"]
    );
    let rows = nav.rows(&discs, &lib, None);
    let notes: Vec<&str> = rows.iter().map(|r| r.note.as_str()).collect();
    assert_eq!(notes, ["1 playlist", "4 artists", "2 albums", "6 songs"]);
    assert_eq!(
        labels(&nav, &discs, &lib, Some("Abba Gold"))[0],
        "Now playing"
    );
    assert_eq!(nav.title(&discs), "Music");
}

#[test]
fn songs_are_listed_by_title_and_one_plays_from_its_disc() {
    let (discs, lib) = library();
    let mut nav = Nav::default();
    nav.move_by(3, 4);
    assert_eq!(nav.enter(&discs, &lib, None), Go::Stay);
    assert_eq!(nav.level(), &Level::Songs);
    // "The Chain" sorts under C.
    assert_eq!(
        labels(&nav, &discs, &lib, None),
        [
            "Business",
            "The Chain",
            "Mystery",
            "SOS",
            "Waterloo",
            "White America"
        ]
    );
    nav.move_by(1, 6);
    assert_eq!(
        nav.enter(&discs, &lib, None),
        Go::Play {
            disc: "Road trip".into(),
            file: Some("x.mp3".into())
        }
    );
    assert_eq!(nav.counted(6), "6 songs");
}

#[test]
fn artists_lead_to_their_songs_and_the_unnamed_come_last() {
    let (discs, lib) = library();
    let mut nav = Nav::default();
    nav.move_by(1, 4);
    nav.enter(&discs, &lib, None);
    assert_eq!(
        labels(&nav, &discs, &lib, None),
        ["ABBA", "Eminem", "Fleetwood Mac", UNKNOWN_ARTIST]
    );
    nav.move_by(1, 4);
    nav.enter(&discs, &lib, None);
    assert_eq!(nav.level(), &Level::Artist("Eminem".into()));
    assert_eq!(nav.title(&discs), "Eminem");
    let rows = nav.rows(&discs, &lib, None);
    assert_eq!(rows[0].label, "Business");
    assert_eq!(rows[0].note, "The Eminem Show");
    assert_eq!(
        nav.enter(&discs, &lib, None),
        Go::Play {
            disc: "Eminem - 2002 - The Eminem Show".into(),
            file: Some("02.mp3".into())
        }
    );
}

#[test]
fn albums_and_playlists_open_their_tracks_in_disc_order_and_b_goes_back_up() {
    let (discs, lib) = library();
    let mut nav = Nav::default();
    nav.move_by(2, 4);
    nav.enter(&discs, &lib, None);
    assert_eq!(
        labels(&nav, &discs, &lib, None),
        ["Abba Gold", "The Eminem Show"]
    );
    nav.enter(&discs, &lib, None);
    assert_eq!(nav.title(&discs), "Abba Gold");
    assert_eq!(labels(&nav, &discs, &lib, None), ["Waterloo", "SOS"]);
    assert_eq!(nav.depth(), 3);
    assert!(nav.back());
    assert_eq!(nav.level(), &Level::Albums);
    assert!(nav.back());
    // The row left is the one come back to.
    assert_eq!((nav.level(), nav.cursor()), (&Level::Root, 2));
    assert!(!nav.back(), "the top of the menu has nowhere to go back to");
    nav.move_by(-2, 4);
    nav.enter(&discs, &lib, None);
    assert_eq!(labels(&nav, &discs, &lib, None), ["Road trip"]);
}

#[test]
fn an_album_just_plays_until_the_library_has_been_read() {
    let (discs, _) = library();
    let empty = Library::default();
    let mut nav = Nav::default();
    nav.move_by(2, 4);
    nav.enter(&discs, &empty, None);
    assert_eq!(
        nav.enter(&discs, &empty, None),
        Go::Play {
            disc: "Abba Gold".into(),
            file: None
        }
    );
    let mut nav = Nav::default();
    nav.move_by(3, 4);
    nav.enter(&discs, &empty, None);
    assert!(nav.rows(&discs, &empty, None).is_empty());
    assert_eq!(nav.enter(&discs, &empty, None), Go::Stay);
}

#[test]
fn now_playing_goes_back_to_the_disc_and_the_row_in_hand_stops_at_the_ends() {
    let (discs, lib) = library();
    let mut nav = Nav::default();
    assert_eq!(nav.enter(&discs, &lib, Some("Abba Gold")), Go::NowPlaying);
    nav.move_by(-5, 5);
    assert_eq!(nav.cursor(), 0);
    nav.move_by(50, 5);
    assert_eq!(nav.cursor(), 4);
    nav.settle(2);
    assert_eq!(nav.cursor(), 1);
}

fn card() -> (tempfile::TempDir, Vec<(String, PathBuf)>) {
    let d = tempfile::tempdir().unwrap();
    let album = d.path().join("Music/Abba Gold");
    std::fs::create_dir_all(&album).unwrap();
    for name in ["01 Waterloo.mp3", "02 SOS.mp3"] {
        std::fs::write(album.join(name), b"not really audio").unwrap();
    }
    let discs = vec![("Abba Gold".to_string(), album)];
    (d, discs)
}

#[test]
fn the_library_is_read_once_and_then_kept_until_a_file_changes() {
    let (d, discs) = card();
    let cache = d.path().join("Cache/Music");
    let opened = Cell::new(0);
    let tags = |p: &Path| {
        opened.set(opened.get() + 1);
        let waterloo = p.to_string_lossy().contains("Waterloo");
        (
            waterloo.then(|| "Waterloo (tagged)".to_string()),
            Some("ABBA".to_string()),
        )
    };
    let first = read_library(&cache, &discs, &tags);
    assert_eq!((first.len(), opened.get()), (2, 2));
    assert!(cache.join("index.tsv").is_file());
    let again = read_library(&cache, &discs, &tags);
    assert_eq!(opened.get(), 2, "an unchanged card was read afresh");
    let mut nav = Nav::default();
    nav.move_by(3, 4);
    let shown = [disc("Abba Gold", "Abba Gold", false)];
    nav.enter(&shown, &again, None);
    assert_eq!(
        labels(&nav, &shown, &again, None),
        ["SOS", "Waterloo (tagged)"]
    );
    // A file that has changed is opened again, and only that one.
    std::fs::write(discs[0].1.join("02 SOS.mp3"), b"a longer file than before").unwrap();
    read_library(&cache, &discs, &tags);
    assert_eq!(opened.get(), 3);
}

#[test]
fn a_song_on_the_card_twice_is_listed_once() {
    let discs = vec![
        disc("Linkin Park", "Linkin Park", false),
        disc("Road trip", "Road trip", true),
    ];
    let mut listed = track("Road trip", "crawling.mp3", "Crawling", "Linkin Park");
    listed.listed = true;
    let lib = Library::new(vec![
        track("Linkin Park", "Crawling.flac", "Crawling", "Linkin Park"),
        // A second copy of the same file beside the first, as a careless copy leaves.
        track(
            "Linkin Park",
            "Crawling 2.flac",
            "Crawling 2",
            "Linkin Park",
        ),
        track("Linkin Park", "Numb.flac", "Numb", "Linkin Park"),
        track("Linkin Park", "Numb (2).flac", "Numb (2)", "Linkin Park"),
        // A title that only ends in a number is not a copy of anything.
        track("Linkin Park", "Part 2.flac", "Part 2", "Linkin Park"),
        listed,
    ]);
    let mut nav = Nav::default();
    nav.move_by(3, 4);
    nav.enter(&discs, &lib, None);
    assert_eq!(
        labels(&nav, &discs, &lib, None),
        ["Crawling", "Numb", "Part 2"]
    );
    assert_eq!(lib.len(), 3);
    // The copy kept is the album's, so choosing the song plays the album.
    assert_eq!(
        nav.enter(&discs, &lib, None),
        Go::Play {
            disc: "Linkin Park".into(),
            file: Some("Crawling.flac".into())
        }
    );
    assert_eq!(lib.titles_of("Linkin Park"), ["Crawling", "Numb", "Part 2"]);
    // The playlist still lists what it names.
    assert_eq!(lib.titles_of("Road trip"), ["Crawling"]);
}
