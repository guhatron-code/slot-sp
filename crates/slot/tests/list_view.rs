#![cfg(feature = "home")]

use slot::list_view::{render, strips, visible_rows, window, Detail, ListData, FOOT, STRIP_W};

const GROUND: [u8; 3] = [0x0D, 0x0F, 0x16];

/// Where things stand down the page. The personal build keeps the top of the page for its row of tabs, so
/// everything sits lower there and the picture is shorter.
const TABBED: bool = cfg!(feature = "snes");
const ROWS: u32 = if TABBED { 67 } else { 42 };
const ROWS_SHOWN: usize = if TABBED { 10 } else { 11 };
/// The picture's top and height.
const ART: (u32, u32) = if TABBED { (49, 180) } else { (18, 204) };
const TITLE: u32 = if TABBED { 241 } else { 236 };
const SYNOPSIS: u32 = if TABBED { 293 } else { 290 };
const RULE: u32 = if TABBED { 410 } else { 402 };
const FACTS: u32 = if TABBED { 418 } else { 414 };
const EMPTY: u32 = if TABBED { 185 } else { 150 };
const PANEL: [u8; 3] = [0x1D, 0x1E, 0x25];
const HAND: [u8; 3] = [0x2A, 0x2B, 0x34];

fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

/// How many pixels in a box are not plain ground.
fn inked(px: &[u8], w: u32, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> usize {
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| at(px, w, x, y) != GROUND)
        .count()
}

fn rows(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("Game number {i}")).collect()
}

fn detail() -> Detail {
    Detail {
        title: "Super Metroid".into(),
        meta: "1994 · Action adventure · Nintendo".into(),
        synopsis: "Samus lands on Zebes. The pirates took the last Metroid. Nothing here is safe."
            .into(),
        foot: vec![
            ("Played".into(), "4 h 20 m".into()),
            ("Saved".into(), "2h ago".into()),
        ],
        ..Detail::default()
    }
}

fn data(selected: usize) -> ListData {
    ListData {
        console: "Super Nintendo".into(),
        count: "115 games".into(),
        rows: rows(11),
        selected,
        detail: Some(detail()),
        empty: None,
        tabs: None,
    }
}

fn png_file(dir: &std::path::Path, name: &str, w: u32, h: u32, rgb: [u8; 3]) -> std::path::PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let body: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    e.write_header().unwrap().write_image_data(&body).unwrap();
    path
}

#[test]
fn the_picture_is_the_size_asked_and_opaque() {
    for (w, h) in [(720, 480), (640, 480)] {
        let px = render(&data(2), w, h);
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert!(px.chunks_exact(4).all(|p| p[3] == 255));
    }
}

#[test]
fn the_foot_strip_is_plain_ground() {
    let mut d = data(10);
    d.rows[10] = "A very long name ".repeat(12);
    for w in [640, 720] {
        let px = render(&d, w, 480);
        for y in 480 - FOOT..480 {
            for x in 0..w {
                assert_eq!(at(&px, w, x, y), GROUND, "({x},{y}) at {w} wide");
            }
        }
    }
}

#[test]
fn the_row_in_hand_has_its_own_fill_and_only_in_its_band() {
    let (a, b) = (render(&data(1), 720, 480), render(&data(4), 720, 480));
    assert_ne!(a, b);
    for (sel, px) in [(1usize, &a), (4, &b)] {
        let band = (ROWS + 34 * sel as u32)..(ROWS + 34 * (sel as u32 + 1));
        let mut inside = 0;
        for y in 0..480 {
            for x in 0..320 {
                if at(px, 720, x, y) == HAND {
                    assert!(band.contains(&y), "fill at ({x},{y}) outside row {sel}");
                    inside += 1;
                }
            }
        }
        assert!(inside > 5000, "the row in hand is not filled: {inside}");
    }
}

#[test]
fn a_page_holds_as_many_rows_as_fit_above_the_foot() {
    assert_eq!(visible_rows(480), ROWS_SHOWN);
    assert!(ROWS + visible_rows(480) as u32 * 34 < 480 - FOOT);
    assert!(ROWS + (visible_rows(480) as u32 + 1) * 34 + 8 > 480 - FOOT);
}

#[test]
fn the_window_keeps_the_row_in_hand_in_view() {
    for (total, visible) in [(115usize, 11usize), (5, 11), (11, 11), (12, 11), (0, 11)] {
        for selected in [0, total / 2, total.saturating_sub(1)] {
            let (start, len) = window(total, selected, visible);
            assert!(len <= visible && len <= total);
            assert!(start + len <= total, "{total} {selected}: {start}+{len}");
            if total > 0 {
                assert!(
                    (start..start + len).contains(&selected),
                    "{total} {selected}: {start}+{len}"
                );
            }
        }
    }
    assert_eq!(window(115, 0, 11), (0, 11));
    assert_eq!(window(115, 57, 11), (52, 11));
    assert_eq!(window(115, 114, 11), (104, 11));
    assert_eq!(window(5, 3, 11), (0, 5));
}

#[test]
fn a_missing_picture_falls_back_to_the_title_on_a_panel() {
    let mut d = data(0);
    d.detail.as_mut().unwrap().art = Some("/nowhere/box.png".into());
    d.detail.as_mut().unwrap().title = "Super Metroid".into();
    let px = render(&d, 720, 480);
    assert_eq!(at(&px, 720, 360, ART.0 + 22), PANEL);
    let corner = ART.0 + ART.1 - 1;
    assert_eq!(at(&px, 720, 699, corner), GROUND, "the corner is rounded");
    let words = (360..700)
        .flat_map(|x| (80..160).map(move |y| (x, y)))
        .filter(|&(x, y)| at(&px, 720, x, y)[0] > 0xC0)
        .count();
    assert!(words > 100, "no title on the panel: {words}");
}

#[test]
fn a_picture_is_fitted_not_cropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = data(0);
    d.detail.as_mut().unwrap().art = Some(png_file(dir.path(), "wide.png", 200, 50, [200, 30, 30]));
    let px = render(&d, 720, 480);
    // Scaled to 360 by 90, so it sits 45 either side of the box's middle and spans the box.
    let mid = ART.0 + ART.1 / 2;
    assert_eq!(at(&px, 720, 520, mid), [200, 30, 30]);
    assert_eq!(at(&px, 720, 341, mid), [200, 30, 30]);
    assert_eq!(at(&px, 720, 698, mid), [200, 30, 30]);
    assert_eq!(at(&px, 720, 520, mid - 60), GROUND);
    assert_eq!(at(&px, 720, 520, mid + 60), GROUND);
    assert_eq!(inked(&px, 720, (340, ART.0, 700, mid - 50)), 0);
    assert_eq!(inked(&px, 720, (340, mid + 50, 700, ART.0 + ART.1)), 0);
}

#[test]
fn a_game_with_no_synopsis_says_so() {
    let mut d = data(0);
    d.detail.as_mut().unwrap().synopsis.clear();
    let px = render(&d, 720, 480);
    let faint = (340..700)
        .flat_map(|x| (SYNOPSIS..SYNOPSIS + 19).map(move |y| (x, y)))
        .filter(|&(x, y)| at(&px, 720, x, y)[0] > 0x60)
        .count();
    assert!(faint > 80, "no fallback line: {faint}");
    assert_eq!(inked(&px, 720, (340, SYNOPSIS + 20, 700, RULE - 2)), 0);
}

#[test]
fn a_long_synopsis_stops_at_five_lines() {
    let mut d = data(0);
    d.detail.as_mut().unwrap().synopsis = "The long road runs on and on. ".repeat(60);
    let px = render(&d, 720, 480);
    assert!(inked(&px, 720, (340, SYNOPSIS + 4 * 19, 700, SYNOPSIS + 5 * 19)) > 50);
    assert_eq!(inked(&px, 720, (340, SYNOPSIS + 5 * 19, 700, RULE)), 0);
    let short = render(&data(0), 720, 480);
    assert_eq!(inked(&short, 720, (340, SYNOPSIS + 3 * 19, 700, RULE)), 0);
}

#[test]
fn the_last_line_ends_in_an_ellipsis() {
    let mut d = data(0);
    d.detail.as_mut().unwrap().synopsis = "word ".repeat(300);
    let px = render(&d, 720, 480);
    let mut cut = d.clone();
    cut.detail.as_mut().unwrap().synopsis = "word ".repeat(30);
    let full = render(&cut, 720, 480);
    // Five lines of a hundred words end differently from a text that just fills them.
    assert_ne!(px, full);
}

#[test]
fn tracks_replace_the_synopsis() {
    let mut a = data(0);
    a.detail.as_mut().unwrap().tracks = vec!["Opening".into(), "Brinstar".into()];
    let mut b = a.clone();
    b.detail.as_mut().unwrap().synopsis.clear();
    let (pa, pb) = (render(&a, 720, 480), render(&b, 720, 480));
    assert_eq!(pa, pb, "the synopsis still shows beside the tracks");
    assert_ne!(pa, render(&data(0), 720, 480));
    assert!(inked(&pa, 720, (340, SYNOPSIS, 700, SYNOPSIS + 38)) > 100);
    assert_eq!(inked(&pa, 720, (340, SYNOPSIS + 2 * 19, 700, RULE)), 0);
}

#[test]
fn many_tracks_end_with_a_count_of_the_rest() {
    let mut d = data(0);
    d.detail.as_mut().unwrap().tracks = (0..9).map(|i| format!("Track {i}")).collect();
    let px = render(&d, 720, 480);
    assert!(inked(&px, 720, (340, SYNOPSIS + 4 * 19, 700, SYNOPSIS + 5 * 19)) > 40);
    assert_eq!(inked(&px, 720, (340, SYNOPSIS + 5 * 19, 700, RULE)), 0);
}

#[test]
fn the_empty_page_has_a_headline_and_no_art_box() {
    let d = ListData {
        console: "Super Nintendo".into(),
        count: "0 games".into(),
        empty: Some((
            "No games yet".into(),
            "Put your Super Nintendo games in the SNES folder on the card and they will show here."
                .into(),
        )),
        ..ListData::default()
    };
    let px = render(&d, 720, 480);
    assert!(inked(&px, 720, (340, EMPTY, 700, EMPTY + 26)) > 100);
    assert!(inked(&px, 720, (340, EMPTY + 34, 700, EMPTY + 91)) > 100);
    assert_eq!(
        inked(&px, 720, (340, 0, 700, EMPTY - 10)),
        0,
        "an art box is drawn"
    );
    assert_eq!(inked(&px, 720, (340, EMPTY + 100, 700, 448)), 0);
}

#[test]
fn the_foot_facts_sit_under_a_hairline() {
    let px = render(&data(0), 720, 480);
    assert_eq!(at(&px, 720, 500, RULE), HAND);
    assert_eq!(at(&px, 720, 339, RULE), GROUND);
    assert!(inked(&px, 720, (340, FACTS, 700, FACTS + 20)) > 100);
}

#[test]
fn a_very_long_row_name_stays_in_the_panel() {
    let mut d = data(3);
    d.rows[3] = "The Legend of an Extremely Long Name That Goes On ".repeat(5);
    d.rows[5] = "Unbrokenwordthatisfarlongerthanthepanelcouldeverhold".repeat(3);
    d.console = "A console with a name far too long for its corner of the page".into();
    for w in [640, 720] {
        let px = render(&d, w, 480);
        let edge = 320 * w / 720;
        for y in 0..480 - FOOT {
            for x in edge..edge + 20 * w / 720 {
                assert_eq!(at(&px, w, x, y), GROUND, "({x},{y}) at {w} wide");
            }
        }
    }
}

/// The rows of the page that hold ink brighter than the row's own fill, in a band of the list.
fn type_rows(px: &[u8], w: u32, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> Vec<u32> {
    (y0..y1)
        .filter(|&y| (x0..x1).any(|x| at(px, w, x, y).iter().all(|c| *c > 0x90)))
        .collect()
}

#[test]
fn a_long_name_is_set_as_tall_as_a_short_one() {
    let short = render(&data(3), 720, 480);
    let mut d = data(3);
    d.rows[3] = "The Legend of an Extremely Long Name That Goes On ".repeat(3);
    d.rows[6] = "Another Name Far Too Long For The Width Of The List It Sits In".into();
    let long = render(&d, 720, 480);
    for row in [3u32, 6] {
        let band = (22, ROWS + row * 34, 298, ROWS + (row + 1) * 34);
        let (a, b) = (type_rows(&short, 720, band), type_rows(&long, 720, band));
        assert!(!a.is_empty() && !b.is_empty(), "row {row} has no type");
        assert!(
            (b.len() as i32 - a.len() as i32).abs() <= 3,
            "row {row}: the long name is {} rows of type tall, a short one {}",
            b.len(),
            a.len()
        );
    }
}

#[test]
fn only_a_name_too_long_for_its_place_gets_a_strip() {
    let [row, title, _] = strips(&data(3), 720, 480);
    assert!(row.is_none() && title.is_none(), "short names got strips");
    let mut d = data(3);
    d.rows[3] = "The Legend of an Extremely Long Name That Goes On And On".into();
    d.rows[5] = "A Long Name That Is Not The One In Hand And So Stays Put".into();
    d.detail.as_mut().unwrap().title = d.rows[3].clone();
    let [row, title, _] = strips(&d, 720, 480);
    let (row, title) = (
        row.expect("no strip for the row"),
        title.expect("no title strip"),
    );
    assert_eq!(
        (row.x, row.y, row.view_w, row.h),
        (22, ROWS + 3 * 34, 276, 34)
    );
    assert_eq!(
        (title.x, title.y, title.view_w, title.h),
        (340, TITLE, 360, 26)
    );
    for s in [&row, &title] {
        assert_eq!(s.rgba.len(), (STRIP_W * s.h * 4) as usize);
        assert!(s.text_w > s.view_w && s.text_w <= STRIP_W);
        assert!(
            s.rgba.chunks_exact(4).all(|p| p[3] == 0xFF),
            "a strip is not opaque"
        );
    }
    // Each stands on the ground of its place, so it hides the cut-short name under it.
    assert_eq!(&row.rgba[..3], &HAND);
    assert_eq!(&title.rgba[..3], &GROUND);
    let past = (row.text_w as usize + 2).min(STRIP_W as usize - 1);
    let bare = (0..row.h as usize).all(|y| {
        let i = (y * STRIP_W as usize + past) * 4;
        row.rgba[i..i + 3] == HAND
    });
    assert!(bare, "the row's strip has ink past the end of its name");
}

#[test]
fn a_strip_rests_runs_to_its_end_rests_and_starts_over() {
    let mut d = data(0);
    d.rows[0] = "The Legend of an Extremely Long Name That Goes On And On".into();
    let [row, _, _] = strips(&d, 720, 480);
    let row = row.unwrap();
    let over = (row.text_w - row.view_w) as f32;
    assert_eq!(row.offset(0), 0.0);
    assert_eq!(row.offset(1199), 0.0);
    let (a, b) = (row.offset(1700), row.offset(2200));
    assert!(a > 0.0 && b > a && b < over, "{a} then {b} of {over}");
    assert_eq!(a, a.floor(), "the name sits between pixels");
    let run = (over / 40.0 * 1000.0).ceil() as u64;
    assert_eq!(row.offset(1200 + run), over);
    assert_eq!(row.offset(1200 + run + 1100), over);
    assert_eq!(row.offset(2400 + run), 0.0);
    assert_eq!(row.offset(2400 + run + 1700), a);
}

#[test]
fn a_synopsis_longer_than_its_place_climbs_past_and_a_short_one_stays_put() {
    let [_, _, short] = strips(&data(0), 720, 480);
    assert!(short.is_none(), "a three-line synopsis got a strip");
    let mut d = data(0);
    d.detail.as_mut().unwrap().synopsis =
        "Samus lands on Zebes and finds the colony silent. The pirates took the last Metroid. "
            .repeat(8);
    let [_, _, tall] = strips(&d, 720, 480);
    let tall = tall.expect("no strip for a long synopsis");
    assert!(tall.tall);
    assert_eq!(
        (tall.x, tall.y, tall.view_w, tall.view_h),
        (340, SYNOPSIS, 360, 5 * 19)
    );
    assert_eq!(tall.rgba.len(), (tall.w * tall.h * 4) as usize);
    assert!(tall.text_h > tall.view_h && tall.text_h <= tall.h);
    assert_eq!(
        tall.text_h % 19,
        0,
        "the synopsis does not end on a whole line"
    );
    // It rests, climbs a whole pixel at a time, rests at the end and starts over.
    let over = (tall.text_h - tall.view_h) as f32;
    assert_eq!(tall.offset(2400), 0.0);
    let mid = tall.offset(2500 + 3000);
    assert!(
        mid > 0.0 && mid < over && mid == mid.floor(),
        "{mid} of {over}"
    );
    let run = (over / 12.0 * 1000.0).ceil() as u64;
    assert_eq!(tall.offset(2500 + run + 100), over);
    assert_eq!(tall.offset(5000 + run), 0.0);
    // What is shown is the place's own size, taken from further down the picture as it climbs.
    let [u, v, uw, vh] = tall.uv(2500 + 3000);
    assert_eq!((u, uw), (0.0, 360.0 / tall.w as f32));
    assert!((v - mid / tall.h as f32).abs() < 1e-6 && (vh - 95.0 / tall.h as f32).abs() < 1e-6);
    // An album's track list is not a synopsis.
    d.detail.as_mut().unwrap().tracks = vec!["One".into()];
    assert!(strips(&d, 720, 480)[2].is_none());
}

/// Set SCRATCH_PNG_DIR to write list-view.png.
#[test]
fn a_sample_page_is_written_for_looking_at() {
    let names = [
        "Super Mario World",
        "Super Metroid",
        "The Legend of Zelda: A Link to the Past",
        "Chrono Trigger",
        "Donkey Kong Country 2: Diddy's Kong Quest",
        "Final Fantasy VI",
        "F-Zero",
        "Super Mario Kart",
        "Secret of Mana",
        "EarthBound",
        "Star Fox",
        "Yoshi's Island",
        "Contra III: The Alien Wars",
        "Street Fighter II Turbo: Hyper Fighting",
    ];
    let (start, len) = window(names.len(), 3, visible_rows(480));
    let d = ListData {
        console: "Super Nintendo".into(),
        count: "115 games".into(),
        rows: names[start..start + len]
            .iter()
            .map(|n| n.to_string())
            .collect(),
        selected: 3 - start,
        detail: Some(Detail {
            title: "Chrono Trigger".into(),
            meta: "1995 · Role playing · Square".into(),
            synopsis: "A boy meets a girl at a fair and a machine throws her through time. \
                       Together with a frog, a robot and a cave girl they chase the thing that \
                       will end the world. Every ending is yours to find."
                .into(),
            art: None,
            tracks: Vec::new(),
            foot: vec![
                ("Played".into(), "4 h 20 m".into()),
                ("Saved".into(), "2h ago".into()),
            ],
            no_synopsis_expected: false,
        }),
        empty: None,
        tabs: None,
    };
    let px = render(&d, 720, 480);
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let file = std::fs::File::create(format!("{dir}/list-view.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), 720, 480);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    assert_eq!(px.len(), 720 * 480 * 4);
}
