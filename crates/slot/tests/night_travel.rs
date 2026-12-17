#![cfg(feature = "snes")]

mod common;

use common::{app_booting_at, tmp_root_with_carts, Clock};
use slot::app::App;
use slot_gfx::blue_light_gain;
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, SlotState, Zone};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

/// A day in the middle of the simulated clock's range, as seconds since the epoch at midnight UTC.
const MIDNIGHT: i64 = 1_786_492_800;

fn at_hour(hour: i64) -> i64 {
    MIDNIGHT + hour * 3_600
}

fn state(night_from: Option<u8>, zone: &str) -> SlotState {
    SlotState {
        clock_set: true,
        night_from,
        zone: Zone::parse(zone).expect("a zone on the list"),
        ..SlotState::default()
    }
}

fn booted(state: SlotState, utc: i64) -> (TempDir, App, Clock) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(d.path(), &state).expect("write slot.state");
    let (a, clock) = app_booting_at(d.path(), utc);
    (d, a, clock)
}

fn open_at(a: &mut App, row: QuickRow) {
    assert_eq!(a.quick_menu(), None, "close the menu before opening it");
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row), "the bar never reached {row:?}");
}

/// Steps a row the way the owner does, then closes the menu.
fn change(a: &mut App, row: QuickRow, right: bool) {
    open_at(a, row);
    press(a, if right { Btn::Right } else { Btn::Left });
    for _ in 0..4 {
        if a.quick_menu().is_some() {
            press(a, Btn::B);
        }
    }
    assert_eq!(a.quick_menu(), None);
}

fn run(a: &mut App, secs: f32) {
    for _ in 0..(secs * 20.0) as usize {
        a.update(0.05);
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn night_blue() -> [f32; 3] {
    blue_light_gain(6)
}

#[test]
fn before_the_hour_nothing_changes() {
    let (_d, mut a, _) = booted(state(Some(21), "Etc/UTC"), at_hour(20) + 3_540);
    run(&mut a, 5.0);
    assert_eq!(a.night_gains(), None);
    assert_eq!(a.night_mix(), 0.0);
}

#[test]
fn at_the_hour_the_filter_and_dimmer_take_their_night_levels() {
    let (_d, mut a, clock) = booted(state(Some(21), "Etc/UTC"), at_hour(20) + 3_540);
    run(&mut a, 1.0);
    clock.advance(60);
    run(&mut a, 4.0);
    let (blue, dim) = a.night_gains().expect("the night look is on");
    assert_eq!(blue, night_blue());
    assert!(
        (dim - 0.8).abs() < 1e-6,
        "one step below an undimmed screen: {dim}"
    );
    assert_eq!(a.blue_light(), 0, "the owner's setting is left as it was");
}

#[test]
fn the_look_eases_in_over_about_three_seconds() {
    let (_d, mut a, _) = booted(state(Some(21), "Etc/UTC"), at_hour(22));
    run(&mut a, 1.5);
    assert!((a.night_mix() - 0.5).abs() < 0.05, "{}", a.night_mix());
    run(&mut a, 2.0);
    assert_eq!(a.night_mix(), 1.0);
}

#[test]
fn the_change_waits_for_the_frame_and_never_lands_in_a_button_press() {
    let (_d, mut a, clock) = booted(state(Some(21), "Etc/UTC"), at_hour(20) + 3_540);
    run(&mut a, 1.0);
    clock.advance(120);
    for _ in 0..10 {
        press(&mut a, Btn::Left);
    }
    assert_eq!(a.night_mix(), 0.0, "a button press moved the look");
    a.update(0.05);
    assert!(a.night_mix() > 0.0);
}

#[test]
fn at_seven_the_owner_s_levels_return() {
    let (_d, mut a, clock) = booted(state(Some(21), "Etc/UTC"), at_hour(23));
    run(&mut a, 4.0);
    assert!(a.night_gains().is_some());
    clock.advance(8 * 3_600 - 60);
    run(&mut a, 4.0);
    assert!(a.night_gains().is_some(), "still before seven");
    clock.advance(60);
    run(&mut a, 4.0);
    assert_eq!(a.night_gains(), None);
}

#[test]
fn a_hand_change_in_the_night_holds_until_the_next_evening() {
    let (_d, mut a, clock) = booted(state(Some(21), "Etc/UTC"), at_hour(22));
    run(&mut a, 4.0);
    assert!(a.night_gains().is_some());
    a.apply(Action::BlueLightUp);
    assert_eq!(a.blue_light(), 1);
    assert_eq!(a.night_gains(), None, "the owner's filter wins at once");
    clock.advance(3 * 3_600);
    run(&mut a, 4.0);
    assert_eq!(a.night_gains(), None, "still held later in the night");
    clock.advance(8 * 3_600);
    run(&mut a, 1.0);
    assert_eq!(a.night_gains(), None, "daytime");
    clock.advance(12 * 3_600);
    run(&mut a, 4.0);
    assert!(a.night_gains().is_some(), "the next evening it is back");
}

#[test]
fn a_brightness_change_in_the_night_holds_too() {
    let (_d, mut a, _) = booted(state(Some(21), "Etc/UTC"), at_hour(22));
    run(&mut a, 4.0);
    a.apply(Action::BrightnessDown);
    assert_eq!(a.night_gains(), None);
}

#[test]
fn the_owner_s_own_stronger_setting_is_not_weakened() {
    let (_d, mut a, _) = booted(
        SlotState {
            blue_light: 8,
            dim: 6,
            ..state(Some(21), "Etc/UTC")
        },
        at_hour(22),
    );
    run(&mut a, 4.0);
    let (blue, dim) = a.night_gains().unwrap();
    assert_eq!(blue, blue_light_gain(8));
    assert_eq!(dim, slot_gfx::dim_gain(6));
}

#[test]
fn the_owner_s_time_zone_decides_what_hour_it_is() {
    // 13:00 UTC is 22:00 in Tokyo and 08:00 in New York.
    let utc = at_hour(13);
    let (_d, mut tokyo, _) = booted(state(Some(21), "Asia/Tokyo"), utc);
    run(&mut tokyo, 4.0);
    assert!(tokyo.night_gains().is_some());
    let (_d, mut york, _) = booted(state(Some(21), "America/New_York"), utc);
    run(&mut york, 4.0);
    assert_eq!(york.night_gains(), None);
}

#[test]
fn the_night_look_row_sits_after_the_warm_filter_and_steps_through_the_hours() {
    let at = |r: QuickRow| QuickRow::SCREEN_GENERAL.iter().position(|g| *g == r);
    assert_eq!(
        at(QuickRow::NightLook),
        at(QuickRow::BlueLight).map(|i| i + 1)
    );
    let (d, mut a, _) = booted(state(None, "Etc/UTC"), at_hour(12));
    assert_eq!(a.quick_value(QuickRow::NightLook), Some(QuickValue::Off));
    let mut seen = Vec::new();
    for _ in 0..5 {
        seen.push(night_after_right(&mut a, &d));
    }
    assert_eq!(
        seen,
        [Some(19), Some(20), Some(21), Some(22), Some(23)],
        "the row did not step through 19:00 to 23:00"
    );
    assert_eq!(night_after_right(&mut a, &d), None, "it ends back at Off");
    assert_eq!(QuickValue::From21.text(), "From 21:00");
}

fn night_after_right(a: &mut App, d: &TempDir) -> Option<u8> {
    change(a, QuickRow::NightLook, true);
    read_slot_state(d.path()).night_from
}

#[test]
fn the_night_hour_is_saved_with_the_other_settings() {
    let (d, mut a, _) = booted(state(None, "Etc/UTC"), at_hour(12));
    change(&mut a, QuickRow::NightLook, true);
    assert_eq!(read_slot_state(d.path()).night_from, Some(19));
    assert_eq!(a.night_from(), Some(19));
}

#[test]
fn with_the_night_look_off_nothing_ever_changes() {
    let (_d, mut a, clock) = booted(state(None, "Etc/UTC"), at_hour(23));
    for _ in 0..3 {
        run(&mut a, 4.0);
        assert_eq!(a.night_gains(), None);
        clock.advance(4 * 3_600);
    }
}

fn travel_app() -> (TempDir, App, Clock) {
    booted(
        SlotState {
            brightness: 8,
            ..state(None, "Etc/UTC")
        },
        at_hour(12),
    )
}

#[test]
fn travel_sits_after_battery_shows_on_the_system_page() {
    let at = |r: QuickRow| QuickRow::SYSTEM.iter().position(|g| *g == r);
    assert_eq!(
        at(QuickRow::Travel),
        at(QuickRow::BatteryShows).map(|i| i + 1)
    );
    assert_eq!(QuickRow::Travel.label(), "Travel");
}

#[test]
fn travel_turns_wifi_off_caps_brightness_and_puts_the_night_filter_on() {
    let (d, mut a, _) = travel_app();
    assert!(!a.wifi_is_off());
    change(&mut a, QuickRow::Travel, true);
    assert_eq!(a.quick_value(QuickRow::Travel), Some(QuickValue::On));
    assert!(a.wifi_is_off());
    assert_eq!(a.brightness(), 4);
    run(&mut a, 4.0);
    let (blue, _) = a.night_gains().expect("the filter is on at noon");
    assert_eq!(blue, night_blue());
    let saved = read_slot_state(d.path());
    assert!(saved.wifi_off && saved.brightness == 4 && saved.travel_back.is_some());
}

#[test]
fn travel_holds_brightness_at_the_middle_step() {
    let (_d, mut a, _) = travel_app();
    change(&mut a, QuickRow::Travel, true);
    for _ in 0..6 {
        a.apply(Action::BrightnessUp);
    }
    assert_eq!(a.brightness(), 4);
}

#[test]
fn travel_off_puts_back_exactly_what_was_there() {
    let (_d, mut a, _) = travel_app();
    change(&mut a, QuickRow::Travel, true);
    run(&mut a, 4.0);
    change(&mut a, QuickRow::Travel, true);
    assert_eq!(a.quick_value(QuickRow::Travel), Some(QuickValue::Off));
    assert!(!a.wifi_is_off());
    assert_eq!(a.brightness(), 8);
    run(&mut a, 4.0);
    assert_eq!(a.night_gains(), None);
}

#[test]
fn travel_off_leaves_wifi_off_if_it_was_off_before() {
    let (_d, mut a, _) = booted(
        SlotState {
            wifi_off: true,
            brightness: 2,
            ..state(None, "Etc/UTC")
        },
        at_hour(12),
    );
    change(&mut a, QuickRow::Travel, true);
    assert_eq!(a.brightness(), 2, "already under the cap");
    change(&mut a, QuickRow::Travel, true);
    assert!(a.wifi_is_off());
    assert_eq!(a.brightness(), 2);
}

#[test]
fn a_restart_in_between_still_restores() {
    let (d, mut a, _) = travel_app();
    change(&mut a, QuickRow::Travel, true);
    drop(a);
    let (mut b, _) = app_booting_at(d.path(), at_hour(12));
    assert!(b.travel_on());
    assert!(b.wifi_is_off());
    assert_eq!(b.brightness(), 4);
    change(&mut b, QuickRow::Travel, true);
    assert!(!b.wifi_is_off());
    assert_eq!(b.brightness(), 8);
    assert_eq!(read_slot_state(d.path()).travel_back, None);
}
