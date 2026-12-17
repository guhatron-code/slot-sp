#![cfg(feature = "home")]

use std::collections::HashMap;

use slot::blurb::{
    blurbs, box_art, normalize_title, trim_synopsis, without_article, write_blurbs, Blurb,
};
use slot_store::Platform;

fn blurb(text: &str) -> Blurb {
    Blurb {
        year: "1994".into(),
        genre: "Action; Adventure".into(),
        developer: "Capcom".into(),
        text: text.into(),
    }
}

#[test]
fn blurbs_survive_a_round_trip_sorted_by_stem() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = HashMap::new();
    all.insert("Zed (USA)".to_string(), blurb("Last."));
    all.insert("Alpha (USA)".to_string(), blurb("First one."));
    write_blurbs(dir.path(), Platform::Gba, &all).unwrap();
    assert_eq!(blurbs(dir.path(), Platform::Gba), all);
    let text = std::fs::read_to_string(dir.path().join("Synopsis").join("GBA.tsv")).unwrap();
    let stems: Vec<&str> = text
        .lines()
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    assert_eq!(stems, ["Alpha (USA)", "Zed (USA)"]);
    assert!(blurbs(dir.path(), Platform::Gb).is_empty());
}

#[test]
fn a_missing_file_is_an_empty_map() {
    let dir = tempfile::tempdir().unwrap();
    assert!(blurbs(dir.path(), Platform::Gba).is_empty());
}

#[test]
fn an_unreadable_file_is_an_empty_map() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Synopsis").join("GBA.tsv")).unwrap();
    assert!(blurbs(dir.path(), Platform::Gba).is_empty());
}

#[test]
fn malformed_lines_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Synopsis")).unwrap();
    std::fs::write(
        dir.path().join("Synopsis").join("GBC.tsv"),
        "Good (USA)\t1999\tRPG\tGame Freak\tA story.\n\
         too\tfew\tfields\n\
         \n\
         a\tb\tc\td\te\tf\n\
         \t1999\tRPG\tNobody\tNo stem.\n\
         Windows (USA)\t2000\tPuzzle\tNintendo\tCrlf ends.\r\n",
    )
    .unwrap();
    let got = blurbs(dir.path(), Platform::Gbc);
    assert_eq!(got.len(), 2);
    assert_eq!(got["Good (USA)"].developer, "Game Freak");
    assert_eq!(got["Windows (USA)"].text, "Crlf ends.");
}

#[test]
fn tabs_and_newlines_in_fields_become_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let mut all = HashMap::new();
    all.insert(
        "Messy".to_string(),
        Blurb {
            year: "19\t94".into(),
            genre: "Action\nAdventure".into(),
            developer: "Cap\r\ncom".into(),
            text: "One.\n\nTwo.\tThree.".into(),
        },
    );
    write_blurbs(dir.path(), Platform::Gb, &all).unwrap();
    let text = std::fs::read_to_string(dir.path().join("Synopsis").join("GB.tsv")).unwrap();
    assert_eq!(text.lines().count(), 1);
    assert_eq!(text.lines().next().unwrap().split('\t').count(), 5);
    let got = &blurbs(dir.path(), Platform::Gb)["Messy"];
    assert_eq!(got.year, "19 94");
    assert_eq!(got.genre, "Action Adventure");
    assert_eq!(got.developer, "Cap  com");
    assert_eq!(got.text, "One.  Two. Three.");
}

#[test]
fn box_art_finds_only_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(box_art(dir.path(), Platform::Gba, "Game (USA)"), None);
    let folder = dir.path().join("Boxart").join("GBA");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Game (USA).png"), b"x").unwrap();
    assert_eq!(
        box_art(dir.path(), Platform::Gba, "Game (USA)"),
        Some(folder.join("Game (USA).png"))
    );
    assert_eq!(box_art(dir.path(), Platform::Gb, "Game (USA)"), None);
    std::fs::create_dir_all(folder.join("Folder.png")).unwrap();
    assert_eq!(box_art(dir.path(), Platform::Gba, "Folder"), None);
}

#[test]
fn titles_are_matched_across_naming_styles() {
    let from_file = normalize_title("Legend of Zelda, The - A Link to the Past (USA)");
    let from_database = normalize_title("The Legend of Zelda: A Link to the Past");
    assert_eq!(from_file, "the legend of zelda a link to the past");
    assert_eq!(from_file, from_database);
    assert_eq!(
        normalize_title("Super Metroid (Japan, USA) (En,Ja)"),
        "super metroid"
    );
    assert_eq!(
        normalize_title("Pokemon - Crystal Version [T-En by Someone v1.0]"),
        "pokemon crystal version"
    );
    assert_eq!(
        normalize_title("Adventures of Lolo, The"),
        "the adventures of lolo"
    );
    assert_eq!(
        normalize_title("Yoshi's Island"),
        normalize_title("Yoshis Island")
    );
    assert_eq!(
        normalize_title("Tom & Jerry"),
        normalize_title("Tom and Jerry")
    );
    assert_eq!(normalize_title("  (Only Notes)  "), "");
}

#[test]
fn a_leading_article_can_be_dropped_for_a_second_try() {
    assert_eq!(without_article("the legend of zelda"), "legend of zelda");
    assert_eq!(without_article("a bug's life"), "bug's life");
    assert_eq!(without_article("another world"), "another world");
}

#[test]
fn synopses_are_cut_at_a_sentence_end_when_there_is_one() {
    assert_eq!(trim_synopsis("  Short\n text. ", 600), "Short text.");
    let long = format!(
        "{} {}",
        "The first sentence is a fairly long one.",
        "word ".repeat(200)
    );
    let cut = trim_synopsis(&long, 100);
    assert_eq!(cut, "The first sentence is a fairly long one.");
    let sentences = "It begins. ".repeat(100);
    let cut = trim_synopsis(&sentences, 600);
    assert!(cut.chars().count() <= 600);
    assert!(cut.ends_with("It begins."));
    let run = "word ".repeat(300);
    let cut = trim_synopsis(&run, 600);
    assert!(cut.chars().count() <= 600);
    assert!(cut.ends_with("word..."));
}
