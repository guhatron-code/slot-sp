#![cfg(all(feature = "snes", feature = "geist", target_os = "macos"))]

mod common;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use common::{clocked, tmp_root_with_carts};
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{Btn, InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_ui::QuickRow;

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

fn run_for(f: &mut Frontend, input: &mut Script, secs: f32) {
    let until = Instant::now() + Duration::from_secs_f32(secs);
    while Instant::now() < until {
        f.advance(input);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn composed(f: &mut Frontend, c: &mut Compositor, name: &str) -> Vec<u8> {
    f.compose(c);
    let px = c.read_frame();
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let file = std::fs::File::create(format!("{dir}/cheats-{name}.png")).expect("create png");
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

fn count(px: &[u8], want: [u8; 3]) -> usize {
    px.chunks(4).filter(|p| p[..3] == want).count()
}

fn long_file() -> String {
    let mut text = String::from("cheats = 14\n");
    for n in 0..14 {
        let desc = match n {
            3 => "Infinite health and magic and arrows and bombs and rupees for every single room"
                .to_string(),
            n => format!("Cheat number {n}"),
        };
        text.push_str(&format!(
            "cheat{n}_desc = \"{desc}\"\ncheat{n}_code = \"7E0DBF{n:02X}\"\ncheat{n}_enable = \"{}\"\n",
            n == 1
        ));
    }
    text
}

#[test]
fn the_cheats_page_is_a_plain_list_with_the_row_in_hand_marked_and_each_cheat_on_or_off() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    clocked(d.path());
    std::fs::write(d.path().join("Cheats/GBA/Emerald.cht"), long_file()).expect("cht");
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut c);
    let mut input = Script(VecDeque::new());
    tap(&mut f, &mut input, Btn::A);
    run_for(&mut f, &mut input, 4.0);
    tap(&mut f, &mut input, Btn::Menu);
    run_for(&mut f, &mut input, 0.5);
    assert_eq!(
        f.app().in_game_menu(),
        Some(QuickRow::Resume),
        "{:?}",
        f.app().phase()
    );
    for _ in 0..12 {
        if f.app().in_game_menu() == Some(QuickRow::Cheats) {
            break;
        }
        tap(&mut f, &mut input, Btn::Down);
    }
    assert_eq!(f.app().in_game_menu(), Some(QuickRow::Cheats));
    run_for(&mut f, &mut input, 0.2);
    let menu = composed(&mut f, &mut c, "menu");
    tap(&mut f, &mut input, Btn::A);
    run_for(&mut f, &mut input, 0.4);
    let page = composed(&mut f, &mut c, "page");
    tap(&mut f, &mut input, Btn::Down);
    tap(&mut f, &mut input, Btn::A);
    run_for(&mut f, &mut input, 0.4);
    let flipped = composed(&mut f, &mut c, "flipped");

    let ground = [0x0d, 0x0f, 0x16];
    for (name, px) in [("page", &page), ("flipped", &flipped)] {
        assert!(
            count(px, ground) > (OUT_W * OUT_H) as usize / 2,
            "{name}: the plain ground is not under the page"
        );
    }
    assert_ne!(menu, page, "the page did not replace the menu");
    assert_ne!(page, flipped, "flipping a cheat changed nothing on screen");
    assert!(
        count(&page, [0x2a, 0x2b, 0x34]) > 2000,
        "no box behind the row in hand"
    );
    let bright = |px: &[u8]| {
        px.chunks(4)
            .filter(|p| p[..3].iter().all(|&v| v > 0xd0))
            .count()
    };
    assert!(bright(&page) > 800, "the cheats' words are not drawn");

    for y in [0usize, 1, 2, 3] {
        for x in [0usize, 360, 719] {
            let o = (y * OUT_W as usize + x) * 4;
            assert_eq!(page[o..o + 3], ground, "({x}, {y}) is not ground");
        }
    }
}
