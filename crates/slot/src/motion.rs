//! Movement in the list view and on Home: the row in hand glides, a new console or menu level slides in,
//! the details beside the list fade across, and Home's lit edge moves from tile to tile.
//!
//! The settings menus move too: the box round the row in hand glides, a page of rows slides in from the
//! side it was opened from, and the menu's rows fade as it opens and closes. Those are drawn from the rows'
//! own textures, laid at other places, with nothing made for the movement.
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
/// A page of a settings menu making way for another, and a menu's rows fading as it opens or closes.
pub const MENU_PAGE_MS: Millis = LEVEL_MS;
pub const MENU_FADE_MS: Millis = 120;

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

/// Where a settings menu is: not on screen, on a screen that is not one of the movable ones, or on a page.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum MenuAt {
    /// The shelf, Home or the game: no menu.
    Scene,
    /// A screen of its own, such as the clock or the keyboard, which is changed to and from at once.
    Other,
    /// A page of rows. `key` tells pages apart and `depth` how far down the menus it is.
    Page { key: u64, depth: i32 },
}

/// Where the row in hand is on a page: the top of its type, the first row of the window, and the rows' pitch.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MenuSpot {
    pub box_y: f32,
    pub start: usize,
    pub pitch: f32,
}

/// One page of a settings menu making way for another. The rows are what the old page last drew.
#[derive(Clone, Debug)]
pub struct MenuSlide {
    pub dir: f32,
    /// Where the new page's left edge is.
    pub glide: Glide,
    pub old: Vec<Draw>,
}

/// A menu's rows fading in as it opens, or the ones it had fading out as it closes.
#[derive(Clone, Debug)]
pub struct MenuFade {
    pub glide: Glide,
    pub old: Option<Vec<Draw>>,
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
    /// Where the settings menus were when last looked at, and the movements of them.
    pub menu_at: Option<(MenuAt, MenuSpot)>,
    /// The fill's top and how far the rows sit below their place, going to the row in hand and to none.
    pub menu_rows: Option<Glide>,
    pub menu_slide: Option<MenuSlide>,
    pub menu_fade: Option<MenuFade>,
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
                if let Some(g) = &mut self.menu_rows {
                    g.start = now;
                }
                if let Some(s) = &mut self.menu_slide {
                    s.glide.start = now;
                }
                if let Some(f) = &mut self.menu_fade {
                    f.glide.start = now;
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

impl Motion {
    /// Lets go of the menu movements that have run their course.
    pub fn settle_menu(&mut self, now: Millis) {
        if self.menu_rows.is_some_and(|g| g.done(now)) {
            self.menu_rows = None;
        }
        if self.menu_slide.as_ref().is_some_and(|s| s.glide.done(now)) {
            self.menu_slide = None;
        }
        if self.menu_fade.as_ref().is_some_and(|f| f.glide.done(now)) {
            self.menu_fade = None;
        }
    }

    /// Says where the menus are now, with `old` the rows they last drew, and starts whatever moves from
    /// where they were: the fill to another row, a page sliding in or out, the rows fading in or out. `w` is
    /// the screen's width.
    pub fn menu_seen(
        &mut self,
        now: Millis,
        at: MenuAt,
        spot: Option<MenuSpot>,
        w: f32,
        old: impl FnOnce() -> Vec<Draw>,
    ) {
        self.settle_menu(now);
        let spot = spot.unwrap_or(MenuSpot {
            box_y: 0.0,
            start: 0,
            pitch: 0.0,
        });
        let before = self.menu_at.replace((at, spot));
        let Some((was, was_spot)) = before else {
            return;
        };
        if !Motion::on() {
            return;
        }
        match (was, at) {
            (MenuAt::Scene, MenuAt::Page { .. }) => {
                self.menu_slide = None;
                self.menu_rows = None;
                self.menu_fade = Some(MenuFade {
                    glide: Glide::new([0.0; 4], [1.0, 0.0, 0.0, 0.0], now, MENU_FADE_MS),
                    old: None,
                });
                self.began();
            }
            (MenuAt::Page { .. }, MenuAt::Scene) => {
                self.menu_slide = None;
                self.menu_rows = None;
                self.menu_fade = Some(MenuFade {
                    glide: Glide::new([1.0, 0.0, 0.0, 0.0], [0.0; 4], now, MENU_FADE_MS),
                    old: Some(old()),
                });
                self.began();
            }
            (
                MenuAt::Page {
                    key: was_key,
                    depth: was_depth,
                },
                MenuAt::Page { key, depth },
            ) if was_key != key => {
                let dir = if depth >= was_depth { 1.0 } else { -1.0 };
                let x = match &self.menu_slide {
                    Some(s) if !s.glide.done(now) => s.glide.at(now)[0],
                    _ => 0.0,
                };
                self.menu_slide = Some(MenuSlide {
                    dir,
                    glide: Glide::new([x + dir * w, 0.0, 0.0, 0.0], [0.0; 4], now, MENU_PAGE_MS),
                    old: old(),
                });
                self.menu_rows = None;
                self.menu_fade = None;
                self.began();
            }
            (MenuAt::Page { .. }, MenuAt::Page { .. }) => {
                if was_spot == spot || self.menu_slide.is_some() {
                    return;
                }
                // A move already under way goes on from where the fill and the rows have got to.
                let (y, off) = match self.menu_rows {
                    Some(g) if !g.done(now) => {
                        let at = g.at(now);
                        (at[0], at[1])
                    }
                    _ => (was_spot.box_y, 0.0),
                };
                let shift = spot.start as f32 - was_spot.start as f32;
                self.menu_rows = Some(Glide::new(
                    [y, off + shift * spot.pitch, 0.0, 0.0],
                    [spot.box_y, 0.0, 0.0, 0.0],
                    now,
                    ROW_MS,
                ));
                self.began();
            }
            (MenuAt::Scene, MenuAt::Scene) | (MenuAt::Other, MenuAt::Other) => {}
            _ => {
                self.menu_slide = None;
                self.menu_rows = None;
                self.menu_fade = None;
            }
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
