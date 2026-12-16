#![cfg(feature = "music")]

use slot_store::{Cart, Platform};
use slot_ui::{
    cart_box, cart_face, cd_case, cd_case_mask, seated_box, writes_by_hand, CD_CASE_H, CD_CASE_W,
    CD_LABEL,
};

const PAPER: [u8; 3] = [0xE9, 0xE7, 0xE1];
const HINGE: [u8; 3] = [0x2B, 0x2C, 0x33];

fn disc(title: &str, label: Option<std::path::PathBuf>) -> Cart {
    Cart {
        platform: Platform::Music,
        stem: title.into(),
        rom: std::path::PathBuf::from("Music").join(title),
        label,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

fn save(name: &str, rgba: &[u8], w: u32, h: u32) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let mut big = Vec::with_capacity(rgba.len() * 9);
    for y in 0..h * 3 {
        for x in 0..w * 3 {
            let i = (((y / 3) * w + x / 3) * 4) as usize;
            big.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    let f =
        std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}@3x.png"))).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w * 3, h * 3);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&big).unwrap();
}

fn at(rgba: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * CD_CASE_W + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

#[test]
fn the_case_is_240_by_212_and_opaque_in_the_middle() {
    assert_eq!(cart_box(Platform::Music), (CD_CASE_W, CD_CASE_H));
    assert_eq!((CD_CASE_W, CD_CASE_H), (240, 212));
    let mask = cd_case_mask();
    assert_eq!(mask.len(), (CD_CASE_W * CD_CASE_H) as usize);
    assert_eq!(mask[(106 * CD_CASE_W + 120) as usize], 255);
    assert!(mask[0] < 128, "the corner is not rounded off");
    assert_eq!(cd_case().len(), (CD_CASE_W * CD_CASE_H * 4) as usize);
}

#[test]
fn the_hinge_runs_down_the_left_and_the_cover_square_sits_inside_the_case() {
    let paint = cd_case();
    assert_eq!(at(paint, 2, 106), HINGE);
    let (x, y, w, h) = CD_LABEL;
    assert_eq!(w, h, "the cover is not square");
    assert!(x > 26 && x + w < CD_CASE_W && y + h < CD_CASE_H);
    assert_eq!(at(paint, x + w / 2, y + h / 2), PAPER);
}

#[test]
fn the_seated_disc_matches_the_carts_in_height() {
    assert_eq!(seated_box(Platform::Music).1, seated_box(Platform::Gba).1);
}

#[test]
fn a_disc_with_no_cover_gets_a_printed_title_not_handwriting() {
    let cart = disc("Kind of Blue", None);
    assert!(!writes_by_hand(&cart));
    let face = cart_face(&cart);
    assert_eq!((face.w, face.h), (CD_CASE_W, CD_CASE_H));
    save("cd-case-untitled", &face.rgba, face.w, face.h);
    let (x, y, w, h) = CD_LABEL;
    let mut colours = std::collections::HashSet::new();
    for yy in y..y + h {
        for xx in x..x + w {
            colours.insert(at(&face.rgba, xx, yy));
        }
    }
    assert!(colours.len() > 2, "nothing is printed on the cover");
    assert_ne!(
        at(&face.rgba, x + 4, y + 4),
        PAPER,
        "the title label left the paper bare"
    );
}

#[test]
fn a_cover_fills_the_square() {
    let d = tempfile::tempdir().unwrap();
    let png_path = d.path().join("cover.png");
    let f = std::fs::File::create(&png_path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), 4, 4);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let red: Vec<u8> = [200u8, 30, 30].repeat(16);
    e.write_header().unwrap().write_image_data(&red).unwrap();
    let cart = disc("Red", Some(png_path));
    let face = cart_face(&cart);
    save("cd-case-cover", &face.rgba, face.w, face.h);
    let (x, y, w, h) = CD_LABEL;
    for (xx, yy) in [
        (x + 2, y + 2),
        (x + w / 2, y + h / 2),
        (x + w - 3, y + h - 3),
    ] {
        let p = at(&face.rgba, xx, yy);
        assert!(
            p[0] > 150 && p[1] < 80,
            "({xx},{yy}) is {p:?}, not the cover"
        );
    }
    assert_eq!(
        at(&face.rgba, 2, 106),
        HINGE,
        "the cover ran over the hinge"
    );
}
