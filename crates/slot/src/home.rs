//! The Home page: what was being played, the latest saves, and a way back into each with one press. The
//! page is drawn here as one picture, which the frontend shows in place of the shelf.

use std::path::PathBuf;

use slot_store::Platform;

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub platform: Platform,
    pub stem: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Save {
    pub game: Game,
    pub state: PathBuf,
    pub thumb: PathBuf,
    pub age: String,
}

#[derive(Default)]
pub struct HomeData {
    /// The game played last, its newest save's picture, and how long it has been played.
    pub last: Option<(Game, Option<PathBuf>, u64)>,
    /// Recently played, newest first, each with its cart's face: the games no other tile shows.
    pub recents: Vec<(Game, slot_ui::CartFace)>,
    /// The cart face of the game to continue, for when it has no save picture.
    pub recents_all: Vec<(Game, slot_ui::CartFace)>,
    /// A picture to fill the Continue tile with when the game has no save picture: its box art, else its
    /// label.
    pub last_art: Option<PathBuf>,
    /// The same for each of `recents`, in step with it. A game with neither shows its cart.
    pub recents_art: Vec<Option<PathBuf>>,
    pub saves: Vec<Save>,
    /// The disc played last and its cover.
    pub album: Option<(Game, Option<PathBuf>)>,
    pub games: usize,
    pub played_secs: u64,
    /// The faint line under the play time that says when the card was last packed, when it was.
    pub packed: Option<String>,
    /// The Random tile's question and small line, when the build asks how long there is. Without it the
    /// tile says "Random game".
    pub pick: Option<(String, String)>,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Tile {
    Continue,
    Recent(usize),
    Save(usize),
    Album,
    Random,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// How many games sit beside Continue: the latest saves first, then the games played before them.
pub const BESIDE: usize = 2;
pub const RECENTS_SHOWN: usize = BESIDE;
pub const SAVES_SHOWN: usize = BESIDE;

impl HomeData {
    /// The tiles stacked to the right of Continue.
    fn beside(&self) -> Vec<Tile> {
        let saves = self.saves.len().min(BESIDE);
        let recents = self.recents.len().min(BESIDE - saves);
        (0..saves)
            .map(Tile::Save)
            .chain((0..recents).map(Tile::Recent))
            .collect()
    }

    /// The tiles along the foot of the page that can be picked.
    fn foot(&self) -> Vec<Tile> {
        let mut tiles = Vec::new();
        if self.album.is_some() {
            tiles.push(Tile::Album);
        }
        if self.games > 0 {
            tiles.push(Tile::Random);
        }
        tiles
    }

    /// Where the highlight starts: on Continue when there is a game to continue.
    pub fn first(&self) -> Option<Tile> {
        match self.last {
            Some(_) => Some(Tile::Continue),
            None => self.beside().first().or(self.foot().first()).copied(),
        }
    }

    /// The tile a press of `dir` moves the highlight to; it stays put at an edge.
    pub fn step(&self, at: Tile, dir: Dir) -> Tile {
        let (beside, foot) = (self.beside(), self.foot());
        let or_stay = |t: Option<&Tile>| t.copied().unwrap_or(at);
        if at == Tile::Continue {
            return match dir {
                Dir::Right => or_stay(beside.first()),
                Dir::Down => or_stay(foot.first()),
                _ => at,
            };
        }
        if let Some(i) = beside.iter().position(|t| *t == at) {
            return match dir {
                Dir::Up if i > 0 => beside[i - 1],
                Dir::Down if i + 1 < beside.len() => beside[i + 1],
                Dir::Down => or_stay(foot.last()),
                Dir::Left if self.last.is_some() => Tile::Continue,
                _ => at,
            };
        }
        if let Some(i) = foot.iter().position(|t| *t == at) {
            return match dir {
                Dir::Left if i > 0 => foot[i - 1],
                Dir::Right if i + 1 < foot.len() => foot[i + 1],
                Dir::Up if self.last.is_some() => Tile::Continue,
                Dir::Up => or_stay(beside.last()),
                _ => at,
            };
        }
        at
    }
}

/// How long ago `then` was, as a save's row says it: "now", "5m ago", "3h ago", "2d ago", "6w ago".
pub fn age(now: i64, then: i64) -> String {
    let s = (now - then).max(0);
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m ago", s / 60),
        3600..=86_399 => format!("{}h ago", s / 3600),
        86_400..=1_209_599 => format!("{}d ago", s / 86_400),
        _ => format!("{}w ago", s / 604_800),
    }
}

mod ink {
    pub const GROUND: [u8; 4] = [0x0D, 0x0F, 0x16, 0xFF];
    pub const PANEL: [u8; 4] = [0x1D, 0x1E, 0x25, 0xFF];
    pub const EDGE: [u8; 4] = ACCENT;
    /// The ink of the row in hand in slot's own menus.
    pub const ACCENT: [u8; 4] = [0xF6, 0xF4, 0xEF, 0xFF];
    pub const VEIL: [u8; 3] = [0x08, 0x09, 0x0E];
    pub const BRIGHT: [u8; 3] = [0xF6, 0xF4, 0xEF];
    pub const DIM: [u8; 3] = [0xB2, 0xB2, 0xBC];
    pub const FAINT: [u8; 3] = [0x86, 0x87, 0x92];
}

/// How round a tile's corners are, and how thick the edge of the one in hand is.
const ROUND: f32 = 4.0;
pub const RING: u32 = 2;
/// The colour of that edge.
pub const RING_INK: [u8; 3] = [ink::ACCENT[0], ink::ACCENT[1], ink::ACCENT[2]];
/// The strip along the foot of the page left for the clock and the battery.
pub const FOOT: u32 = crate::bar::BAR_H;

struct Page {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

#[derive(Copy, Clone)]
enum Set {
    Left,
    Centre,
}

type Rect = (u32, u32, u32, u32);

impl Page {
    /// Lays a colour over a rounded box, its edge smoothed; `ink` gives each pixel's colour and strength.
    fn round_with(&mut self, (x, y, w, h): Rect, radius: f32, ink: impl Fn(u32, u32) -> [u8; 4]) {
        let (mx, my) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let (hx, hy) = (w as f32 / 2.0 - radius, h as f32 / 2.0 - radius);
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                let dx = ((xx as f32 + 0.5 - mx).abs() - hx).max(0.0);
                let dy = ((yy as f32 + 0.5 - my).abs() - hy).max(0.0);
                let cover = (0.5 - ((dx * dx + dy * dy).sqrt() - radius)).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let c = ink(xx - x, yy - y);
                let k = cover * c[3] as f32 / 255.0;
                let i = ((yy * self.w + xx) * 4) as usize;
                for (n, to) in c[..3].iter().enumerate() {
                    let was = self.rgba[i + n] as f32;
                    self.rgba[i + n] = (was + (*to as f32 - was) * k).round() as u8;
                }
            }
        }
    }

    /// A tile's ground, with the edge that marks the one in hand.
    fn tile(&mut self, r: Rect, lit: bool, ground: [u8; 4], edge: [u8; 4]) {
        let (x, y, w, h) = r;
        if lit {
            self.round_with(
                (
                    x.saturating_sub(RING),
                    y.saturating_sub(RING),
                    w + 2 * RING,
                    h + 2 * RING,
                ),
                ROUND,
                |_, _| edge,
            );
        }
        self.round_with(r, ROUND, |_, _| ground);
    }

    /// A picture filling a tile to its rounded corners, darkened toward the foot so type reads on it.
    fn face(&mut self, path: Option<&PathBuf>, r: Rect) -> bool {
        let (_, _, w, h) = r;
        let Some(px) = path.and_then(|p| tile_picture(p, w, h)) else {
            return false;
        };
        self.round_with(r, ROUND, |x, y| {
            let i = ((y * w + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], 255]
        });
        self.round_with(r, ROUND, |_, y| {
            let t = ((y as f32 / h as f32 - 0.3) / 0.7).clamp(0.0, 1.0);
            [ink::VEIL[0], ink::VEIL[1], ink::VEIL[2], (t * 235.0) as u8]
        });
        true
    }

    /// Pastes a picture with its own see-through parts, cut to the page.
    fn paste(&mut self, src: &[u8], sw: u32, sh: u32, x: u32, y: u32) {
        for yy in 0..sh.min(self.h.saturating_sub(y)) {
            for xx in 0..sw.min(self.w.saturating_sub(x)) {
                let s = ((yy * sw + xx) * 4) as usize;
                let a = src[s + 3] as u32;
                if a == 0 {
                    continue;
                }
                let d = (((y + yy) * self.w + x + xx) * 4) as usize;
                for c in 0..3 {
                    let under = self.rgba[d + c] as u32;
                    self.rgba[d + c] = ((src[s + c] as u32 * a + under * (255 - a)) / 255) as u8;
                }
            }
        }
    }

    /// A cart's face, as large as fits in a box, in its middle.
    fn cart(&mut self, face: &slot_ui::CartFace, (x, y, w, h): Rect) {
        let k = (w as f32 / face.w as f32).min(h as f32 / face.h as f32);
        let (fw, fh) = (
            ((face.w as f32 * k) as u32).max(1),
            ((face.h as f32 * k) as u32).max(1),
        );
        if let Some(small) = slot_ui::cover_from_rgba(&face.rgba, face.w, face.h, fw, fh) {
            self.paste(&small, fw, fh, x + (w - fw) / 2, y + (h - fh) / 2);
        }
    }

    /// One line of type in a box, shrunk to fit.
    fn line(&mut self, text: &str, (x, y, w, h): Rect, px: f32, set: Set, c: [u8; 3]) {
        let Some(font) = slot_ui::text::label_font() else {
            return;
        };
        if text.is_empty() || w == 0 || h == 0 || x >= self.w || y >= self.h {
            return;
        }
        let layout = slot_ui::text::fit(font, text, w as f32, 1, px, (px * 0.6).max(8.0));
        let mut tile = vec![0u8; (w * h * 4) as usize];
        for yy in 0..h.min(self.h - y) {
            let from = (((y + yy) * self.w + x) * 4) as usize;
            let cols = w.min(self.w - x) as usize * 4;
            let to = (yy * w * 4) as usize;
            tile[to..to + cols].copy_from_slice(&self.rgba[from..from + cols]);
        }
        match set {
            Set::Left => slot_ui::text::draw_left(&mut tile, w, h, &layout, 0.0, c),
            Set::Centre => slot_ui::text::draw_centred(&mut tile, w, h, &layout, c),
        }
        for yy in 0..h.min(self.h - y) {
            let to = (((y + yy) * self.w + x) * 4) as usize;
            let cols = w.min(self.w - x) as usize * 4;
            let from = (yy * w * 4) as usize;
            self.rgba[to..to + cols].copy_from_slice(&tile[from..from + cols]);
        }
    }

    /// The two lines at a tile's foot: a name and, under it, a quieter note.
    fn caption(&mut self, (x, y, w, h): Rect, name: &str, px: f32, note: &str, inks: [[u8; 3]; 2]) {
        let (tx, tw) = (x + 14, w.saturating_sub(28));
        let name_h = (px * 1.3) as u32;
        self.line(
            name,
            (tx, (y + h).saturating_sub(32 + name_h), tw, name_h),
            px,
            Set::Left,
            inks[0],
        );
        self.line(
            note,
            (tx, (y + h).saturating_sub(31), tw, 18),
            13.0,
            Set::Left,
            inks[1],
        );
    }
}

/// Where the tiles are on a page `w` by `h`.
struct Places {
    m: u32,
    big_w: u32,
    top_h: u32,
    low_y: u32,
    big: Rect,
    beside: Vec<(Tile, Rect)>,
    /// The tiles along the foot, the last of them the totals, which cannot be picked.
    foot: Vec<(Option<Tile>, Rect)>,
}

fn places(data: &HomeData, w: u32, h: u32) -> Places {
    let (m, gap) = (16u32, 10u32);
    let inner = w.saturating_sub(2 * m);
    // A little air between the lowest tiles and the status bar.
    let tall = h.saturating_sub(m + FOOT + 8);
    let low_h = (tall.saturating_sub(gap)) * 34 / 100;
    let top_h = tall.saturating_sub(gap + low_h);
    let big_w = (inner.saturating_sub(gap)) * 63 / 100;
    let side_w = inner.saturating_sub(gap + big_w);
    let side_h = (top_h.saturating_sub(gap)) / 2;
    let beside = data
        .beside()
        .into_iter()
        .enumerate()
        .map(|(i, tile)| {
            let r: Rect = (
                m + big_w + gap,
                m + i as u32 * (side_h + gap),
                side_w,
                side_h,
            );
            (tile, r)
        })
        .collect();
    let low_y = m + top_h + gap;
    let mut cells: Vec<Option<Tile>> = data.foot().into_iter().map(Some).collect();
    cells.push(None);
    let n = cells.len() as u32;
    let cell_w = (inner.saturating_sub(gap * (n - 1))) / n;
    let foot = cells
        .into_iter()
        .enumerate()
        .map(|(i, tile)| {
            let x = m + i as u32 * (cell_w + gap);
            let width = match i as u32 + 1 == n {
                true => (m + inner).saturating_sub(x),
                false => cell_w,
            };
            (tile, (x, low_y, width, low_h))
        })
        .collect();
    Places {
        m,
        big_w,
        top_h,
        low_y,
        big: (m, m, big_w, top_h),
        beside,
        foot,
    }
}

/// Where `tile` is on a page `w` by `h`, as x, y, width and height; its lit edge is `RING` outside that.
pub fn tile_rect(data: &HomeData, tile: Tile, w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let at = places(data, w, h);
    if tile == Tile::Continue {
        return Some(at.big);
    }
    let beside = at.beside.into_iter().map(|(t, r)| (Some(t), r));
    beside
        .chain(at.foot)
        .find(|(t, _)| *t == Some(tile))
        .map(|(_, r)| r)
}

/// A picture cut to a tile's size, kept from one drawing of the page to the next. Home is drawn again each
/// time the lit tile moves, and opening and scaling its pictures anew each time takes the handheld longer
/// than the move lasts.
fn tile_picture(path: &PathBuf, w: u32, h: u32) -> Option<std::sync::Arc<Vec<u8>>> {
    type Kept = Vec<(
        (PathBuf, u32, u32, Option<std::time::SystemTime>),
        std::sync::Arc<Vec<u8>>,
    )>;
    static KEPT: std::sync::Mutex<Kept> = std::sync::Mutex::new(Vec::new());
    const MOST: usize = 12;
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let key = (path.clone(), w, h, changed);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = kept.iter().position(|(k, _)| *k == key) {
        let hit = kept.remove(at);
        let px = hit.1.clone();
        kept.push(hit);
        return Some(px);
    }
    let px = std::sync::Arc::new(slot_ui::cover(path, w, h)?);
    if kept.len() >= MOST {
        kept.remove(0);
    }
    kept.push((key, px.clone()));
    Some(px)
}

/// The page as an opaque RGBA picture `w` by `h`, with `cursor` lit. The strip `FOOT` high along the
/// bottom is left bare for the clock and the battery.
pub fn render(data: &HomeData, cursor: Option<Tile>, w: u32, h: u32) -> Vec<u8> {
    let mut p = Page {
        w,
        h,
        rgba: ink::GROUND.repeat((w * h) as usize),
    };
    let lit = |t: Tile| cursor == Some(t);
    let at = places(data, w, h);
    let (m, big_w, top_h) = (at.m, at.big_w, at.top_h);
    let plain = [ink::BRIGHT, ink::DIM];

    let big: Rect = at.big;
    p.tile(big, lit(Tile::Continue), ink::PANEL, ink::EDGE);
    match &data.last {
        Some((game, thumb, secs)) => {
            if !p.face(thumb.as_ref(), big) && !p.face(data.last_art.as_ref(), big) {
                if let Some((_, face)) = data.recents_all.first() {
                    p.cart(
                        face,
                        (m + 30, m + 20, big_w - 60, top_h.saturating_sub(130)),
                    );
                }
            }
            let (tx, tw) = (m + 14, big_w.saturating_sub(28));
            p.line(
                "Continue",
                (tx, (m + top_h).saturating_sub(92), tw, 18),
                14.0,
                Set::Left,
                ink::DIM,
            );
            let note = format!(
                "{} · {} played",
                game.platform.name(),
                crate::playtime::spoken(*secs)
            );
            p.caption(big, &game.title, 28.0, &note, plain);
        }
        None => p.line(
            "Nothing played yet",
            (m + 14, m, big_w.saturating_sub(28), top_h),
            18.0,
            Set::Centre,
            ink::FAINT,
        ),
    }

    for (tile, r) in &at.beside {
        let r = *r;
        p.tile(r, lit(*tile), ink::PANEL, ink::EDGE);
        match *tile {
            Tile::Save(n) => {
                let save = &data.saves[n];
                p.face(Some(&save.thumb), r);
                p.caption(
                    r,
                    &save.game.title,
                    17.0,
                    &format!("Saved {}", save.age),
                    plain,
                );
            }
            Tile::Recent(n) => {
                let (game, face) = &data.recents[n];
                let art = data.recents_art.get(n).and_then(Option::as_ref);
                if !p.face(art, r) {
                    p.cart(face, (r.0 + 20, r.1 + 10, r.2 - 40, r.3.saturating_sub(70)));
                }
                p.caption(r, &game.title, 17.0, game.platform.name(), plain);
            }
            _ => {}
        }
    }

    let low_y = at.low_y;
    for (tile, r) in &at.foot {
        let r = *r;
        let (x, width) = (r.0, r.2);
        match tile {
            Some(Tile::Album) => {
                p.tile(r, lit(Tile::Album), ink::PANEL, ink::EDGE);
                // The cover fills the tile, as a game's picture does.
                p.face(data.album.as_ref().and_then(|(_, c)| c.as_ref()), r);
                let name = data.album.as_ref().map_or("", |(d, _)| d.title.as_str());
                p.caption(r, name, 17.0, "Last album", plain);
            }
            Some(Tile::Random) => {
                p.tile(r, lit(Tile::Random), ink::PANEL, ink::EDGE);
                match &data.pick {
                    Some((ask, line)) => p.caption(r, ask, 20.0, line, plain),
                    None => p.caption(r, "Random game", 20.0, "Pick something for me", plain),
                }
            }
            _ => {
                p.tile(r, false, ink::PANEL, ink::EDGE);
                let played = crate::playtime::spoken(data.played_secs);
                p.line(
                    &played,
                    (x + 14, low_y + 12, width.saturating_sub(28), 44),
                    34.0,
                    Set::Left,
                    ink::BRIGHT,
                );
                if let Some(packed) = &data.packed {
                    p.line(
                        packed,
                        (x + 14, low_y + 54, width.saturating_sub(28), 18),
                        13.0,
                        Set::Left,
                        ink::FAINT,
                    );
                }
                let games = match data.games {
                    0 => "No games on the card".to_string(),
                    1 => "1 game".to_string(),
                    n => format!("{n} games"),
                };
                p.caption(r, &games, 17.0, "Played in total", plain);
            }
        }
    }
    let hints: &[(&str, &str)] = match (cursor, &data.pick) {
        (Some(Tile::Random), Some(_)) => &[("A", "Pick"), ("X", "Length"), ("R", "Shelves")],
        _ => &[("A", "Open"), ("R", "Shelves")],
    };
    crate::bar::paint(&mut p.rgba, w, h, hints);
    p.rgba
}
