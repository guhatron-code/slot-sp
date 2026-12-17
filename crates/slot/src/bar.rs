//! The status bar as a page paints it: the bar's fill, its hairline, and the button hints in its middle.
//! The app lays the battery, Wi-Fi and the clock over the ends.

/// How tall the bar is, along the foot of every page.
pub const BAR_H: u32 = 32;

const FILL: [u8; 3] = [0x10, 0x11, 0x16];
const LINE: [u8; 3] = [0x2c, 0x2d, 0x35];
const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
const DIM: [u8; 3] = [0xb2, 0xb2, 0xbc];
const PX: f32 = 16.0;
/// Between a button's name and what it does, and between one hint and the next.
const KEY_GAP: f32 = 6.0;
const HINT_GAP: f32 = 18.0;
const TEXT_H: u32 = 24;

/// Paints the bar over the bottom of an RGBA picture `w` by `h`, with `hints` as (button, what it does).
pub fn paint(rgba: &mut [u8], w: u32, h: u32, hints: &[(&str, &str)]) {
    if h < BAR_H || rgba.len() < (w * h * 4) as usize {
        return;
    }
    let top = h - BAR_H;
    for y in top..h {
        let c = if y == top { LINE } else { FILL };
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let Some(font) = slot_ui::text::label_font() else {
        return;
    };
    let wide = |text: &str| {
        let layout = slot_ui::text::fit(font, text, w as f32, 1, PX, PX);
        layout.lines.first().map_or(0.0, |l| {
            slot_ui::text::line_width(font, l, layout.px, layout.tracking)
        })
    };
    let all: f32 = hints
        .iter()
        .map(|(key, word)| wide(key) + KEY_GAP + wide(word))
        .sum::<f32>()
        + HINT_GAP * hints.len().saturating_sub(1) as f32;
    let mut x = ((w as f32 - all) / 2.0).round().max(0.0);
    let y = top + (BAR_H - TEXT_H) / 2 + 1;
    for (key, word) in hints {
        for (text, ink, after) in [(key, INK, KEY_GAP), (word, DIM, HINT_GAP)] {
            let tw = wide(text).ceil() as u32 + 2;
            if x as u32 + tw > w {
                return;
            }
            let layout = slot_ui::text::fit(font, text, tw as f32, 1, PX, PX);
            let mut tile: Vec<u8> = [FILL[0], FILL[1], FILL[2], 255].repeat((tw * TEXT_H) as usize);
            slot_ui::text::draw_left(&mut tile, tw, TEXT_H, &layout, 0.0, ink);
            for row in 0..TEXT_H {
                let from = (row * tw * 4) as usize;
                let to = (((y + row) * w + x as u32) * 4) as usize;
                rgba[to..to + (tw * 4) as usize]
                    .copy_from_slice(&tile[from..from + (tw * 4) as usize]);
            }
            x += wide(text) + after;
        }
    }
}
