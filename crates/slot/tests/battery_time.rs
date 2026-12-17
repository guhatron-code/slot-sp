#![cfg(feature = "snes")]

mod common;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::App;
use slot_power::{Battery, Charge};
use slot_store::{read_slot_state, write_slot_state, BatteryShows, Core, Platform, StateRing};
use slot_ui::Toast;

fn on_battery(percent: u8) -> Battery {
    Battery {
        percent,
        charge: Charge::Discharging,
    }
}

fn booted(shows: BatteryShows) -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut s = read_slot_state(d.path());
    s.battery_shows = shows;
    s.clock_set = true;
    write_slot_state(d.path(), &s).unwrap();
    let a = App::boot(d.path());
    (d, a)
}

/// Thirty minutes of a gauge falling by one point every five.
fn fall(a: &mut App) {
    for i in 0..=30u32 {
        a.note_battery(on_battery(90 - (i / 5) as u8), i as f64 * 60.0);
    }
}

#[test]
fn battery_shows_the_percentage_when_asked_to() {
    let (_d, mut a) = booted(BatteryShows::Percent);
    fall(&mut a);
    assert_eq!(a.battery_words().as_deref(), Some("84%"));
}

#[test]
fn battery_shows_the_time_left_when_asked_to() {
    let (_d, mut a) = booted(BatteryShows::TimeLeft);
    fall(&mut a);
    let words = a.battery_words().expect("a battery reading");
    assert!(words.contains(" h ") && words.ends_with(" m"), "{words}");
}

#[test]
fn time_left_falls_back_to_the_percentage_until_there_is_an_estimate() {
    let (_d, mut a) = booted(BatteryShows::TimeLeft);
    a.note_battery(on_battery(90), 0.0);
    a.note_battery(on_battery(90), 120.0);
    assert_eq!(a.battery_words().as_deref(), Some("90%"));
}

#[test]
fn time_left_falls_back_to_the_percentage_while_charging() {
    let (_d, mut a) = booted(BatteryShows::TimeLeft);
    fall(&mut a);
    a.note_battery(
        Battery {
            percent: 84,
            charge: Charge::Charging,
        },
        31.0 * 60.0,
    );
    assert_eq!(a.battery_words().as_deref(), Some("84%"));
}

#[test]
fn battery_shows_is_a_row_after_battery_display_and_flips_on_a_press() {
    use slot_ui::{QuickRow, QuickValue};
    let (_d, a) = booted(BatteryShows::Percent);
    assert_eq!(
        a.quick_value(QuickRow::BatteryShows),
        Some(QuickValue::Percentage)
    );
    let (_d, a) = booted(BatteryShows::TimeLeft);
    assert_eq!(
        a.quick_value(QuickRow::BatteryShows),
        Some(QuickValue::TimeLeft)
    );
    let at = |row| QuickRow::SYSTEM.iter().position(|r| *r == row).unwrap();
    assert_eq!(at(QuickRow::BatteryShows), at(QuickRow::BatteryDisplay) + 1);
    assert_eq!(QuickRow::BatteryShows.label(), "Battery shows");
    assert_eq!(QuickValue::TimeLeft.text(), "Time left");
}

fn resume_written(root: &std::path::Path) -> bool {
    StateRing::new(root, Platform::Gba, Core::Mgba, "Emerald")
        .read_resume()
        .unwrap()
        .is_some()
}

#[test]
fn a_nearly_flat_battery_saves_says_so_and_then_switches_off_once() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.on_battery(on_battery(4));
    assert!(resume_written(d.path()), "the game was not saved");
    assert_eq!(a.toast(), Some(Toast::BatteryLow));
    assert!(!a.powering_off(), "it must give the notice time to be read");
    a.on_battery(on_battery(4));
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    assert!(a.powering_off());
    a.on_battery(on_battery(3));
    assert!(a.powering_off());
}

#[test]
fn a_battery_at_five_percent_is_left_running() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.on_battery(on_battery(5));
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    assert!(!a.powering_off());
    assert!(!resume_written(d.path()));
    assert_eq!(a.toast(), None);
}

#[test]
fn a_low_battery_on_the_charger_does_nothing() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.on_battery(Battery {
        percent: 3,
        charge: Charge::Charging,
    });
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    assert!(!a.powering_off());
    assert_eq!(a.toast(), None);
    assert!(!resume_written(d.path()));
}

#[test]
fn plugging_in_during_the_notice_stops_the_switch_off() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.on_battery(on_battery(4));
    a.on_battery(Battery {
        percent: 4,
        charge: Charge::Charging,
    });
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    assert!(!a.powering_off());
}

#[test]
fn on_the_shelf_the_low_battery_notice_and_save_do_not_happen() {
    let (d, mut a) = booted(BatteryShows::Percent);
    a.on_battery(on_battery(4));
    assert_eq!(a.toast(), None);
    assert!(!resume_written(d.path()));
}
