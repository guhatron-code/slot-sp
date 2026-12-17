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
#[test]
fn the_home_page_draws_over_the_wallpaper() {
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
