//! The About page as a plain information panel, drawn in the Geist look.

use crate::plate::UndoFace;
use crate::sticker::StickerFields;
use crate::text;

pub const PANEL: [u8; 3] = [0x1d, 0x1e, 0x25];
pub const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
pub const DIM: [u8; 3] = [0xb2, 0xb2, 0xbc];
pub const FAINT: [u8; 3] = [0x86, 0x87, 0x92];

pub const ABOUT_W: u32 = 480;
const PAD: u32 = 20;
const RADIUS: f32 = 4.0;
const TITLE_PX: f32 = 20.0;
const GAP: u32 = 12;
pub const SMALL_PRINT: &str = "\u{a9} 2026 Brandon T. Kowalski. See README.";

/// Sizes the page falls back through until the panel fits above the status bar.
const SIZES: [(f32, u32); 2] = [(14.0, 24), (12.0, 20)];

pub const MAX_ABOUT_H: u32 = 480 - 32;

/// What this build calls itself. It is the owner's own build of slot, and says so before slot's credits.
pub const NAME: &str = "Chronicle";

const CREDITS: &str = "Chronicle is built by Tuneer Guha on the slot backbone by Brandon T. Kowalski. \
     The exquisite skeuomorphic artwork made by Markus. Emulation powered by \
     mGBA, gpSP, Gambatte and Snes9x. The underlying OS is BaseOS by pvaibhav. Type is Geist \
     and Open Sans, with Nerd Fonts symbols by Ryan L McIntyre. The panel mask is derived from Gigahertz's LCD3x. \
     The cart sounds are Brandon's childhood Gameboy.";

fn rows(f: &StickerFields) -> Vec<(&'static str, String)> {
    let mut out = vec![
        ("Version", f.version.to_string()),
        ("Build", f.serial.to_string()),
    ];
    if !f.model.is_empty() {
        out.push(("Model", f.model.to_string()));
    }
    if let Some(v) = f.baseos {
        out.push(("BaseOS", v.to_string()));
    }
    if let Some(p) = f.battery {
        out.push(("Battery", format!("{p}%")));
    }
    out
}

fn line_h(px: f32) -> u32 {
    text::label_font()
        .and_then(|f| f.horizontal_line_metrics(px))
        .map_or(px.ceil() as u32, |m| m.new_line_size.ceil() as u32)
}

fn over(dst: &mut [u8], src: [u8; 3], a: u32) {
    let under = dst[3] as u32 * (255 - a) / 255;
    let out = a + under;
    if out == 0 {
        return;
    }
    for c in 0..3 {
        dst[c] = ((src[c] as u32 * a + dst[c] as u32 * under + out / 2) / out) as u8;
    }
    dst[3] = out as u8;
}

fn rounded_distance(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (qx, qy) = (
        (x - w / 2.0).abs() - (w / 2.0 - r),
        (y - h / 2.0).abs() - (h / 2.0 - r),
    );
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

struct Face {
    rgba: Vec<u8>,
    w: u32,
    h: u32,
}

impl Face {
    fn new(w: u32, h: u32) -> Face {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let d =
                    rounded_distance(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, RADIUS);
                let a = ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u8;
                let o = ((y * w + x) * 4) as usize;
                rgba[o..o + 3].copy_from_slice(&PANEL);
                rgba[o + 3] = a;
            }
        }
        Face { rgba, w, h }
    }

    /// Draws `layout` with its block's top at `top`, starting at `left`.
    fn put(&mut self, layout: &text::Layout, ink: [u8; 3], left: f32, top: u32) {
        let rh = line_h(layout.px) * layout.lines.len() as u32;
        let rw = self.w;
        let cover = text::coverage_left(rw, rh, layout, left);
        for ry in 0..rh {
            for rx in 0..rw {
                let a = cover[(ry * rw + rx) as usize] as u32;
                let y = top + ry;
                if a > 0 && y < self.h {
                    let o = ((y * self.w + rx) * 4) as usize;
                    over(&mut self.rgba[o..o + 4], ink, a);
                }
            }
        }
    }

    fn row(&mut self, label: &str, value: &str, px: f32, top: u32, pitch: u32) {
        let Some(font) = text::label_font() else {
            return;
        };
        let inner = (self.w - 2 * PAD) as f32;
        let at = top + (pitch - line_h(px)) / 2;
        let lay = text::fit(font, label, inner, 1, px, px);
        self.put(&lay, DIM, PAD as f32, at);
        let lay = text::fit(font, value, inner, 1, px, px);
        let width = text::line_width(font, value, lay.px, lay.tracking);
        self.put(&lay, INK, self.w as f32 - PAD as f32 - width, at);
    }
}

/// The About page: one panel of title, build facts and credits, drawn at its own size.
pub fn about_panel_face(f: &StickerFields) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: vec![0; 4],
            w: 1,
            h: 1,
        };
    };
    let inner = (ABOUT_W - 2 * PAD) as f32;
    let rows = rows(f);
    let mut chosen = None;
    for &(px, pitch) in &SIZES {
        let credit = text::fit(font, CREDITS, inner, 32, px, px);
        let small = text::fit(font, SMALL_PRINT, inner, 4, px, px);
        let credit_h = line_h(px) * credit.lines.len() as u32;
        let small_h = line_h(px) * small.lines.len() as u32;
        let h = PAD
            + line_h(TITLE_PX)
            + GAP
            + pitch * rows.len() as u32
            + GAP
            + credit_h
            + GAP / 2
            + small_h
            + PAD;
        chosen = Some((px, pitch, credit, small, h));
        if h <= MAX_ABOUT_H {
            break;
        }
    }
    let (px, pitch, credit, small, h) = chosen.expect("a size");
    let mut face = Face::new(ABOUT_W, h);
    let mut y = PAD;
    let title = text::fit(font, NAME, inner, 1, TITLE_PX, TITLE_PX);
    face.put(&title, INK, PAD as f32, y);
    y += line_h(TITLE_PX) + GAP;
    for (label, value) in &rows {
        face.row(label, value, px, y, pitch);
        y += pitch;
    }
    y += GAP;
    face.put(&credit, FAINT, PAD as f32, y);
    y += line_h(px) * credit.lines.len() as u32 + GAP / 2;
    face.put(&small, FAINT, PAD as f32, y);
    UndoFace {
        rgba: face.rgba,
        w: face.w,
        h: face.h,
    }
}
