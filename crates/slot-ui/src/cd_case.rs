//! The compact disc jewel case, drawn in code: a hinge strip down the left and the cover in a clear tray.

use std::sync::OnceLock;

pub const CD_CASE_W: u32 = 240;
pub const CD_CASE_H: u32 = 212;
const CORNER: f32 = 3.0;
/// The ridged strip the lid hinges on.
const HINGE_W: u32 = 26;
const RIDGES: u32 = 30;

mod ink {
    pub const CASE: [u8; 3] = [0xD4, 0xD7, 0xDD];
    pub const CASE_LIT: [u8; 3] = [0xF1, 0xF3, 0xF6];
    pub const HINGE: [u8; 3] = [0x2B, 0x2C, 0x33];
    pub const RIDGE: [u8; 3] = [0x1B, 0x1C, 0x22];
    pub const RIDGE_LIT: [u8; 3] = [0x4A, 0x4C, 0x56];
    pub const SEAM: [u8; 3] = [0x8D, 0x91, 0x9B];
    pub const PAPER: [u8; 3] = [0xE9, 0xE7, 0xE1];
    pub const EDGE: [u8; 3] = [0x7C, 0x80, 0x8A];
    pub const TAB: [u8; 3] = [0xB3, 0xB7, 0xC0];
}

fn cover(x: u32, y: u32, w: f32, h: f32, r: f32) -> f32 {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let cx = px.clamp(r, w - r);
    let cy = py.clamp(r, h - r);
    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
    (r + 0.5 - d).clamp(0.0, 1.0)
}

pub fn cd_case_mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        let (w, h) = (CD_CASE_W as f32, CD_CASE_H as f32);
        (0..CD_CASE_H)
            .flat_map(|y| (0..CD_CASE_W).map(move |x| (x, y)))
            .map(|(x, y)| (cover(x, y, w, h, CORNER) * 255.0).round() as u8)
            .collect()
    })
}

pub fn cd_case() -> &'static [u8] {
    static PAINT: OnceLock<Vec<u8>> = OnceLock::new();
    PAINT.get_or_init(|| {
        let (w, h) = (CD_CASE_W as usize, CD_CASE_H as usize);
        let mask = cd_case_mask();
        let mut rgb = vec![ink::CASE; w * h];
        let mut rect = |(x, y, rw, rh): (u32, u32, u32, u32), c: [u8; 3]| {
            for yy in y..(y + rh).min(CD_CASE_H) {
                for xx in x..(x + rw).min(CD_CASE_W) {
                    rgb[yy as usize * w + xx as usize] = c;
                }
            }
        };
        // The hinge strip, ridged from top to bottom, with a seam where the lid meets it.
        rect((0, 0, HINGE_W, CD_CASE_H), ink::HINGE);
        for k in 0..RIDGES {
            let y = 8 + k * (CD_CASE_H - 16) / RIDGES;
            rect((5, y, HINGE_W - 10, 2), ink::RIDGE);
            rect((5, y + 2, HINGE_W - 10, 1), ink::RIDGE_LIT);
        }
        rect((HINGE_W, 0, 1, CD_CASE_H), ink::SEAM);
        rect((HINGE_W + 1, 0, 1, CD_CASE_H), ink::CASE_LIT);
        // The lid's top edge catches the light; two tabs hold the booklet on the right.
        rect((HINGE_W + 2, 1, CD_CASE_W - HINGE_W - 3, 1), ink::CASE_LIT);
        for y in [CD_CASE_H / 4, CD_CASE_H * 3 / 4] {
            rect((CD_CASE_W - 5, y - 9, 3, 18), ink::TAB);
        }
        // Paper where the cover goes, for a disc that has none.
        let (lx, ly, lw, lh) = crate::cart::CD_LABEL;
        rect((lx - 1, ly - 1, lw + 2, lh + 2), ink::SEAM);
        rect((lx, ly, lw, lh), ink::PAPER);

        let solid = |x: i32, y: i32| {
            x >= 0
                && y >= 0
                && (x as usize) < w
                && (y as usize) < h
                && mask[y as usize * w + x as usize] >= 128
        };
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let (xi, yi) = (x as i32, y as i32);
                let rim = solid(xi, yi)
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(dx, dy)| !solid(xi + dx, yi + dy));
                let c = if rim { ink::EDGE } else { rgb[y * w + x] };
                out.extend_from_slice(&[c[0], c[1], c[2], mask[y * w + x]]);
            }
        }
        out
    })
}
