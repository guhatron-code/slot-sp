//! Movement in the list view and on Home: the row in hand glides, a new console or menu level slides in,
//! the details beside the list fade across, and Home's lit edge moves from tile to tile.
//!
//! Nothing here draws a page. Each page is still drawn once, in software, when what it shows changes; the
//! frontend keeps the page before it in a second texture, and a change is shown by moving and fading those
//! two pictures and a few plain boxes for a moment. Once a movement has run its course the page is drawn
//! exactly as it was before there was movement. A press in the middle of one starts the next from wherever
//! things are, so nothing waits on a movement to finish.

use slot_gfx::Draw;
use slot_ui::{Millis, TexId};

/// How long each movement takes.
pub const ROW_MS: Millis = 90;
pub const CONSOLE_MS: Millis = 160;
pub const LEVEL_MS: Millis = 140;
pub const DETAIL_MS: Millis = 120;
pub const TILE_MS: Millis = 110;
pub const HOME_MS: Millis = 150;

/// Fast at first and settling gently: how far along a movement is when `u` of its time has passed.
pub fn ease_out(u: f32) -> f32 {
    let v = 1.0 - u.clamp(0.0, 1.0);
    1.0 - v * v * v
}

/// Up to four numbers moving together from one set of values to another over `ms`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Glide {
    pub from: [f32; 4],
    pub to: [f32; 4],
    pub start: Millis,
    pub ms: Millis,
}

impl Glide {
    pub fn new(from: [f32; 4], to: [f32; 4], start: Millis, ms: Millis) -> Glide {
        Glide {
            from,
            to,
            start,
            ms,
        }
    }

    /// The share of the way it has come by `now`, eased.
    pub fn progress(&self, now: Millis) -> f32 {
        if self.ms == 0 {
            return 1.0;
        }
        ease_out(now.saturating_sub(self.start) as f32 / self.ms as f32)
    }

    pub fn at(&self, now: Millis) -> [f32; 4] {
        let k = self.progress(now);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }

    pub fn done(&self, now: Millis) -> bool {
        now.saturating_sub(self.start) >= self.ms
    }

    /// A glide to `to` that sets off from wherever this one is at `now`.
    pub fn retarget(&self, now: Millis, to: [f32; 4], ms: Millis) -> Glide {
        Glide::new(self.at(now), to, now, ms)
    }
}

/// The row in hand moved within one list. `from` is the redraw the page was before.
#[derive(Copy, Clone, Debug)]
pub struct RowMove {
    pub from: u64,
    /// How many rows the window moved down (up when below zero).
    pub shift: i32,
    /// The fill's top and how far the rows sit below their place, going to the new row and to none.
    pub glide: Glide,
    /// How many rows the page before had, for its rows that leave.
    pub old_rows: usize,
    /// The page before's details beside the list, fading out over the new ones.
    pub fade: Glide,
}

/// One page making way for another sideways: a console, a level of the Music menu, Home and the shelf.
#[derive(Copy, Clone, Debug)]
pub struct Slide {
    pub from: u64,
    /// +1 when the new page comes in from the right, -1 from the left.
    pub dir: f32,
    /// Where the new page's left edge is.
    pub glide: Glide,
}

/// Home's lit edge moving from one tile to the next: the box it is round, as x, y, width and height.
#[derive(Copy, Clone, Debug)]
pub struct Ring {
    pub from: u64,
    pub glide: Glide,
}

/// What is moving now, and the textures it is drawn from.
#[derive(Default)]
pub struct Motion {
    /// The texture that holds the page shown before the present one, and which redraw that is.
    pub page_back: Option<(TexId, u64)>,
    /// The list's rows as type alone, now and before, with the redraw each belongs to.
    pub rows_face: Option<(TexId, u64)>,
    pub rows_back: Option<(TexId, u64)>,
    /// The redraw of the last page made, Home's or the list's: only a change from what was last on screen
    /// is shown as movement.
    pub latest: u64,
    /// Which way the shoulder button last pressed on the list leads, for the console that follows.
    pub cue: Option<f32>,
    pub rows: Option<RowMove>,
    pub slide: Option<Slide>,
    pub ring: Option<Ring>,
    /// Counts down the frames until a movement just begun is first seen. Drawing the page a press leads to
    /// can take longer on the handheld than the movement lasts, so a movement is timed from the frame that
    /// first shows it and not from the press.
    pub fresh: u8,
}

impl Motion {
    /// Whether this build moves at all.
    pub fn on() -> bool {
        cfg!(feature = "geist")
    }

    /// Says a movement has just begun, to be timed from when it is first seen.
    pub fn began(&mut self) {
        self.fresh = 2;
    }

    /// Called once a frame, before anything is drawn: a movement begun on an earlier frame sets off now.
    pub fn frame(&mut self, now: Millis) {
        match self.fresh {
            0 => {}
            2 => self.fresh = 1,
            _ => {
                self.fresh = 0;
                if let Some(r) = &mut self.rows {
                    r.glide.start = now;
                    r.fade.start = now;
                }
                if let Some(s) = &mut self.slide {
                    s.glide.start = now;
                }
                if let Some(r) = &mut self.ring {
                    r.glide.start = now;
                }
            }
        }
    }

    /// The texture of redraw `version` as it was before the present one, if it is still held.
    pub fn back(&self, version: u64) -> Option<TexId> {
        self.page_back
            .filter(|(_, held)| *held == version)
            .map(|(tex, _)| tex)
    }

    /// Starts a page sliding in, from wherever a slide already running has got to.
    pub fn slide(&mut self, from: u64, dir: f32, w: f32, now: Millis, ms: Millis) {
        let x = match self.slide {
            Some(s) if !s.glide.done(now) => s.glide.at(now)[0],
            _ => 0.0,
        };
        let start = [x + dir * w, 0.0, 0.0, 0.0];
        self.slide = Some(Slide {
            from,
            dir,
            glide: Glide::new(start, [0.0; 4], now, ms),
        });
        self.rows = None;
        self.ring = None;
        self.began();
    }

    /// Lets go of whatever has finished, so the page is drawn still.
    pub fn settle(&mut self, now: Millis) {
        if self.slide.is_some_and(|s| s.glide.done(now)) {
            self.slide = None;
        }
        if self
            .rows
            .is_some_and(|r| r.glide.done(now) && r.fade.done(now))
        {
            self.rows = None;
        }
        if self.ring.is_some_and(|r| r.glide.done(now)) {
            self.ring = None;
        }
    }
}

/// Draws the part of a `tw` by `th` texture laid at (`x`, `y`) that falls inside the box `clip`.
#[allow(clippy::too_many_arguments)]
pub fn part_in(
    out: &mut Vec<Draw>,
    tex: TexId,
    (tw, th): (f32, f32),
    (x, y): (f32, f32),
    (cx, cy, cw, ch): (f32, f32, f32, f32),
    alpha: f32,
) {
    let (x0, y0) = (x.max(cx), y.max(cy));
    let (x1, y1) = ((x + tw).min(cx + cw), (y + th).min(cy + ch));
    if x1 <= x0 || y1 <= y0 || tw <= 0.0 || th <= 0.0 {
        return;
    }
    out.push(Draw::Part {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
        tex,
        alpha,
        uv: [(x0 - x) / tw, (y0 - y) / th, (x1 - x0) / tw, (y1 - y0) / th],
    });
}

/// A box with its corners cut by `r` pixels, cut to the rows `top`..`bottom`: near enough a rounded
/// box while it moves.
pub fn notched(
    out: &mut Vec<Draw>,
    (x, y, w, h): (f32, f32, f32, f32),
    r: f32,
    band: (f32, f32),
    colour: [f32; 4],
) {
    let mut put = |x: f32, y: f32, w: f32, h: f32| {
        let (y0, y1) = (y.max(band.0), (y + h).min(band.1));
        if y1 > y0 && w > 0.0 {
            out.push(Draw::Rect {
                x,
                y: y0,
                w,
                h: y1 - y0,
                colour,
            });
        }
    };
    put(x + r, y, w - 2.0 * r, h);
    put(x, y + r, r, h - 2.0 * r);
    put(x + w - r, y + r, r, h - 2.0 * r);
}

/// An edge `t` thick round the outside of a box.
pub fn ring(out: &mut Vec<Draw>, (x, y, w, h): (f32, f32, f32, f32), t: f32, colour: [f32; 4]) {
    for (x, y, w, h) in [
        (x - t, y - t, w + 2.0 * t, t),
        (x - t, y + h, w + 2.0 * t, t),
        (x - t, y, t, h),
        (x + w, y, t, h),
    ] {
        out.push(Draw::Rect { x, y, w, h, colour });
    }
}

/// A colour as the compositor takes it.
pub fn colour(c: [u8; 3]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        1.0,
    ]
}

/// Draws a page sliding: the one before at its place beside the new one, both above the foot strip, and
/// the new page's foot, which stays still.
pub fn draw_slide(
    out: &mut Vec<Draw>,
    (new, old): (TexId, TexId),
    (w, h): (f32, f32),
    foot: f32,
    s: &Slide,
    now: Millis,
    ground: [f32; 4],
) {
    let x = s.glide.at(now)[0];
    let top = h - foot;
    out.push(Draw::Rect {
        x: 0.0,
        y: 0.0,
        w,
        h: top,
        colour: ground,
    });
    let above = (0.0, 0.0, w, top);
    part_in(out, old, (w, h), (x - s.dir * w, 0.0), above, 1.0);
    part_in(out, new, (w, h), (x, 0.0), above, 1.0);
    part_in(out, new, (w, h), (0.0, 0.0), (0.0, top, w, foot), 1.0);
}
