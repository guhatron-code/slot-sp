#![cfg(feature = "snes")]

use slot_store::{
    guide_mark_name, read_guide_marks, read_guide_spot, write_guide_marks, write_guide_spot,
    GuideMark, GuideSpot, MAX_GUIDE_MARKS,
};
use tempfile::tempdir;

fn mark(line: u32, name: &str) -> GuideMark {
    GuideMark {
        line,
        name: name.to_string(),
    }
}

fn lines(text: &[&str]) -> Vec<String> {
    text.iter().map(|s| s.to_string()).collect()
}

#[test]
fn bookmarks_come_back_as_they_were_written() {
    let d = tempdir().unwrap();
    let g = d.path().join("Guides/GBA/Emerald.txt");
    let marks = vec![mark(3, "1. Controls"), mark(900, "Odd | name, 100% done")];
    write_guide_marks(d.path(), &g, &marks).unwrap();
    assert_eq!(read_guide_marks(d.path(), &g), marks);
}

#[test]
fn each_guide_keeps_its_own_bookmarks() {
    let d = tempdir().unwrap();
    let a = d.path().join("Guides/GBA/Emerald.txt");
    let b = d.path().join("Guides/GB/Emerald.txt");
    write_guide_marks(d.path(), &a, &[mark(1, "one")]).unwrap();
    assert!(read_guide_marks(d.path(), &b).is_empty());
}

#[test]
fn a_file_with_only_a_reading_place_has_no_bookmarks() {
    let d = tempdir().unwrap();
    let g = d.path().join("Guides/GBA/Emerald.txt");
    let spot = GuideSpot {
        line: 40,
        col: 2,
        zoom: 3,
        wrap: true,
    };
    write_guide_spot(d.path(), &g, spot).unwrap();
    assert!(read_guide_marks(d.path(), &g).is_empty());
    assert_eq!(read_guide_spot(d.path(), &g), Some(spot));
}

#[test]
fn writing_bookmarks_leaves_the_reading_place_alone_and_the_other_way_round() {
    let d = tempdir().unwrap();
    let g = d.path().join("Guides/GBA/Emerald.txt");
    let spot = GuideSpot {
        line: 40,
        col: 2,
        zoom: 3,
        wrap: true,
    };
    write_guide_spot(d.path(), &g, spot).unwrap();
    write_guide_marks(d.path(), &g, &[mark(7, "Seven")]).unwrap();
    assert_eq!(read_guide_spot(d.path(), &g), Some(spot));
    let moved = GuideSpot { line: 41, ..spot };
    write_guide_spot(d.path(), &g, moved).unwrap();
    assert_eq!(read_guide_marks(d.path(), &g), [mark(7, "Seven")]);
}

#[test]
fn an_old_file_with_only_places_still_reads_and_takes_bookmarks() {
    let d = tempdir().unwrap();
    let g = d.path().join("Guides/GBA/Emerald.txt");
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(
        d.path().join("Config/guides.txt"),
        "GBA/Emerald.txt = 5 0 2 1\n",
    )
    .unwrap();
    let spot = GuideSpot {
        line: 5,
        col: 0,
        zoom: 2,
        wrap: true,
    };
    assert_eq!(read_guide_spot(d.path(), &g), Some(spot));
    write_guide_marks(d.path(), &g, &[mark(7, "Seven")]).unwrap();
    assert_eq!(read_guide_spot(d.path(), &g), Some(spot));
}

#[test]
fn the_single_place_reader_ignores_the_bookmark_line_in_the_file() {
    let d = tempdir().unwrap();
    let g = d.path().join("Guides/GBA/Emerald.txt");
    write_guide_marks(d.path(), &g, &[mark(7, "Seven")]).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/guides.txt")).unwrap();
    assert!(text.contains("Seven"));
    assert_eq!(read_guide_spot(d.path(), &g), None);
    assert_eq!(slot_store::ini::parse(&text).get("GBA/Emerald.txt"), None);
}

#[test]
fn removing_every_bookmark_drops_the_entry() {
    let d = tempdir().unwrap();
    let g = d.path().join("Guides/GBA/Emerald.txt");
    write_guide_marks(d.path(), &g, &[mark(7, "Seven")]).unwrap();
    write_guide_marks(d.path(), &g, &[]).unwrap();
    assert!(read_guide_marks(d.path(), &g).is_empty());
}

#[test]
fn no_more_than_twenty_bookmarks_are_kept() {
    let d = tempdir().unwrap();
    let g = d.path().join("Guides/GBA/Emerald.txt");
    let many: Vec<GuideMark> = (0..30).map(|i| mark(i, "x")).collect();
    write_guide_marks(d.path(), &g, &many).unwrap();
    assert_eq!(read_guide_marks(d.path(), &g).len(), MAX_GUIDE_MARKS);
    assert_eq!(MAX_GUIDE_MARKS, 20);
}

#[test]
fn a_bookmark_is_named_after_the_heading_above_it() {
    let text = lines(&[
        "intro text",
        "",
        "THE FIRST TOWN",
        "walk north",
        "talk to the man",
    ]);
    assert_eq!(guide_mark_name(&text, 4), "THE FIRST TOWN");
    assert_eq!(guide_mark_name(&text, 2), "THE FIRST TOWN");
}

#[test]
fn an_underlined_line_and_a_numbered_line_are_headings() {
    let text = lines(&[
        "Getting Started",
        "===============",
        "press start",
        "2.1 Gym Leaders",
        "beat them",
    ]);
    assert_eq!(guide_mark_name(&text, 2), "Getting Started");
    assert_eq!(guide_mark_name(&text, 4), "2.1 Gym Leaders");
}

#[test]
fn without_a_heading_the_first_forty_characters_name_it() {
    let long = "go north and then keep going north until the road ends at a gate";
    let text = lines(&["some words here", long]);
    let name = guide_mark_name(&text, 1);
    assert_eq!(name, &long[..40]);
    assert_eq!(guide_mark_name(&text, 0), "some words here");
}
