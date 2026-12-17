use slot_power::{clock_words, Estimator};

const MIN: f64 = 60.0;

/// Feeds a gauge that loses `per_hour` percent an hour, read every 30 seconds, for `minutes`.
fn falling(from: f64, per_hour: f64, minutes: f64) -> Estimator {
    let mut e = Estimator::new();
    let mut t = 0.0;
    while t <= minutes * MIN {
        let percent = (from - per_hour * t / 3600.0).floor().max(0.0) as u8;
        e.note(t, percent, true);
        t += 30.0;
    }
    e
}

#[test]
fn there_is_no_estimate_before_enough_has_been_seen() {
    let mut e = Estimator::new();
    assert_eq!(e.minutes_left(), None);
    e.note(0.0, 80, true);
    assert_eq!(e.minutes_left(), None);
    e.note(3.0 * MIN, 78, true);
    assert_eq!(e.minutes_left(), None, "three minutes is too little time");
    let e = falling(80.0, 1.0, 40.0);
    assert_eq!(e.minutes_left(), None, "less than two points have gone");
}

#[test]
fn a_steady_fall_gives_the_time_left() {
    let e = falling(90.0, 12.0, 60.0);
    let left = e.minutes_left().expect("an estimate after an hour");
    assert!((left as i64 - 390).abs() <= 25, "said {left} minutes");
}

#[test]
fn above_an_hour_it_rounds_to_five_minutes_and_below_to_the_minute() {
    let e = falling(90.0, 12.0, 60.0);
    assert_eq!(e.minutes_left().unwrap() % 5, 0);
    let mut e = Estimator::new();
    for i in 0..=30 {
        e.note(i as f64 * MIN, 30 - i as u8, true);
    }
    let left = e.minutes_left().unwrap();
    assert!(left < 60, "{left}");
}

#[test]
fn a_noisy_gauge_does_not_make_the_estimate_jump_about() {
    let mut e = Estimator::new();
    let mut seen = Vec::new();
    for i in 0..=120 {
        let t = i as f64 * 30.0;
        let wobble = [0.0, 1.0, 0.0, 1.0, 1.0, 0.0][i % 6];
        let percent = (80.0 - 10.0 * t / 3600.0 + wobble).floor() as u8;
        e.note(t, percent, true);
        if let Some(m) = e.minutes_left().filter(|_| t > 20.0 * MIN) {
            seen.push(m as i64);
        }
    }
    assert!(seen.len() > 20);
    for pair in seen.windows(2) {
        assert!(
            (pair[0] - pair[1]).abs() <= 20,
            "the estimate went {} then {}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn the_charger_going_in_or_out_starts_the_count_again() {
    let mut e = falling(90.0, 12.0, 30.0);
    assert!(e.minutes_left().is_some());
    e.note(31.0 * MIN, 70, false);
    assert_eq!(e.minutes_left(), None, "charging has no time left");
    e.note(32.0 * MIN, 71, true);
    e.note(40.0 * MIN, 70, true);
    assert_eq!(
        e.minutes_left(),
        None,
        "the old fall must not count after a charge"
    );
}

#[test]
fn a_gauge_that_does_not_move_gives_no_estimate() {
    let mut e = Estimator::new();
    for i in 0..=200 {
        e.note(i as f64 * 30.0, 64, true);
    }
    assert_eq!(e.minutes_left(), None);
}

#[test]
fn an_hour_of_sleep_between_readings_still_counts() {
    let mut e = Estimator::new();
    for i in 0..=20 {
        e.note(i as f64 * 30.0, 80, true);
    }
    e.note(3600.0, 78, true);
    e.note(3630.0, 78, true);
    e.note(3660.0, 77, true);
    assert!(e.minutes_left().is_some());
}

#[test]
fn the_estimate_counts_down_between_readings() {
    let mut e = Estimator::new();
    for i in 0..=60 {
        e.note(i as f64 * 60.0, 90 - (i / 6) as u8 * 1, true);
    }
    let first = e.seconds_left().unwrap();
    for i in 61..=70 {
        e.note(i as f64 * 60.0, 90 - (i / 6) as u8, true);
    }
    assert!(e.seconds_left().unwrap() < first);
}

#[test]
fn time_is_worded_as_hours_and_minutes() {
    assert_eq!(clock_words(35), "35 m");
    assert_eq!(clock_words(160), "2 h 40 m");
    assert_eq!(clock_words(60), "1 h 0 m");
}
