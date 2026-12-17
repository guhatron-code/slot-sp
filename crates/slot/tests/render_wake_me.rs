#![cfg(all(feature = "snes", target_os = "macos"))]

mod common;

use std::collections::VecDeque;

use common::{clocked, tmp_root_with_carts};
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{Btn, InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_ui::{QuickRow, MOUTH_H};

struct Script(VecDeque<Vec<RawEvent>>);

impl InputSource for Script {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.0.pop_front().unwrap_or_default()
    }
}

fn tap(f: &mut Frontend, input: &mut Script, btn: Btn) {
    input.0.push_back(vec![RawEvent::Down(btn)]);
    f.advance(input);
    input.0.push_back(vec![RawEvent::Up(btn)]);
    f.advance(input);
}

fn picture(f: &mut Frontend, c: &mut Compositor, name: &str) -> Vec<u8> {
    // A page or a fade that has just begun is still moving; the personal build's menus are looked at once
    // they have come to rest.
    if cfg!(feature = "geist") {
        for _ in 0..6 {
            f.app_mut().update(0.1);
        }
    }
    f.compose(c);
    let px = c.read_frame();
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let file = std::fs::File::create(format!("{dir}/wake-me-{name}.png")).expect("create png");
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .expect("png header")
            .write_image_data(&px)
            .expect("png data");
    }
    px
}

/// How many bright pixels lie in the box.
fn ink(px: &[u8], xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> usize {
    let mut n = 0;
    for y in ys {
        for x in xs.clone() {
            let o = (y * OUT_W as usize + x) * 4;
            if px[o..o + 3].iter().all(|c| *c > 0x70) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn the_wake_me_row_shows_its_value_and_says_the_motor_ignores_rumble() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    clocked(d.path());
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    common::connect(f.app_mut());
    f.upload_faces(&mut c);
    let mut input = Script(VecDeque::new());
    tap(&mut f, &mut input, Btn::Menu);
    for _ in 0..QuickRow::System.position(&[]) {
        tap(&mut f, &mut input, Btn::Down);
    }
    tap(&mut f, &mut input, Btn::A);
    for _ in 0..QuickRow::WakeMe.position(&f.app().hidden_rows()) {
        tap(&mut f, &mut input, Btn::Down);
    }
    assert_eq!(f.app().quick_menu(), Some(QuickRow::WakeMe));
    let off = picture(&mut f, &mut c, "off");
    let (w, h) = (OUT_W as usize, OUT_H as usize);
    let value = (w - 160)..(w - 20);
    let row = {
        let hidden = f.app().hidden_rows();
        slot_ui::quick_row_top_at(
            slot_ui::Canvas::FRAMED,
            QuickRow::WakeMe,
            QuickRow::WakeMe,
            &hidden,
        ) as usize
    };
    assert!(
        ink(&off, value.clone(), row..row + 44) > 20,
        "the row shows no value"
    );
    let note = (h - MOUTH_H as usize - 60)..(h - MOUTH_H as usize);
    assert!(
        ink(&off, 60..w - 60, note.clone()) > 100,
        "the row has no line under it"
    );
    tap(&mut f, &mut input, Btn::Right);
    tap(&mut f, &mut input, Btn::Right);
    let ten = picture(&mut f, &mut c, "ten");
    assert_ne!(
        ink(&ten, value.clone(), row..row + 44),
        ink(&off, value, row..row + 44),
        "the value did not change from Off to 10 m"
    );
}
