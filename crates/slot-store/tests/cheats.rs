#![cfg(feature = "snes")]

use slot_store::{
    find_cheats, parse_cheats, read_cheat_set, write_cheat_set, Platform, MAX_CHEATS,
};

#[test]
fn a_retroarch_cheat_file_gives_each_cheat_its_words_and_code() {
    let text = r#"cheats = 2

cheat0_desc = "Infinite Health"
cheat0_code = "7E0DBF63"
cheat0_enable = false

cheat1_desc = "Max Money"
cheat1_code = "7E09C0FF"
cheat1_enable = true
"#;
    let cheats = parse_cheats(text.as_bytes());
    assert_eq!(cheats.len(), 2);
    assert_eq!(cheats[0].desc, "Infinite Health");
    assert_eq!(cheats[0].code, "7E0DBF63");
    assert!(!cheats[0].enabled);
    assert_eq!(cheats[1].desc, "Max Money");
    assert!(cheats[1].enabled);
}

#[test]
fn codes_joined_with_a_plus_are_one_cheat_of_several_lines() {
    let text = "cheat0_desc = \"Walk through walls\"\ncheat0_code = \" 83A1F6D4 + 83A1F6D5+ \"\n";
    let cheats = parse_cheats(text.as_bytes());
    assert_eq!(cheats.len(), 1);
    assert_eq!(cheats[0].code, "83A1F6D4+83A1F6D5");
}

#[test]
fn a_broken_file_gives_what_can_be_read_and_never_fails() {
    let text = "\u{feff}cheats = 9\nnonsense\ncheat0_desc = \"No code here\"\n\
                cheat1_code = \"AAAA-BBBB\"\ncheatx_code = \"1\"\ncheat2_desc = \"\"\ncheat2_code = \"CCCC\"\n\
                cheat3_code = \"\"\ncheat4_desc = \"Unclosed\ncheat4_code = \"DDDD\n";
    let cheats = parse_cheats(text.as_bytes());
    let descs: Vec<&str> = cheats.iter().map(|c| c.desc.as_str()).collect();
    assert_eq!(descs, ["Cheat 2", "Cheat 3", "Unclosed"]);
    assert_eq!(cheats[0].code, "AAAA-BBBB");
    assert!(parse_cheats(&[0xff, 0xfe, 0x00, b'=']).is_empty());
    assert!(parse_cheats(b"").is_empty());
}

#[test]
fn a_file_with_more_cheats_than_fit_a_page_keeps_them_in_order_up_to_a_limit() {
    let mut text = String::new();
    for n in 0..MAX_CHEATS + 20 {
        text.push_str(&format!(
            "cheat{n}_desc = \"Cheat number {n}\"\ncheat{n}_code = \"{n:08X}\"\n"
        ));
    }
    let cheats = parse_cheats(text.as_bytes());
    assert_eq!(cheats.len(), MAX_CHEATS);
    assert_eq!(cheats[0].desc, "Cheat number 0");
    assert_eq!(cheats[11].desc, "Cheat number 11");
    assert_eq!(
        cheats[MAX_CHEATS - 1].code,
        format!("{:08X}", MAX_CHEATS - 1)
    );
}

#[test]
fn the_cheat_file_is_found_by_the_games_name_in_any_case() {
    let d = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(d.path().join("Cheats/SNES")).expect("dir");
    std::fs::write(d.path().join("Cheats/SNES/Chrono Trigger.CHT"), "x").expect("write");
    let found = find_cheats(d.path(), Platform::Snes, "Chrono Trigger").expect("found");
    assert!(found.ends_with("Chrono Trigger.CHT"));
    assert!(find_cheats(d.path(), Platform::Snes, "Earthbound").is_none());
    assert!(find_cheats(d.path(), Platform::Gba, "Chrono Trigger").is_none());
}

#[test]
fn what_is_switched_on_is_kept_per_game_and_the_cheat_file_is_left_alone() {
    let d = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(d.path().join("Cheats/SNES")).expect("dir");
    let file = d.path().join("Cheats/SNES/Game.cht");
    std::fs::write(&file, "cheat0_code = \"1\"\n").expect("write");
    assert_eq!(read_cheat_set(d.path(), Platform::Snes, "Game"), None);
    let on = vec!["Health | max".to_string(), "100% money".to_string()];
    write_cheat_set(d.path(), Platform::Snes, "Game", &on).expect("write set");
    write_cheat_set(d.path(), Platform::Snes, "Other", &[]).expect("write other");
    assert_eq!(read_cheat_set(d.path(), Platform::Snes, "Game"), Some(on));
    assert_eq!(
        read_cheat_set(d.path(), Platform::Snes, "Other"),
        Some(Vec::new())
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("read"),
        "cheat0_code = \"1\"\n"
    );
}
