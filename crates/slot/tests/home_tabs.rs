#![cfg(all(feature = "snes", feature = "home"))]

mod common;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::{App, Phase};
use slot::home::{render, tile_rect, Again, Dir, Game, HomeData, Tile};
use slot::tabs::{self, Tab, TabRow, TABS_H};
use slot_input::{Action, Btn};
use slot_store::{format_stamp, write_slot_state, Core, Platform, Recent, SlotState, StateRing};
use slot_ui::QuickRow;

const INK: [u8; 3] = [0xF6, 0xF4, 0xEF];
const PANEL: [u8; 3] = [0x1D, 0x1E, 0x25];

fn game(stem: &str) -> Game {
    Game {
        platform: Platform::Gba,
        stem: stem.into(),
        title: stem.into(),
    }
}

fn data(again: usize, album: bool, games: usize) -> HomeData {
    HomeData {
        last: Some((game("Metroid Fusion"), None, 6 * 3600)),
        last_note: "Game Boy Advance · 6 h 00 m played".into(),
        again: (0..again)
            .map(|i| Again {
                game: game(&format!("Game {i}")),
                picture: None,
                note: "Saved yesterday".into(),
            })
            .collect(),
        album: album.then(|| (game("Abba Gold"), None)),
        games,
        week: Some(("4.5 h this week".into(), "6 days in a row".into())),
        tabs: Some(TabRow::new(
            &tabs::tabs(&[Platform::Gba, Platform::Gbc], true),
            Some(0),
        )),
        ..HomeData::default()
    }
}

fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

fn write_png(name: &str, px: &[u8], w: u32, h: u32) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn picture(path: &std::path::Path, w: u32, h: u32, rgb: [u8; 3]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let body: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    e.write_header().unwrap().write_image_data(&body).unwrap();
}

/// A short silent disc, enough for the card to have Music.
fn disc(root: &std::path::Path, name: &str) {
    let dir = root.join("Music").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let data = vec![0u8; 44_100 * 4 / 10];
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for v in [16u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&44_100u32.to_le_bytes());
    out.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::write(dir.join("01.wav"), out).unwrap();
}

/// A card of Game Boy Advance games, the first `played` of them played newest first, shown as lists.
fn card(stems: &[&str], played: usize) -> tempfile::TempDir {
    let d = tmp_root_with_carts(stems);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            recents: stems
                .iter()
                .take(played)
                .map(|stem| Recent {
                    platform: Platform::Gba,
                    stem: stem.to_string(),
                })
                .collect(),
            ..SlotState::default()
        },
    )
    .unwrap();
    slot_store::ini::write(d.path(), "Config/look.txt", "shelf", "list").unwrap();
    d
}

/// The suite is run with Home turned off; these start on Home.
fn boot(root: &std::path::Path) -> App {
    std::env::remove_var("SLOT_NO_HOME");
    App::boot(root)
}

fn press(a: &mut App, action: Action) {
    a.apply(action);
    for _ in 0..4 {
        a.update(1.0 / 60.0);
    }
}

fn tap(a: &mut App, b: Btn) {
    press(a, Action::GbaDown(b));
    press(a, Action::GbaUp(b));
}

fn shown(a: &App) -> (Vec<String>, Option<usize>) {
    let row = a.tabs_shown().expect("no row of tabs");
    (row.names, row.lit)
}

#[test]
fn the_tabs_are_home_each_console_with_games_music_with_discs_and_settings() {
    assert_eq!(
        tabs::tabs(&[Platform::Gba, Platform::Gb], false),
        [
            Tab::Home,
            Tab::Console(Platform::Gba),
            Tab::Console(Platform::Gb),
            Tab::Settings
        ]
    );
    let names: Vec<&str> = tabs::tabs(&[Platform::Gba, Platform::Gbc, Platform::Snes], true)
        .iter()
        .map(|t| t.name())
        .collect();
    assert_eq!(names, ["Home", "GBA", "GBC", "SNES", "Music", "Settings"]);

    // A card with no Game Boy Color or Super Nintendo games and no discs has no tabs for them.
    let d = card(&["Fusion", "Emerald"], 0);
    write_gb_cart(&d, "Tetris", "TETRIS");
    let a = boot(d.path());
    assert_eq!(shown(&a).0, ["Home", "GBA", "GB", "Settings"]);
    disc(d.path(), "Abba Gold");
    let a = boot(d.path());
    assert_eq!(shown(&a).0, ["Home", "GBA", "GB", "Music", "Settings"]);

    // The cart shelf has no tabs.
    slot_store::ini::write(d.path(), "Config/look.txt", "shelf", "carts").unwrap();
    assert!(boot(d.path()).tabs_shown().is_none());
}

#[test]
fn the_shoulders_step_one_tab_at_a_time_and_stop_at_either_end() {
    let d = card(&["Fusion", "Emerald"], 2);
    write_gb_cart(&d, "Tetris", "TETRIS");
    let mut a = boot(d.path());
    assert!(a.home_open());
    assert_eq!(shown(&a).1, Some(0), "Home is not lit on Home");
    press(&mut a, Action::PreviousShelf);
    assert!(a.home_open(), "the left shoulder went past Home");

    press(&mut a, Action::NextShelf);
    assert!(!a.home_open());
    assert_eq!(shown(&a).1, Some(1));
    assert_eq!(a.selected_cart().map(|c| c.platform), Some(Platform::Gba));
    press(&mut a, Action::NextShelf);
    assert_eq!(shown(&a).1, Some(2));
    assert_eq!(a.selected_cart().map(|c| c.platform), Some(Platform::Gb));

    // Settings is the last tab: its menu's first page, with the row lit at its end.
    press(&mut a, Action::NextShelf);
    assert!(
        matches!(a.phase(), Phase::QuickMenu { row } if *row == QuickRow::MAIN[0]),
        "{:?}",
        a.phase()
    );
    assert_eq!(shown(&a).1, Some(3));
    assert!(
        a.home_page().is_some(),
        "no picture of the row over the menu"
    );
    tap(&mut a, Btn::R1);
    assert!(
        matches!(a.phase(), Phase::QuickMenu { .. }),
        "R went past Settings"
    );
    tap(&mut a, Btn::L1);
    assert!(matches!(a.phase(), Phase::Shelf));
    assert_eq!(shown(&a).1, Some(2), "L did not go back to the tab before");

    // And back to Home, a tab at a time.
    press(&mut a, Action::PreviousShelf);
    press(&mut a, Action::PreviousShelf);
    assert!(a.home_open());
}

#[test]
fn menu_still_opens_and_closes_settings_and_without_the_row() {
    let d = card(&["Fusion", "Emerald"], 2);
    let mut a = boot(d.path());
    press(&mut a, Action::NextShelf);
    press(&mut a, Action::NextShelf);
    assert!(matches!(a.phase(), Phase::QuickMenu { .. }));
    press(&mut a, Action::QuickMenu);
    assert!(matches!(a.phase(), Phase::Shelf), "Menu did not close it");
    press(&mut a, Action::QuickMenu);
    assert!(matches!(a.phase(), Phase::QuickMenu { .. }));
    assert_eq!(
        shown(&a).1,
        Some(1),
        "Settings opened with Menu is lit as a tab"
    );
    assert!(
        a.home_page().is_none(),
        "the row is laid over settings opened with Menu"
    );
    // L on settings opened with Menu is the menu's, not the row's.
    tap(&mut a, Btn::L1);
    assert!(matches!(a.phase(), Phase::QuickMenu { .. }));
    press(&mut a, Action::QuickMenu);
    assert!(matches!(a.phase(), Phase::Shelf));
}

#[test]
fn the_highlight_moves_by_where_the_tiles_are() {
    let d = data(3, true, 9);
    assert_eq!(
        d.tiles(),
        [
            Tile::Continue,
            Tile::Recent(0),
            Tile::Recent(1),
            Tile::Recent(2),
            Tile::Random,
            Tile::Album,
            Tile::Play
        ]
    );
    assert_eq!(d.first(), Some(Tile::Continue));
    let moves = [
        (Tile::Continue, Dir::Up, Tile::Continue),
        (Tile::Continue, Dir::Left, Tile::Continue),
        (Tile::Continue, Dir::Right, Tile::Recent(0)),
        (Tile::Continue, Dir::Down, Tile::Random),
        (Tile::Recent(0), Dir::Up, Tile::Recent(0)),
        (Tile::Recent(0), Dir::Right, Tile::Recent(0)),
        (Tile::Recent(0), Dir::Down, Tile::Recent(1)),
        (Tile::Recent(1), Dir::Down, Tile::Recent(2)),
        (Tile::Recent(1), Dir::Left, Tile::Continue),
        (Tile::Recent(2), Dir::Up, Tile::Recent(1)),
        (Tile::Recent(2), Dir::Down, Tile::Play),
        (Tile::Random, Dir::Right, Tile::Album),
        (Tile::Random, Dir::Left, Tile::Random),
        (Tile::Random, Dir::Down, Tile::Random),
        (Tile::Random, Dir::Up, Tile::Continue),
        (Tile::Album, Dir::Up, Tile::Continue),
        (Tile::Album, Dir::Right, Tile::Play),
        (Tile::Play, Dir::Left, Tile::Album),
        (Tile::Play, Dir::Right, Tile::Play),
        (Tile::Play, Dir::Up, Tile::Recent(2)),
    ];
    for (from, dir, to) in moves {
        assert_eq!(d.step(from, dir), to, "{from:?} {dir:?}");
    }
    // With nothing beside Continue and no album, the moves close up.
    let few = data(0, false, 9);
    assert_eq!(few.step(Tile::Continue, Dir::Right), Tile::Continue);
    assert_eq!(few.step(Tile::Random, Dir::Right), Tile::Play);
    assert_eq!(few.step(Tile::Play, Dir::Up), Tile::Continue);
}

#[test]
fn the_tiles_stand_where_the_design_puts_them() {
    let d = data(3, true, 9);
    let rect = |t: Tile| tile_rect(&d, t, 720, 480).unwrap();
    assert_eq!(TABS_H, 35);
    assert_eq!(rect(Tile::Continue), (16, 47, 515, 300));
    // The games beside it are smaller copies of it, the same shape, filling its height.
    for i in 0..3 {
        let (x, _, w, h) = rect(Tile::Recent(i));
        assert_eq!((x, w), (541, 163));
        assert!((94..=96).contains(&h), "{h}");
        let shape = w as f32 / h as f32;
        assert!((shape - 515.0 / 300.0).abs() < 0.03, "{shape}");
    }
    assert_eq!(rect(Tile::Recent(0)).1, 47);
    let (_, y2, _, h2) = rect(Tile::Recent(2));
    assert_eq!(y2 + h2, 347);
    // The strip fills down to 12 above the status bar.
    let strip = [Tile::Random, Tile::Album, Tile::Play].map(rect);
    for (x, y, w, h) in strip {
        assert_eq!((y, y + h), (357, 480 - 32 - 12));
        assert!(w >= 222);
        assert!(x >= 16 && x + w <= 704);
    }
    assert_eq!(strip[2].0 + strip[2].2, 704);
    // Without the row of tabs, as with the cart shelf, everything rises and the strip grows.
    let mut bare = data(3, true, 9);
    bare.tabs = None;
    assert_eq!(
        tile_rect(&bare, Tile::Continue, 720, 480),
        Some((16, 16, 515, 300))
    );
}

#[test]
fn the_page_draws_the_row_the_ring_and_the_bar_at_both_widths() {
    let d = data(3, true, 212);
    for w in [720u32, 640] {
        let px = render(&d, Some(Tile::Continue), w, 480);
        write_png(&format!("home-{w}"), &px, w, 480);
        assert_eq!(px.len(), (w * 480 * 4) as usize);
        // The hairline under the tabs, and the lit tab's line.
        assert_eq!(at(&px, w, w / 2, 34), [0x23, 0x24, 0x2C]);
        assert_eq!(at(&px, w, 20, 33), INK, "Home's tab is not marked");
        let (x, y, cw, _) = tile_rect(&d, Tile::Continue, w, 480).unwrap();
        assert_eq!(at(&px, w, x + cw / 2, y - 1), INK, "no ring round Continue");
        // Nothing runs over the row or into the status bar.
        let (_, sy, _, sh) = tile_rect(&d, Tile::Play, w, 480).unwrap();
        assert!(sy + sh <= 480 - 32 - 12);
        assert!(y >= TABS_H + 12);
    }
    let on_play = render(&d, Some(Tile::Play), 720, 480);
    write_png("home-on-play", &on_play, 720, 480);
    let (x, y, w, _) = tile_rect(&d, Tile::Play, 720, 480).unwrap();
    assert_eq!(at(&on_play, 720, x + w / 2, y - 1), INK);
}

#[test]
fn a_name_too_long_for_its_card_ends_short_of_the_edge() {
    let mut d = data(3, true, 9);
    d.again[0].game.title = "The Legend of Zelda: The Minish Cap and Four Swords".into();
    let px = render(&d, None, 720, 480);
    write_png("home-long-name", &px, 720, 480);
    let (x, y, w, h) = tile_rect(&d, Tile::Recent(0), 720, 480).unwrap();
    let band = (y + h - 48)..(y + h - 26);
    let inked = |xs: std::ops::Range<u32>| {
        xs.flat_map(|xx| band.clone().map(move |yy| (xx, yy)))
            .filter(|&(xx, yy)| at(&px, 720, xx, yy).iter().all(|c| *c > 0xC0))
            .count()
    };
    assert!(inked(x + w - 40..x + w - 10) > 10, "the name stops early");
    assert_eq!(inked(x + w - 9..x + w), 0, "the name runs to the edge");
}

/// Where Continue's picture shows clear of the darkening: near its top left.
fn continue_colour(a: &App) -> [u8; 3] {
    let (_, page, w, _) = a.home_page().unwrap();
    at(page, w, 16 + 20, 47 + 20)
}

#[test]
fn a_picture_is_found_in_the_order_thumb_save_box_art_label() {
    let d = card(&["Fusion", "Emerald"], 2);
    let root = d.path();
    let thumb = root.join("Thumbs/GBA/Fusion.png");
    let boxart = root.join("Boxart/GBA/Fusion.png");
    let label = root.join("Labels/GBA/Fusion.png");
    picture(&thumb, 515, 300, [0xC0, 0x20, 0x20]);
    picture(&boxart, 60, 90, [0x20, 0x20, 0xC0]);
    picture(&label, 120, 80, [0xC0, 0xC0, 0x20]);
    let ring = StateRing::new(root, Platform::Gba, Core::Mgba, "Fusion");
    let shot = slot::thumb::png(&[0x20, 0xC0, 0x20, 0xFF].repeat(240 * 160), 240, 160).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    ring.push(b"state", &shot, &format_stamp(now - 7200))
        .unwrap();

    assert_eq!(continue_colour(&boot(root)), [0xC0, 0x20, 0x20]);
    std::fs::remove_file(&thumb).unwrap();
    let green = continue_colour(&boot(root));
    assert!(green[1] > 0xA0 && green[0] < 0x60, "{green:?}");
    for entry in ring.list().unwrap() {
        std::fs::remove_file(&entry.thumb).unwrap();
    }
    assert_eq!(continue_colour(&boot(root)), [0x20, 0x20, 0xC0]);
    std::fs::remove_file(&boxart).unwrap();
    assert_eq!(continue_colour(&boot(root)), [0xC0, 0xC0, 0x20]);
    std::fs::remove_file(&label).unwrap();
    assert_eq!(continue_colour(&boot(root)), PANEL);
}

#[test]
fn up_to_three_recent_games_stand_beside_continue_newest_first() {
    let stems = ["Fusion", "Emerald", "Zero", "Wars", "Sun"];
    for (played, cards) in [(5usize, 3usize), (4, 3), (3, 2), (2, 1), (1, 0)] {
        let d = card(&stems, played);
        let mut a = boot(d.path());
        assert_eq!(a.home_cursor(), Some(Tile::Continue));
        tap(&mut a, Btn::Right);
        let mut seen = Vec::new();
        while let Some(Tile::Recent(i)) = a.home_cursor() {
            seen.push(i);
            tap(&mut a, Btn::Down);
            if seen.len() > 4 {
                break;
            }
        }
        assert_eq!(seen, (0..cards).collect::<Vec<_>>(), "{played} played");
        let after = if cards == 0 {
            Tile::Continue
        } else {
            Tile::Play
        };
        assert_eq!(a.home_cursor(), Some(after));
    }
    // A card puts its game in, as Continue does: the first is the game played before the last.
    let d = card(&stems, 3);
    let mut a = boot(d.path());
    tap(&mut a, Btn::Right);
    tap(&mut a, Btn::A);
    assert!(!a.home_open());
    assert!(
        matches!(a.phase(), Phase::Inserting { cart, .. } if cart == "Emerald"),
        "{:?}",
        a.phase()
    );
}

#[test]
fn with_nothing_played_there_are_no_cards_and_the_play_tile_opens_your_play() {
    let d = card(&["Fusion", "Emerald"], 0);
    let mut a = boot(d.path());
    assert!(a.home_open());
    assert_eq!(a.home_cursor(), Some(Tile::Random));
    tap(&mut a, Btn::Right);
    assert_eq!(a.home_cursor(), Some(Tile::Play));
    tap(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::YourPlay), "{:?}", a.phase());
    tap(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Shelf));
    assert!(a.home_open(), "B did not go back Home");
}
