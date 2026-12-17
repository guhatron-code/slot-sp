#![cfg(all(feature = "snes", feature = "home"))]

mod common;

use common::{tmp_root_with_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot::home::{render, Dir, Game, HomeData, Tile};
use slot::marks::{Mark, Marks};
use slot::pick::{pick, Candidate, Dice, Length};
use slot_input::{Action, Btn};
use slot_store::{Platform, Recent, SlotState};

fn running(genre: &str) -> Candidate {
    Candidate {
        genre: genre.into(),
        ..Candidate::default()
    }
}

#[test]
fn a_mark_is_written_and_read_back() {
    let d = tempfile::tempdir().unwrap();
    let mut marks = Marks::load(d.path());
    marks.set(Platform::Gba, "Emerald", Some(Mark::Finished));
    marks.set(Platform::Snes, "Chrono", Some(Mark::Shelved));
    let back = Marks::load(d.path());
    assert_eq!(back.get(Platform::Gba, "Emerald"), Some(Mark::Finished));
    assert_eq!(back.get(Platform::Snes, "Chrono"), Some(Mark::Shelved));
    assert_eq!(back.get(Platform::Gba, "Fusion"), None);
    marks.set(Platform::Gba, "Emerald", None);
    assert_eq!(Marks::load(d.path()).get(Platform::Gba, "Emerald"), None);
}

#[test]
fn the_button_goes_round_none_playing_finished_shelved() {
    let d = tempfile::tempdir().unwrap();
    let mut marks = Marks::load(d.path());
    let seen: Vec<Option<Mark>> = (0..5)
        .map(|_| marks.cycle(Platform::Gba, "Emerald"))
        .collect();
    assert_eq!(
        seen,
        [
            Some(Mark::Playing),
            Some(Mark::Finished),
            Some(Mark::Shelved),
            None,
            Some(Mark::Playing)
        ]
    );
}

#[test]
fn a_first_save_marks_an_unmarked_game_as_playing_and_leaves_other_marks_alone() {
    let d = tempfile::tempdir().unwrap();
    let mut marks = Marks::load(d.path());
    marks.saved(Platform::Gba, "Emerald");
    assert_eq!(marks.get(Platform::Gba, "Emerald"), Some(Mark::Playing));
    marks.set(Platform::Gba, "Fusion", Some(Mark::Finished));
    marks.saved(Platform::Gba, "Fusion");
    assert_eq!(marks.get(Platform::Gba, "Fusion"), Some(Mark::Finished));
}

#[test]
fn a_broken_marks_file_is_ignored() {
    let d = tempfile::tempdir().unwrap();
    Marks::load(d.path()).set(Platform::Gba, "Fusion", Some(Mark::Finished));
    let file = d.path().join(slot::marks::FILE);
    let mut junk = b"no tab here\n\xff\xfe\nGBA/Emerald\tNonsense\n".to_vec();
    junk.extend(std::fs::read(&file).unwrap());
    std::fs::write(&file, junk).unwrap();
    let marks = Marks::load(d.path());
    assert_eq!(marks.get(Platform::Gba, "Emerald"), None);
    assert_eq!(marks.get(Platform::Gba, "Fusion"), Some(Mark::Finished));
}

/// Draws many times and returns which games came up.
fn drawn(length: Length, all: &[Candidate]) -> std::collections::BTreeSet<usize> {
    let mut dice = Dice::new(0x9E37_79B9_7F4A_7C15);
    (0..400)
        .filter_map(|_| pick(length, all, &mut dice))
        .collect()
}

fn library() -> Vec<Candidate> {
    let mut all = vec![
        running("Puzzle"),             // 0
        running("Platform"),           // 1
        running("Role-Playing (RPG)"), // 2
        running("Strategy"),           // 3
        running("Adventure"),          // 4
        running(""),                   // 5 no genre
        running("Fighting"),           // 6
    ];
    all[3].started = true;
    all[4].started = true;
    all[0].mark = Some(Mark::Finished);
    all[1].mark = Some(Mark::Shelved);
    all[6].mark = Some(Mark::Playing);
    all[6].recent_save = true;
    all
}

#[test]
fn ten_minutes_draws_only_from_quick_genres_and_playing_games_with_a_recent_save() {
    let got = drawn(Length::Ten, &library());
    // Puzzle and Platform are left out by their marks; the rest are the unmarked games with no genre and
    // the one being played with a recent save.
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [5, 6]);
}

#[test]
fn an_hour_prefers_long_genres_that_have_been_started() {
    let got = drawn(Length::Hour, &library());
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [3, 4]);
    let mut none_started = library();
    none_started[3].started = false;
    none_started[4].started = false;
    let got = drawn(Length::Hour, &none_started);
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [2, 3, 4, 5]);
}

#[test]
fn thirty_minutes_takes_any_game_in_the_running_and_favours_those_being_played() {
    let all = library();
    let mut dice = Dice::new(7);
    let mut counts = [0usize; 7];
    for _ in 0..6000 {
        counts[pick(Length::Thirty, &all, &mut dice).unwrap()] += 1;
    }
    assert_eq!(
        counts[0] + counts[1],
        0,
        "a finished or shelved game came up"
    );
    assert!(counts[2..].iter().all(|&n| n > 0), "{counts:?}");
    assert!(
        counts[6] > counts[5] * 2,
        "playing is not favoured: {counts:?}"
    );
}

#[test]
fn an_empty_group_falls_back_to_any_game_in_the_running() {
    let mut all = vec![
        running("Fighting"),
        running("Beat em up"),
        running("Puzzle"),
    ];
    all[2].mark = Some(Mark::Finished);
    let got = drawn(Length::Ten, &all);
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [0, 1]);
    let got = drawn(Length::Hour, &all);
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [0, 1]);
    let mut nothing = all.clone();
    nothing[0].mark = Some(Mark::Shelved);
    nothing[1].mark = Some(Mark::Finished);
    assert_eq!(pick(Length::Thirty, &nothing, &mut Dice::new(1)), None);
}

#[test]
fn the_same_seed_gives_the_same_pick() {
    let all = library();
    let a: Vec<_> = (0..20)
        .scan(Dice::new(42), |d, _| pick(Length::Thirty, &all, d))
        .collect();
    let b: Vec<_> = (0..20)
        .scan(Dice::new(42), |d, _| pick(Length::Thirty, &all, d))
        .collect();
    assert_eq!(a, b);
}

fn game(stem: &str) -> Game {
    Game {
        platform: Platform::Gba,
        stem: stem.into(),
        title: stem.into(),
    }
}

fn page(length: Length, line: &str) -> HomeData {
    HomeData {
        last: Some((game("Emerald"), None, 600)),
        games: 212,
        played_secs: 3600,
        album: Some((game("Blue"), None)),
        pick: Some((length.question().into(), line.into())),
        ..HomeData::default()
    }
}

#[test]
fn home_draws_the_tile_in_each_length_and_tile_movement_is_unchanged() {
    let dir = std::env::var_os("SCRATCH_PNG_DIR").map(std::path::PathBuf::from);
    let mut pages = Vec::new();
    let mut length = Length::Ten;
    for _ in 0..3 {
        let d = page(length, "212 games in the running");
        pages.push(render(&d, Some(Tile::Random), 720, 480));
        if let Some(dir) = &dir {
            let name = format!("home_pick_{}.png", length.word());
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut e = png::Encoder::new(std::io::BufWriter::new(file), 720, 480);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header()
                .unwrap()
                .write_image_data(pages.last().unwrap())
                .unwrap();
        }
        length = length.next();
    }
    assert_ne!(pages[0], pages[1]);
    assert_ne!(pages[1], pages[2]);
    assert_ne!(pages[0], pages[2]);
    let d = page(Length::Ten, "x");
    // The pick leads the strip along the foot, the album beside it and the play tile last.
    assert_eq!(d.step(Tile::Random, Dir::Right), Tile::Album);
    assert_eq!(d.step(Tile::Album, Dir::Left), Tile::Random);
    assert_eq!(d.step(Tile::Random, Dir::Up), Tile::Continue);
    assert_eq!(d.step(Tile::Random, Dir::Left), Tile::Random);
}

fn card(stems: &[&str]) -> tempfile::TempDir {
    let d = tmp_root_with_carts(stems);
    slot_store::write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            recents: vec![Recent {
                platform: Platform::Gba,
                stem: stems[0].into(),
            }],
            ..SlotState::default()
        },
    )
    .unwrap();
    d
}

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

fn to_random(a: &mut App) {
    for _ in 0..6 {
        if a.home_cursor() == Some(Tile::Random) {
            return;
        }
        tap(a, Btn::Down);
    }
}

#[test]
fn x_on_the_tile_changes_the_length_and_the_choice_is_remembered() {
    let d = card(&["Emerald", "Fusion", "Zero"]);
    let mut a = boot(d.path());
    to_random(&mut a);
    assert_eq!(a.home_cursor(), Some(Tile::Random));
    let before = a.home_page().unwrap().1.to_vec();
    tap(&mut a, Btn::X);
    assert_eq!(a.home_cursor(), Some(Tile::Random), "X moved off the tile");
    let after = a.home_page().unwrap().1.to_vec();
    assert_ne!(before, after, "the tile did not change");
    let kept = std::fs::read_to_string(d.path().join("Config/pick.txt")).unwrap();
    assert!(kept.contains("60"), "{kept}");
    drop(a);
    let mut a = boot(d.path());
    to_random(&mut a);
    assert_eq!(
        after,
        a.home_page().unwrap().1,
        "the length was not read back"
    );
}

#[test]
fn the_pick_never_lands_on_a_finished_or_shelved_game() {
    let d = card(&["Emerald", "Fusion", "Zero"]);
    let mut marks = Marks::load(d.path());
    marks.set(Platform::Gba, "Emerald", Some(Mark::Finished));
    marks.set(Platform::Gba, "Zero", Some(Mark::Shelved));
    for _ in 0..6 {
        let mut a = boot(d.path());
        to_random(&mut a);
        tap(&mut a, Btn::A);
        assert_eq!(a.selected_cart().map(|c| c.stem.as_str()), Some("Fusion"));
    }
}

#[test]
fn x_in_the_list_marks_the_game_in_hand() {
    let d = card(&["Emerald", "Fusion", "Zero"]);
    slot_store::ini::write(d.path(), "Config/look.txt", "shelf", "list").unwrap();
    let mut a = boot(d.path());
    press(&mut a, Action::NextShelf);
    assert!(!a.home_open());
    let stem = a.selected_cart().map(|c| c.stem.clone()).unwrap();
    tap(&mut a, Btn::X);
    assert_eq!(
        Marks::load(d.path()).get(Platform::Gba, &stem),
        Some(Mark::Playing)
    );
    tap(&mut a, Btn::X);
    assert_eq!(
        Marks::load(d.path()).get(Platform::Gba, &stem),
        Some(Mark::Finished)
    );
}

#[test]
fn the_first_save_of_a_game_marks_it_as_playing() {
    let d = tmp_root_with_carts(&["Fusion"]);
    slot_store::write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Fusion".into()),
            cart_platform: Some(Platform::Gba),
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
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
    assert_eq!(Marks::load(d.path()).get(Platform::Gba, "Fusion"), None);
    press(&mut a, Action::SaveState);
    assert_eq!(
        Marks::load(d.path()).get(Platform::Gba, "Fusion"),
        Some(Mark::Playing)
    );
}
