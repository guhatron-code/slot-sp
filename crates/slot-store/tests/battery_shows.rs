#![cfg(feature = "snes")]

use slot_store::{read_slot_state, write_slot_state, BatteryShows, SlotState};

#[test]
fn battery_shows_the_percentage_unless_told_otherwise() {
    assert_eq!(SlotState::default().battery_shows, BatteryShows::Percent);
}

#[test]
fn battery_shows_survives_a_restart() {
    for shows in [BatteryShows::Percent, BatteryShows::TimeLeft] {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        write_slot_state(
            d.path(),
            &SlotState {
                battery_shows: shows,
                ..SlotState::default()
            },
        )
        .unwrap();
        assert_eq!(read_slot_state(d.path()).battery_shows, shows);
    }
}

#[test]
fn a_state_file_from_before_the_setting_reads_as_the_percentage() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            battery_shows: BatteryShows::TimeLeft,
            ..SlotState::default()
        },
    )
    .unwrap();
    let path = d.path().join("Config/slot.state");
    let text = std::fs::read_to_string(&path).unwrap();
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with("battery_shows="))
        .collect();
    std::fs::write(&path, kept.join("\n") + "\n").unwrap();
    assert_eq!(
        read_slot_state(d.path()).battery_shows,
        BatteryShows::Percent
    );
}

#[test]
fn the_setting_steps_between_its_two_values() {
    assert_eq!(BatteryShows::Percent.step(), BatteryShows::TimeLeft);
    assert_eq!(BatteryShows::TimeLeft.step(), BatteryShows::Percent);
}
