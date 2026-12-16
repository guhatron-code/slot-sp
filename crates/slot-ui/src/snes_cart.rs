//! The Super Nintendo cart, drawn in code. Kept apart from `bitmaps` so upstream changes there merge cleanly.

use std::sync::OnceLock;

pub const SNES_CART_W: u32 = 268;
pub const SNES_CART_H: u32 = 212;
/// The North American cart is boxy: its corners are only just rounded.
const SNES_CORNER: f32 = 3.0;
const SNES_COLUMN_W: u32 = 37;
const SNES_GROOVES: u32 = 5;
/// The recessed label bay, and inside it (see `cart::SNES_LABEL_*`) the label itself.
pub const SNES_BAY: (u32, u32, u32, u32) = (43, 10, 182, 86);
const SNES_RECESS: (u32, u32, u32, u32) = (47, 124, 174, 80);

mod snes_ink {
    pub const COLUMN: [u8; 3] = [0x8E, 0x8F, 0x9A];
    pub const SLAB: [u8; 3] = [0x98, 0x99, 0xA4];
    pub const SEAM: [u8; 3] = [0x7B, 0x7C, 0x87];
    pub const GROOVE: [u8; 3] = [0x6D, 0x6E, 0x79];
    pub const GROOVE_LIT: [u8; 3] = [0xA6, 0xA7, 0xB2];
    pub const BAY: [u8; 3] = [0x88, 0x89, 0x94];
    pub const BAY_SHADOW: [u8; 3] = [0x70, 0x71, 0x7C];
    pub const PAPER: [u8; 3] = [0xC9, 0xCA, 0xD0];
    pub const RECESS: [u8; 3] = [0x8B, 0x8C, 0x97];
    pub const RECESS_SHADOW: [u8; 3] = [0x70, 0x71, 0x7C];
    pub const SLOT: [u8; 3] = [0x62, 0x63, 0x6E];
    pub const HOLE: [u8; 3] = [0x4A, 0x4B, 0x55];
    pub const METAL: [u8; 3] = [0xB8, 0xB9, 0xC2];
    pub const EDGE: [u8; 3] = [0x6E, 0x6F, 0x7A];
    pub const SHEEN: [u8; 3] = [0xA9, 0xAA, 0xB5];
}

/// Coverage of a rounded rectangle whose top corners have radius `top` and bottom corners
/// `bottom`, at the pixel `(x, y)` of a `w` by `h` box.
pub(crate) fn snes_cover(x: u32, y: u32, w: f32, h: f32, top: f32, bottom: f32) -> f32 {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let r = if py < h / 2.0 { top } else { bottom };
    let cx = px.clamp(r, w - r);
    let cy = if py < h / 2.0 {
        py.max(top)
    } else {
        py.min(h - bottom)
    };
    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
    (r + 0.5 - d).clamp(0.0, 1.0)
}

pub fn snes_cart_mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        let (w, h) = (SNES_CART_W as f32, SNES_CART_H as f32);
        let mut out = Vec::with_capacity((SNES_CART_W * SNES_CART_H) as usize);
        for y in 0..SNES_CART_H {
            for x in 0..SNES_CART_W {
                let cover = snes_cover(x, y, w, h, SNES_CORNER, SNES_CORNER);
                out.push((cover * 255.0).round() as u8);
            }
        }
        out
    })
}

struct Canvas3 {
    w: usize,
    rgb: Vec<[u8; 3]>,
}

impl Canvas3 {
    fn blend(&mut self, x: i32, y: i32, ink: [u8; 3], cover: f32) {
        let h = self.rgb.len() / self.w;
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= h || cover <= 0.0 {
            return;
        }
        let px = &mut self.rgb[y as usize * self.w + x as usize];
        for c in 0..3 {
            px[c] = (ink[c] as f32 * cover + px[c] as f32 * (1.0 - cover)).round() as u8;
        }
    }

    fn rect(&mut self, (x, y, w, h): (u32, u32, u32, u32), ink: [u8; 3]) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.blend(xx as i32, yy as i32, ink, 1.0);
            }
        }
    }

    fn rounded(&mut self, (x, y, w, h): (u32, u32, u32, u32), r: f32, ink: [u8; 3]) {
        for yy in 0..h {
            for xx in 0..w {
                let c = snes_cover(xx, yy, w as f32, h as f32, r, r);
                self.blend((x + xx) as i32, (y + yy) as i32, ink, c);
            }
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, ink: [u8; 3]) {
        for y in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
            for x in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                self.blend(x, y, ink, (r + 0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    fn screw(&mut self, cx: f32, cy: f32, r: f32) {
        self.disc(cx, cy, r, snes_ink::HOLE);
        self.disc(cx, cy, r * 0.5, snes_ink::METAL);
    }
}

pub fn snes_cart() -> &'static [u8] {
    static PAINT: OnceLock<Vec<u8>> = OnceLock::new();
    PAINT.get_or_init(|| {
        use snes_ink as ink;
        let (w, h) = (SNES_CART_W as usize, SNES_CART_H as usize);
        let mask = snes_cart_mask();
        let mut c = Canvas3 {
            w,
            rgb: vec![ink::COLUMN; w * h],
        };
        let slab_w = SNES_CART_W - 2 * SNES_COLUMN_W;
        // The raised centre slab, with a seam where it meets each side column.
        c.rect((SNES_COLUMN_W, 0, slab_w, SNES_CART_H), ink::SLAB);
        c.rect((SNES_COLUMN_W - 1, 0, 1, SNES_CART_H), ink::SEAM);
        c.rect((SNES_CART_W - SNES_COLUMN_W, 0, 1, SNES_CART_H), ink::SEAM);
        c.rect((SNES_COLUMN_W, 0, 1, SNES_CART_H), ink::GROOVE_LIT);
        // Five grooves split each column into six blocks: a dark line with a light edge under it.
        for k in 1..=SNES_GROOVES {
            let y = SNES_CART_H * k / (SNES_GROOVES + 1);
            for x0 in [0, SNES_CART_W - SNES_COLUMN_W + 1] {
                let span = SNES_COLUMN_W - 1;
                c.rect((x0, y, span, 1), ink::GROOVE);
                c.rect((x0, y + 1, span, 1), ink::GROOVE_LIT);
            }
        }
        // The label bay: darker than the slab, shadowed along its top and left.
        let (bx, by, bw, bh) = SNES_BAY;
        c.rounded(SNES_BAY, 5.0, ink::BAY_SHADOW);
        c.rounded((bx + 1, by + 1, bw - 1, bh - 1), 5.0, ink::BAY);
        c.disc(
            SNES_CART_W as f32 / 2.0,
            (by + bh) as f32 - 8.0,
            3.0,
            ink::HOLE,
        );
        c.disc(
            SNES_CART_W as f32 / 2.0,
            (by + bh) as f32 - 8.0,
            1.4,
            ink::METAL,
        );
        // Paper under the label, where the label is not drawn.
        let (lx, ly) = (crate::cart::SNES_LABEL_X, crate::cart::SNES_LABEL_Y);
        let (lw, lh) = (crate::cart::SNES_LABEL_W, crate::cart::SNES_LABEL_H);
        c.rounded((lx, ly, lw, lh), 4.0, ink::PAPER);
        // The lower recess, shadowed along its top, with two tapering grooves.
        let (rx, ry, rw, rh) = SNES_RECESS;
        c.rounded(SNES_RECESS, 4.0, ink::RECESS_SHADOW);
        c.rounded((rx + 1, ry + 3, rw - 2, rh - 3), 3.0, ink::RECESS);
        for third in [1, 2] {
            let gx = (rx + rw * third / 3) as f32;
            let len = (rh - 12) as f32;
            for dy in 0..(rh - 12) {
                let half = 2.2 * (1.0 - dy as f32 / len) + 0.2;
                let y = (ry + 3 + dy) as i32;
                for dx in -4i32..=4 {
                    let d = dx as f32;
                    let dark = (half + 0.5 - d.abs()).clamp(0.0, 1.0);
                    c.blend(gx as i32 + dx, y, ink::SLOT, dark * 0.75);
                    let lit = (1.0 - (d - half).abs()).clamp(0.0, 1.0);
                    if d > 0.0 {
                        c.blend(gx as i32 + dx, y, ink::GROOVE_LIT, lit * 0.6);
                    }
                }
            }
        }
        // A screw hole near each bottom corner, inside the columns.
        let hole_y = SNES_CART_H as f32 - 16.0;
        c.screw(SNES_COLUMN_W as f32 / 2.0, hole_y, 4.5);
        c.screw((SNES_CART_W - SNES_COLUMN_W / 2) as f32, hole_y, 4.5);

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
                let mut rgb = c.rgb[y * w + x];
                // A faint highlight on the row under the top edge.
                if solid(xi, yi) && !solid(xi, yi - 2) && solid(xi, yi - 1) {
                    rgb = ink::SHEEN;
                }
                let rim = solid(xi, yi)
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(dx, dy)| !solid(xi + dx, yi + dy));
                if rim {
                    rgb = ink::EDGE;
                }
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], mask[y * w + x]]);
            }
        }
        out
    })
}
