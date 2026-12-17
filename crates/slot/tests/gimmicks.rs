#![cfg(feature = "snes")]

mod common;

use std::time::{Duration, Instant};

use common::{session_with_platform, tmp_root_with_real_carts, write_retail_header};
use slot::app::Phase;
use slot::core::{sunlight_on, tilt_from_stick};
use slot::session::Session;
use slot_input::{Btn, Millis, RawEvent};
use slot_store::{parse_stamp, write_slot_state, SlotState};
use tempfile::TempDir;

const FRAME_MS: Millis = 16;
const DT: f32 = 1.0 / 60.0;

fn local(stamp: &str) -> i64 {
    parse_stamp(stamp).expect("a stamp")
}

#[test]
fn the_sun_is_brightest_at_noon_and_dark_at_night_on_any_day() {
    for day in ["2026-06-21", "2026-03-20", "2026-12-21"] {
        assert_eq!(sunlight_on(local(&format!("{day}_12-00-00"))), 8, "{day}");
        assert_eq!(sunlight_on(local(&format!("{day}_00-00-00"))), 0, "{day}");
        assert_eq!(sunlight_on(local(&format!("{day}_23-30-00"))), 0, "{day}");
    }
}

#[test]
fn a_summer_day_is_longer_than_a_winter_day() {
    let lit = |day: &str| {
        (0..24 * 4)
            .filter(|q| sunlight_on(local(&format!("{day}_00-00-00")) + q * 900) > 0)
            .count()
    };
    let summer = lit("2026-06-21");
    let winter = lit("2026-12-21");
    let equinox = lit("2026-03-20");
    assert!(
        summer > equinox && equinox > winter,
        "{summer} {equinox} {winter}"
    );
    assert!(summer >= 4 * 12, "a summer day lit under 12 hours");
    assert!(winter <= 4 * 9, "a winter day lit over 9 hours");
}

#[test]
fn the_sun_rises_and_sets_later_and_earlier_in_winter_than_summer() {
    let at = |day: &str, time: &str| sunlight_on(local(&format!("{day}_{time}")));
    assert!(at("2026-06-21", "07-00-00") > 0);
    assert_eq!(at("2026-12-21", "07-00-00"), 0);
    assert!(at("2026-06-21", "17-30-00") > 0);
    assert_eq!(at("2026-12-21", "17-30-00"), 0);
}

#[test]
fn a_stick_inside_the_dead_zone_tilts_nothing_and_the_edge_tilts_fully() {
    assert_eq!(tilt_from_stick(0.1, -0.1), (0.0, 0.0));
    assert_eq!(tilt_from_stick(1.0, 0.0), (1.0, 0.0));
    let (x, y) = tilt_from_stick(0.0, -1.0);
    assert_eq!((x, y), (0.0, -1.0), "up must tilt away");
    let (x, _) = tilt_from_stick(0.5, 0.0);
    assert!(x > 0.0 && x < 1.0, "half a push tilted {x}");
}

fn tilt_root(stem: &str, code: &str) -> TempDir {
    let d = tmp_root_with_real_carts(&[]);
    write_retail_header(&d, stem, "WARIOWARE", code);
    d
}

fn step(s: &mut Session, now: &mut Millis) {
    *now += FRAME_MS;
    s.feed([], *now);
    s.update(DT);
}

fn play(s: &mut Session, now: &mut Millis) {
    for ev in [RawEvent::Down(Btn::A), RawEvent::Up(Btn::A)] {
        *now += FRAME_MS;
        s.feed([ev], *now);
        s.update(DT);
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "the cart never seated");
        step(s, now);
        std::thread::sleep(Duration::from_millis(1));
    }
    step(s, now);
}

fn playing(code: &str) -> (TempDir, Session, Millis) {
    let d = tilt_root("Game", code);
    let (mut s, _) = session_with_platform(d.path());
    s.app_mut().set_left_stick(true);
    let mut now = 0;
    play(&mut s, &mut now);
    (d, s, now)
}

#[test]
fn the_stick_tilts_a_game_that_has_a_tilt_sensor() {
    let (_d, mut s, mut now) = playing("RZWE");
    assert!(s.stick_tilts(), "the sensor game was not offered the stick");
    s.set_stick(Some((1.0, 0.0)));
    step(&mut s, &mut now);
    assert_eq!(s.core_sensors().unwrap().tilt(), (1.0, 0.0));
    s.set_stick(Some((0.0, -1.0)));
    step(&mut s, &mut now);
    assert_eq!(s.core_sensors().unwrap().tilt(), (0.0, -1.0));
    s.set_stick(Some((0.05, 0.1)));
    step(&mut s, &mut now);
    assert_eq!(s.core_sensors().unwrap().tilt(), (0.0, 0.0));
    s.set_stick(None);
    step(&mut s, &mut now);
    assert_eq!(s.core_sensors().unwrap().tilt(), (0.0, 0.0));
}

#[test]
fn a_game_without_a_tilt_sensor_keeps_the_stick_as_a_dpad() {
    let (_d, mut s, mut now) = playing("AXVE");
    assert!(!s.stick_tilts());
    s.set_stick(Some((1.0, 1.0)));
    step(&mut s, &mut now);
    assert_eq!(s.core_sensors().unwrap().tilt(), (0.0, 0.0));
}

#[test]
fn turning_the_left_stick_off_turns_the_tilt_off() {
    let d = tilt_root("Game", "RZWE");
    write_slot_state(
        d.path(),
        &SlotState {
            left_stick_dpad: false,
            ..SlotState::default()
        },
    )
    .expect("write slot.state");
    let (mut s, _) = session_with_platform(d.path());
    s.app_mut().set_left_stick(true);
    let mut now = 0;
    play(&mut s, &mut now);
    assert!(!s.stick_tilts());
    s.set_stick(Some((1.0, 0.0)));
    step(&mut s, &mut now);
    assert_eq!(s.core_sensors().unwrap().tilt(), (0.0, 0.0));
}

#[test]
fn the_tilt_lets_go_while_the_game_is_paused_in_the_menu() {
    let (_d, mut s, mut now) = playing("RZWE");
    s.set_stick(Some((1.0, 0.0)));
    step(&mut s, &mut now);
    assert_eq!(s.core_sensors().unwrap().tilt(), (1.0, 0.0));
    s.app_mut().apply(slot_input::Action::QuickMenu);
    step(&mut s, &mut now);
    assert!(!s.stick_tilts());
    assert_eq!(s.core_sensors().unwrap().tilt(), (0.0, 0.0));
}
