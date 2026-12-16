#![cfg(all(feature = "snes", target_os = "macos"))]

mod common;

use common::{clocked, tmp_root_with_carts, StubSnapshot};
use slot::app::Phase;
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_power::SimPlatform;
use slot_store::{write_slot_state, Platform, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

fn setup(seated: bool) -> Option<(TempDir, Frontend, Compositor, HeadlessSurface)> {
    // These screens are the shelf's; the Home page has tests of its own.
    std::env::set_var("SLOT_NO_HOME", "1");
    let surface = HeadlessSurface::new().ok()?;
    let mut compositor = Compositor::new(&surface).ok()?;
    let d = tmp_root_with_carts(&[]);
    clocked(d.path());
    std::fs::create_dir_all(d.path().join("Games/SNES")).unwrap();
    for name in ["Super Mario Kart", "ActRaiser", "Chrono Trigger"] {
        let rom = d.path().join(format!("Games/SNES/{name}.sfc"));
        std::fs::write(rom, vec![0u8; 0x200]).unwrap();
    }
    write_slot_state(
        d.path(),
        &SlotState {
            cart: seated.then(|| "Super Mario Kart".into()),
            cart_platform: seated.then_some(Platform::Snes),
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut compositor);
    Some((d, f, compositor, surface))
}

fn frame(f: &mut Frontend, c: &mut Compositor) -> Vec<u8> {
    f.compose(c);
    f.compose(c);
    c.read_frame()
}

fn dump(px: &[u8], name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/snes-{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4)
        .filter(|p| p[0] > 0xd0 && p[1] > 0xd0 && p[2] > 0xd0)
        .count()
}

fn press(f: &mut Frontend, b: Btn) {
    f.app_mut().apply(Action::GbaDown(b));
    f.app_mut().apply(Action::GbaUp(b));
    for _ in 0..10 {
        f.app_mut().update(1.0 / 60.0);
    }
}

/// Set SCRATCH_PNG_DIR to write snes-shelf.png, snes-in-game-menu.png and snes-controls.png.
#[test]
fn the_snes_shelf_menu_and_controls_page_draw() {
    let Some((_d, mut f, mut c, _s)) = setup(false) else {
        eprintln!("no headless surface, skipping");
        return;
    };
    assert_eq!(
        f.app().selected_cart().map(|c| c.platform),
        Some(Platform::Snes),
        "a card of SNES games did not open on the SNES shelf"
    );
    for _ in 0..240 {
        f.app_mut().update(1.0 / 60.0);
    }
    let shelf = frame(&mut f, &mut c);
    dump(&shelf, "shelf");
    assert!(lit(&shelf) > 200, "the SNES shelf drew almost nothing");
    drop((f, c));

    let Some((_d, mut f, mut c, _s)) = setup(true) else {
        return;
    };
    f.app_mut().set_snapshot(StubSnapshot::boxed());
    f.app_mut().on_core_ready();
    for _ in 0..120 {
        f.app_mut().update(1.0 / 60.0);
    }
    assert!(
        matches!(f.app().phase(), Phase::Playing { .. }),
        "{:?}",
        f.app().phase()
    );
    assert_eq!(f.app().playing_platform(), Platform::Snes);

    f.app_mut().apply(Action::QuickMenu);
    for _ in 0..60 {
        f.app_mut().update(1.0 / 60.0);
    }
    assert!(f.app().in_game_menu().is_some(), "the in-game menu is shut");
    let menu = frame(&mut f, &mut c);
    dump(&menu, "in-game-menu");
    assert!(lit(&menu) > 200, "the in-game menu drew almost no type");

    let mut path = vec![QuickRow::GameTurboA];
    while let Some(parent) = path.last().and_then(|r| r.parent_in_game()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(&mut f, Btn::A);
        }
        let hidden = f.app().in_game_hidden();
        for _ in 0..step.position(&hidden) {
            press(&mut f, Btn::Down);
        }
    }
    assert_eq!(f.app().in_game_menu(), Some(QuickRow::GameTurboA));
    let controls = frame(&mut f, &mut c);
    dump(&controls, "controls");
    assert!(
        lit(&controls) > 200,
        "the controls page drew almost no type"
    );
}
