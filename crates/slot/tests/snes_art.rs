#![cfg(feature = "snes")]

mod common;

use std::sync::Mutex;

use slot::art::index::ArtIndex;
use slot::art::jobs::{fetch_missing_with, ArtEvent};
use slot::art::libretro::{candidates, is_png, pointed, thumb_name, url, BASE, BOXARTS, LOGOS};
use slot::art::make::Kind;
use slot::update::UpdateFail;
use slot_store::{scan, Platform};

fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = rgb.repeat((w * h) as usize);
    e.write_header().unwrap().write_image_data(&data).unwrap();
    out
}

#[test]
fn a_games_file_name_is_its_picture_name_with_awkward_characters_swapped() {
    assert_eq!(thumb_name("ActRaiser (USA)"), "ActRaiser (USA)");
    assert_eq!(
        thumb_name("Lufia & The Fortress: \"Doom\"? <2>"),
        "Lufia _ The Fortress_ _Doom__ _2_"
    );
    assert_eq!(
        url(BOXARTS, "Super Mario World 2 - Yoshi's Island (USA)"),
        format!("{BASE}Named_Boxarts/Super%20Mario%20World%202%20-%20Yoshi%27s%20Island%20%28USA%29.png")
    );
    assert_eq!(
        candidates("Super Mario World 2 - Yoshi's Island (USA) (Rev 1)"),
        [
            "Super Mario World 2 - Yoshi's Island (USA) (Rev 1)",
            "Super Mario World 2 - Yoshi's Island (USA)"
        ]
    );
    assert_eq!(candidates("ActRaiser (USA)"), ["ActRaiser (USA)"]);
    assert_eq!(candidates("Plain Name"), ["Plain Name"]);
    assert_eq!(
        candidates("Bahamut Lagoon (Japan) [T-En by Tom & Near v1.2]"),
        [
            "Bahamut Lagoon (Japan) [T-En by Tom _ Near v1.2]",
            "Bahamut Lagoon (Japan)"
        ]
    );
    assert_eq!(
        candidates("Tactics Ogre (Japan) (Rev 2) [T-En by AG v1.00b] [n]"),
        [
            "Tactics Ogre (Japan) (Rev 2) [T-En by AG v1.00b] [n]",
            "Tactics Ogre (Japan) (Rev 2)",
            "Tactics Ogre (Japan)"
        ]
    );
    assert_eq!(candidates("[only notes]"), ["[only notes]"]);
    assert_eq!(candidates(""), [""]);
}

#[test]
fn a_pointer_file_names_one_picture_and_nothing_else_is_taken_for_one() {
    assert_eq!(
        pointed(b"ActRaiser (USA, Europe).png"),
        Some("ActRaiser (USA, Europe)".into())
    );
    assert_eq!(pointed(b"  Game.png\n"), Some("Game".into()));
    assert_eq!(pointed(b"../../etc/passwd.png"), None);
    assert_eq!(pointed(b"404: Not Found"), None);
    assert_eq!(pointed(b".png"), None);
    assert_eq!(pointed(&[0xff, 0xfe, 0x00]), None);
    assert_eq!(pointed(&vec![b'a'; 4000]), None);
    let real = png(4, 4, [1, 2, 3]);
    assert!(is_png(&real));
    assert_eq!(pointed(&real), None);
    assert!(!is_png(b"<html>"));
}

#[test]
fn fetch_art_labels_snes_games_from_the_collection_and_passes_over_the_rest() {
    let d = common::tmp_root_with_carts(&[]);
    let dir = d.path().join("Games/SNES");
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "ActRaiser (USA)",
        "Yoshi (USA) (Rev 1)",
        "Homebrew Thing",
        "Broken (USA)",
    ] {
        std::fs::write(dir.join(format!("{name}.sfc")), vec![0u8; 0x200]).unwrap();
    }
    let asked: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let fetch = |u: &str| -> Result<Vec<u8>, UpdateFail> {
        asked.lock().unwrap().push(u.to_string());
        if u == url(BOXARTS, "ActRaiser (USA)") {
            return Ok(png(512, 364, [200, 40, 40]));
        }
        // The exact name is missing, the name without its revision is a pointer, and that leads to a picture.
        if u == url(BOXARTS, "Yoshi (USA)") {
            return Ok(b"Yoshi (USA, Europe).png".to_vec());
        }
        if u == url(BOXARTS, "Yoshi (USA, Europe)") {
            return Ok(png(512, 364, [40, 200, 40]));
        }
        if u == url(BOXARTS, "Broken (USA)") {
            return Ok(b"<html>not a picture</html>".to_vec());
        }
        Err(UpdateFail::Download)
    };
    let index = ArtIndex::parse("{}").unwrap();
    let mut events = Vec::new();
    fetch_missing_with(d.path(), Kind::Real, &index, &fetch, &|| false, &mut |e| {
        events.push(e)
    });

    let landed: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            ArtEvent::Landed { stem, platform, .. } => {
                assert_eq!(*platform, Platform::Snes);
                Some(stem.as_str())
            }
            _ => None,
        })
        .collect();
    let mut sorted = landed.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ["ActRaiser (USA)", "Yoshi (USA) (Rev 1)"]);
    assert!(
        matches!(events.last(), Some(ArtEvent::Done { landed: 2, missed }) if missed.len() == 2),
        "{:?}",
        events.last()
    );
    let carts = scan(d.path()).unwrap();
    for cart in &carts {
        let labelled = ["ActRaiser (USA)", "Yoshi (USA) (Rev 1)"].contains(&cart.stem.as_str());
        assert_eq!(cart.label.is_some(), labelled, "{}", cart.stem);
    }
    let label = d.path().join("Labels/SNES/ActRaiser (USA).png");
    let (rgba, w, h) = slot_ui::decode_png(&label).expect("the label is not a picture");
    assert!(
        w as f32 / h as f32 > 2.0,
        "the label is {w}x{h}, not the cart label's wide shape"
    );
    let mid = ((h / 2 * w + w / 2) * 4) as usize;
    assert!(
        rgba[mid] > 150 && rgba[mid + 1] < 90,
        "the label is not the box's picture"
    );
    let asked = asked.lock().unwrap();
    assert!(
        asked.iter().all(|u| u.starts_with(BASE)),
        "a SNES game was asked of another server: {asked:?}"
    );
    assert!(
        asked.iter().any(|u| u.contains(LOGOS)),
        "the logo was never tried for a game with no box"
    );
}

#[test]
fn a_lost_connection_stops_the_run_and_says_so() {
    let d = common::tmp_root_with_carts(&[]);
    let dir = d.path().join("Games/SNES");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ActRaiser (USA).sfc"), vec![0u8; 0x200]).unwrap();
    let index = ArtIndex::parse("{}").unwrap();
    let mut events = Vec::new();
    fetch_missing_with(
        d.path(),
        Kind::Real,
        &index,
        &|_| Err(UpdateFail::Offline),
        &|| false,
        &mut |e| events.push(e),
    );
    assert!(
        matches!(events.last(), Some(ArtEvent::Failed(UpdateFail::Offline))),
        "{:?}",
        events.last()
    );
    assert!(scan(d.path()).unwrap().iter().all(|c| c.label.is_none()));
}
