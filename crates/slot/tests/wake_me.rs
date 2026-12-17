#![cfg(feature = "snes")]

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use common::{tmp_root_with_carts, tmp_root_with_real_carts};
use slot::app::{App, Phase};
use slot::audio::Sfx;
use slot::session::Session;
use slot::wake_me::MINUTES;
use slot_input::{Action, Btn, Millis, RawEvent};
use slot_power::{Battery, Charge, LedState, Motor, Platform, Power, SimPlatform};
use slot_store::{write_slot_state, SlotState};
use slot_ui::{QuickRow, Toast};

const DT: f32 = 1.0 / 60.0;
const FRAME_MS: Millis = 16;

/// The simulated device, counting the times it was put to sleep.
struct Watched {
    inner: SimPlatform,
    sleeps: Arc<AtomicUsize>,
}

impl Platform for Watched {
    fn set_backlight(&mut self, step: u8) {
        self.inner.set_backlight(step)
    }
    fn battery(&self) -> Option<Battery> {
        self.inner.battery()
    }
    fn charge(&self) -> Charge {
        self.inner.charge()
    }
    fn set_led(&mut self, state: LedState) {
        self.inner.set_led(state)
    }
    fn poweroff(&mut self) -> ! {
        self.inner.poweroff()
    }
    fn restart(&mut self) -> ! {
        self.inner.restart()
    }
    fn root(&self) -> &Path {
        self.inner.root()
    }
    fn now(&self) -> i64 {
        self.inner.now()
    }
    fn set_clock(&mut self, secs: i64) {
        self.inner.set_clock(secs)
    }
    fn set_network_time(&mut self, on: bool) {
        self.inner.set_network_time(on)
    }
    fn set_rumble(&mut self, strength: u16) {
        self.inner.set_rumble(strength)
    }
    fn sleep(&mut self) {
        self.sleeps.fetch_add(1, Ordering::Relaxed);
    }
}

struct Rig {
    session: Session,
    motor: Motor,
    sleeps: Arc<AtomicUsize>,
    now: Millis,
}

impl Rig {
    fn boot(root: &Path) -> Rig {
        let inner = SimPlatform::at(root.to_path_buf());
        let motor = inner.motor();
        let sleeps = Arc::new(AtomicUsize::new(0));
        let mut session = Session::boot(root.to_path_buf());
        session.app_mut().set_power(Power::new(
            Box::new(Watched {
                inner,
                sleeps: sleeps.clone(),
            }),
            Duration::from_secs(300),
        ));
        Rig {
            session,
            motor,
            sleeps,
            now: 0,
        }
    }

    fn frame(&mut self, events: Vec<RawEvent>) {
        self.now += FRAME_MS;
        self.session.feed(events, self.now);
        self.session.update(DT);
    }

    /// Lets whole seconds go by, leaving `keep` seconds of the stretch to be walked frame by frame.
    fn skip_to(&mut self, secs_from_now: u32, keep: u32) {
        for _ in 0..secs_from_now.saturating_sub(keep) {
            self.session.update(1.0);
        }
    }

    /// Walks `secs` seconds frame by frame and says when, in milliseconds from the start, the motor came on.
    fn pulses_in(&mut self, secs: u32) -> Vec<u32> {
        let mut starts = Vec::new();
        let mut on = false;
        for i in 0..secs * 60 {
            self.frame(vec![]);
            let now_on = self.motor.last() > 0;
            if now_on && !on {
                starts.push((i as f32 * DT * 1000.0) as u32);
            }
            on = now_on;
        }
        starts
    }

    fn press(&mut self, btn: Btn) {
        self.frame(vec![RawEvent::Down(btn)]);
        self.frame(vec![]);
        self.frame(vec![RawEvent::Up(btn)]);
        self.frame(vec![]);
    }

    fn lid(&mut self, shut: bool) {
        self.frame(vec![if shut {
            RawEvent::Down(Btn::Lid)
        } else {
            RawEvent::Up(Btn::Lid)
        }]);
        for _ in 0..30 {
            self.frame(vec![]);
        }
    }

    fn phase(&self) -> &Phase {
        self.session.app().phase()
    }
}

fn card(rumble: bool, real: bool) -> tempfile::TempDir {
    std::env::set_var("SLOT_NO_HOME", "1");
    let d = match real {
        true => tmp_root_with_real_carts(&["Advance Wars"]),
        false => tmp_root_with_carts(&["Emerald", "Fusion"]),
    };
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            rumble,
            ..SlotState::default()
        },
    )
    .unwrap();
    d
}

fn app() -> (tempfile::TempDir, App) {
    let d = card(true, false);
    let a = App::boot(d.path());
    (d, a)
}

fn minutes(a: &mut App, n: u32) {
    for _ in 0..n * 60 {
        a.update(1.0);
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

#[test]
fn the_row_comes_straight_after_the_sleep_timer_with_nine_settings() {
    let at = QuickRow::SYSTEM
        .iter()
        .position(|r| *r == QuickRow::SleepTimer)
        .unwrap();
    assert_eq!(QuickRow::SYSTEM[at + 1], QuickRow::WakeMe);
    assert_eq!(QuickRow::WakeMe.label(), "Wake me in");
    assert_eq!(
        QuickRow::ALL[QuickRow::WakeMe.index()],
        QuickRow::WakeMe,
        "the row is out of place in the list of all rows"
    );
    assert_eq!(MINUTES, [0, 5, 10, 15, 20, 30, 45, 60, 90]);
}

#[test]
fn the_row_shows_the_time_left_and_off_cancels() {
    let (_d, mut a) = app();
    assert_eq!(a.wake_text(), "Off");
    a.set_wake_timer(45);
    assert_eq!(a.wake_text(), "45 m");
    minutes(&mut a, 3);
    assert_eq!(a.wake_text(), "42 m");
    a.set_wake_timer(0);
    assert_eq!(a.wake_text(), "Off");
    assert_eq!(a.wake_timer(), None);
    minutes(&mut a, 60);
    assert!(!a.wake_ringing(), "a cancelled timer rang");
}

#[test]
fn a_new_choice_starts_the_count_again() {
    let (_d, mut a) = app();
    a.set_wake_timer(10);
    minutes(&mut a, 8);
    a.set_wake_timer(10);
    assert_eq!(a.wake_text(), "10 m");
    minutes(&mut a, 8);
    assert!(!a.wake_ringing(), "the old end was kept");
    minutes(&mut a, 2);
    a.update(0.5);
    assert!(a.wake_ringing());
}

#[test]
fn the_row_steps_through_its_values_in_the_settings_menu() {
    let (_d, mut a) = app();
    a.apply(Action::QuickMenu);
    for _ in 0..12 {
        if a.quick_menu() == Some(QuickRow::System) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::System));
    press(&mut a, Btn::A);
    for _ in 0..12 {
        if a.quick_menu() == Some(QuickRow::WakeMe) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::WakeMe));
    press(&mut a, Btn::Right);
    assert_eq!(a.wake_timer().map(|(m, _)| m), Some(5));
    press(&mut a, Btn::Right);
    assert_eq!(a.wake_timer().map(|(m, _)| m), Some(10));
    press(&mut a, Btn::Left);
    press(&mut a, Btn::Left);
    assert_eq!(a.wake_timer(), None, "Off did not cancel");
    press(&mut a, Btn::Left);
    assert_eq!(a.wake_timer().map(|(m, _)| m), Some(90));
}

#[test]
fn when_time_is_up_a_notice_and_a_chime_come() {
    let (_d, mut a) = app();
    a.set_wake_timer(5);
    minutes(&mut a, 4);
    assert_eq!(a.toast(), None);
    a.take_sfx();
    minutes(&mut a, 1);
    a.update(0.5);
    assert!(a.wake_ringing());
    assert_eq!(a.toast(), Some(Toast::TimesUp));
    assert_eq!(Toast::TimesUp.text(), "Time's up");
    assert_eq!(a.take_sfx(), Some(Sfx::Chime));
    assert!(
        !Sfx::Chime.render(48_000).is_empty() && Sfx::Chime.render(48_000).len() < 200_000,
        "the chime has no sound, or is too long"
    );
}

#[test]
fn the_alarm_stops_by_itself_after_a_minute() {
    let (_d, mut a) = app();
    a.set_wake_timer(5);
    minutes(&mut a, 5);
    a.update(0.5);
    assert!(a.wake_ringing());
    for _ in 0..55 {
        a.update(1.0);
    }
    assert!(a.wake_ringing(), "the alarm stopped early");
    for _ in 0..8 {
        a.update(1.0);
    }
    assert!(!a.wake_ringing());
    assert!(!a.wake_motor());
}

#[test]
fn the_motor_gives_three_pulses_a_second_apart_every_five_seconds() {
    let d = card(true, false);
    let mut r = Rig::boot(d.path());
    r.session.app_mut().set_wake_timer(5);
    r.skip_to(5 * 60, 2);
    r.session.update(0.5);
    let starts = r.pulses_in(14);
    let near = |got: u32, want: u32| got.abs_diff(want) <= 60;
    let want = [0, 1000, 2000, 5000, 6000, 7000, 10000, 11000, 12000];
    assert_eq!(starts.len(), want.len(), "{starts:?}");
    let first = starts[0];
    for (got, want) in starts.iter().zip(want) {
        assert!(near(*got - first, want), "{starts:?}");
    }
}

#[test]
fn with_rumble_off_the_motor_still_pulses_for_the_alarm() {
    let d = card(false, false);
    let mut r = Rig::boot(d.path());
    r.session.app_mut().set_wake_timer(5);
    r.skip_to(5 * 60, 2);
    assert!(!r.session.app().rumble_enabled());
    assert!(!r.pulses_in(8).is_empty(), "the motor never ran");
}

#[test]
fn a_button_stops_the_alarm_and_does_nothing_else() {
    let d = card(true, false);
    let mut r = Rig::boot(d.path());
    r.session.app_mut().set_wake_timer(5);
    r.skip_to(5 * 60, 2);
    r.pulses_in(3);
    assert!(r.session.app().wake_ringing());
    r.press(Btn::A);
    assert!(!r.session.app().wake_ringing(), "the alarm went on");
    assert_eq!(r.motor.last(), 0, "the motor went on");
    assert!(
        matches!(r.phase(), Phase::Shelf),
        "A also put a cart in: {:?}",
        r.phase()
    );
    assert!(r.pulses_in(8).is_empty(), "the alarm came back");
    // With no alarm the same press does its usual work.
    r.press(Btn::A);
    for _ in 0..30 {
        r.frame(vec![]);
    }
    assert!(!matches!(r.phase(), Phase::Shelf), "A did nothing after");
}

#[test]
fn it_fires_with_the_lid_shut_and_the_device_stays_awake_until_then() {
    let d = card(true, false);
    let mut r = Rig::boot(d.path());
    r.session.app_mut().set_wake_timer(10);
    r.lid(true);
    assert!(matches!(r.phase(), Phase::Doze { .. }));
    r.skip_to(10 * 60, 2);
    assert_eq!(
        r.sleeps.load(Ordering::Relaxed),
        0,
        "the device went to sleep with a wake-me counting"
    );
    assert!(!r.pulses_in(4).is_empty(), "no buzz with the lid shut");
    assert!(r.session.app().wake_ringing());
    assert!(matches!(r.phase(), Phase::Doze { .. }));
    // A button stops it; the device then goes to sleep as the lid had asked.
    r.press(Btn::B);
    assert!(!r.session.app().wake_ringing());
    assert!(matches!(r.phase(), Phase::Doze { .. }));
    assert_eq!(r.sleeps.load(Ordering::Relaxed), 1);
}

#[test]
fn without_a_wake_me_the_lid_puts_the_device_to_sleep_at_once() {
    let d = card(true, false);
    let mut r = Rig::boot(d.path());
    r.lid(true);
    assert_eq!(r.sleeps.load(Ordering::Relaxed), 1);
}

#[test]
fn it_fires_over_a_game_in_the_slot() {
    let d = card(true, true);
    let mut r = Rig::boot(d.path());
    r.press(Btn::A);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !matches!(r.phase(), Phase::Playing { .. }) {
        assert!(
            std::time::Instant::now() < deadline,
            "the cart never seated"
        );
        r.frame(vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
    r.session.app_mut().set_wake_timer(5);
    r.lid(true);
    assert!(matches!(r.phase(), Phase::Doze { cart: Some(_) }));
    r.skip_to(5 * 60, 2);
    assert_eq!(r.sleeps.load(Ordering::Relaxed), 0, "the device slept");
    assert!(!r.pulses_in(4).is_empty(), "no buzz over the game");
    r.press(Btn::B);
    assert!(!r.session.app().wake_ringing());
    assert!(
        matches!(r.phase(), Phase::Doze { cart: Some(_) }),
        "{:?}",
        r.phase()
    );
    r.lid(false);
    assert!(matches!(r.phase(), Phase::Playing { .. }));
}

#[test]
fn it_fires_on_a_game_with_the_lid_open() {
    let d = card(true, true);
    let mut r = Rig::boot(d.path());
    r.press(Btn::A);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !matches!(r.phase(), Phase::Playing { .. }) {
        assert!(
            std::time::Instant::now() < deadline,
            "the cart never seated"
        );
        r.frame(vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
    r.session.app_mut().set_wake_timer(5);
    r.skip_to(5 * 60, 2);
    assert!(!r.pulses_in(4).is_empty(), "no buzz in the game");
    assert_eq!(r.session.app().toast(), Some(Toast::TimesUp));
}
