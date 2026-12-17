#![cfg(feature = "geist")]

use slot_gfx::{Canvas, Draw, TexId};
use slot_ui::{about_panel_face, draw_sticker, StickerFields, UndoFace, BAR_H, MAX_ABOUT_H};

const PANEL: [u8; 3] = [0x1d, 0x1e, 0x25];
const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
const DIM: [u8; 3] = [0xb2, 0xb2, 0xbc];
const FAINT: [u8; 3] = [0x86, 0x87, 0x92];

fn fields() -> StickerFields<'static> {
    StickerFields {
        battery: Some(87),
        serial: "04738857",
        version: "0.1.0",
        baseos: Some("1.5.2"),
        model: "RG SP",
    }
}

fn px(f: &UndoFace, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.w + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
}

fn near(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= 2
}

/// Whether `p` lies on the straight line from the panel colour to `ink`.
fn blends(p: [u8; 4], ink: [u8; 3]) -> bool {
    let t = (0..3)
        .filter(|&c| ink[c] != PANEL[c])
        .map(|c| (p[c] as f32 - PANEL[c] as f32) / (ink[c] as f32 - PANEL[c] as f32))
        .collect::<Vec<_>>();
    let lo = t.iter().cloned().fold(f32::MAX, f32::min);
    let hi = t.iter().cloned().fold(f32::MIN, f32::max);
    lo > -0.03 && hi < 1.03 && hi - lo < 0.06
}

fn count(f: &UndoFace, ink: [u8; 3]) -> usize {
    f.rgba
        .chunks(4)
        .filter(|p| p[3] == 255 && near(p[0], ink[0]) && near(p[1], ink[1]) && near(p[2], ink[2]))
        .count()
}

#[test]
fn the_panel_is_480_wide_and_fits_above_the_bar() {
    let f = about_panel_face(&fields());
    assert_eq!(f.w, 480);
    assert!(f.h <= MAX_ABOUT_H && f.h > 150, "height {}", f.h);
    assert_eq!(f.rgba.len(), (f.w * f.h * 4) as usize);
}

#[test]
fn the_face_is_the_panel_colour_with_ink_text() {
    let f = about_panel_face(&fields());
    assert_eq!(px(&f, 240, f.h - 4), [PANEL[0], PANEL[1], PANEL[2], 255]);
    assert!(count(&f, INK) > 100, "no ink text");
    assert!(count(&f, DIM) > 50, "no dim labels");
    assert!(count(&f, FAINT) > 200, "no faint credits");
}

#[test]
fn corners_are_no_rounder_than_four_pixels() {
    let f = about_panel_face(&fields());
    assert!(px(&f, 0, 0)[3] < 40, "the corner pixel is not cut away");
    assert_eq!(px(&f, 4, 4)[3], 255);
    assert_eq!(px(&f, 4, 0)[3], 255);
    assert_eq!(px(&f, 0, 4)[3], 255);
    assert_eq!(px(&f, f.w - 5, f.h - 5)[3], 255);
}

#[test]
fn every_opaque_pixel_is_a_blend_of_the_five_colours() {
    let f = about_panel_face(&fields());
    for y in 0..f.h {
        for x in 0..f.w {
            let p = px(&f, x, y);
            if p[3] != 255 {
                assert!(
                    x < 4 || x >= f.w - 4,
                    "translucent pixel off the corners at {x},{y}"
                );
                assert!(
                    y < 4 || y >= f.h - 4,
                    "translucent pixel off the corners at {x},{y}"
                );
                continue;
            }
            assert!(
                [INK, DIM, FAINT].iter().any(|&c| blends(p, c)),
                "{p:?} at {x},{y} is not a blend of the panel and a text colour"
            );
        }
    }
}

fn changed(a: &UndoFace, b: &UndoFace) -> bool {
    a.rgba != b.rgba
}

#[test]
fn each_field_changes_the_face() {
    let base = about_panel_face(&fields());
    let was = |g: StickerFields| about_panel_face(&g);
    assert!(changed(
        &base,
        &was(StickerFields {
            version: "0.2.0",
            ..fields()
        })
    ));
    assert!(changed(
        &base,
        &was(StickerFields {
            serial: "12345678",
            ..fields()
        })
    ));
    assert!(changed(
        &base,
        &was(StickerFields {
            model: "RG XX",
            ..fields()
        })
    ));
    assert!(changed(
        &base,
        &was(StickerFields {
            baseos: Some("1.6.0"),
            ..fields()
        })
    ));
    assert!(changed(
        &base,
        &was(StickerFields {
            battery: Some(50),
            ..fields()
        })
    ));
}

#[test]
fn omitted_fields_remove_a_row() {
    let base = about_panel_face(&fields());
    for fewer in [
        StickerFields {
            model: "",
            ..fields()
        },
        StickerFields {
            baseos: None,
            ..fields()
        },
        StickerFields {
            battery: None,
            ..fields()
        },
    ] {
        let f = about_panel_face(&fewer);
        assert!(f.h < base.h, "a missing field left its row behind");
    }
    let none = about_panel_face(&StickerFields {
        battery: None,
        baseos: None,
        model: "",
        ..fields()
    });
    assert_eq!(base.h - none.h, 3 * 24);
}

#[test]
fn values_sit_on_the_right_padding() {
    let f = about_panel_face(&fields());
    let rightmost = (0..f.h)
        .flat_map(|y| (0..f.w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = px(&f, x, y);
            p[3] == 255 && near(p[0], INK[0]) && near(p[1], INK[1]) && near(p[2], INK[2])
        })
        .map(|(x, _)| x)
        .max()
        .unwrap();
    assert!((440..=460).contains(&rightmost), "ink ends at {rightmost}");
}

#[test]
fn the_panel_is_centred_above_the_status_bar() {
    let f = about_panel_face(&fields());
    let mut out = Vec::new();
    draw_sticker(
        Canvas::FRAMED,
        Some((TexId::from_raw(1), f.w, f.h)),
        &mut out,
    );
    let Some(&Draw::Tex { x, y, w, h, .. }) = out.first() else {
        panic!("no panel drawn");
    };
    assert_eq!((x, w, h), (120.0, 480.0, f.h as f32));
    let above = 480.0 - BAR_H;
    assert!((y - (above - (y + h))).abs() <= 1.0, "{y} {h}");
    assert!(y + h <= above);
}

#[test]
fn same_input_gives_same_pixels() {
    assert_eq!(
        about_panel_face(&fields()).rgba,
        about_panel_face(&fields()).rgba
    );
}
