#![cfg(feature = "snes")]

mod common;

use common::{tmp_root_with_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot_input::Btn;
use slot_store::{read_slot_state, write_slot_state, Platform, Scale, SlotState};
use slot_ui::QuickRow;

fn snes_root(gba: &[&str]) -> tempfile::TempDir {
    let d = tmp_root_with_carts(gba);
    std::fs::create_dir_all(d.path().join("Games/SNES")).unwrap();
    std::fs::write(d.path().join("Games/SNES/Kart.sfc"), vec![0u8; 0x200]).unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Kart".into()),
            cart_platform: Some(Platform::Snes),
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    d
}

fn play(a: &mut App) {
    a.set_panel((640, 480));
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "{:?}",
        a.phase()
    );
    assert_eq!(a.playing_platform(), Platform::Snes);
}

fn playing_snes() -> (tempfile::TempDir, App) {
    let d = snes_root(&[]);
    let mut a = App::boot(d.path());
    play(&mut a);
    (d, a)
}

fn press(a: &mut App, b: Btn) {
    a.apply(slot_input::Action::GbaDown(b));
    a.apply(slot_input::Action::GbaUp(b));
}

#[test]
fn a_snes_game_reaches_playing() {
    let (_d, a) = playing_snes();
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.playing_platform(), Platform::Snes);
}

#[test]
fn a_snes_game_fast_forwards_but_does_not_rewind() {
    let (_d, a) = playing_snes();
    assert!(a.may_fast_forward(), "a SNES game cannot fast forward");
    assert!(!a.records_rewind(), "a SNES game still records rewind");
    assert!(!a.may_rewind(), "a SNES game still rewinds");
}

#[test]
fn the_quick_menu_hides_what_snes_does_not_have() {
    let (_d, a) = playing_snes();
    let hidden = a.in_game_hidden();
    for row in [
        QuickRow::Rewind,
        QuickRow::Shader,
        QuickRow::ColourCorrection,
        QuickRow::Bezel,
        QuickRow::Stretch,
        QuickRow::Overlay,
        QuickRow::GameL,
        QuickRow::GameR,
    ] {
        assert!(
            hidden.contains(&row),
            "{row:?} is still offered in a SNES game"
        );
    }
    for row in [
        QuickRow::FastForward,
        QuickRow::FastForwardSound,
        QuickRow::Scale,
    ] {
        assert!(!hidden.contains(&row), "{row:?} is hidden in a SNES game");
    }
    let menu = a.hidden_rows();
    assert!(
        menu.contains(&QuickRow::CheckUpdates),
        "Check for Updates is still offered"
    );
    assert!(!menu.contains(&QuickRow::SnesScale));
    assert!(!menu.contains(&QuickRow::ScreenSnes));
}

#[test]
fn snes_offers_three_scales_and_remembers_the_choice() {
    let (d, mut a) = playing_snes();
    let gba = read_slot_state(d.path()).scale_gba;
    let choices = a.scale_choices(Platform::Snes);
    assert!(choices.len() >= 2, "{choices:?}");
    assert_eq!(choices[0], Scale::Fit);
    assert_eq!(a.resolved_scale(Platform::Snes), Scale::Fit);

    a.apply(slot_input::Action::QuickMenu);
    for _ in 0..QuickRow::Settings.position(&a.in_game_hidden()) {
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.in_game_menu(), Some(QuickRow::Settings));
    press(&mut a, Btn::A);
    assert_eq!(a.in_game_menu(), Some(QuickRow::PlayScreen));
    press(&mut a, Btn::A);
    common::reach(
        &mut a,
        QuickRow::Scale,
        |a| a.in_game_menu(),
        |a| press(a, Btn::Down),
    );
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_scale(Platform::Snes), Scale::Integer);
    drop(a);

    let mut again = App::boot(d.path());
    again.set_panel((640, 480));
    assert_eq!(again.resolved_scale(Platform::Snes), Scale::Integer);
    let state = read_slot_state(d.path());
    assert_eq!(state.scale_snes, Scale::Integer);
    assert_eq!(state.scale_gba, gba);
}

#[test]
fn the_shelf_screen_menu_reaches_the_snes_scale() {
    assert_eq!(QuickRow::ScreenSnes.child(), Some(QuickRow::SnesScale));
    assert_eq!(QuickRow::SnesScale.parent(), Some(QuickRow::ScreenSnes));
    assert!(QuickRow::SCREEN.contains(&QuickRow::ScreenSnes));
}

#[test]
fn the_whole_frame_is_the_picture() {
    let (_d, a) = playing_snes();
    assert_eq!(a.picture_rect(), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(a.source_rect(), slot_gfx::WHOLE_TEXTURE);
}

#[test]
fn a_snes_thumbnail_is_256_by_224() {
    let encoded = slot::thumb::png(&vec![0x40; 256 * 224 * 4], 256, 224).expect("encode");
    let reader = png::Decoder::new(&encoded[..])
        .read_info()
        .expect("read info");
    let info = reader.info();
    assert_eq!((info.width, info.height), (256, 224));
}

#[cfg(target_os = "macos")]
#[test]
fn a_snes_thumbnail_is_256_by_224_and_the_states_screen_takes_it() {
    use slot::frontend::Frontend;
    use slot_gfx::{Compositor, HeadlessSurface};
    use slot_power::SimPlatform;
    use slot_store::{Core, StateRing};

    let thumb = slot::thumb::png(&vec![0x40; 256 * 224 * 4], 256, 224).expect("encode");
    let d = snes_root(&["Zzz"]);
    StateRing::new(d.path(), Platform::Snes, Core::Snes9x, "Kart")
        .push(&[7u8; 64], &thumb, "2026-12-01_10-00-00")
        .expect("push");

    let surface = HeadlessSurface::new().expect("headless gl");
    let mut c = Compositor::new(&surface).expect("compositor");
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut c);
    struct Idle;
    impl slot_input::InputSource for Idle {
        fn poll(&mut self, _now: slot_input::Millis) -> Vec<slot_input::RawEvent> {
            Vec::new()
        }
    }
    let mut input = Idle;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while std::time::Instant::now() < until && !matches!(f.app().phase(), Phase::Playing { .. }) {
        f.advance(&mut input);
        f.compose(&mut c);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        matches!(f.app().phase(), Phase::Playing { .. }),
        "{:?}",
        f.app().phase()
    );
    assert_eq!(f.app().playing_platform(), Platform::Snes);
    assert!(
        !f.app().palette_live(),
        "a SNES game took the Game Boy palette"
    );
    assert!(f.app().in_game_hidden().contains(&QuickRow::Palette));
    f.compose(&mut c);
    assert_eq!(c.game_source_size(), (256, 224));

    f.app_mut().apply(slot_input::Action::Polaroids);
    assert!(
        matches!(f.app().phase(), Phase::Polaroids { .. }),
        "{:?}",
        f.app().phase()
    );
    for _ in 0..30 {
        f.advance(&mut input);
    }
    f.compose(&mut c);

    press(f.app_mut(), Btn::B);
    f.app_mut().apply(slot_input::Action::Eject);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while std::time::Instant::now() < until && !matches!(f.app().phase(), Phase::Shelf) {
        f.advance(&mut input);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        matches!(f.app().phase(), Phase::Shelf),
        "{:?}",
        f.app().phase()
    );
    f.compose(&mut c);
    assert_eq!(
        c.game_source_size(),
        (slot_gfx::SRC_W, slot_gfx::SRC_H),
        "the shelf keeps the SNES source size"
    );
}

#[test]
fn a_snes_game_has_no_bezel_whatever_the_gba_one_is() {
    for scale in [Scale::Fit, Scale::Integer] {
        for panel in [(640u32, 480u32), (720, 480)] {
            let d = snes_root(&[]);
            let mut s = read_slot_state(d.path());
            s.bezel_gba = slot_store::BezelPick::Default;
            s.scale_snes = scale;
            write_slot_state(d.path(), &s).unwrap();
            let mut a = App::boot(d.path());
            a.set_panel(panel);
            play(&mut a);
            assert_eq!(
                a.resolved_bezel(Platform::Snes),
                slot_store::BezelPick::None,
                "{scale:?} on {panel:?}"
            );
            assert!(!a.sp_frame());
        }
    }
}

#[test]
fn a_stale_stretch_mode_does_not_make_a_snes_picture_fill() {
    let (_d, mut a) = playing_snes();
    a.set_video_mode(slot::video_mode::VideoMode::Stretch);
    assert!(!a.picture_fills());
}
