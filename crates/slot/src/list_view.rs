//! The list view page: a column of games on the left and, on the right, the box art, title, facts and
//! synopsis of the one in hand. The page is drawn here as one picture; the app shows it as it does Home.

use std::path::Path;
use std::path::PathBuf;

/// What the right-hand side says about the row in hand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub title: String,
    /// One line of facts, already joined: "1994 · Action adventure · Nintendo".
    pub meta: String,
    /// The synopsis; empty when there is none.
    pub synopsis: String,
    /// Box art or album cover; None draws the title on a plain panel instead.
    pub art: Option<PathBuf>,
    /// An album's track names; when not empty they are listed in place of the synopsis.
    pub tracks: Vec<String>,
    /// Facts along the foot, as (label, value): ("Played", "4 h 20 m"), ("Saved", "2h ago").
    pub foot: Vec<(String, String)>,
    /// Whether a missing synopsis is passed over in silence, as it is for anything that is not a game.
    pub no_synopsis_expected: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListData {
    /// The console's name, top left of the list: "Super Nintendo".
    pub console: String,
    /// Top right of the list: "115 games".
    pub count: String,
    /// Only the rows now on screen, top to bottom.
    pub rows: Vec<String>,
    /// Which of `rows` is in hand.
    pub selected: usize,
    pub detail: Option<Detail>,
    /// Shown on the right when there are no rows: (headline, explanation).
    pub empty: Option<(String, String)>,
    /// The row of tabs across the top, in the personal build.
    pub tabs: Option<crate::tabs::TabRow>,
}

/// The strip along the bottom the app draws its status bar in.
pub const FOOT: u32 = 32;

pub(crate) mod ink {
    pub const GROUND: [u8; 3] = [0x0D, 0x0F, 0x16];
    pub const SIDE: [u8; 3] = [0x14, 0x15, 0x1B];
    pub const PANEL: [u8; 3] = [0x1D, 0x1E, 0x25];
    pub const HAND: [u8; 3] = [0x2A, 0x2B, 0x34];
    pub const HAIRLINE: [u8; 3] = [0x2A, 0x2B, 0x34];
    pub const BRIGHT: [u8; 3] = [0xF6, 0xF4, 0xEF];
    pub const DIM: [u8; 3] = [0xB2, 0xB2, 0xBC];
    pub const FAINT: [u8; 3] = [0x86, 0x87, 0x92];
}

/// The width the positions below were drawn for.
const DESIGN_W: u32 = 720;
const ROUND: f32 = 4.0;

/// Where things stand down the page, from the top: the heading, the first row, the picture and how tall it
/// is, the title, the facts, the synopsis, the hairline over the foot facts and the facts under it, and the
/// headline of an empty page.
struct Down {
    head: u32,
    rows: u32,
    art: u32,
    art_h: u32,
    title: u32,
    meta: u32,
    synopsis: u32,
    rule: u32,
    facts: u32,
    empty: u32,
}

/// The personal build keeps the top of the page for the row of tabs, so everything sits lower and the
/// picture is shorter to leave the synopsis its room.
const DOWN: Down = match cfg!(feature = "snes") {
    true => Down {
        head: 42,
        rows: 67,
        art: 49,
        art_h: 180,
        title: 241,
        meta: 266,
        synopsis: 293,
        rule: 410,
        facts: 418,
        empty: 185,
    },
    false => Down {
        head: 14,
        rows: 42,
        art: 18,
        art_h: 204,
        title: 236,
        meta: 264,
        synopsis: 290,
        rule: 402,
        facts: 414,
        empty: 150,
    },
};
const ROWS_TOP: u32 = DOWN.rows;
const ROW_H: u32 = 34;
/// Air kept between the last row and the foot strip.
const AIR: u32 = 8;
const PITCH: u32 = 19;
const SYNOPSIS_LINES: usize = 5;
const ROW_PX: f32 = 17.0;
const TITLE_PX: f32 = 22.0;
const TITLE_Y: u32 = DOWN.title;
const TITLE_H: u32 = 26;
const SYNOPSIS_Y: u32 = DOWN.synopsis;
/// How wide a strip's picture is. A name longer than this ends in an ellipsis even as it runs past.
pub const STRIP_W: u32 = 1024;
/// How long a name too long for its place rests at each end, and how fast it runs between them.
const STRIP_REST_MS: u64 = 1200;
const STRIP_PX_PER_S: f32 = 40.0;

/// The synopsis strip's picture: as wide as the synopsis is at its widest, and this many lines tall.
pub const TALL_W: u32 = 360;
pub const TALL_LINES: usize = 24;
pub const TALL_H: u32 = TALL_LINES as u32 * PITCH;
/// A synopsis longer than its place rests longer at each end and climbs slowly enough to read.
const TALL_REST_MS: u64 = 2500;
const TALL_PX_PER_S: f32 = 12.0;

/// Type too long for its place, on its own ground, to be drawn over the page and run past: a name as one
/// line that runs sideways, or a synopsis that climbs. A picture is the same size whatever it says
/// (`STRIP_W` wide for a name, `TALL_W` by `TALL_H` for a synopsis), so one texture serves each kind.
pub struct Strip {
    pub rgba: Vec<u8>,
    /// The picture's size.
    pub w: u32,
    pub h: u32,
    /// How much of the picture the type takes, across and down.
    pub text_w: u32,
    pub text_h: u32,
    /// Where on the page the type's place is, and how big that place is.
    pub x: u32,
    pub y: u32,
    pub view_w: u32,
    pub view_h: u32,
    /// Whether it climbs, as a synopsis does, or runs sideways.
    pub tall: bool,
}

impl Strip {
    /// How far along the type the near edge of its place is, `elapsed` ms after it came into hand: it rests
    /// at the start, runs to the end, rests there, and starts over.
    pub fn offset(&self, elapsed: u64) -> f32 {
        let (over, rest, speed) = match self.tall {
            true => (
                self.text_h.saturating_sub(self.view_h) as f32,
                TALL_REST_MS,
                TALL_PX_PER_S,
            ),
            false => (
                self.text_w.saturating_sub(self.view_w) as f32,
                STRIP_REST_MS,
                STRIP_PX_PER_S,
            ),
        };
        if over <= 0.0 {
            return 0.0;
        }
        let run = (over / speed * 1000.0).ceil() as u64;
        let t = elapsed % (2 * rest + run);
        let ran = t.saturating_sub(rest) as f32 * speed / 1000.0;
        ran.min(over).floor()
    }

    /// The part of the picture to show `elapsed` ms in, as the share of it from the left, from the top,
    /// across and down.
    pub fn uv(&self, elapsed: u64) -> [f32; 4] {
        let from = self.offset(elapsed);
        let (w, h) = (self.w as f32, self.h as f32);
        let (u, v) = match self.tall {
            true => (0.0, from / h),
            false => (from / w, 0.0),
        };
        [u, v, self.view_w as f32 / w, self.view_h as f32 / h]
    }
}

/// A synopsis with more lines than its place holds, every line of it set out to climb past.
fn tall_strip(text: &str, (x, y, w, h): Rect) -> Option<Strip> {
    let w = w.min(TALL_W);
    let (lines, px, tracking) = wrapped(text, w as f32, 14.0, TALL_LINES);
    if lines.len() as u32 * PITCH <= h {
        return None;
    }
    let mut rgba =
        [ink::GROUND[0], ink::GROUND[1], ink::GROUND[2], 0xFF].repeat((TALL_W * TALL_H) as usize);
    let text_h = lines.len() as u32 * PITCH;
    for (i, line) in lines.into_iter().enumerate() {
        let layout = slot_ui::text::Layout {
            lines: vec![line],
            px,
            tracking,
        };
        let mut tile = [ink::GROUND[0], ink::GROUND[1], ink::GROUND[2], 0xFF]
            .repeat((TALL_W * PITCH) as usize);
        slot_ui::text::draw_left(&mut tile, TALL_W, PITCH, &layout, 0.0, ink::DIM);
        let at = (i as u32 * PITCH * TALL_W * 4) as usize;
        rgba[at..at + tile.len()].copy_from_slice(&tile);
    }
    Some(Strip {
        rgba,
        w: TALL_W,
        h: TALL_H,
        text_w: w,
        text_h,
        x,
        y,
        view_w: w,
        view_h: h,
        tall: true,
    })
}

fn strip(text: &str, (x, y, w, h): Rect, px: f32, c: [u8; 3], ground: [u8; 3]) -> Option<Strip> {
    let font = slot_ui::text::label_font()?;
    let (lines, px, tracking) = wrapped(text, STRIP_W as f32, px, 1);
    let line = lines.first()?;
    let text_w = (slot_ui::text::line_width(font, line, px, tracking).ceil() as u32).min(STRIP_W);
    if text_w <= w {
        return None;
    }
    let mut rgba = [ground[0], ground[1], ground[2], 0xFF].repeat((STRIP_W * h) as usize);
    let layout = slot_ui::text::Layout {
        lines,
        px,
        tracking,
    };
    slot_ui::text::draw_left(&mut rgba, STRIP_W, h, &layout, 0.0, c);
    Some(Strip {
        rgba,
        w: STRIP_W,
        h,
        text_w,
        text_h: h,
        x,
        y,
        view_w: w,
        view_h: h,
        tall: false,
    })
}

/// The strips for what on this page is too long for its place: the name of the row in hand, the title
/// beside the list, and the synopsis under it. Each is `None` when what it says fits.
pub fn strips(data: &ListData, w: u32, h: u32) -> [Option<Strip>; 3] {
    let sx = |x: u32| x * w / DESIGN_W;
    let limit = h.saturating_sub(FOOT);
    let row_y = ROWS_TOP + data.selected as u32 * ROW_H;
    let row = data
        .rows
        .get(data.selected)
        .filter(|_| row_y + ROW_H <= limit)
        .and_then(|name| {
            let place = (sx(22), row_y, sx(276), ROW_H);
            strip(name, place, ROW_PX, ink::BRIGHT, ink::HAND)
        });
    let (rx, rw) = (sx(340), sx(700) - sx(340));
    let title = data
        .detail
        .as_ref()
        .filter(|_| TITLE_Y + TITLE_H <= limit)
        .and_then(|d| {
            let place = (rx, TITLE_Y, rw, TITLE_H);
            strip(&d.title, place, TITLE_PX, ink::BRIGHT, ink::GROUND)
        });
    let body_h = SYNOPSIS_LINES as u32 * PITCH;
    let synopsis = data
        .detail
        .as_ref()
        .filter(|d| d.tracks.is_empty() && SYNOPSIS_Y + body_h <= limit)
        .and_then(|d| tall_strip(&d.synopsis, (rx, SYNOPSIS_Y, rw, body_h)));
    [row, title, synopsis]
}

/// Where the rows are on a page `w` wide, for moving them without drawing the page again.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Geometry {
    /// The column the rows are in, from the left edge.
    pub side_w: u32,
    pub rows_top: u32,
    pub row_h: u32,
    /// The fill of the row in hand, across.
    pub fill_x: u32,
    pub fill_w: u32,
    pub fill_round: f32,
    /// A row's name, across.
    pub text_x: u32,
    pub text_w: u32,
    pub side: [u8; 3],
    pub hand: [u8; 3],
    pub ground: [u8; 3],
}

pub fn geometry(w: u32) -> Geometry {
    let sx = |x: u32| x * w / DESIGN_W;
    Geometry {
        side_w: sx(320),
        rows_top: ROWS_TOP,
        row_h: ROW_H,
        fill_x: sx(10),
        fill_w: sx(310) - sx(10),
        fill_round: ROUND,
        text_x: sx(22),
        text_w: sx(276),
        side: ink::SIDE,
        hand: ink::HAND,
        ground: ink::GROUND,
    }
}

/// The names of the rows `render` draws, as type alone on a see-through picture: one row's height for each,
/// as wide as a name's place. Laid over the rows' fill while it moves. Returns the picture, its width and
/// its height.
pub fn rows_layer(data: &ListData, w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let g = geometry(w);
    let limit = h.saturating_sub(FOOT);
    let shown = data
        .rows
        .iter()
        .enumerate()
        .take_while(|(i, _)| ROWS_TOP + *i as u32 * ROW_H + ROW_H <= limit)
        .count();
    let (lw, lh) = (g.text_w.max(1), (shown as u32 * ROW_H).max(1));
    let mut rgba = vec![0u8; (lw * lh * 4) as usize];
    for (i, name) in data.rows.iter().take(shown).enumerate() {
        if name.is_empty() {
            continue;
        }
        let c = if i == data.selected {
            ink::BRIGHT
        } else {
            ink::DIM
        };
        let (lines, px, tracking) = wrapped(name, lw as f32, ROW_PX, 1);
        let layout = slot_ui::text::Layout {
            lines,
            px,
            tracking,
        };
        let at = (i as u32 * ROW_H * lw * 4) as usize;
        let tile = &mut rgba[at..at + (lw * ROW_H * 4) as usize];
        slot_ui::text::draw_left(tile, lw, ROW_H, &layout, 0.0, c);
    }
    (rgba, lw, lh)
}

/// How many rows fit on a page `h` pixels high.
pub fn visible_rows(h: u32) -> usize {
    (h.saturating_sub(FOOT + ROWS_TOP + AIR) / ROW_H) as usize
}

/// The first row to show and how many, so the row in hand stays near the middle: (start, len).
pub fn window(total: usize, selected: usize, visible: usize) -> (usize, usize) {
    let len = total.min(visible);
    let selected = selected.min(total.saturating_sub(1));
    let start = selected
        .saturating_sub(visible / 2)
        .min(total.saturating_sub(len));
    (start, len)
}

#[derive(Copy, Clone)]
pub(crate) enum Set {
    Left,
    Centre,
    Right,
}

/// A box on the page: x, y, width, height.
pub(crate) type Rect = (u32, u32, u32, u32);

pub(crate) struct Page {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Page {
    /// A horizontal position or width, scaled from the 720 wide design.
    pub(crate) fn sx(&self, x: u32) -> u32 {
        x * self.w / DESIGN_W
    }

    /// The first row of the foot strip, which stays bare.
    pub(crate) fn limit(&self) -> u32 {
        self.h.saturating_sub(FOOT)
    }

    pub(crate) fn rect(&mut self, (x, y, w, h): Rect, c: [u8; 3]) {
        for yy in y..(y + h).min(self.limit()) {
            for xx in x..(x + w).min(self.w) {
                let i = ((yy * self.w + xx) * 4) as usize;
                self.rgba[i..i + 3].copy_from_slice(&c);
            }
        }
    }

    /// A filled box with rounded corners, the edge smoothed.
    fn round(&mut self, (x, y, w, h): Rect, radius: f32, c: [u8; 3]) {
        let (mx, my) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let (hx, hy) = (w as f32 / 2.0 - radius, h as f32 / 2.0 - radius);
        for yy in y..(y + h).min(self.limit()) {
            for xx in x..(x + w).min(self.w) {
                let dx = ((xx as f32 + 0.5 - mx).abs() - hx).max(0.0);
                let dy = ((yy as f32 + 0.5 - my).abs() - hy).max(0.0);
                let k = (0.5 - ((dx * dx + dy * dy).sqrt() - radius)).clamp(0.0, 1.0);
                if k <= 0.0 {
                    continue;
                }
                let i = ((yy * self.w + xx) * 4) as usize;
                for (n, to) in c.iter().enumerate() {
                    let was = self.rgba[i + n] as f32;
                    self.rgba[i + n] = (was + (*to as f32 - was) * k).round() as u8;
                }
            }
        }
    }

    /// Draws a laid out block of type into a box, which it is cut to.
    fn draw(&mut self, layout: &slot_ui::text::Layout, (x, y, w, h): Rect, set: Set, c: [u8; 3]) {
        let h = h.min(self.limit().saturating_sub(y));
        let w = w.min(self.w.saturating_sub(x));
        if w == 0 || h == 0 || layout.lines.is_empty() {
            return;
        }
        let Some(font) = slot_ui::text::label_font() else {
            return;
        };
        let mut tile = vec![0u8; (w * h * 4) as usize];
        let cols = w as usize * 4;
        for yy in 0..h {
            let from = (((y + yy) * self.w + x) * 4) as usize;
            let to = (yy * w * 4) as usize;
            tile[to..to + cols].copy_from_slice(&self.rgba[from..from + cols]);
        }
        match set {
            Set::Left => slot_ui::text::draw_left(&mut tile, w, h, layout, 0.0, c),
            Set::Centre => slot_ui::text::draw_centred(&mut tile, w, h, layout, c),
            Set::Right => {
                let used =
                    slot_ui::text::line_width(font, &layout.lines[0], layout.px, layout.tracking);
                slot_ui::text::draw_left(&mut tile, w, h, layout, w as f32 - used, c);
            }
        }
        for yy in 0..h {
            let to = (((y + yy) * self.w + x) * 4) as usize;
            let from = (yy * w * 4) as usize;
            self.rgba[to..to + cols].copy_from_slice(&tile[from..from + cols]);
        }
    }

    /// One line of type in a box, shrunk to fit.
    pub(crate) fn line(&mut self, text: &str, r: Rect, px: f32, set: Set, c: [u8; 3]) {
        let Some(font) = slot_ui::text::label_font() else {
            return;
        };
        if text.is_empty() || r.2 == 0 {
            return;
        }
        let layout = slot_ui::text::fit(font, text, r.2 as f32, 1, px, (px * 0.6).max(8.0));
        self.draw(&layout, r, set, c);
    }

    /// One line of type at one size, cut short with an ellipsis when it does not fit. A name too long for its
    /// place is run past as a [`Strip`] over this when it is the one in hand.
    fn line_cut(&mut self, text: &str, r: Rect, px: f32, c: [u8; 3]) {
        if text.is_empty() || r.2 == 0 {
            return;
        }
        let (lines, px, tracking) = wrapped(text, r.2 as f32, px, 1);
        let layout = slot_ui::text::Layout {
            lines,
            px,
            tracking,
        };
        self.draw(&layout, r, Set::Left, c);
    }

    /// Wrapped type on a fixed pitch, ending in an ellipsis when it does not all fit.
    fn block(&mut self, text: &str, (x, y, w, _): Rect, px: f32, max_lines: usize, c: [u8; 3]) {
        let (lines, px, tracking) = wrapped(text, w as f32, px, max_lines);
        for (i, line) in lines.into_iter().enumerate() {
            let layout = slot_ui::text::Layout {
                lines: vec![line],
                px,
                tracking,
            };
            self.draw(&layout, (x, y + i as u32 * PITCH, w, PITCH), Set::Left, c);
        }
    }

    /// A picture scaled to fit inside a box, its shape kept, centred on what is there.
    fn art(&mut self, path: &Path, (x, y, w, h): Rect) -> bool {
        let Some((src, sw, sh)) = slot_ui::decode_png(path) else {
            return false;
        };
        if sw == 0 || sh == 0 || w == 0 || h == 0 {
            return false;
        }
        let k = (w as f32 / sw as f32).min(h as f32 / sh as f32);
        let fw = ((sw as f32 * k).round() as u32).clamp(1, w);
        let fh = ((sh as f32 * k).round() as u32).clamp(1, h);
        let Some(px) = slot_ui::cover_from_rgba(&src, sw, sh, fw, fh) else {
            return false;
        };
        let (x0, y0) = (x + (w - fw) / 2, y + (h - fh) / 2);
        for yy in 0..fh {
            for xx in 0..fw {
                let s = ((yy * fw + xx) * 4) as usize;
                let a = px[s + 3] as u32;
                let (dx, dy) = (x0 + xx, y0 + yy);
                if dx >= self.w || dy >= self.limit() {
                    continue;
                }
                let d = ((dy * self.w + dx) * 4) as usize;
                for c in 0..3 {
                    let under = self.rgba[d + c] as u32;
                    self.rgba[d + c] =
                        ((px[s + c] as u32 * a + under * (255 - a) + 127) / 255) as u8;
                }
            }
        }
        true
    }
}

/// How wide a space is at `px`, with the letter spacing after it.
fn space(px: f32) -> u32 {
    let Some(font) = slot_ui::text::label_font() else {
        return 0;
    };
    let tracking = slot_ui::text::fit(font, "a", 1000.0, 1, px, px).tracking;
    slot_ui::text::line_width(font, " ", px, 0.0).ceil() as u32 + tracking as u32
}

/// Text broken into at most `max_lines` lines at one size: (lines, size, tracking). When it runs
/// over, the last line is cut short and ends with an ellipsis.
pub(crate) fn wrapped(text: &str, w: f32, px: f32, max_lines: usize) -> (Vec<String>, f32, f32) {
    let Some(font) = slot_ui::text::label_font() else {
        return (Vec::new(), px, 0.0);
    };
    let all = slot_ui::text::fit(font, text, w, usize::MAX, px, px);
    let (px, tracking) = (all.px, all.tracking);
    let mut lines = all.lines;
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            let mut cut = last.trim_end().to_string();
            loop {
                let tried = format!("{}…", cut.trim_end());
                if cut.is_empty() || slot_ui::text::line_width(font, &tried, px, tracking) <= w {
                    *last = tried;
                    break;
                }
                cut.pop();
            }
        }
    }
    (lines, px, tracking)
}

/// The page as an opaque RGBA picture `w` by `h`. The bottom `FOOT` pixels are left as plain ground:
/// the app draws its status bar there.
pub fn render(data: &ListData, w: u32, h: u32) -> Vec<u8> {
    let ground = [ink::GROUND[0], ink::GROUND[1], ink::GROUND[2], 0xFF];
    let mut p = Page {
        w,
        h,
        rgba: ground.repeat((w * h) as usize),
    };
    let Some(font) = slot_ui::text::label_font() else {
        return tabbed(p, data);
    };

    let side = p.sx(320);
    p.rect((0, 0, side, h), ink::SIDE);

    // The header: the console, and how many games.
    let (left, right) = (p.sx(20), p.sx(300));
    let count_w = match data.count.is_empty() {
        true => 0,
        false => {
            let l =
                slot_ui::text::fit(font, &data.count, (right - left) as f32 / 2.0, 1, 14.0, 8.4);
            slot_ui::text::line_width(font, &l.lines[0], l.px, l.tracking).ceil() as u32 + 1
        }
    };
    let gap = if count_w > 0 { 12 } else { 0 };
    let name_w = (right - left).saturating_sub(count_w + gap);
    p.line(
        &data.console,
        (left, DOWN.head, name_w, 20),
        14.0,
        Set::Left,
        ink::DIM,
    );
    p.line(
        &data.count,
        (right - count_w, DOWN.head, count_w, 20),
        14.0,
        Set::Right,
        ink::FAINT,
    );

    // The rows.
    for (i, name) in data.rows.iter().enumerate() {
        let y = ROWS_TOP + i as u32 * ROW_H;
        if y + ROW_H > p.limit() {
            break;
        }
        let hand = i == data.selected;
        if hand {
            let (x0, x1) = (p.sx(10), p.sx(310));
            p.round((x0, y, x1 - x0, ROW_H), ROUND, ink::HAND);
        }
        let c = if hand { ink::BRIGHT } else { ink::DIM };
        p.line_cut(name, (p.sx(22), y, p.sx(276), ROW_H), ROW_PX, c);
    }

    let (rx, rw) = (p.sx(340), p.sx(700) - p.sx(340));
    if data.rows.is_empty() {
        if let Some((head, why)) = &data.empty {
            p.line(head, (rx, DOWN.empty, rw, 28), 22.0, Set::Left, ink::BRIGHT);
            let why_y = DOWN.empty + 34;
            p.block(why, (rx, why_y, rw, 3 * PITCH), 14.0, 3, ink::DIM);
            return tabbed(p, data);
        }
    }
    let Some(d) = &data.detail else {
        return tabbed(p, data);
    };

    // The box art, or the title on a plain panel.
    let art: Rect = (rx, DOWN.art, rw, DOWN.art_h);
    let drawn = d.art.as_ref().is_some_and(|path| p.art(path, art));
    if !drawn {
        p.round(art, ROUND, ink::PANEL);
        if !d.title.is_empty() {
            let inner = rw.saturating_sub(40);
            let l = slot_ui::text::fit(font, &d.title, inner as f32, 2, 22.0, 13.0);
            p.draw(
                &l,
                (rx + 20, DOWN.art, inner, DOWN.art_h),
                Set::Centre,
                ink::BRIGHT,
            );
        }
    }

    p.line_cut(&d.title, (rx, TITLE_Y, rw, TITLE_H), TITLE_PX, ink::BRIGHT);
    p.line(
        &d.meta,
        (rx, DOWN.meta, rw, 20),
        13.5,
        Set::Left,
        ink::FAINT,
    );

    // The synopsis, or an album's tracks.
    let body: Rect = (rx, SYNOPSIS_Y, rw, SYNOPSIS_LINES as u32 * PITCH);
    let one = |t: &str| slot_ui::text::fit(font, t, rw as f32, 1, 14.0, 14.0);
    let width = |l: &slot_ui::text::Layout| {
        slot_ui::text::line_width(font, &l.lines[0], l.px, l.tracking).ceil() as u32
    };
    let at = |n: usize| (rx, body.1 + n as u32 * PITCH, rw, PITCH);
    if !d.tracks.is_empty() {
        let shown = match d.tracks.len() > SYNOPSIS_LINES {
            true => SYNOPSIS_LINES - 1,
            false => d.tracks.len(),
        };
        for (i, name) in d.tracks.iter().take(shown).enumerate() {
            // Two spaces would be squeezed to one by the line breaker, so the gap is set by hand.
            let (x, y, w, h) = at(i);
            let lead = space(14.0) * 2 + width(&one(&format!("{:02}", i + 1)));
            p.line(
                &format!("{:02}", i + 1),
                (x, y, lead, h),
                14.0,
                Set::Left,
                ink::DIM,
            );
            p.line(
                name,
                (x + lead, y, w.saturating_sub(lead), h),
                14.0,
                Set::Left,
                ink::DIM,
            );
        }
        if d.tracks.len() > shown {
            let more = format!("and {} more", d.tracks.len() - shown);
            p.line(&more, at(shown), 14.0, Set::Left, ink::FAINT);
        }
    } else if d.synopsis.trim().is_empty() {
        if !d.no_synopsis_expected {
            p.line(
                "No description for this game.",
                at(0),
                14.0,
                Set::Left,
                ink::FAINT,
            );
        }
    } else {
        p.block(&d.synopsis, body, 14.0, SYNOPSIS_LINES, ink::DIM);
    }

    // The foot: a hairline, then the facts side by side.
    p.rect((rx, DOWN.rule, rw, 1), ink::HAIRLINE);
    let end = rx + rw;
    let mut x = rx;
    for (label, value) in &d.foot {
        if x >= end {
            break;
        }
        let (l, v) = (one(label), one(value));
        let (lw, vw) = (width(&l) + space(14.0), width(&v));
        p.draw(
            &l,
            (x, DOWN.facts, (end - x).min(lw + 2), 20),
            Set::Left,
            ink::FAINT,
        );
        if x + lw < end {
            let room = (end - x - lw).min(vw + 2);
            p.line(
                value,
                (x + lw, DOWN.facts, room, 20),
                14.0,
                Set::Left,
                ink::BRIGHT,
            );
        }
        x += lw + vw + 24;
    }
    tabbed(p, data)
}

/// The finished page, with the row of tabs over its top when it has one.
fn tabbed(mut p: Page, data: &ListData) -> Vec<u8> {
    if let Some(tabs) = &data.tabs {
        crate::tabs::paint(&mut p.rgba, p.w, tabs);
    }
    p.rgba
}
