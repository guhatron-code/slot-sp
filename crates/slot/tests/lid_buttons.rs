#![cfg(all(feature = "snes", feature = "music"))]

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slot::app::Phase;
use slot::session::Session;
use slot_input::{Btn, Millis, RawEvent};
use slot_power::{Motor, Power, SimPlatform};
use slot_store::{write_slot_state, Core, Platform, SlotState};

const FRAME_MS: Millis = 16;
const DT: f32 = 1.0 / 60.0;

fn wav(path: &Path, seconds: f32) {
    let rate = 44_100u32;
    let n = (rate as f32 * seconds) as usize;
    let mut data = Vec::with_capacity(n * 4);
    for i in 0..n {
        let s = (12000.0 * (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin()) as i16;
        data.extend_from_slice(&s.to_le_bytes());
        data.extend_from_slice(&s.to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, out).unwrap();
}

/// A card whose slot holds the disc `seated`, so it goes in at boot.
fn card(discs: &[&str], seated: &str, rumble: bool) -> tempfile::TempDir {
    let d = common::tmp_root_with_carts(&[]);
    for disc in discs {
        for track in ["01.wav", "02.wav", "03.wav"] {
            wav(&d.path().join("Music").join(disc).join(track), 20.0);
        }
    }
    seat(d.path(), seated, rumble);
    d
}

fn seat(root: &Path, stem: &str, rumble: bool) {
    write_slot_state(
        root,
        &SlotState {
            cart: Some(stem.into()),
            cart_platform: Some(Platform::Music),
            clock_set: true,
            rumble,
            ..SlotState::default()
        },
    )
    .unwrap();
}

struct Pass {
    session: Session,
    root: PathBuf,
    motor: Motor,
    now: Millis,
}

impl Pass {
    fn boot(root: &Path) -> Self {
        let platform = SimPlatform::at(root.to_path_buf());
        let motor = platform.motor();
        let mut session = Session::boot(root.to_path_buf());
        session
            .app_mut()
            .set_power(Power::new(Box::new(platform), Duration::from_secs(300)));
        Pass {
            session,
            root: root.to_path_buf(),
            motor,
            now: 0,
        }
    }

    fn step(&mut self) {
        self.now += FRAME_MS;
        self.session.feed([], self.now);
        self.session.update(DT);
        std::thread::sleep(Duration::from_millis(10));
    }

    fn event(&mut self, ev: RawEvent) {
        self.now += FRAME_MS;
        self.session.feed([ev], self.now);
        self.session.update(DT);
    }

    fn settle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.step();
        }
    }

    fn play(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !matches!(self.session.app().phase(), Phase::Playing { .. }) {
            assert!(Instant::now() < deadline, "the disc never played");
            self.step();
        }
        self.settle(20);
    }

    /// Holds the buttons for `ms` of the app's own time, and says the most the motor was asked for.
    fn hold(&mut self, buttons: &[Btn], ms: Millis) -> u16 {
        for b in buttons {
            self.event(RawEvent::Down(*b));
        }
        let mut most = 0;
        let until = self.session.app().now() + ms;
        while self.session.app().now() < until {
            self.step();
            most = most.max(self.motor.last());
        }
        for b in buttons {
            self.event(RawEvent::Up(*b));
        }
        for _ in 0..15 {
            self.step();
            most = most.max(self.motor.last());
        }
        most
    }

    fn lid(&mut self, shut: bool) {
        self.event(if shut {
            RawEvent::Down(Btn::Lid)
        } else {
            RawEvent::Up(Btn::Lid)
        });
        self.settle(30);
    }

    fn eject(&mut self) {
        self.event(RawEvent::Down(Btn::Menu));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !matches!(self.session.app().phase(), Phase::Shelf) {
            assert!(Instant::now() < deadline, "the disc never came out");
            self.step();
        }
        self.event(RawEvent::Up(Btn::Menu));
    }

    fn left(&self) -> String {
        slot::persist::read_resume(&self.root, Platform::Music, Core::Music, "Blue")
            .unwrap()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .expect("the disc left no resume state")
    }
}

const HOLD: Millis = 600;

fn shut_over_a_disc(rumble: bool) -> (tempfile::TempDir, Pass) {
    let d = card(&["Blue", "Other"], "Blue", rumble);
    let mut p = Pass::boot(d.path());
    p.play();
    p.lid(true);
    assert!(p.session.app().music_dark(), "the screen stayed lit");
    (d, p)
}

#[test]
fn holding_r1_with_the_lid_shut_plays_the_next_track() {
    let (_d, mut p) = shut_over_a_disc(true);
    p.hold(&[Btn::R1], HOLD);
    p.lid(false);
    p.eject();
    assert!(p.left().contains("track=02.wav"), "{}", p.left());
}

#[test]
fn holding_l1_with_the_lid_shut_goes_back_a_track() {
    let (_d, mut p) = shut_over_a_disc(true);
    p.hold(&[Btn::R1], HOLD);
    p.hold(&[Btn::R1], HOLD);
    p.hold(&[Btn::L1], HOLD);
    p.lid(false);
    p.eject();
    let left = p.left();
    assert!(left.contains("track=02.wav"), "{left}");
}

#[test]
fn holding_both_shoulders_with_the_lid_shut_pauses_and_then_plays_again() {
    let (_d, mut p) = shut_over_a_disc(true);
    p.hold(&[Btn::L1, Btn::R1], HOLD);
    assert!(
        p.session.app().music_dark() && matches!(p.session.app().phase(), Phase::Playing { .. }),
        "the device went to sleep over a paused disc"
    );
    p.settle(20);
    p.lid(false);
    p.eject();
    assert!(p.left().contains("paused=1"), "{}", p.left());

    let (_d, mut p) = shut_over_a_disc(true);
    p.hold(&[Btn::L1, Btn::R1], HOLD);
    p.settle(20);
    p.hold(&[Btn::L1, Btn::R1], HOLD);
    p.lid(false);
    p.eject();
    let left = p.left();
    assert!(
        left.contains("paused=0") && left.contains("track=01.wav"),
        "{left}"
    );
}

#[test]
fn a_short_press_with_the_lid_shut_does_nothing() {
    let (_d, mut p) = shut_over_a_disc(true);
    let most = p.hold(&[Btn::R1], 200);
    p.hold(&[Btn::L1], 200);
    p.hold(&[Btn::L1, Btn::R1], 200);
    assert_eq!(most, 0, "a short press made the motor run");
    p.lid(false);
    p.eject();
    let left = p.left();
    assert!(
        left.contains("track=01.wav") && left.contains("paused=0"),
        "{left}"
    );
}

#[test]
fn one_long_hold_acts_once_however_long_it_lasts() {
    let (_d, mut p) = shut_over_a_disc(true);
    p.hold(&[Btn::R1], 3_000);
    p.lid(false);
    p.eject();
    assert!(p.left().contains("track=02.wav"), "{}", p.left());
}

#[test]
fn the_shoulders_behave_as_before_with_the_lid_open() {
    let d = card(&["Blue", "Other"], "Blue", true);
    let mut p = Pass::boot(d.path());
    p.play();
    let most = p.hold(&[Btn::R1], 200);
    assert_eq!(most, 0, "the motor ran for a plain press");
    p.eject();
    assert!(p.left().contains("track=02.wav"), "{}", p.left());
}

#[test]
fn the_holds_steer_a_disc_playing_behind_the_shelf() {
    let d = card(&["Blue", "Other"], "Blue", true);
    let mut p = Pass::boot(d.path());
    p.play();
    p.eject();
    p.settle(5);
    assert_eq!(p.session.background_disc(), Some("Blue"));
    p.lid(true);
    assert!(p.session.app().music_dark());
    p.hold(&[Btn::R1], HOLD);
    p.hold(&[Btn::L1, Btn::R1], HOLD);
    p.settle(20);
    assert_eq!(
        p.session.background_disc(),
        Some("Blue"),
        "the paused disc was stopped"
    );
    p.hold(&[Btn::L1, Btn::R1], HOLD);
    p.settle(20);
    p.lid(false);
    // Menu with A stops the disc, which writes down where it got to.
    p.event(RawEvent::Down(Btn::Menu));
    p.event(RawEvent::Down(Btn::A));
    p.settle(6);
    p.event(RawEvent::Up(Btn::A));
    p.event(RawEvent::Up(Btn::Menu));
    p.settle(6);
    assert_eq!(p.session.background_disc(), None);
    let left = p.left();
    assert!(left.contains("track=02.wav"), "{left}");
}

#[test]
fn each_hold_gives_one_tick_of_the_motor_when_rumble_is_on() {
    let (_d, mut p) = shut_over_a_disc(true);
    assert!(p.hold(&[Btn::R1], HOLD) > 0, "no tick for next");
    assert!(p.hold(&[Btn::L1], HOLD) > 0, "no tick for previous");
    assert!(p.hold(&[Btn::L1, Btn::R1], HOLD) > 0, "no tick for pause");
    assert_eq!(p.motor.last(), 0, "the motor was left running");
}

#[test]
fn with_rumble_off_a_hold_makes_no_tick() {
    let (_d, mut p) = shut_over_a_disc(false);
    assert_eq!(p.hold(&[Btn::R1], HOLD), 0);
    assert_eq!(p.hold(&[Btn::L1, Btn::R1], HOLD), 0);
    p.lid(false);
    p.eject();
    assert!(p.left().contains("track=02.wav"), "{}", p.left());
}

#[test]
fn a_game_in_the_slot_with_the_lid_shut_is_not_touched() {
    let d = common::tmp_root_with_real_carts(&["Advance Wars"]);
    let (mut s, motor) = common::session_with_platform(d.path());
    let mut now: Millis = 0;
    let mut step = |s: &mut Session, evs: Vec<RawEvent>| {
        now += FRAME_MS;
        s.feed(evs, now);
        s.update(DT);
        std::thread::sleep(Duration::from_millis(5));
    };
    step(&mut s, vec![RawEvent::Down(Btn::A)]);
    step(&mut s, vec![RawEvent::Up(Btn::A)]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "the cart never seated");
        step(&mut s, vec![]);
    }
    step(&mut s, vec![RawEvent::Down(Btn::Lid)]);
    for _ in 0..10 {
        step(&mut s, vec![]);
    }
    assert!(matches!(s.app().phase(), Phase::Doze { .. }));
    step(&mut s, vec![RawEvent::Down(Btn::R1)]);
    let until = s.app().now() + HOLD;
    while s.app().now() < until {
        step(&mut s, vec![]);
        assert_eq!(motor.last(), 0, "the motor ticked for a game");
    }
    step(&mut s, vec![RawEvent::Up(Btn::R1)]);
    assert!(matches!(s.app().phase(), Phase::Doze { .. }));
}
