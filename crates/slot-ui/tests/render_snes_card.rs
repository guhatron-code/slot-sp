#![cfg(feature = "snes")]

use slot_store::{Cart, Platform};
use slot_ui::{
    cart_box, cart_face, cart_face_with, label_size, seated_box, snes_cart, snes_cart_mask,
    writes_by_hand, SNES_BAY, SNES_CART_H, SNES_CART_W, SNES_LABEL_H, SNES_LABEL_W, SNES_LABEL_X,
    SNES_LABEL_Y,
};

const PAPER: [u8; 3] = [0xC9, 0xCA, 0xD0];
const SLAB: [u8; 3] = [0x98, 0x99, 0xA4];

fn snes_cart_of(title: &str) -> Cart {
    Cart {
        platform: Platform::Snes,
        stem: title.into(),
        rom: std::path::PathBuf::from("Games/SNES/Kart.sfc"),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

fn near(px: &[u8], want: [u8; 3], tol: i32) -> bool {
    (0..3).all(|c| (px[c] as i32 - want[c] as i32).abs() <= tol)
}

fn save(name: &str, rgba: &[u8], w: u32, h: u32) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let write = |file: String, rgba: &[u8], w: u32, h: u32| {
        let f = std::fs::File::create(std::path::Path::new(&dir).join(file)).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(rgba).unwrap();
    };
    write(format!("{name}.png"), rgba, w, h);
    let mut big = Vec::with_capacity(rgba.len() * 9);
    for y in 0..h * 3 {
        for x in 0..w * 3 {
            let i = (((y / 3) * w + x / 3) * 4) as usize;
            big.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    write(format!("{name}@3x.png"), &big, w * 3, h * 3);
}

fn at(rgba: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * SNES_CART_W + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

fn luma(p: [u8; 3]) -> i32 {
    p.iter().map(|c| *c as i32).sum()
}

#[test]
fn the_snes_cart_is_268_by_212_and_opaque_in_the_middle() {
    assert_eq!((SNES_CART_W, SNES_CART_H), (268, 212));
    assert_eq!(snes_cart().len(), 268 * 212 * 4);
    let mask = snes_cart_mask();
    assert_eq!(mask.len(), 268 * 212);
    assert_eq!(mask[106 * 268 + 134], 255);
    assert!(mask[0] < 255, "the corner is not a full pixel");
    assert_eq!(
        mask[4 * 268 + 4],
        255,
        "but the box is square just inside it"
    );
    assert!(mask[211 * 268 + 267] < 255 && mask[267] < 255);
    assert_eq!(mask[2 * 268 + 134], 255, "the top edge is flat");
    assert_eq!(cart_box(Platform::Snes), (268, 212));
}

#[test]
fn the_body_is_grey() {
    // On the centre slab, between the label bay and the lower recess.
    assert!(near(&at(snes_cart(), 134, 110), SLAB, 6));
}

#[test]
fn the_side_columns_are_grooved() {
    let p = snes_cart();
    let y = 212 * 2 / 6;
    let groove = luma(at(p, 18, y));
    assert!(groove < luma(at(p, 18, y - 6)), "no dark groove at y={y}");
    assert!(groove < luma(at(p, 18, y + 6)));
    let right = luma(at(p, 250, y));
    assert!(right < luma(at(p, 250, y - 6)));
}

#[test]
fn the_lower_recess_is_darker_than_the_slab() {
    let p = snes_cart();
    assert!(luma(at(p, 134, 190)) < luma(at(p, 134, 110)) - 20);
    assert!(
        luma(at(p, 134, 190)) < luma(at(p, 18, 190)),
        "darker than the side column too"
    );
}

#[test]
fn the_label_box_lies_inside_the_label_bay() {
    let (bx, by, bw, bh) = SNES_BAY;
    assert!(SNES_LABEL_X > bx && SNES_LABEL_Y > by);
    assert!(SNES_LABEL_X + SNES_LABEL_W < bx + bw && SNES_LABEL_Y + SNES_LABEL_H < by + bh);
    let r = SNES_LABEL_W as f32 / SNES_LABEL_H as f32;
    assert!((2.5..=3.0).contains(&r), "label aspect {r}");
    let (hw, hh) = slot_ui::house_label::size(Platform::Snes);
    assert!(
        (hw as f32 / hh as f32 - r).abs() < 0.02,
        "house label {hw}x{hh}"
    );
}

#[test]
fn an_unlabelled_snes_cart_gets_a_generated_label() {
    let cart = snes_cart_of("Super Mario Kart");
    assert_eq!(
        label_size(&cart),
        (SNES_LABEL_W, SNES_LABEL_H),
        "the label well is the SNES label box"
    );
    let face = cart_face(&cart);
    assert_eq!((face.w, face.h), (268, 212));
    let drawn = (SNES_LABEL_Y..SNES_LABEL_Y + SNES_LABEL_H)
        .flat_map(|y| (SNES_LABEL_X..SNES_LABEL_X + SNES_LABEL_W).map(move |x| (x, y)))
        .filter(|&(x, y)| !near(&face.rgba[((y * 268 + x) * 4) as usize..], PAPER, 2))
        .count();
    assert!(
        drawn as u32 > SNES_LABEL_W * SNES_LABEL_H / 2,
        "only {drawn} label pixels were drawn"
    );
    assert!(!writes_by_hand(&cart), "a SNES cart is never handwritten");
    save("snes-cart-unlabelled", &face.rgba, face.w, face.h);
}

#[test]
fn a_labelled_snes_cart_shows_the_label() {
    let cart = snes_cart_of("Kart");
    let (lw, lh) = label_size(&cart);
    let magenta: Vec<u8> = (0..lw * lh).flat_map(|_| [255, 0, 255, 255]).collect();
    let face = cart_face_with(&cart, Some(magenta));
    let (cx, cy) = (
        SNES_LABEL_X + SNES_LABEL_W / 2,
        SNES_LABEL_Y + SNES_LABEL_H / 2,
    );
    let i = ((cy * 268 + cx) * 4) as usize;
    assert_eq!(&face.rgba[i..i + 4], &[255, 0, 255, 255]);
}

#[test]
#[ignore = "writes a preview PNG when SCRATCH_PNG_DIR is set"]
fn a_labelled_snes_cart_for_the_eye() {
    // Set SCRATCH_PNG_DIR to write snes-cart-labelled.png: a title-card label like a real one.
    let cart = snes_cart_of("Super Mario Kart");
    let (lw, lh) = label_size(&cart);
    let mut art = Vec::new();
    for y in 0..lh {
        for x in 0..lw {
            let t = y as f32 / lh as f32;
            let band = if (30..44).contains(&(x as i32 - y as i32 / 2 + 20)) {
                25
            } else {
                0
            };
            art.extend_from_slice(&[
                (230.0 - 120.0 * t).round() as u8 + band,
                (60.0 + 90.0 * t) as u8,
                (40.0 + 150.0 * t) as u8,
                255,
            ]);
        }
    }
    let face = cart_face_with(&cart, Some(art));
    save("snes-cart-labelled", &face.rgba, face.w, face.h);
}

#[test]
fn the_seated_snes_cart_matches_the_others_in_height() {
    let (sw, sh) = seated_box(Platform::Snes);
    assert_eq!(sh, seated_box(Platform::Gba).1);
    assert!(
        (sw as f32 / sh as f32 - 268.0 / 212.0).abs() < 0.02,
        "seated {sw}x{sh}"
    );
}

#[test]
fn the_snes_slot_mouth_hugs_the_seated_cart() {
    let (sw, _) = seated_box(Platform::Snes);
    let gba = slot_ui::slot_back();
    let snes = slot_ui::snes_slot_back();
    assert_eq!(gba.len(), snes.len());
    assert_ne!(gba, snes);
    let gap = (slot_ui::SNES_MOUTH_W as i32 - sw as i32) / 2;
    assert!((0..=8).contains(&gap), "gap {gap} each side");
    assert!((slot_ui::SNES_MOUTH_W as f32) < slot_ui::MOUTH_W);
    let w = slot_ui::SLOT_W as usize;
    for y in [5usize, 30, 50] {
        for x in [10usize, 200, 520, 710] {
            let at = |px: &[u8]| px[(y * w + x) * 4..(y * w + x) * 4 + 4].to_vec();
            assert_eq!(
                at(gba),
                at(snes),
                "the strip changed outside the mouth at {x},{y}"
            );
        }
    }
}

#[test]
fn a_receding_snes_cart_is_not_backed_by_the_gba_shadow() {
    use slot_ui::{Canvas, Draw, Shelf, TexId};
    let backed = |platform: Platform| {
        let carts = ["Kart", "Zelda", "Metroid"]
            .map(|t| Cart {
                platform,
                ..snes_cart_of(t)
            })
            .to_vec();
        let mut s = Shelf::new(carts);
        for _ in 0..600 {
            s.update(1.0 / 60.0);
        }
        s.set_faces((0..3).map(|i| TexId::from_raw(20 + i)).collect());
        let gba = TexId::from_raw(98);
        s.set_shadow(gba);
        let mut out = Vec::new();
        s.draw_row(Canvas::FRAMED, None, 0.0, 0.3, 1.0, &mut out);
        out.iter()
            .any(|d| matches!(*d, Draw::Tex { tex, .. } if tex == gba))
    };
    assert!(
        backed(Platform::Gba),
        "control: a receding GBA row is backed"
    );
    assert!(
        !backed(Platform::Snes),
        "the GBA silhouette was stretched under a SNES cart"
    );
}

#[test]
fn a_snes_cart_keeps_its_own_plastic_whatever_the_shell_colour() {
    use slot_store::{Outline, ShellChoice, ShellFinish};
    let shelled = |colour: [u8; 3]| Cart {
        shell: Some(ShellChoice {
            outline: Outline::Auto,
            colour,
            finish: ShellFinish::Solid,
        }),
        ..snes_cart_of("Kart")
    };
    let (lw, lh) = label_size(&snes_cart_of("Kart"));
    let art = || {
        Some(
            (0..lw * lh)
                .flat_map(|_| [255, 0, 255, 255])
                .collect::<Vec<u8>>(),
        )
    };
    let red = cart_face_with(&shelled([0xe0, 0x20, 0x20]), art());
    let blue = cart_face_with(&shelled([0x20, 0x40, 0xe0]), art());
    assert_eq!((red.w, red.h), (SNES_CART_W, SNES_CART_H));
    assert!(
        red.rgba == blue.rgba,
        "the shell colour tinted the SNES cart"
    );
}
