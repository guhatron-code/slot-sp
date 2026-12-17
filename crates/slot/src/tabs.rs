//! The row of tabs across the top of Home, each console's list and the Music menu: one tab for every page
//! of the app, the one on screen lit. The shoulder buttons step along it. Each page paints the row into its
//! own picture, so a page that slides in brings the row with it, drawn the same.

use slot_store::Platform;

/// How much of the top of a page the row takes: the row itself and the hairline under it.
pub const TABS_H: u32 = ROW_H + 1;
const ROW_H: u32 = 34;
const PX: f32 = 14.5;
const GAP: f32 = 22.0;
const LEFT: f32 = 16.0;
/// The line under the tab in hand.
const MARK_H: u32 = 2;

const GROUND: [u8; 3] = [0x0D, 0x0F, 0x16];
const HAIRLINE: [u8; 3] = [0x23, 0x24, 0x2C];
const INK: [u8; 3] = [0xF6, 0xF4, 0xEF];
const FAINT: [u8; 3] = [0x86, 0x87, 0x92];

/// A page the row leads to.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Tab {
    Home,
    Console(Platform),
    Music,
    Settings,
}

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Tab::Home => "Home",
            Tab::Console(p) => short_name(p),
            Tab::Music => "Music",
            Tab::Settings => "Settings",
        }
    }
}

/// A console's name as short as a tab wants it.
pub fn short_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Gba | Platform::Gbav => "GBA",
        Platform::Gbc => "GBC",
        Platform::Gb => "GB",
        #[cfg(feature = "nds")]
        Platform::Nds => "DS",
        #[cfg(feature = "snes")]
        Platform::Snes => "SNES",
        #[cfg(feature = "music")]
        Platform::Music => "Music",
    }
}

/// The tabs for a card: Home, then each console that has games in the order given, Music when there are
/// discs, and Settings.
pub fn tabs(consoles: &[Platform], music: bool) -> Vec<Tab> {
    std::iter::once(Tab::Home)
        .chain(consoles.iter().map(|p| Tab::Console(*p)))
        .chain(music.then_some(Tab::Music))
        .chain(std::iter::once(Tab::Settings))
        .collect()
}

/// The tab one step `by` from `at` among `len`: it stops at either end rather than wrapping.
pub fn step(len: usize, at: usize, by: i32) -> Option<usize> {
    let to = at as i64 + by as i64;
    (to >= 0 && to < len as i64 && to != at as i64).then_some(to as usize)
}

/// What the row shows: the tabs' names and which is lit, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabRow {
    pub names: Vec<String>,
    pub lit: Option<usize>,
}

impl TabRow {
    pub fn new(tabs: &[Tab], lit: Option<usize>) -> TabRow {
        TabRow {
            names: tabs.iter().map(|t| t.name().to_string()).collect(),
            lit,
        }
    }

    /// Where each tab's name starts and how wide it is on a page `w` wide. When the row is wider than the
    /// page it is moved left just far enough for the lit tab to show whole.
    pub fn places(&self, w: u32) -> Vec<(f32, f32)> {
        let Some(font) = slot_ui::text::label_font() else {
            return Vec::new();
        };
        let mut x = LEFT;
        let mut at = Vec::with_capacity(self.names.len());
        for name in &self.names {
            let l = slot_ui::text::fit(font, name, 10_000.0, 1, PX, PX);
            let tw = l.lines.first().map_or(0.0, |s| {
                slot_ui::text::line_width(font, s, l.px, l.tracking)
            });
            at.push((x, tw));
            x += tw + GAP;
        }
        let shift = self
            .lit
            .and_then(|i| at.get(i))
            .map_or(0.0, |(x, tw)| (x + tw + LEFT - w as f32).max(0.0));
        at.iter().map(|(x, tw)| (x - shift, *tw)).collect()
    }
}

/// Paints the row over the top `TABS_H` rows of an RGBA picture `w` wide.
pub fn paint(rgba: &mut [u8], w: u32, row: &TabRow) {
    if rgba.len() < (w * TABS_H * 4) as usize {
        return;
    }
    let mut band = [GROUND[0], GROUND[1], GROUND[2], 0xFF].repeat((w * ROW_H) as usize);
    if let Some(font) = slot_ui::text::label_font() {
        for (i, (name, (x, tw))) in row.names.iter().zip(row.places(w)).enumerate() {
            let lit = row.lit == Some(i);
            let layout = slot_ui::text::fit(font, name, 10_000.0, 1, PX, PX);
            let ink = if lit { INK } else { FAINT };
            slot_ui::text::draw_left(&mut band, w, ROW_H, &layout, x, ink);
            if lit {
                let (x0, x1) = (x.round().max(0.0) as u32, ((x + tw).round() as u32).min(w));
                for y in ROW_H - MARK_H..ROW_H {
                    for xx in x0..x1 {
                        let p = ((y * w + xx) * 4) as usize;
                        band[p..p + 3].copy_from_slice(&INK);
                    }
                }
            }
        }
    }
    rgba[..band.len()].copy_from_slice(&band);
    let line = (ROW_H * w * 4) as usize;
    for px in rgba[line..line + (w * 4) as usize].chunks_exact_mut(4) {
        px.copy_from_slice(&[HAIRLINE[0], HAIRLINE[1], HAIRLINE[2], 0xFF]);
    }
}
