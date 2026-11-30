#![cfg(feature = "snes")]

mod common;

use slot::app::{App, Phase};
use slot::input::Pad;
use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};
use slot_retro::{mask_for, ButtonMask};
use slot_store::{write_controls, write_slot_state, Controls, GameButton, Platform, SlotState};
use slot_ui::{QuickMenuFaces, QuickRow};

fn snes_root() -> tempfile::TempDir {
    let d = common::tmp_root_with_carts(&[]);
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

fn unbound_turbo() -> Controls {
    let mut c = Controls::default();
    c.set_game(GameButton::TurboA, None);
    c.set_game(GameButton::TurboB, None);
    c
}

fn play(a: &mut App, platform: Platform) {
    a.set_panel((640, 480));
    a.set_snapshot(common::StubSnapshot::boxed());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "{:?}",
        a.phase()
    );
    assert_eq!(a.playing_platform(), platform);
}

fn playing_snes(controls: Option<Controls>) -> (tempfile::TempDir, App) {
    let d = snes_root();
    if let Some(c) = controls {
        write_controls(d.path(), &c).unwrap();
    }
    let mut a = App::boot(d.path());
    play(&mut a, Platform::Snes);
    (d, a)
}

fn playing_gba(controls: Option<Controls>) -> (tempfile::TempDir, App) {
    let d = common::tmp_root_with_carts(&["Zelda"]);
    if let Some(c) = controls {
        write_controls(d.path(), &c).unwrap();
    }
    let a = common::app_playing_in(d.path(), "Zelda");
    assert_eq!(a.playing_platform(), Platform::Gba);
    (d, a)
}

fn holding(buttons: &[Btn]) -> Pad {
    let mut pad = Pad::default();
    for b in buttons {
        pad.apply(Action::GbaDown(*b));
    }
    pad
}

#[test]
fn with_turbo_unbound_a_snes_game_still_gets_x_and_y() {
    let (_d, a) = playing_snes(Some(unbound_turbo()));
    assert_eq!(a.pad_mask(&holding(&[Btn::X])), ButtonMask(ButtonMask::X));
    assert_eq!(a.pad_mask(&holding(&[Btn::Y])), ButtonMask(ButtonMask::Y));
    assert_eq!(
        a.pad_mask(&holding(&[Btn::X, Btn::Y, Btn::A])),
        ButtonMask(ButtonMask::X | ButtonMask::Y | ButtonMask::A)
    );
}

#[test]
fn with_turbo_bound_to_its_defaults_x_and_y_carry_through_once_and_steady() {
    let (_d, a) = playing_snes(None);
    assert_eq!(a.controls(), Controls::default());
    for (btn, bit) in [(Btn::X, ButtonMask::X), (Btn::Y, ButtonMask::Y)] {
        let mask = a.pad_mask(&holding(&[btn]));
        assert_eq!(mask, ButtonMask(bit), "{btn:?}");
        for frame in 0..12 {
            assert_eq!(
                mask_for(true, mask, frame),
                ButtonMask(bit),
                "{btn:?} pulses on frame {frame}"
            );
        }
    }
}

#[test]
fn a_snes_game_shows_the_l_and_r_rows() {
    let (_d, a) = playing_snes(None);
    let hidden = a.in_game_hidden();
    assert!(!hidden.contains(&QuickRow::GameL), "{hidden:?}");
    assert!(!hidden.contains(&QuickRow::GameR), "{hidden:?}");
}

#[test]
fn a_snes_game_names_the_turbo_rows_after_x_and_y() {
    let (_d, a) = playing_snes(None);
    assert_eq!(a.in_game_label(QuickRow::GameTurboA), "X Button");
    assert_eq!(a.in_game_label(QuickRow::GameTurboB), "Y Button");
    assert_eq!(a.in_game_label(QuickRow::GameL), "L Button");
    assert_eq!(a.in_game_label(QuickRow::GameA), "A Button");
}

#[test]
fn a_gba_game_keeps_its_turbo_rows_and_unbound_turbo_means_none() {
    let (_d, a) = playing_gba(Some(unbound_turbo()));
    assert_eq!(a.in_game_label(QuickRow::GameTurboA), "Turbo A");
    assert_eq!(a.in_game_label(QuickRow::GameTurboB), "Turbo B");
    assert_eq!(a.pad_mask(&holding(&[Btn::X, Btn::Y])), ButtonMask(0));
    let hidden = a.in_game_hidden();
    assert!(!hidden.contains(&QuickRow::GameL), "{hidden:?}");
    assert!(!hidden.contains(&QuickRow::GameR), "{hidden:?}");
}

#[test]
fn a_gba_game_with_default_turbo_still_pulses() {
    let (_d, a) = playing_gba(None);
    let mask = a.pad_mask(&holding(&[Btn::X]));
    assert_eq!(mask, ButtonMask(ButtonMask::X));
    let frames: Vec<u16> = (0..12).map(|f| mask_for(false, mask, f).0).collect();
    assert!(
        frames.contains(&ButtonMask::A) && frames.contains(&0),
        "{frames:?}"
    );
}

fn press(a: &mut App, b: Btn) {
    a.apply(Action::GbaDown(b));
    a.apply(Action::GbaUp(b));
}

fn in_game_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent_in_game()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        let hidden = a.in_game_hidden();
        for _ in 0..step.position(&hidden) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.in_game_menu(), Some(row));
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
}

const SNES_X_UNLIT: usize = 900;
const SNES_X_LIT: usize = 950;

/// One label pair per row, ids 100+ unlit and 300+ lit, then the SNES-named pair for each renamed row.
fn label_faces(a: &mut App) {
    let id = TexId::from_raw;
    let mut labels: Vec<_> = (0..QuickRow::ALL.len())
        .map(|i| [(id(100 + i), 80, 40), (id(300 + i), 80, 40)])
        .collect();
    labels.extend(
        (0..QuickRow::SNES_RENAMED.len())
            .map(|k| [(id(SNES_X_UNLIT + k), 80, 40), (id(SNES_X_LIT + k), 80, 40)]),
    );
    let legend = [70, 110, 80, 90, 85, 75, 95, 90];
    a.set_quick_menu_faces(QuickMenuFaces {
        labels,
        pointer: (id(700), 16, 40),
        values: Vec::new(),
        legend: std::array::from_fn(|i| (id(400 + i), legend[i])),
        legend_light: std::array::from_fn(|i| (id(400 + i), legend[i])),
        descriptions: [(id(410), 300, 44), (id(411), 340, 44)],
    });
}

fn drawn(a: &App) -> Vec<usize> {
    let mut out = Vec::new();
    a.draw(&mut out);
    let texes: Vec<TexId> = out
        .iter()
        .filter_map(|d| match *d {
            Draw::Tex { tex, .. } => Some(tex),
            _ => None,
        })
        .collect();
    (0..1000)
        .filter(|i| texes.contains(&TexId::from_raw(*i)))
        .collect()
}

#[test]
fn the_snes_controls_page_draws_the_x_and_y_labels() {
    let (_d, mut a) = playing_snes(None);
    label_faces(&mut a);
    in_game_at(&mut a, QuickRow::GameTurboA);
    let shown = drawn(&a);
    let turbo_a = QuickRow::GameTurboA.index();
    assert!(
        shown.contains(&SNES_X_LIT),
        "no lit X Button label in {shown:?}"
    );
    assert!(
        shown.contains(&(SNES_X_UNLIT + 1)),
        "no Y Button label in {shown:?}"
    );
    assert!(
        !shown.contains(&(300 + turbo_a)),
        "the Turbo A label is still drawn"
    );
}

#[test]
fn the_gba_controls_page_keeps_the_turbo_labels() {
    let (_d, mut a) = playing_gba(None);
    label_faces(&mut a);
    in_game_at(&mut a, QuickRow::GameTurboA);
    let shown = drawn(&a);
    assert!(
        shown.contains(&(300 + QuickRow::GameTurboA.index())),
        "{shown:?}"
    );
    assert!(!shown.contains(&SNES_X_LIT) && !shown.contains(&(SNES_X_UNLIT + 1)));
}
