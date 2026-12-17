#![cfg(all(feature = "snes", target_os = "macos"))]

mod common;

use common::{clocked, tmp_root_with_carts};
use slot::app::App;
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_power::SimPlatform;
use slot_store::{read_slot_state, write_slot_state};
use slot_ui::QuickRow;

const NOON: i64 = 1_786_492_800 + 12 * 3_600;

/// Set SCRATCH_PNG_DIR to write night-<name>.png.
fn compose(f: &mut Frontend, c: &mut Compositor, name: &str) -> Vec<u8> {
    f.render(c, (OUT_W, OUT_H));
    f.render(c, (OUT_W, OUT_H));
    let px = c.read_window((OUT_W, OUT_H));
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let file = std::fs::File::create(format!("{dir}/night-{name}.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    px
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row));
}

fn close(a: &mut App) {
    for _ in 0..5 {
        if a.quick_menu().is_some() {
            press(a, Btn::B);
        }
    }
}

fn booted(c: &mut Compositor) -> (tempfile::TempDir, Frontend) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    clocked(d.path());
    let mut s = read_slot_state(d.path());
    s.brightness = 7;
    // Wi-Fi starts off so that turning Travel on and off leaves the bar's icon where it was.
    s.wifi_off = true;
    write_slot_state(d.path(), &s).unwrap();
    let mut f = Frontend::boot(Box::new(
        SimPlatform::at(d.path().to_path_buf()).stopped_at(NOON),
    ));
    f.upload_faces(c);
    (d, f)
}

fn settle(f: &mut Frontend) {
    for _ in 0..100 {
        f.app_mut().update(0.05);
    }
}

#[test]
fn with_the_night_look_and_travel_off_the_frame_is_what_it_was() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let (_d, mut f) = booted(&mut c);
    settle(&mut f);
    let before = compose(&mut f, &mut c, "before");

    // Turn the night look on for an evening hour that is not yet here, then off; the same for Travel.
    for row in [QuickRow::NightLook, QuickRow::Travel] {
        open_at(f.app_mut(), row);
        press(f.app_mut(), Btn::Right);
        close(f.app_mut());
        settle(&mut f);
        if row == QuickRow::Travel {
            let on = compose(&mut f, &mut c, "travel-on");
            assert_ne!(on, before, "Travel changed nothing on screen");
            open_at(f.app_mut(), row);
            press(f.app_mut(), Btn::Right);
            close(f.app_mut());
            settle(&mut f);
        }
    }
    let after = compose(&mut f, &mut c, "after");
    assert_eq!(
        before, after,
        "a frame rendered after turning things on and off differs from the one before"
    );
}

#[test]
fn the_screen_page_and_the_system_page_show_the_new_rows() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let (_d, mut f) = booted(&mut c);
    settle(&mut f);
    let plain = compose(&mut f, &mut c, "shelf");
    open_at(f.app_mut(), QuickRow::NightLook);
    press(f.app_mut(), Btn::Right);
    press(f.app_mut(), Btn::Right);
    press(f.app_mut(), Btn::Right);
    settle(&mut f);
    let screen = compose(&mut f, &mut c, "screen-page");
    assert_ne!(screen, plain);
    close(f.app_mut());
    open_at(f.app_mut(), QuickRow::Travel);
    press(f.app_mut(), Btn::Right);
    settle(&mut f);
    let system = compose(&mut f, &mut c, "system-page");
    assert_ne!(system, screen);
}
