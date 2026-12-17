#![cfg(all(feature = "snes", feature = "home"))]

mod common;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::App;
use slot::sessions::{self, Session, SessionLog};
use slot_input::{Action, Btn};
use slot_power::{Battery, Charge};
use slot_store::{days_from_civil, Platform, Zone};

fn log(root: &std::path::Path) -> Vec<Session> {
    sessions::read(root)
}

fn seconds(a: &mut App, n: u32) {
    for _ in 0..n {
        a.update(1.0);
    }
}

fn utc(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
    days_from_civil(y, m, d) * 86_400 + h * 3600 + min * 60
}

fn session(console: &str, stem: &str, start: i64, secs: u64) -> Session {
    Session {
        console: console.into(),
        stem: stem.into(),
        start,
        secs,
    }
}

#[test]
fn a_session_is_appended_when_the_game_is_ejected() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    seconds(&mut a, 45);
    assert!(
        log(d.path()).is_empty(),
        "a line was written before the end"
    );
    a.apply(Action::Eject);
    seconds(&mut a, 2);
    let lines = log(d.path());
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].console, "GBA");
    assert_eq!(lines[0].stem, "Emerald");
    assert!((44..=46).contains(&lines[0].secs), "{}", lines[0].secs);
    assert!(lines[0].start > 1_600_000_000);
}

#[test]
fn a_session_is_appended_when_the_device_switches_off() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    seconds(&mut a, 40);
    let flat = Battery {
        percent: 4,
        charge: Charge::Discharging,
    };
    a.on_battery(flat);
    a.on_battery(flat);
    seconds(&mut a, 6);
    assert!(a.powering_off());
    let lines = log(d.path());
    assert_eq!(lines.len(), 1, "{lines:?}");
    // The notice is on screen for a few seconds before the switch-off; they count, nothing later does.
    assert!((40..=48).contains(&lines[0].secs), "{}", lines[0].secs);
}

#[test]
fn a_session_is_appended_when_the_device_dozes() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    seconds(&mut a, 40);
    a.apply(Action::LidClose);
    seconds(&mut a, 60);
    let lines = log(d.path());
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!((39..=41).contains(&lines[0].secs), "{}", lines[0].secs);
}

#[test]
fn a_short_session_is_not_logged() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    seconds(&mut a, 20);
    a.apply(Action::Eject);
    seconds(&mut a, 2);
    assert!(log(d.path()).is_empty());
}

#[test]
fn time_paused_in_a_menu_does_not_count() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    seconds(&mut a, 20);
    a.apply(Action::QuickMenu);
    assert!(a.game_menu_open() || a.in_game_menu().is_some());
    seconds(&mut a, 300);
    a.apply(Action::GbaDown(Btn::B));
    assert!(!a.game_menu_open() && a.in_game_menu().is_none());
    seconds(&mut a, 20);
    a.apply(Action::Eject);
    seconds(&mut a, 2);
    let lines = log(d.path());
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        (38..=42).contains(&lines[0].secs),
        "{} seconds were counted",
        lines[0].secs
    );
}

#[test]
fn a_broken_line_is_skipped_when_reading() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(
        d.path().join(sessions::FILE),
        "GBA\tEmerald\t1700000000\t600\nnot a line\nGBA\tFusion\tsoon\t5\nGBA\tZero\t1700000100\n\
         \u{0}\u{1}\tx\t1\nSNES\tChrono Trigger\t1700001000\t90\n",
    )
    .unwrap();
    let lines = log(d.path());
    assert_eq!(
        lines,
        vec![
            session("GBA", "Emerald", 1_700_000_000, 600),
            session("SNES", "Chrono Trigger", 1_700_001_000, 90),
        ]
    );
}

#[test]
fn a_line_cut_short_by_a_power_loss_does_not_swallow_the_next_session() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(
        d.path().join(sessions::FILE),
        "GBA\tEmerald\t1700000000\t600\nGBA\tFus",
    )
    .unwrap();
    let mut l = SessionLog::load(d.path());
    l.tick(1_700_005_000, Some((Platform::Gba, "Zero")), true, 60.0);
    l.end();
    let lines = log(d.path());
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[1], session("GBA", "Zero", 1_700_005_000, 60));
}

#[test]
fn the_log_is_cut_only_at_start_up_and_only_the_oldest_lines_go() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let all: String = (0..sessions::MAX_LINES + 5)
        .map(|i| format!("GBA\tG{i}\t{}\t60\n", 1_700_000_000 + i))
        .collect();
    std::fs::write(d.path().join(sessions::FILE), &all).unwrap();
    let mut l = SessionLog::load(d.path());
    let kept = log(d.path());
    assert_eq!(kept.len(), sessions::MAX_LINES);
    assert_eq!(kept[0].stem, "G5");
    assert_eq!(
        kept.last().unwrap().stem,
        format!("G{}", sessions::MAX_LINES + 4)
    );
    // Appending afterwards never rewrites: the file only grows.
    l.tick(1_800_000_000, Some((Platform::Gba, "New")), true, 40.0);
    l.end();
    let after = log(d.path());
    assert_eq!(after.len(), sessions::MAX_LINES + 1);
    assert_eq!(after[0].stem, "G5");
}

#[test]
fn a_log_within_the_cap_is_left_as_it_is() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let text = "GBA\tA\t1700000000\t60\nbroken\nGBA\tB\t1700000100\t60\n";
    std::fs::write(d.path().join(sessions::FILE), text).unwrap();
    let _ = SessionLog::load(d.path());
    assert_eq!(
        std::fs::read_to_string(d.path().join(sessions::FILE)).unwrap(),
        text
    );
}

#[test]
fn hours_are_counted_for_today_this_week_and_this_year_across_a_year_boundary() {
    // Thursday 1 January 2026; the week began on Monday 29 December.
    let now = utc(2026, 1, 1, 10, 0);
    let log = [
        session("GBA", "Old", utc(2025, 12, 28, 12, 0), 100), // the Sunday before
        session("GBA", "Old", utc(2025, 12, 31, 23, 0), 3600),
        session("GBA", "New", utc(2026, 1, 1, 8, 0), 1800),
    ];
    let s = sessions::stats(&log, now, Zone::parse("Etc/UTC").unwrap());
    assert_eq!(s.today, 1800);
    assert_eq!(s.week, 5400);
    assert_eq!(s.year, 1800);
    assert_eq!(s.first, Some((2025, 12, 28)));
}

#[test]
fn the_time_zone_decides_which_day_a_session_belongs_to() {
    let now = utc(2026, 1, 1, 10, 0);
    let log = [session("GBA", "Late", utc(2025, 12, 31, 12, 0), 600)];
    let utc_zone = Zone::parse("Etc/UTC").unwrap();
    let auckland = Zone::parse("Pacific/Auckland").unwrap();
    let new_york = Zone::parse("America/New_York").unwrap();
    let there = sessions::stats(&log, now, auckland);
    assert_eq!((there.today, there.year), (600, 600));
    let here = sessions::stats(&log, now, utc_zone);
    assert_eq!((here.today, here.year), (0, 0));
    // Early on New Year's Day in New York it is still the 31st, and still last year.
    let ny = sessions::stats(&log, utc(2026, 1, 1, 3, 0), new_york);
    assert_eq!((ny.today, ny.year), (600, 600));
}

#[test]
fn streaks_count_days_in_a_row_now_and_the_longest_run() {
    let zone = Zone::parse("Etc/UTC").unwrap();
    let days: [(i64, i64, i64); 8] = [
        (2025, 12, 20),
        (2025, 12, 21),
        (2025, 12, 22),
        (2025, 12, 23),
        (2025, 12, 24),
        // a gap on the 25th
        (2025, 12, 26),
        (2025, 12, 27),
        (2025, 12, 28),
    ];
    let log: Vec<Session> = days
        .iter()
        .map(|(y, m, d)| session("GBA", "G", utc(*y, *m, *d, 20, 0), 60))
        .collect();
    let on = |d| sessions::stats(&log, utc(2025, 12, d, 9, 0), zone);
    // The 28th is the last day played: still a run of three on the 28th and the 29th.
    assert_eq!((on(28).streak, on(28).longest), (3, 5));
    assert_eq!(
        on(29).streak,
        3,
        "today has not been played yet; the run stands"
    );
    assert_eq!(on(30).streak, 0, "a whole day missed ends it");
    assert_eq!(on(25).streak, 5, "the 25th is not over yet");
}

#[test]
fn the_most_played_games_and_albums_are_listed_most_first_with_ties_in_name_order() {
    let zone = Zone::parse("Etc/UTC").unwrap();
    let now = utc(2026, 6, 1, 12, 0);
    let at = utc(2026, 3, 1, 12, 0);
    let mut log = vec![
        session("GBA", "Zebra", at, 3600),
        session("GBA", "Apple", at, 1800),
        session("GBA", "Apple", at + 90_000, 1800),
        session("GBA", "Mango", at, 600),
        session("SNES", "Chrono", at, 7200),
        session("GBA", "Pear", at, 300),
        session("GBA", "Plum", at, 200),
        session("GBA", "Last Year", utc(2025, 6, 1, 12, 0), 99_999),
        session("Music", "Blue", at, 900),
        session("Music", "Amber", at, 900),
        session("Music", "Cloud", at, 2000),
        session("Music", "Dawn", at, 100),
    ];
    let s = sessions::stats(&log, now, zone);
    let names: Vec<&str> = s.games.iter().map(|t| t.stem.as_str()).collect();
    // Apple and Zebra tie on an hour: the name breaks it.
    assert_eq!(names, ["Chrono", "Apple", "Zebra", "Mango", "Pear"]);
    assert_eq!(s.games[1].secs, 3600);
    let albums: Vec<&str> = s.albums.iter().map(|t| t.stem.as_str()).collect();
    assert_eq!(albums, ["Cloud", "Amber", "Blue"]);
    // The same log in another order gives the same lists.
    log.reverse();
    assert_eq!(sessions::stats(&log, now, zone), s);
}

#[test]
fn an_empty_log_has_no_stats() {
    let s = sessions::stats(&[], utc(2026, 1, 1, 0, 0), Zone::default());
    assert!(s.is_empty());
    assert_eq!(
        (s.today, s.week, s.year, s.streak, s.longest),
        (0, 0, 0, 0, 0)
    );
}
