#![cfg(feature = "timer")]

mod common;

use common::{tmp_root_with_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot_store::{write_slot_state, Platform, SlotState};
use slot_ui::{QuickRow, QuickValue};

fn shelf() -> (tempfile::TempDir, App) {
    std::env::set_var("SLOT_NO_HOME", "1");
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let a = App::boot(d.path());
    (d, a)
}

fn minutes(a: &mut App, n: u32) {
    for _ in 0..n * 60 {
        a.update(1.0);
    }
}

#[test]
fn the_row_sits_in_the_system_menu_with_five_settings() {
    assert!(QuickRow::SYSTEM.contains(&QuickRow::SleepTimer));
    assert_eq!(QuickRow::SleepTimer.label(), "Sleep Timer");
    assert_eq!(QuickRow::ALL.last(), Some(&QuickRow::SleepTimer));
    assert_eq!(QuickRow::SleepTimer.index(), QuickRow::ALL.len() - 1);
    let mins: Vec<u8> = QuickValue::SLEEP
        .iter()
        .map(|v| v.minutes().unwrap_or(0))
        .collect();
    assert_eq!(mins, [0, 15, 30, 60, 90]);
    for (i, v) in QuickValue::ALL.iter().enumerate() {
        assert_eq!(v.index(), i, "{v:?} is out of place");
    }
    assert_eq!(QuickValue::Min90.text(), "90 min");
}

#[test]
fn the_timer_counts_down_puts_the_device_to_sleep_and_turns_itself_off() {
    let (_d, mut a) = shelf();
    assert_eq!(a.sleep_timer(), None);
    a.set_sleep_timer(15);
    let (set, left) = a.sleep_timer().unwrap();
    assert_eq!(set, 15);
    assert!(
        (895..=900).contains(&left),
        "{left} seconds left of fifteen minutes"
    );
    minutes(&mut a, 14);
    assert!(matches!(a.phase(), Phase::Shelf), "the timer fired early");
    minutes(&mut a, 2);
    assert!(matches!(a.phase(), Phase::Doze { .. }), "{:?}", a.phase());
    assert_eq!(a.sleep_timer(), None, "the timer did not turn itself off");
}

#[test]
fn turning_the_timer_off_or_setting_it_again_starts_over() {
    let (_d, mut a) = shelf();
    a.set_sleep_timer(15);
    minutes(&mut a, 10);
    a.set_sleep_timer(0);
    minutes(&mut a, 30);
    assert!(matches!(a.phase(), Phase::Shelf), "a cancelled timer fired");
    a.set_sleep_timer(15);
    minutes(&mut a, 10);
    a.set_sleep_timer(30);
    minutes(&mut a, 25);
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "a timer set again kept its old end"
    );
    minutes(&mut a, 6);
    assert!(matches!(a.phase(), Phase::Doze { .. }));
}

#[test]
fn a_game_in_play_goes_to_sleep_when_the_timer_runs_out() {
    std::env::set_var("SLOT_NO_HOME", "1");
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Emerald".into()),
            cart_platform: Some(Platform::Gba),
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let mut a = App::boot(d.path());
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    a.set_sleep_timer(30);
    minutes(&mut a, 31);
    assert!(
        matches!(a.phase(), Phase::Doze { cart: Some(_) }),
        "{:?}",
        a.phase()
    );
}
