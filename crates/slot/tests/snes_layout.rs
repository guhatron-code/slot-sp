#![cfg(feature = "snes")]

mod common;

use common::{tmp_root_with_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot_gfx::{OUT_H, OUT_W};
use slot_store::{write_slot_state, Platform, Scale, SlotState};

fn playing_on(panel: (u32, u32), scale: Scale) -> App {
    let d = tmp_root_with_carts(&[]);
    std::fs::create_dir_all(d.path().join("Games/SNES")).unwrap();
    std::fs::write(d.path().join("Games/SNES/Kart.sfc"), vec![0u8; 0x200]).unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Kart".into()),
            cart_platform: Some(Platform::Snes),
            clock_set: true,
            scale_snes: scale,
            ..SlotState::default()
        },
    )
    .unwrap();
    let mut a = App::boot(d.path());
    a.set_panel(panel);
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
    a
}

fn device_rect(a: &App, panel: (u32, u32)) -> [f32; 4] {
    let [x, y, w, h] = a.game_layout().rect;
    let (sx, sy) = (panel.0 as f32 / OUT_W as f32, panel.1 as f32 / OUT_H as f32);
    [x * sx, y * sy, w * sx, h * sy]
}

#[test]
fn fit_is_four_by_three_inside_the_panel() {
    for panel in [(640u32, 480u32), (720, 480)] {
        let a = playing_on(panel, Scale::Fit);
        let [x, y, w, h] = a.game_layout().rect;
        assert!(
            x >= 0.0 && y >= 0.0 && x + w <= OUT_W as f32 + 0.01 && y + h <= OUT_H as f32 + 0.01,
            "{panel:?}: {:?} leaves the canvas",
            [x, y, w, h]
        );
        let [_, _, w, h] = device_rect(&a, panel);
        let shape = w / h;
        assert!(
            (shape - 4.0 / 3.0).abs() < 0.01,
            "{panel:?}: the SNES picture is {shape:.3}:1, not 4:3"
        );
    }
}

#[test]
fn integer_is_twice_native() {
    let panel = (720u32, 480u32);
    let a = playing_on(panel, Scale::Integer);
    let [x, y, w, h] = device_rect(&a, panel);
    assert_eq!((w.round(), h.round()), (512.0, 448.0));
    assert_eq!(
        (x.round(), y.round()),
        (((720 - 512) / 2) as f32, ((480 - 448) / 2) as f32)
    );
}
