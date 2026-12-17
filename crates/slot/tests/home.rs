#![cfg(feature = "home")]
// The personal build lays Home out anew, so the old layout's tests and their helpers stand down there.
#![cfg_attr(feature = "geist", allow(unused_imports, dead_code))]

mod common;

use common::{tmp_root_with_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot::home::{age, render, Dir, Game, HomeData, Save, Tile};
use slot::playtime::{spoken, PlayTime};
use slot_input::{Action, Btn};
use slot_store::{format_stamp, write_slot_state, Core, Platform, Recent, SlotState, StateRing};

const NOW: i64 = 1_790_784_000;

fn game(stem: &str) -> Game {
    Game {
        platform: Platform::Gba,
        stem: stem.into(),
        title: stem.into(),
    }
}

fn data(last: bool, recents: usize, saves: usize, album: bool, games: usize) -> HomeData {
    let face = || slot_ui::CartFace {
        rgba: vec![200; 16 * 12 * 4],
        w: 16,
        h: 12,
    };
    HomeData {
        last: last.then(|| (game("Emerald"), None, 3 * 3600 + 5 * 60)),
        recents: (0..recents)
            .map(|i| (game(&format!("R{i}")), face()))
            .collect(),
        recents_all: Vec::new(),
        last_art: None,
        recents_art: Vec::new(),
        saves: (0..saves)
            .map(|i| Save {
                game: game(&format!("S{i}")),
                state: "x.state".into(),
                thumb: "x.png".into(),
                age: "2h ago".into(),
            })
            .collect(),
        album: album.then(|| (game("Blue"), None)),
        games,
        played_secs: 31 * 3600,
        packed: None,
        pick: None,
        ..HomeData::default()
    }
}

/// The suite is run with Home turned off so that stock slot's tests start on the shelf; these start on Home.
fn boot(root: &std::path::Path) -> App {
    std::env::remove_var("SLOT_NO_HOME");
    App::boot(root)
}

fn picture(dir: &std::path::Path, name: &str, w: u32, h: u32, rgb: [u8; 3]) -> std::path::PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let body: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    e.write_header().unwrap().write_image_data(&body).unwrap();
    path
}

/// The personal build lays Home out anew; `home_plain` covers its tiles and moves.
#[cfg(not(feature = "geist"))]
#[test]
fn box_art_and_the_album_cover_fill_their_tiles() {
    let d = tempfile::tempdir().unwrap();
    // A tall box, a wide label and a square cover: none has its tile's shape.
    let tall = picture(d.path(), "box.png", 60, 90, [0x30, 0x90, 0x40]);
    let wide = picture(d.path(), "label.png", 120, 40, [0x90, 0x30, 0x40]);
    let cover = picture(d.path(), "cover.png", 80, 80, [0x30, 0x40, 0x90]);
    let px_at = |px: &[u8], x: u32, y: u32| {
        let i = ((y * 720 + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    };
    let mut with = data(true, 2, 0, true, 4);
    with.last_art = Some(tall.clone());
    with.recents_art = vec![Some(tall), Some(wide)];
    with.album = Some((game("Blue"), Some(cover)));
    let px = render(&with, None, 720, 480);
    // The four corners of each tile's top band, inside its rounded corners and above the darkening.
    type Tiled = ((u32, u32, u32, u32), [u8; 3]);
    let tiles: [Tiled; 4] = [
        ((16, 16, 427, 274), [0x30, 0x90, 0x40]),
        ((453, 16, 251, 132), [0x30, 0x90, 0x40]),
        ((453, 158, 251, 132), [0x90, 0x30, 0x40]),
        ((16, 300, 222, 140), [0x30, 0x40, 0x90]),
    ];
    for ((x, y, w, h), want) in tiles {
        for (sx, sy) in [
            (x + 8, y + 8),
            (x + w - 9, y + 8),
            (x + 8, y + h / 4),
            (x + w - 9, y + h / 4),
        ] {
            assert_eq!(
                px_at(&px, sx, sy),
                want,
                "the picture does not reach ({sx},{sy})"
            );
        }
    }
    // With no picture a recent game still shows its cart, set inside the tile.
    let bare = render(&data(true, 2, 0, true, 4), None, 720, 480);
    assert_ne!(px_at(&bare, 453 + 8, 16 + 8), [0x30, 0x90, 0x40]);
    let (corner, middle) = (
        px_at(&bare, 453 + 8, 16 + 8),
        px_at(&bare, 453 + 125, 16 + 40),
    );
    assert_ne!(
        middle, corner,
        "no cart in the middle of a tile with no picture"
    );
}

#[test]
fn an_age_reads_in_the_largest_unit_that_fits() {
    assert_eq!(age(1000, 1000), "now");
    assert_eq!(
        age(1000, 2000),
        "now",
        "a save from the future is not an age"
    );
    assert_eq!(age(10_000, 10_000 - 300), "5m ago");
    assert_eq!(age(100_000, 100_000 - 7200), "2h ago");
    assert_eq!(age(1_000_000, 1_000_000 - 3 * 86_400), "3d ago");
    assert_eq!(age(10_000_000, 10_000_000 - 6 * 604_800), "6w ago");
    assert_eq!(spoken(59), "0 m");
    assert_eq!(spoken(45 * 60), "45 m");
    assert_eq!(spoken(3 * 3600 + 5 * 60), "3 h 05 m");
}

/// The personal build lays Home out anew; `home_plain` covers its tiles and moves.
#[cfg(not(feature = "geist"))]
#[test]
fn the_highlight_walks_the_tiles_and_stops_at_the_edges() {
    // Continue, one save and one recent game beside it, and the album and Random along the foot.
    let d = data(true, 3, 1, true, 9);
    assert_eq!(d.first(), Some(Tile::Continue));
    assert_eq!(d.step(Tile::Continue, Dir::Up), Tile::Continue);
    assert_eq!(d.step(Tile::Continue, Dir::Left), Tile::Continue);
    assert_eq!(d.step(Tile::Continue, Dir::Right), Tile::Save(0));
    assert_eq!(d.step(Tile::Save(0), Dir::Up), Tile::Save(0));
    assert_eq!(d.step(Tile::Save(0), Dir::Down), Tile::Recent(0));
    assert_eq!(d.step(Tile::Recent(0), Dir::Up), Tile::Save(0));
    assert_eq!(d.step(Tile::Recent(0), Dir::Right), Tile::Recent(0));
    assert_eq!(d.step(Tile::Recent(0), Dir::Left), Tile::Continue);
    assert_eq!(d.step(Tile::Recent(0), Dir::Down), Tile::Random);
    assert_eq!(d.step(Tile::Continue, Dir::Down), Tile::Album);
    assert_eq!(d.step(Tile::Album, Dir::Left), Tile::Album);
    assert_eq!(d.step(Tile::Album, Dir::Right), Tile::Random);
    assert_eq!(d.step(Tile::Random, Dir::Right), Tile::Random);
    assert_eq!(d.step(Tile::Random, Dir::Down), Tile::Random);
    assert_eq!(d.step(Tile::Random, Dir::Left), Tile::Album);
    assert_eq!(d.step(Tile::Random, Dir::Up), Tile::Continue);
    // Two saves fill both places beside Continue, so no recent game is shown there.
    let full = data(true, 3, 3, false, 9);
    assert_eq!(full.step(Tile::Save(0), Dir::Down), Tile::Save(1));
    assert_eq!(full.step(Tile::Save(1), Dir::Down), Tile::Random);
    assert_eq!(full.step(Tile::Continue, Dir::Down), Tile::Random);
}

/// The personal build lays Home out anew; `home_plain` covers its tiles and moves.
#[cfg(not(feature = "geist"))]
#[test]
fn a_fresh_card_has_only_what_it_can_offer() {
    let empty = data(false, 0, 0, false, 0);
    assert_eq!(empty.first(), None);
    let games_only = data(false, 0, 0, false, 4);
    assert_eq!(games_only.first(), Some(Tile::Random));
    assert_eq!(games_only.step(Tile::Random, Dir::Left), Tile::Random);
    assert_eq!(games_only.step(Tile::Random, Dir::Up), Tile::Random);
    for d in [&empty, &games_only] {
        let page = render(d, d.first(), 640, 480);
        assert_eq!(page.len(), 640 * 480 * 4);
        assert!(
            page.chunks_exact(4).any(|p| p[3] > 0),
            "an empty page drew nothing at all"
        );
    }
}

#[test]
fn the_page_draws_at_both_panel_widths_and_lights_the_tile_in_hand() {
    let d = data(true, 5, 3, true, 142);
    for w in [640u32, 720] {
        let on_continue = render(&d, Some(Tile::Continue), w, 480);
        let on_random = render(&d, Some(Tile::Random), w, 480);
        assert_eq!(on_continue.len(), (w * 480 * 4) as usize);
        assert_ne!(on_continue, on_random, "the highlight does not show");
        let gold = |page: &[u8]| {
            page.chunks_exact(4)
                .filter(|p| p[0] == 0xF6 && p[1] == 0xF4 && p[2] == 0xEF)
                .count()
        };
        assert!(gold(&on_continue) > 500, "no edge round the tile in hand");
        assert!(
            gold(&on_random) < gold(&on_continue),
            "the edge did not move"
        );
        assert!(
            on_continue.chunks_exact(4).all(|p| p[3] == 0xFF),
            "the page is not its own ground"
        );
    }
}

#[test]
fn play_time_adds_up_survives_a_restart_and_shrugs_off_a_bad_file() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let mut t = PlayTime::load(d.path());
    assert_eq!(t.of(Platform::Gba, "Emerald"), 0);
    t.add(Platform::Gba, "Emerald", 90.0);
    t.add(Platform::Gba, "Emerald", 30.5);
    t.add(Platform::Gb, "Tetris", 10.0);
    t.add(Platform::Gb, "Tetris", f32::NAN);
    t.add(Platform::Gb, "Tetris", -5.0);
    assert_eq!(t.of(Platform::Gba, "Emerald"), 120);
    assert_eq!(t.total_but(None), 130);
    assert_eq!(t.total_but(Some(Platform::Gb)), 120);
    t.flush();
    assert!(!t.dirty());
    let again = PlayTime::load(d.path());
    assert_eq!(again.of(Platform::Gba, "Emerald"), 120);
    assert_eq!(again.of(Platform::Gb, "Tetris"), 10);

    std::fs::write(
        d.path().join(slot::playtime::FILE),
        b"\xff\xfe junk\nGBA/Emerald\tmany\nGBA/A Game\t-4\nGB/Tab\tin name\t7\nGBA/Fusion\t60\n",
    )
    .unwrap();
    let torn = PlayTime::load(d.path());
    assert_eq!(
        torn.of(Platform::Gba, "Fusion"),
        60,
        "one bad byte cost every game its time"
    );
    assert_eq!(torn.total_but(None), 67);
    std::fs::write(
        d.path().join(slot::playtime::FILE),
        "GBA/Emerald\tmany\nGBA/A Game\t-4\nGB/Tab\tin name\t7\nGBA/Fusion\t60\n",
    )
    .unwrap();
    let odd = PlayTime::load(d.path());
    assert_eq!(odd.of(Platform::Gba, "Fusion"), 60);
    assert_eq!(odd.of(Platform::Gb, "Tab\tin name"), 7);
    assert_eq!(odd.total_but(None), 67);
}

fn card(recents: &[&str], seated: Option<&str>) -> tempfile::TempDir {
    let d = tmp_root_with_carts(&["Emerald", "Fusion", "Zero"]);
    write_slot_state(
        d.path(),
        &SlotState {
            cart: seated.map(str::to_string),
            cart_platform: seated.map(|_| Platform::Gba),
            clock_set: true,
            recents: recents
                .iter()
                .map(|stem| Recent {
                    platform: Platform::Gba,
                    stem: stem.to_string(),
                })
                .collect(),
            ..SlotState::default()
        },
    )
    .unwrap();
    d
}

fn save(root: &std::path::Path, stem: &str, secs: i64) {
    let ring = StateRing::new(root, Platform::Gba, Core::Mgba, stem);
    let thumb = slot::thumb::png(&vec![0x40u8; 240 * 160 * 4], 240, 160).unwrap();
    ring.push(b"state", &thumb, &format_stamp(secs)).unwrap();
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

#[test]
fn slot_opens_on_home_and_the_shoulders_lead_in_and_out() {
    let d = card(&["Fusion", "Emerald"], None);
    let mut a = boot(d.path());
    assert!(a.home_open(), "slot did not open on Home");
    assert_eq!(a.home_cursor(), Some(Tile::Continue));
    let (_, page, w, h) = a.home_page().unwrap();
    assert_eq!(page.len(), (w * h * 4) as usize);
    press(&mut a, Action::NextShelf);
    assert!(!a.home_open());
    assert!(matches!(a.phase(), Phase::Shelf));
    for _ in 0..12 {
        if a.home_open() {
            break;
        }
        press(&mut a, Action::PreviousShelf);
    }
    assert!(a.home_open(), "the left shoulder never led back Home");
    tap(&mut a, Btn::B);
    assert!(!a.home_open());
}

#[test]
fn a_game_going_straight_back_in_and_a_one_cart_card_skip_home() {
    let d = card(&["Fusion"], Some("Fusion"));
    assert!(!boot(d.path()).home_open());
    let one = tmp_root_with_carts(&["Only"]);
    write_slot_state(
        one.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    assert!(!boot(one.path()).home_open());
}

/// The personal build lays Home out anew; `home_plain` covers its tiles and moves.
#[cfg(not(feature = "geist"))]
#[test]
fn continue_puts_the_last_game_in_and_a_recent_only_shows_it() {
    let d = card(&["Fusion", "Emerald"], None);
    let mut a = boot(d.path());
    tap(&mut a, Btn::A);
    assert!(!a.home_open());
    assert!(
        matches!(a.phase(), Phase::Inserting { cart, .. } if cart == "Fusion"),
        "{:?}",
        a.phase()
    );

    let mut a = boot(d.path());
    tap(&mut a, Btn::Right);
    assert_eq!(a.home_cursor(), Some(Tile::Recent(0)));
    tap(&mut a, Btn::A);
    assert!(!a.home_open());
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "a recent went straight in"
    );
    assert_eq!(a.selected_cart().map(|c| c.stem.as_str()), Some("Emerald"));
}

/// The personal build lays Home out anew; `home_plain` covers its tiles and moves.
#[cfg(not(feature = "geist"))]
#[test]
fn the_latest_saves_are_listed_newest_first_and_random_lands_on_a_game() {
    let d = card(&["Fusion", "Emerald", "Zero"], None);
    save(d.path(), "Emerald", NOW - 7200);
    save(d.path(), "Zero", NOW - 60);
    let mut a = boot(d.path());
    tap(&mut a, Btn::Right);
    assert_eq!(a.home_cursor(), Some(Tile::Save(0)));
    tap(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Inserting { cart, .. } if cart == "Zero"),
        "the newest save is not first: {:?}",
        a.phase()
    );

    let mut a = boot(d.path());
    tap(&mut a, Btn::Right);
    for _ in 0..4 {
        tap(&mut a, Btn::Down);
    }
    assert_eq!(a.home_cursor(), Some(Tile::Random));
    tap(&mut a, Btn::A);
    assert!(!a.home_open());
    assert!(matches!(a.phase(), Phase::Shelf));
    let landed = a.selected_cart().map(|c| c.stem.clone()).unwrap();
    assert!(["Emerald", "Fusion", "Zero"].contains(&landed.as_str()));
}

#[test]
fn time_is_counted_only_while_a_game_is_being_played() {
    let d = card(&["Fusion"], Some("Fusion"));
    let mut a = boot(d.path());
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "{:?}",
        a.phase()
    );
    let before = a.played_secs(Platform::Gba, "Fusion");
    for _ in 0..600 {
        a.update(1.0 / 60.0);
    }
    let played = a.played_secs(Platform::Gba, "Fusion");
    assert!(
        (9..=11).contains(&(played - before)),
        "ten seconds counted as {}",
        played - before
    );
    a.apply(Action::QuickMenu);
    for _ in 0..600 {
        a.update(1.0 / 60.0);
    }
    let paused = a.played_secs(Platform::Gba, "Fusion");
    assert!(paused - played <= 1, "time ran on with the menu open");
}

#[test]
fn a_locked_kid_mode_never_sees_home() {
    let d = card(&["Fusion", "Emerald"], None);
    let state = slot_store::read_slot_state(d.path());
    write_slot_state(
        d.path(),
        &SlotState {
            kid_mode: slot_store::KidMode::OneShelf,
            ..state
        },
    )
    .unwrap();
    let mut a = boot(d.path());
    assert!(a.kid_locked());
    assert!(!a.home_open(), "a locked kid mode opened on Home");
    for _ in 0..6 {
        press(&mut a, Action::PreviousShelf);
    }
    assert!(
        !a.home_open(),
        "the left shoulder led a locked kid mode Home"
    );
}

#[test]
fn the_right_shoulder_leaves_home_for_the_first_shelf() {
    let d = card(&["Fusion", "Emerald"], None);
    let mut a = boot(d.path());
    assert!(a.home_open());
    press(&mut a, Action::NextShelf);
    assert!(!a.home_open());
    press(&mut a, Action::PreviousShelf);
    assert!(
        a.home_open(),
        "one press left of the first shelf is not Home"
    );
}
