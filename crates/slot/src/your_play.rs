//! The "Your play" page: hours played today, this week and this year, the streaks, and the most-played
//! games and albums of the year. It is drawn here as one picture, as the list view is.

use crate::list_view::{ink, Page, Set};
use crate::sessions::Stats;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MARGIN: u32 = 28;
const FIGURE_PX: f32 = 38.0;
const ROW_H: u32 = 25;
const ROW_PX: f32 = 16.0;

/// A name to show beside its hours: a game's title or an album's name.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub secs: u64,
}

/// What the page says; `stats` and the names already worked out from the log.
#[derive(Clone, Debug, PartialEq)]
pub struct YourPlay {
    pub stats: Stats,
    pub games: Vec<Entry>,
    pub albums: Vec<Entry>,
}

/// Hours for a big figure, short enough to share a column with two others: "45 m", "3.5 h", "120 h".
pub fn figure(secs: u64) -> String {
    match secs {
        0..=3599 => format!("{} m", secs / 60),
        3600..=359_999 => format!("{:.1} h", (secs / 360) as f64 / 10.0),
        _ => format!("{} h", secs / 3600),
    }
}

fn days(n: u32) -> String {
    match n {
        1 => "1 day".to_string(),
        n => format!("{n} days"),
    }
}

fn since((y, m, d): (i64, i64, i64)) -> String {
    format!("Since {d} {} {y}", MONTHS[(m.clamp(1, 12) - 1) as usize])
}

/// The page as an opaque RGBA picture `w` by `h`, the status bar's strip left bare for the app.
pub fn render(page: &YourPlay, w: u32, h: u32) -> Vec<u8> {
    let ground = [ink::GROUND[0], ink::GROUND[1], ink::GROUND[2], 0xFF];
    let mut p = Page {
        w,
        h,
        rgba: ground.repeat((w * h) as usize),
    };
    let stats = &page.stats;
    let (x0, cw) = (MARGIN * w / 720, w - 2 * (MARGIN * w / 720));
    if stats.is_empty() {
        p.line(
            "Nothing played yet",
            (x0, 0, cw, p.limit()),
            22.0,
            Set::Centre,
            ink::DIM,
        );
        return p.rgba;
    }

    p.line("Your play", (x0, 14, cw / 2, 20), 14.0, Set::Left, ink::DIM);
    if let Some(first) = stats.first {
        p.line(
            &since(first),
            (x0 + cw / 2, 14, cw / 2, 20),
            14.0,
            Set::Right,
            ink::FAINT,
        );
    }

    let col = cw / 3;
    for (i, (secs, label)) in [
        (stats.today, "Today"),
        (stats.week, "This week"),
        (stats.year, "This year"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = x0 + col * i as u32;
        p.line(
            &figure(secs),
            (x, 50, col - 8, 46),
            FIGURE_PX,
            Set::Left,
            ink::BRIGHT,
        );
        p.line(label, (x, 98, col - 8, 20), 14.0, Set::Left, ink::FAINT);
    }

    p.rect((x0, 132, cw, 1), ink::HAIRLINE);
    let streaks = format!(
        "{} in a row now  ·  longest {}",
        days(stats.streak),
        days(stats.longest)
    );
    p.line(&streaks, (x0, 142, cw, 24), 16.0, Set::Left, ink::DIM);
    p.rect((x0, 176, cw, 1), ink::HAIRLINE);

    let y = list(&mut p, "Most played this year", &page.games, 188, (x0, cw));
    list(&mut p, "Albums this year", &page.albums, y + 12, (x0, cw));
    p.rgba
}

/// A heading and its rows, each with a thin bar for its share of the first row's time. Returns the y below.
fn list(p: &mut Page, heading: &str, rows: &[Entry], top: u32, (x0, cw): (u32, u32)) -> u32 {
    p.line(heading, (x0, top, cw, 20), 14.0, Set::Left, ink::FAINT);
    let lead = rows.first().map_or(1, |r| r.secs.max(1));
    let mut y = top + 24;
    if rows.is_empty() {
        p.line(
            "Nothing yet",
            (x0, y, cw, ROW_H),
            ROW_PX,
            Set::Left,
            ink::FAINT,
        );
        return y + ROW_H;
    }
    let (bar_x, bar_w) = (x0 + cw * 52 / 100, cw * 29 / 100);
    let hours_x = bar_x + bar_w + cw * 2 / 100;
    for r in rows {
        p.line(
            &r.name,
            (x0, y, cw * 48 / 100, ROW_H),
            ROW_PX,
            Set::Left,
            ink::BRIGHT,
        );
        let by = y + ROW_H / 2 - 2;
        p.rect((bar_x, by, bar_w, 4), ink::HAIRLINE);
        let fill = ((bar_w as u64 * r.secs / lead) as u32).clamp(1, bar_w);
        p.rect((bar_x, by, fill, 4), ink::BRIGHT);
        p.line(
            &figure(r.secs),
            (hours_x, y, x0 + cw - hours_x, ROW_H),
            ROW_PX,
            Set::Right,
            ink::DIM,
        );
        y += ROW_H;
    }
    y
}
