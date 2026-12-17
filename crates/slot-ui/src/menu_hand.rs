//! What the settings menus need to move: the row in hand as a box with smoothed 4 px corners, and the plain
//! sums for laying the rows they draw at another place, cut to the part of the screen they may show in.
//!
//! The menus still draw every row from its own texture. A movement draws the same pictures at other places
//! and faintness, so nothing here makes a texture.

use slot_gfx::Draw;

/// How round the row in hand's box is.
pub const BOX_RADIUS: f32 = 4.0;

/// Where the row in hand and the rows stand while the row in hand changes. `box_y` is the top of the type
/// the box is round, and `off` is how far below their places the rows sit.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Hand {
    pub box_y: Option<f32>,
    pub off: f32,
}

impl Hand {
    pub const STILL: Hand = Hand {
        box_y: None,
        off: 0.0,
    };
}

/// A box of `ink` at whole pixels with its corners smoothed by `r`, made of plain rectangles: the middle
/// ones whole, and the pixels a corner only half covers as faint ones of their own. A box that is not a
/// whole number of pixels is cut to its rows and columns.
pub fn rounded_box(out: &mut Vec<Draw>, (x, y, w, h): (f32, f32, f32, f32), r: f32, ink: [u8; 3]) {
    let colour = |a: f32| {
        [
            f32::from(ink[0]) / 255.0,
            f32::from(ink[1]) / 255.0,
            f32::from(ink[2]) / 255.0,
            a,
        ]
    };
    let rows = r.ceil() as usize;
    let mut rect = |x: f32, y: f32, w: f32, h: f32, a: f32| {
        if w > 0.0 && h > 0.0 && a > 0.0 {
            out.push(Draw::Rect {
                x,
                y,
                w,
                h,
                colour: colour(a),
            });
        }
    };
    let (w, h) = (w.round(), h.round());
    if h <= 2.0 * rows as f32 {
        rect(x, y, w, h, 1.0);
        return;
    }
    for j in 0..rows {
        let dy = (r - (j as f32 + 0.5)).max(0.0);
        let cover: Vec<f32> = (0..rows)
            .map(|i| {
                let dx = (r - (i as f32 + 0.5)).max(0.0);
                (0.5 - ((dx * dx + dy * dy).sqrt() - r)).clamp(0.0, 1.0)
            })
            .collect();
        let whole = cover.iter().position(|k| *k >= 1.0).unwrap_or(rows);
        for (i, k) in cover.iter().enumerate().take(whole) {
            rect(x + i as f32, y + j as f32, 1.0, 1.0, *k);
            rect(x + w - 1.0 - i as f32, y + j as f32, 1.0, 1.0, *k);
            rect(x + i as f32, y + h - 1.0 - j as f32, 1.0, 1.0, *k);
            rect(x + w - 1.0 - i as f32, y + h - 1.0 - j as f32, 1.0, 1.0, *k);
        }
        let run = w - 2.0 * whole as f32;
        rect(x + whole as f32, y + j as f32, run, 1.0, 1.0);
        rect(x + whole as f32, y + h - 1.0 - j as f32, run, 1.0, 1.0);
    }
    rect(x, y + rows as f32, w, h - 2.0 * rows as f32, 1.0);
}

/// The part of `d` inside the box `clip` (x, y, width, height), or nothing if none of it is.
pub fn clipped(d: Draw, (cx, cy, cw, ch): (f32, f32, f32, f32)) -> Option<Draw> {
    let (x, y, w, h) = match d {
        Draw::Rect { x, y, w, h, .. }
        | Draw::Tex { x, y, w, h, .. }
        | Draw::Part { x, y, w, h, .. } => (x, y, w, h),
        other => return Some(other),
    };
    let (x0, y0) = (x.max(cx), y.max(cy));
    let (x1, y1) = ((x + w).min(cx + cw), (y + h).min(cy + ch));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    if (x0, y0, x1, y1) == (x, y, x + w, y + h) {
        return Some(d);
    }
    let (nw, nh) = (x1 - x0, y1 - y0);
    Some(match d {
        Draw::Rect { colour, .. } => Draw::Rect {
            x: x0,
            y: y0,
            w: nw,
            h: nh,
            colour,
        },
        Draw::Tex { tex, alpha, .. } => Draw::Part {
            x: x0,
            y: y0,
            w: nw,
            h: nh,
            tex,
            alpha,
            uv: [(x0 - x) / w, (y0 - y) / h, nw / w, nh / h],
        },
        Draw::Part { tex, alpha, uv, .. } => Draw::Part {
            x: x0,
            y: y0,
            w: nw,
            h: nh,
            tex,
            alpha,
            uv: [
                uv[0] + uv[2] * (x0 - x) / w,
                uv[1] + uv[3] * (y0 - y) / h,
                uv[2] * nw / w,
                uv[3] * nh / h,
            ],
        },
        other => other,
    })
}

/// `d` moved by (`dx`, `dy`) and made `alpha` as strong.
pub fn moved(d: Draw, dx: f32, dy: f32, alpha: f32) -> Draw {
    match d {
        Draw::Rect { x, y, w, h, colour } => Draw::Rect {
            x: x + dx,
            y: y + dy,
            w,
            h,
            colour: [colour[0], colour[1], colour[2], colour[3] * alpha],
        },
        Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha: a,
        } => Draw::Tex {
            x: x + dx,
            y: y + dy,
            w,
            h,
            tex,
            alpha: a * alpha,
        },
        Draw::Part {
            x,
            y,
            w,
            h,
            tex,
            alpha: a,
            uv,
        } => Draw::Part {
            x: x + dx,
            y: y + dy,
            w,
            h,
            tex,
            alpha: a * alpha,
            uv,
        },
        other => other,
    }
}

/// Everything from `from` on, cut to `clip`.
pub fn clip_from(out: &mut Vec<Draw>, from: usize, clip: (f32, f32, f32, f32)) {
    let rows = out.split_off(from.min(out.len()));
    out.extend(rows.into_iter().filter_map(|d| clipped(d, clip)));
}

/// `rows` laid on `out` shifted by (`dx`, `dy`), `alpha` as strong, and cut to `clip`.
pub fn lay(
    out: &mut Vec<Draw>,
    rows: &[Draw],
    (dx, dy): (f32, f32),
    alpha: f32,
    clip: (f32, f32, f32, f32),
) {
    out.extend(
        rows.iter()
            .filter_map(|d| clipped(moved(*d, dx, dy, alpha), clip)),
    );
}
