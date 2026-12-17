#![cfg(all(feature = "snes", feature = "home"))]

mod common;

use common::tmp_root_with_carts;
use slot::app::{App, Phase};
use slot::sessions::{self, Stats, Top};
use slot::your_play::{figure, render, Entry, YourPlay};
use slot_input::{Action, Btn};
use slot_ui::QuickRow;

const HAIRLINE: [u8; 3] = [0x2A, 0x2B, 0x34];
const INK: [u8; 3] = [0xF6, 0xF4, 0xEF];

fn entries(list: &[(&str, u64)]) -> Vec<Entry> {
    list.iter()
        .map(|(n, s)| Entry {
            name: n.to_string(),
            secs: *s,
        })
        .collect()
}

fn page() -> YourPlay {
    let top = |n: &str, s| Top {
        console: "GBA".into(),
        stem: n.into(),
        secs: s,
    };
    YourPlay {
        stats: Stats {
            today: 2700,
            week: 5 * 3600 + 1200,
            year: 142 * 3600,
            streak: 4,
            longest: 12,
            games: vec![top("a", 1)],
            albums: vec![],
            first: Some((2025, 3, 9)),
        },
        games: entries(&[
            ("Metroid Fusion", 40 * 3600),
            ("Pokemon Emerald", 30 * 3600),
            ("Chrono Trigger", 20 * 3600),
            ("Zero Mission", 10 * 3600),
            ("Advance Wars", 5 * 3600),
        ]),
        albums: entries(&[("Blue", 8 * 3600), ("Amber", 4 * 3600)]),
    }
}

fn pixel(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

fn write_png(name: &str, rgba: &[u8], w: u32, h: u32) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgba).unwrap();
}

/// The bars: for each row of the page that holds a run of only ink and hairline between 100 and 400
/// pixels, how long the run is and how much of it is ink. One bar is four rows tall, so those repeat.
fn bars(rgba: &[u8], w: u32, h: u32) -> Vec<(u32, u32, u32)> {
    let mut found: Vec<(u32, u32, u32)> = Vec::new();
    for y in 0..h {
        let mut x = 0;
        while x < w {
            let c = pixel(rgba, w, x, y);
            if c != HAIRLINE && c != INK {
                x += 1;
                continue;
            }
            let from = x;
            let mut ink = 0;
            while x < w && [HAIRLINE, INK].contains(&pixel(rgba, w, x, y)) {
                ink += (pixel(rgba, w, x, y) == INK) as u32;
                x += 1;
            }
            let len = x - from;
            if (100..400).contains(&len) && ink > 0 {
                found.push((y, len, ink));
            }
        }
    }
    found.dedup_by_key(|(_, len, ink)| (*len, *ink));
    found
}

#[test]
fn the_page_draws_its_figures_and_proportionate_bars_at_both_widths() {
    for (w, h) in [(720u32, 480u32), (640, 480)] {
        let mut px = render(&page(), w, h);
        slot::bar::paint(&mut px, w, h, &[("B", "Back")]);
        write_png(&format!("your-play-{w}"), &px, w, h);
        assert_eq!(px.len(), (w * h * 4) as usize);
        let found = bars(&px, w, h);
        // Five games and two albums.
        assert_eq!(found.len(), 7, "{w}: {found:?}");
        let games = &found[..5];
        let lead = games[0].2 as f32;
        for (got, share) in games.iter().zip([1.0, 0.75, 0.5, 0.25, 0.125]) {
            let have = got.2 as f32 / lead;
            assert!((have - share).abs() < 0.03, "{w}: bar {have} for {share}");
        }
        assert!(
            found[5].2 >= found[6].2 * 3 / 2,
            "the albums' bars: {found:?}"
        );
        // No colour beyond the page's own greys and ink.
        let ground = pixel(&px, w, 2, 2);
        assert_eq!(ground, [0x0D, 0x0F, 0x16]);
        // The foot strip is the bar's.
        assert_eq!(pixel(&px, w, 2, h - 2), [0x10, 0x11, 0x16]);
    }
}

#[test]
fn nothing_but_one_line_is_drawn_when_nothing_has_been_played() {
    for (w, h) in [(720u32, 480u32), (640, 480)] {
        let empty = YourPlay {
            stats: Stats::default(),
            games: vec![],
            albums: vec![],
        };
        let px = render(&empty, w, h);
        write_png(&format!("your-play-empty-{w}"), &px, w, h);
        let lit: Vec<(u32, u32)> = (0..h - 32)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|(x, y)| pixel(&px, w, *x, *y) != [0x0D, 0x0F, 0x16])
            .collect();
        assert!(!lit.is_empty(), "the words are missing");
        let (top, bottom) = (
            lit.iter().map(|p| p.1).min().unwrap(),
            lit.iter().map(|p| p.1).max().unwrap(),
        );
        assert!(bottom - top < 40, "more than one line was drawn");
        let (left, right) = (
            lit.iter().map(|p| p.0).min().unwrap(),
            lit.iter().map(|p| p.0).max().unwrap(),
        );
        assert!(left > w / 4 && right < w * 3 / 4, "{left} {right}");
    }
}

#[test]
fn the_figures_stay_short() {
    assert_eq!(figure(0), "0 m");
    assert_eq!(figure(45 * 60), "45 m");
    assert_eq!(figure(3600 + 1800), "1.5 h");
    assert_eq!(figure(142 * 3600), "142 h");
}

fn open_page(root: &std::path::Path) -> App {
    std::env::set_var("SLOT_NO_HOME", "1");
    let mut a = common::boot(root);
    a.apply(Action::QuickMenu);
    let mut path = vec![QuickRow::YourPlay];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(&mut a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(&mut a, Btn::Down);
        }
    }
    a
}

fn press(a: &mut App, b: Btn) {
    a.apply(Action::GbaDown(b));
}

#[test]
fn your_play_sits_right_after_about_and_b_goes_back_to_the_system_page() {
    let at = |r: QuickRow| QuickRow::SYSTEM.iter().position(|x| *x == r).unwrap();
    assert_eq!(at(QuickRow::YourPlay), at(QuickRow::About) + 1);
    assert_eq!(QuickRow::YourPlay.label(), "Your play");

    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = open_page(d.path());
    assert_eq!(a.quick_menu(), Some(QuickRow::YourPlay));
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::YourPlay));
    let (_, page, w, h) = a.home_page().expect("the page has no picture");
    assert_eq!(page.len(), (w * h * 4) as usize);
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::YourPlay));
    assert!(a.home_page().is_none());
}

#[test]
fn the_page_reads_the_log_of_the_card() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    std::fs::write(
        d.path().join(sessions::FILE),
        format!("GBA\tEmerald\t{}\t3600\n", now - 10),
    )
    .unwrap();
    let mut a = open_page(d.path());
    press(&mut a, Btn::A);
    let (_, page, w, h) = a.home_page().unwrap();
    let blank = render(
        &YourPlay {
            stats: Stats::default(),
            games: vec![],
            albums: vec![],
        },
        w,
        h,
    );
    assert_ne!(
        page[..(w * (h - 32) * 4) as usize],
        blank[..(w * (h - 32) * 4) as usize]
    );
}
