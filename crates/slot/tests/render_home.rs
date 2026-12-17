#![cfg(all(feature = "home", target_os = "macos"))]

mod common;

use common::{clocked, tmp_root_with_carts};
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_power::SimPlatform;
use slot_store::{
    format_stamp, read_slot_state, write_slot_state, Core, Platform, Recent, SlotState, StateRing,
};

/// Set SCRATCH_PNG_DIR to write home.png.
/// One test wants slot to open on Home and the other not, and both say so through the same environment
/// variable, so they take turns.
static HOME_SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn the_home_page_draws_over_the_wallpaper() {
    let _one_at_a_time = HOME_SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let d = tmp_root_with_carts(&[
        "Pokemon Emerald",
        "Metroid Fusion",
        "Zero Mission",
        "Advance Wars",
    ]);
    clocked(d.path());
    let now = read_slot_state(d.path());
    write_slot_state(
        d.path(),
        &SlotState {
            recents: [
                "Metroid Fusion",
                "Pokemon Emerald",
                "Zero Mission",
                "Advance Wars",
            ]
            .iter()
            .map(|stem| Recent {
                platform: Platform::Gba,
                stem: stem.to_string(),
            })
            .collect(),
            ..now
        },
    )
    .unwrap();
    let wall = 1_790_784_000i64;
    for (stem, ago, shade) in [
        ("Metroid Fusion", 7200, 0x60u8),
        ("Zero Mission", 90_000, 0x90),
    ] {
        let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, stem);
        let mut px = vec![0u8; 240 * 160 * 4];
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[shade, (i % 240) as u8, 0x40, 0]);
        }
        let thumb = slot::thumb::png(&px, 240, 160).unwrap();
        ring.push(b"state", &thumb, &format_stamp(wall - ago))
            .unwrap();
    }
    // The suite is run with Home turned off; this test is about Home.
    std::env::remove_var("SLOT_NO_HOME");
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut c);
    assert!(f.app().home_open(), "slot did not open on Home");
    f.compose(&mut c);
    f.compose(&mut c);
    let px = c.read_frame();
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let file = std::fs::File::create(format!("{dir}/home.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    let gold = px
        .chunks_exact(4)
        .filter(|p| p[0] > 0xe8 && p[1] > 0xe8 && p[2] > 0xe4)
        .count();
    assert!(
        gold > 2000,
        "the tile in hand has no edge on screen: {gold}"
    );
    let bright = px
        .chunks_exact(4)
        .filter(|p| p[0] > 0xd0 && p[1] > 0xd0 && p[2] > 0xd0)
        .count();
    assert!(bright > 300, "no type on the Home page");
}

/// With List View on, a shelf is a list of names with the game in hand's details beside it.
/// Set SCRATCH_PNG_DIR to write list-shelf.png.
#[test]
fn a_shelf_draws_as_a_list_when_list_view_is_on() {
    let _one_at_a_time = HOME_SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    std::env::set_var("SLOT_NO_HOME", "1");
    let d = tmp_root_with_carts(&[
        "Pokemon Emerald",
        "Metroid Fusion",
        "Zero Mission",
        "Advance Wars",
        "Golden Sun",
    ]);
    clocked(d.path());
    slot_store::ini::write(d.path(), "Config/look.txt", "shelf", "list").unwrap();
    let mut blurbs = std::collections::HashMap::new();
    blurbs.insert(
        "Advance Wars".to_string(),
        slot::blurb::Blurb {
            year: "2001".into(),
            genre: "Strategy".into(),
            developer: "Intelligent Systems".into(),
            text: "Command an army across a map of plains, cities and seas, one turn at a time. \
                   Capture cities to pay for tanks and planes, and outthink the rival commander."
                .into(),
        },
    );
    slot::blurb::write_blurbs(d.path(), Platform::Gba, &blurbs).unwrap();
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut c);
    assert!(f.app().list_on(), "the setting was not read");
    struct Quiet;
    impl slot_input::InputSource for Quiet {
        fn poll(&mut self, _now: slot_input::Millis) -> Vec<slot_input::RawEvent> {
            Vec::new()
        }
    }
    for _ in 0..5 {
        f.advance(&mut Quiet);
        f.compose(&mut c);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let px = c.read_frame();
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let file = std::fs::File::create(format!("{dir}/list-shelf.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    let at = |x: u32, y: u32| {
        let i = ((y * OUT_W + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    };
    assert_eq!(at(4, 100), [0x14, 0x15, 0x1B], "no list panel on the left");
    assert_eq!(at(700, 200), [0x0D, 0x0F, 0x16], "the wallpaper shows");
    assert_eq!(
        at(4, OUT_H - 4),
        [0x10, 0x11, 0x16],
        "no status bar at the foot"
    );
    let lit = px
        .chunks_exact(4)
        .filter(|p| p[0] == 0x2A && p[1] == 0x2B && p[2] == 0x34)
        .count();
    assert!(lit > 5000, "no row is in hand: {lit}");
}
