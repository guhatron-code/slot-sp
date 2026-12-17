#![cfg(feature = "music")]

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slot::app::Phase;
use slot::session::Session;
use slot_input::{Btn, Millis, RawEvent};
use slot_store::{write_slot_state, Core, Platform, SlotState};
use slot_ui::QuickRow;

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
fn card(discs: &[&str], seated: &str) -> tempfile::TempDir {
    let d = common::tmp_root_with_carts(&[]);
    for disc in discs {
        for track in ["01.wav", "02.wav", "03.wav"] {
            wav(&d.path().join("Music").join(disc).join(track), 20.0);
        }
    }
    seat(d.path(), seated);
    d
}

fn seat(root: &Path, stem: &str) {
    write_slot_state(
        root,
        &SlotState {
            cart: Some(stem.into()),
            cart_platform: Some(Platform::Music),
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
}

struct Pass {
    session: Session,
    root: PathBuf,
    now: Millis,
}

impl Pass {
    fn boot(root: &Path) -> Self {
        Pass {
            session: Session::boot(root.to_path_buf()),
            root: root.to_path_buf(),
            now: 0,
        }
    }

    fn step(&mut self) {
        self.now += FRAME_MS;
        self.session.feed([], self.now);
        self.session.update(DT);
    }

    fn event(&mut self, ev: RawEvent) {
        self.now += FRAME_MS;
        self.session.feed([ev], self.now);
        self.session.update(DT);
    }

    fn tap(&mut self, b: Btn) {
        self.event(RawEvent::Down(b));
        for _ in 0..3 {
            self.step();
            std::thread::sleep(Duration::from_millis(20));
        }
        self.event(RawEvent::Up(b));
        for _ in 0..3 {
            self.step();
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn until(&mut self, what: &str, cond: impl Fn(&Session) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !cond(&self.session) {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what} in {:?}",
                self.session.app().phase()
            );
            self.step();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn play(&mut self) {
        self.until("the disc to play", |s| {
            matches!(s.app().phase(), Phase::Playing { .. })
        });
    }

    fn frame(&mut self) -> Vec<u8> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(frame) = self.session.frame() {
                return frame.to_vec();
            }
            assert!(Instant::now() < deadline, "timed out waiting for a frame");
            self.step();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn eject(&mut self) {
        self.event(RawEvent::Down(Btn::Menu));
        self.until("the eject", |s| matches!(s.app().phase(), Phase::Shelf));
        self.event(RawEvent::Up(Btn::Menu));
    }

    fn resume(&self, stem: &str) -> Option<String> {
        slot::persist::read_resume(&self.root, Platform::Music, Core::Music, stem)
            .unwrap()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }
}

#[test]
fn a_disc_goes_in_and_plays_on_a_picture_the_panels_size() {
    let d = card(&["Blue"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    assert_eq!(p.session.app().playing_platform(), Platform::Music);
    assert_eq!(p.session.video_size(), Some((720, 480)));
    let lit = |frame: &[u8]| {
        frame
            .chunks_exact(4)
            .filter(|px| px[0] > 0xc0 && px[1] > 0xc0 && px[2] > 0xc0)
            .count()
    };
    let mut frame = p.frame();
    for _ in 0..200 {
        if lit(&frame) > 30 {
            break;
        }
        p.step();
        std::thread::sleep(Duration::from_millis(5));
        frame = p.frame();
    }
    assert_eq!(frame.len(), 720 * 480 * 4);
    assert!(lit(&frame) > 30, "the now-playing screen is blank");
}

#[test]
fn a_disc_has_no_states_rewind_or_fast_forward() {
    let d = card(&["Blue"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    let app = p.session.app();
    assert!(!app.may_rewind() && !app.records_rewind() && !app.may_fast_forward());
    let hidden = app.in_game_hidden();
    for row in [
        QuickRow::States,
        QuickRow::Screenshots,
        QuickRow::Rewind,
        QuickRow::FastForward,
        QuickRow::Scale,
        QuickRow::Shader,
        QuickRow::PlayControls,
    ] {
        assert!(hidden.contains(&row), "{row:?} is offered for a disc");
    }
    assert!(!hidden.contains(&QuickRow::Resume));
    assert!(app.hidden_rows().contains(&QuickRow::CheckUpdates));
    let ring = slot_store::StateRing::new(d.path(), Platform::Music, Core::Music, "Blue");
    p.event(RawEvent::Down(Btn::Select));
    p.tap(Btn::R1);
    p.event(RawEvent::Up(Btn::Select));
    for _ in 0..30 {
        p.step();
    }
    assert!(
        ring.list().unwrap_or_default().is_empty(),
        "a save state was made of a disc"
    );
}

#[test]
fn the_shoulders_skip_tracks_and_the_disc_comes_back_where_it_was() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    p.tap(Btn::R1);
    p.tap(Btn::Right);
    p.eject();
    let left = p.resume("Blue").expect("the disc left no resume state");
    assert!(left.contains("track=02.wav"), "{left}");
    let at: u64 = left
        .lines()
        .find_map(|l| l.strip_prefix("pos_ms=")?.parse().ok())
        .unwrap();
    assert!(at >= 9_000, "the seek was not kept: {at} ms");

    drop(p);
    seat(d.path(), "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    for _ in 0..30 {
        p.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    p.eject();
    let again = p.resume("Blue").unwrap();
    assert!(again.contains("track=02.wav"), "{again}");
    let now: u64 = again
        .lines()
        .find_map(|l| l.strip_prefix("pos_ms=")?.parse().ok())
        .unwrap();
    assert!(now >= at, "the disc started over: {now} ms after {at} ms");
}

#[test]
fn two_albums_of_one_name_keep_their_own_place() {
    let d = card(&["A/Hits", "B/Hits"], "B - Hits");
    let mut p = Pass::boot(d.path());
    p.play();
    p.tap(Btn::R1);
    p.eject();
    assert!(p.resume("B - Hits").unwrap().contains("track=02.wav"));
    assert_eq!(p.resume("A - Hits"), None);
}

#[test]
fn a_disc_that_will_not_play_comes_back_out() {
    let d = common::tmp_root_with_carts(&[]);
    let dir = d.path().join("Music/Bad");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("01.mp3"), b"").unwrap();
    std::fs::write(dir.join("02.flac"), vec![7u8; 500]).unwrap();
    seat(d.path(), "Bad");
    let mut p = Pass::boot(d.path());
    p.until("the disc to come back out", |s| {
        matches!(s.app().phase(), Phase::Shelf)
    });
    assert!(p.session.frame().is_none());
}

fn settle(p: &mut Pass, frames: usize) {
    for _ in 0..frames {
        p.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn shutting_the_lid_on_a_playing_disc_darkens_the_screen_and_plays_on() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 60);
    assert!(p.session.app().music_dark(), "the screen stayed lit");
    assert!(
        matches!(p.session.app().phase(), Phase::Playing { .. }),
        "the disc stopped: {:?}",
        p.session.app().phase()
    );
    // A hold of R1 still works blind: the next track comes on.
    p.event(RawEvent::Down(Btn::R1));
    for _ in 0..40 {
        p.step();
        std::thread::sleep(Duration::from_millis(15));
    }
    p.event(RawEvent::Up(Btn::R1));
    settle(&mut p, 10);
    p.event(RawEvent::Up(Btn::Lid));
    settle(&mut p, 5);
    assert!(
        !p.session.app().music_dark(),
        "opening the lid left the screen dark"
    );
    assert!(matches!(p.session.app().phase(), Phase::Playing { .. }));
    p.eject();
    let left = p.resume("Blue").unwrap();
    assert!(left.contains("track=02.wav"), "{left}");
    let at: u64 = left
        .lines()
        .find_map(|l| l.strip_prefix("pos_ms=")?.parse().ok())
        .unwrap();
    assert!(at > 0, "the disc did not play on in the dark");
}

#[test]
fn a_paused_disc_lets_the_device_doze_and_so_does_one_paused_in_the_dark() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.tap(Btn::A);
    settle(&mut p, 20);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 10);
    assert!(!p.session.app().music_dark());
    assert!(
        matches!(p.session.app().phase(), Phase::Doze { .. }),
        "a paused disc held the device awake: {:?}",
        p.session.app().phase()
    );
    p.event(RawEvent::Up(Btn::Lid));
    settle(&mut p, 10);
    assert!(matches!(p.session.app().phase(), Phase::Playing { .. }));

    p.tap(Btn::A);
    settle(&mut p, 20);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 20);
    assert!(p.session.app().music_dark());
    p.tap(Btn::A);
    settle(&mut p, 30);
    assert!(
        matches!(p.session.app().phase(), Phase::Doze { .. }),
        "pausing in the dark did not let the device doze: {:?}",
        p.session.app().phase()
    );
}

#[test]
fn a_menu_opened_in_the_dark_lets_the_device_doze() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 20);
    assert!(p.session.app().music_dark());
    // A stray press opens the in-game menu, which holds the player: nothing sounds, so nothing keeps the
    // device awake.
    p.tap(Btn::Menu);
    p.until("a silent, held disc to let the device doze", |s| {
        matches!(s.app().phase(), Phase::Doze { .. })
    });
}

#[test]
fn a_game_dozes_as_it_always_did() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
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
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 10);
    assert!(!p.session.app().music_dark());
    assert!(matches!(p.session.app().phase(), Phase::Doze { .. }));
    p.event(RawEvent::Up(Btn::Lid));
    settle(&mut p, 10);
    assert!(matches!(p.session.app().phase(), Phase::Playing { .. }));
}

#[test]
fn a_disc_comes_back_where_it_was_even_when_games_start_fresh() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    p.tap(Btn::R1);
    p.eject();
    drop(p);
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Blue".into()),
            cart_platform: Some(Platform::Music),
            clock_set: true,
            resume_power_on: false,
            resume_insert: false,
            ..SlotState::default()
        },
    )
    .unwrap();
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.eject();
    assert!(p.resume("Blue").unwrap().contains("track=02.wav"));
}

#[cfg(feature = "timer")]
#[test]
fn the_sleep_timer_stops_a_disc_that_would_play_all_night() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 20);
    assert!(p.session.app().music_dark());
    p.session.app_mut().set_sleep_timer(15);
    p.session.update(16.0 * 60.0);
    settle(&mut p, 5);
    assert!(!p.session.app().music_dark());
    assert!(
        matches!(p.session.app().phase(), Phase::Doze { .. }),
        "the disc played on past the sleep timer: {:?}",
        p.session.app().phase()
    );
}

fn place(text: &str) -> (String, u64) {
    let track = text
        .lines()
        .find_map(|l| l.strip_prefix("track="))
        .unwrap_or("")
        .to_string();
    let at = text
        .lines()
        .find_map(|l| l.strip_prefix("pos_ms=")?.parse().ok())
        .unwrap_or(0);
    (track, at)
}

/// Steps until the disc behind the shelf has written its place to the card again.
fn saved_place(p: &mut Pass, stem: &str) -> (String, u64) {
    let before = p.resume(stem);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        p.step();
        std::thread::sleep(Duration::from_millis(1));
        let now = p.resume(stem);
        if now != before {
            return place(&now.unwrap());
        }
        assert!(
            Instant::now() < deadline,
            "the background disc never saved its place"
        );
    }
}

fn chord(p: &mut Pass, b: Btn) {
    p.event(RawEvent::Down(Btn::Menu));
    p.event(RawEvent::Down(b));
    settle(p, 6);
    p.event(RawEvent::Up(b));
    p.event(RawEvent::Up(Btn::Menu));
    settle(p, 6);
}

#[test]
fn a_playing_disc_taken_out_plays_on_behind_the_shelf() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.eject();
    settle(&mut p, 5);
    assert_eq!(p.session.background_disc(), Some("Blue"));
    assert!(p.session.app().music_background());
    let (track, first) = saved_place(&mut p, "Blue");
    assert_eq!(track, "01.wav");
    let (_, second) = saved_place(&mut p, "Blue");
    assert!(
        second > first,
        "the disc stood still behind the shelf: {first} then {second}"
    );

    // Menu with the right shoulder skips a track; Menu with A stops the disc.
    chord(&mut p, Btn::R1);
    assert_eq!(saved_place(&mut p, "Blue").0, "02.wav");
    chord(&mut p, Btn::A);
    settle(&mut p, 10);
    assert_eq!(
        p.session.background_disc(),
        None,
        "Menu and A did not stop the disc"
    );
    assert!(!p.session.app().music_background());
    assert!(matches!(p.session.app().phase(), Phase::Shelf));
}

#[test]
fn putting_the_disc_back_carries_on_and_another_cart_stops_it() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    p.tap(Btn::R1);
    p.eject();
    settle(&mut p, 5);
    assert_eq!(p.session.background_disc(), Some("Blue"));
    let (_, behind) = saved_place(&mut p, "Blue");

    assert_eq!(
        p.session.app().selected_cart().map(|c| c.stem.clone()),
        Some("Blue".to_string())
    );
    p.tap(Btn::A);
    p.play();
    assert_eq!(p.session.background_disc(), None);
    settle(&mut p, 20);
    p.tap(Btn::A);
    settle(&mut p, 10);
    p.eject();
    settle(&mut p, 5);
    assert_eq!(p.session.background_disc(), None, "a paused disc played on");
    let (track, at) = place(&p.resume("Blue").unwrap());
    assert_eq!(
        track, "02.wav",
        "the disc started over when it went back in"
    );
    assert!(
        at >= behind,
        "the disc lost its place: {at} ms after {behind} ms"
    );

    p.tap(Btn::A);
    p.play();
    settle(&mut p, 10);
    p.tap(Btn::A);
    settle(&mut p, 10);
    p.eject();
    settle(&mut p, 5);
    assert_eq!(p.session.background_disc(), Some("Blue"));
    p.tap(Btn::Right);
    settle(&mut p, 30);
    assert_eq!(
        p.session.app().selected_cart().map(|c| c.stem.clone()),
        Some("Other".to_string())
    );
    p.tap(Btn::A);
    p.play();
    assert_eq!(
        p.session.background_disc(),
        None,
        "two discs played at once"
    );
    assert_eq!(p.session.app().playing_platform(), Platform::Music);
}

#[test]
fn the_lid_shut_over_a_background_disc_darkens_the_screen_and_plays_on() {
    let d = card(&["Blue", "Other"], "Blue");
    let mut p = Pass::boot(d.path());
    p.play();
    settle(&mut p, 20);
    p.eject();
    settle(&mut p, 5);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 20);
    assert!(
        p.session.app().music_dark(),
        "the device dozed over a playing disc"
    );
    assert!(matches!(p.session.app().phase(), Phase::Shelf));
    assert_eq!(p.session.background_disc(), Some("Blue"));
    p.event(RawEvent::Up(Btn::Lid));
    settle(&mut p, 5);
    assert!(!p.session.app().music_dark());
    chord(&mut p, Btn::A);
    settle(&mut p, 10);
    p.event(RawEvent::Down(Btn::Lid));
    settle(&mut p, 10);
    assert!(matches!(p.session.app().phase(), Phase::Doze { .. }));
}

/// The Music menu of the list view, from choosing a song to coming back to the menu with it playing.
#[cfg(feature = "home")]
#[test]
fn the_menu_plays_a_chosen_song_and_b_comes_back_to_it_playing() {
    std::env::set_var("SLOT_NO_HOME", "1");
    let d = common::tmp_root_with_carts(&[]);
    for disc in ["Blue", "Other"] {
        for track in ["01.wav", "02.wav", "03.wav"] {
            wav(&d.path().join("Music").join(disc).join(track), 20.0);
        }
    }
    common::clocked(d.path());
    slot_store::ini::write(d.path(), "Config/look.txt", "shelf", "list").unwrap();
    let mut p = Pass::boot(d.path());
    p.until("the shelf", |s| matches!(s.app().phase(), Phase::Shelf));
    p.until("the library", |s| s.app().music_library_ready());
    settle(&mut p, 3);
    let rows = |p: &Pass| {
        p.session
            .app()
            .music_menu_rows()
            .expect("the menu is not up")
    };
    assert_eq!(
        rows(&p),
        (
            "Music".to_string(),
            ["Playlists", "Artists", "Albums", "Songs"]
                .map(String::from)
                .to_vec()
        )
    );

    // Albums, the first album, its second song.
    p.tap(Btn::Down);
    p.tap(Btn::Down);
    p.tap(Btn::A);
    assert_eq!(
        rows(&p),
        (
            "Albums".to_string(),
            vec!["Blue".to_string(), "Other".to_string()]
        )
    );
    p.tap(Btn::A);
    assert_eq!(rows(&p).0, "Blue");
    assert_eq!(rows(&p).1, ["01", "02", "03"]);
    p.tap(Btn::Down);
    p.tap(Btn::A);
    p.play();
    assert_eq!(
        p.session.app().seated_cart().map(|c| c.stem.as_str()),
        Some("Blue")
    );
    settle(&mut p, 20);

    // B takes the disc out, back to the list it was chosen from, and it plays on from the song chosen.
    p.tap(Btn::B);
    p.until("the menu again", |s| {
        matches!(s.app().phase(), Phase::Shelf)
    });
    settle(&mut p, 5);
    assert_eq!(p.session.background_disc(), Some("Blue"));
    assert_eq!(rows(&p).0, "Blue");
    assert_eq!(saved_place(&mut p, "Blue").0, "02.wav");

    // B again goes up a level at a time, and Now playing leads back to the disc.
    p.tap(Btn::B);
    p.tap(Btn::B);
    assert_eq!(rows(&p).1[0], "Now playing");
    p.tap(Btn::Up);
    p.tap(Btn::Up);
    p.tap(Btn::A);
    p.play();
    assert_eq!(
        p.session.app().seated_cart().map(|c| c.stem.as_str()),
        Some("Blue")
    );
    assert_eq!(
        p.session.background_disc(),
        None,
        "the disc is in the slot and behind it"
    );
}
