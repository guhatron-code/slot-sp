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
    /// Recently played, newest first, each with its cart's face.
    pub recents: Vec<(Game, slot_ui::CartFace)>,
    pub saves: Vec<Save>,
    /// The disc played last and its cover.
    pub album: Option<(Game, Option<PathBuf>)>,
    pub games: usize,
    pub played_secs: u64,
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

pub const RECENTS_SHOWN: usize = 5;
pub const SAVES_SHOWN: usize = 3;

impl HomeData {
    fn right_column(&self) -> Vec<Tile> {
        let mut tiles: Vec<Tile> = (0..self.saves.len().min(SAVES_SHOWN))
            .map(Tile::Save)
            .collect();
        if self.album.is_some() {
            tiles.push(Tile::Album);
        }
        if self.games > 0 {
            tiles.push(Tile::Random);
        }
        tiles
    }

    fn recents_shown(&self) -> usize {
        self.recents.len().min(RECENTS_SHOWN)
    }

    /// Where the highlight starts: on Continue when there is a game to continue.
    pub fn first(&self) -> Option<Tile> {
        match self.last {
            Some(_) => Some(Tile::Continue),
            None => self.right_column().first().copied(),
        }
    }

    /// The tile a press of `dir` moves the highlight to; it stays put at an edge.
    pub fn step(&self, at: Tile, dir: Dir) -> Tile {
        let right = self.right_column();
        let recents = self.recents_shown();
        let place = right.iter().position(|t| *t == at);
        match (at, dir) {
            (Tile::Continue, Dir::Down) if recents > 0 => Tile::Recent(0),
            (Tile::Continue, Dir::Right) => right.first().copied().unwrap_or(at),
            (Tile::Recent(_), Dir::Up) if self.last.is_some() => Tile::Continue,
            (Tile::Recent(i), Dir::Left) if i > 0 => Tile::Recent(i - 1),
            (Tile::Recent(i), Dir::Right) if i + 1 < recents => Tile::Recent(i + 1),
            (Tile::Recent(_), Dir::Right) => right.last().copied().unwrap_or(at),
            (_, Dir::Up) => match place {
                Some(i) if i > 0 => right[i - 1],
                _ => at,
            },
            (_, Dir::Down) => match place {
                Some(i) if i + 1 < right.len() => right[i + 1],
                _ => at,
            },
            (_, Dir::Left) if place.is_some() => match (self.last.is_some(), recents) {
                (true, _) => Tile::Continue,
                (false, n) if n > 0 => Tile::Recent(0),
                _ => at,
            },
            _ => at,
        }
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
    pub const PANEL: [u8; 4] = [0x1A, 0x1B, 0x20, 0xE6];
    pub const PANEL_LIT: [u8; 4] = [0x2C, 0x2D, 0x35, 0xF2];
    pub const EDGE: [u8; 4] = [0xE8, 0xB8, 0x3C, 0xFF];
    pub const HOLE: [u8; 4] = [0x0E, 0x0F, 0x12, 0xFF];
    pub const BRIGHT: [u8; 3] = [0xF6, 0xF4, 0xEF];
    pub const DIM: [u8; 3] = [0xB2, 0xB2, 0xBC];
    pub const FAINT: [u8; 3] = [0x7C, 0x7D, 0x88];
}

struct Page {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

#[derive(Copy, Clone)]
enum Set {
    Left,
    Right,
    Centre,
}

type Rect = (u32, u32, u32, u32);

impl Page {
    fn fill(&mut self, (x, y, w, h): Rect, c: [u8; 4]) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                let i = ((yy * self.w + xx) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(&c);
            }
        }
    }

    fn panel(&mut self, r: Rect, lit: bool) {
        let (x, y, w, h) = r;
        if lit {
            self.fill(
                (x.saturating_sub(2), y.saturating_sub(2), w + 4, h + 4),
                ink::EDGE,
            );
        }
        self.fill(r, if lit { ink::PANEL_LIT } else { ink::PANEL });
    }

    /// Pastes an opaque picture, cut to the page.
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
                self.rgba[d + 3] = self.rgba[d + 3].max(src[s + 3]);
            }
        }
    }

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
        let width = layout.lines.first().map_or(0.0, |l| {
            slot_ui::text::line_width(font, l, layout.px, layout.tracking)
        });
        match set {
            Set::Left => slot_ui::text::draw_left(&mut tile, w, h, &layout, 0.0, c),
            Set::Right => {
                slot_ui::text::draw_left(&mut tile, w, h, &layout, (w as f32 - width).max(0.0), c)
            }
            Set::Centre => slot_ui::text::draw_centred(&mut tile, w, h, &layout, c),
        }
        for yy in 0..h.min(self.h - y) {
            let to = (((y + yy) * self.w + x) * 4) as usize;
            let cols = w.min(self.w - x) as usize * 4;
            let from = (yy * w * 4) as usize;
            self.rgba[to..to + cols].copy_from_slice(&tile[from..from + cols]);
        }
    }

    fn picture(&mut self, path: Option<&PathBuf>, (x, y, w, h): Rect) {
        self.fill((x, y, w, h), ink::HOLE);
        if let Some(px) = path.and_then(|p| slot_ui::cover(p, w, h)) {
            self.paste(&px, w, h, x, y);
        }
    }
}

/// The page as an RGBA picture `w` by `h`, clear where the wallpaper shows through, with `cursor` lit.
pub fn render(data: &HomeData, cursor: Option<Tile>, w: u32, h: u32) -> Vec<u8> {
    let mut p = Page {
        w,
        h,
        rgba: vec![0; (w * h * 4) as usize],
    };
    let lit = |t: Tile| cursor == Some(t);
    let (m, gap, top) = (24, 16, 44);
    let col = (w - 2 * m - gap) / 2;
    let (lx, rx) = (m, m + col + gap);

    p.line("Continue", (lx, top, col, 18), 13.0, Set::Left, ink::DIM);
    let cont: Rect = (lx, top + 22, col, 150);
    p.panel(cont, lit(Tile::Continue));
    match &data.last {
        Some((game, thumb, secs)) => {
            p.picture(thumb.as_ref(), (lx + 10, top + 32, 144, 108));
            let (tx, tw) = (lx + 164, col.saturating_sub(174));
            p.line(
                &game.title,
                (tx, top + 40, tw, 24),
                16.0,
                Set::Left,
                ink::BRIGHT,
            );
            p.line(
                game.platform.name(),
                (tx, top + 68, tw, 18),
                12.0,
                Set::Left,
                ink::DIM,
            );
            let played = format!("{} played", crate::playtime::spoken(*secs));
            p.line(&played, (tx, top + 90, tw, 18), 12.0, Set::Left, ink::FAINT);
        }
        None => p.line(
            "Nothing played yet",
            (lx + 10, top + 22, col - 20, 150),
            14.0,
            Set::Centre,
            ink::FAINT,
        ),
    }

    let ry = top + 22 + 150 + 14;
    if !data.recents.is_empty() {
        p.line("Recents", (lx, ry, col, 18), 13.0, Set::Left, ink::DIM);
        let slot_w = col / RECENTS_SHOWN as u32;
        for (i, (_, face)) in data.recents.iter().take(RECENTS_SHOWN).enumerate() {
            let cell: Rect = (lx + i as u32 * slot_w, ry + 22, slot_w - 6, 64);
            p.panel(cell, lit(Tile::Recent(i)));
            let k = ((cell.2 - 8) as f32 / face.w as f32).min(56.0 / face.h as f32);
            let (fw, fh) = (
                ((face.w as f32 * k) as u32).max(1),
                ((face.h as f32 * k) as u32).max(1),
            );
            if let Some(small) = slot_ui::cover_from_rgba(&face.rgba, face.w, face.h, fw, fh) {
                p.paste(
                    &small,
                    fw,
                    fh,
                    cell.0 + (cell.2 - fw) / 2,
                    cell.1 + (64 - fh) / 2,
                );
            }
        }
    }

    let mut y = top;
    if !data.saves.is_empty() {
        p.line("Latest Saves", (rx, y, col, 18), 13.0, Set::Left, ink::DIM);
        y += 22;
        for (i, save) in data.saves.iter().take(SAVES_SHOWN).enumerate() {
            let row: Rect = (rx, y, col, 46);
            p.panel(row, lit(Tile::Save(i)));
            p.picture(Some(&save.thumb), (rx + 6, y + 5, 48, 36));
            p.line(
                &save.game.title,
                (rx + 62, y + 4, col - 132, 38),
                14.0,
                Set::Left,
                ink::BRIGHT,
            );
            p.line(
                &save.age,
                (rx + col - 66, y + 4, 60, 38),
                11.0,
                Set::Right,
                ink::DIM,
            );
            y += 52;
        }
        y += 8;
    }
    if let Some((disc, cover)) = &data.album {
        p.line("Last Album", (rx, y, col, 18), 13.0, Set::Left, ink::DIM);
        y += 22;
        p.panel((rx, y, col, 46), lit(Tile::Album));
        p.picture(cover.as_ref(), (rx + 6, y + 5, 36, 36));
        p.line(
            &disc.title,
            (rx + 50, y + 4, col - 58, 38),
            14.0,
            Set::Left,
            ink::BRIGHT,
        );
        y += 60;
    }
    if data.games > 0 {
        p.panel((rx, y, col, 40), lit(Tile::Random));
        p.line(
            "Random Game",
            (rx + 12, y, col - 24, 40),
            14.0,
            Set::Left,
            ink::BRIGHT,
        );
    }

    let totals = match data.games {
        0 => "No games on the card".to_string(),
        1 => format!(
            "1 game · {} played",
            crate::playtime::spoken(data.played_secs)
        ),
        n => format!(
            "{n} games · {} played",
            crate::playtime::spoken(data.played_secs)
        ),
    };
    p.line(
        &totals,
        (m, h.saturating_sub(96), w - 2 * m, 18),
        12.0,
        Set::Centre,
        ink::DIM,
    );
    p.rgba
}
