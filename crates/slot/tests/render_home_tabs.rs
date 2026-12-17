#![cfg(all(
    feature = "snes",
    feature = "home",
    feature = "music",
    target_os = "macos"
))]

mod common;

use std::collections::VecDeque;

use common::{clocked, tmp_root_with_carts, write_gb_cart};
use slot::app::Phase;
use slot::frontend::Frontend;
use slot::list_view::{self, Detail, ListData};
use slot::tabs::{self, TabRow};
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{Btn, InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_store::{read_slot_state, write_slot_state, Platform, Recent, SlotState};

const INK: [u8; 3] = [0xF6, 0xF4, 0xEF];
const HAIRLINE: [u8; 3] = [0x23, 0x24, 0x2C];

struct Script(VecDeque<Vec<RawEvent>>);

impl InputSource for Script {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.0.pop_front().unwrap_or_default()
    }
}

fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

/// Set SCRATCH_PNG_DIR to write each picture looked at.
fn keep(px: &[u8], w: u32, name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, px.len() as u32 / 4 / w);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let opaque: Vec<u8> = px
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2], 0xFF])
        .collect();
    e.write_header().unwrap().write_image_data(&opaque).unwrap();
}

fn frame(f: &mut Frontend, c: &mut Compositor, ms: f32) -> Vec<u8> {
    f.app_mut().update(ms / 1000.0);
    f.compose(c);
    c.read_frame()
}

fn settle(f: &mut Frontend, c: &mut Compositor) -> Vec<u8> {
    for _ in 0..4 {
        frame(f, c, 100.0);
    }
    frame(f, c, 100.0)
}

fn press(f: &mut Frontend, input: &mut Script, btn: Btn) {
    input.0.push_back(vec![RawEvent::Down(btn)]);
    f.advance(input);
    input.0.push_back(vec![RawEvent::Up(btn)]);
    f.advance(input);
}

/// How far along the row the line under the lit tab runs, as its first and last x.
fn mark(px: &[u8]) -> Option<(u32, u32)> {
    let xs: Vec<u32> = (0..OUT_W)
        .filter(|x| at(px, OUT_W, *x, 33) == INK)
        .collect();
    Some((*xs.first()?, *xs.last()?))
}

fn wav(path: &std::path::Path) {
    let data = vec![0u8; 44_100 * 4 / 5];
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&44_100u32.to_le_bytes());
    out.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, out).unwrap();
}

/// Home, a console's list, the Music menu and the settings menu, each with the row of tabs, stepped through
/// with the shoulder buttons. Set SCRATCH_PNG_DIR to write tabs-*.png.
#[test]
fn every_page_wears_the_row_and_the_shoulders_walk_it() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let d = tmp_root_with_carts(&[
        "Metroid Fusion",
        "Golden Sun",
        "Advance Wars",
        "Pokemon Emerald",
    ]);
    write_gb_cart(&d, "Tetris", "TETRIS");
    wav(&d.path().join("Music/Abba Gold/01.wav"));
    clocked(d.path());
    let now = read_slot_state(d.path());
    write_slot_state(
        d.path(),
        &SlotState {
            recents: [
                "Metroid Fusion",
                "Golden Sun",
                "Advance Wars",
                "Pokemon Emerald",
            ]
            .iter()
            .map(|stem| Recent {
                platform: Platform::Gba,
                stem: stem.to_string(),
            })
            .collect(),
            ..now
        },
    )
    .unwrap();
    slot_store::ini::write(d.path(), "Config/look.txt", "shelf", "list").unwrap();
    std::env::remove_var("SLOT_NO_HOME");
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    std::env::set_var("SLOT_NO_HOME", "1");
    f.upload_faces(&mut c);
    let mut input = Script(VecDeque::new());
    assert!(f.app().home_open(), "slot did not open on Home");
    for _ in 0..200 {
        if f.app().music_library_ready() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        frame(&mut f, &mut c, 16.0);
    }
    let home = settle(&mut f, &mut c);
    keep(&home, OUT_W, "tabs-home");
    assert_eq!(at(&home, OUT_W, 360, 34), HAIRLINE);
    let on_home = mark(&home).expect("no tab lit on Home");
    assert!(on_home.0 <= 17, "{on_home:?}");

    // To the first console: the page slides, the row stays where it is with its new tab lit at once.
    // The press is handed to the app straight, as the movement tests do, so that no time passes but the
    // frames' own.
    f.app_mut().apply(slot_input::Action::NextShelf);
    frame(&mut f, &mut c, 0.0);
    frame(&mut f, &mut c, 0.0);
    let mid = frame(&mut f, &mut c, 50.0);
    keep(&mid, OUT_W, "tabs-sliding");
    let edge = (1..OUT_W)
        .find(|x| at(&mid, OUT_W, *x, 235) == [0x14, 0x15, 0x1B])
        .unwrap_or(0);
    assert!(
        (100..500).contains(&edge),
        "the list is not sliding in: {edge}"
    );
    let sliding = mark(&mid).expect("no tab lit while sliding");
    assert!(
        sliding.0 > on_home.1,
        "the row slid with the page: {sliding:?}"
    );
    assert_eq!(at(&mid, OUT_W, 700, 34), HAIRLINE);
    let gba = settle(&mut f, &mut c);
    keep(&gba, OUT_W, "tabs-gba");
    assert_eq!(mark(&gba), Some(sliding));

    press(&mut f, &mut input, Btn::R1);
    press(&mut f, &mut input, Btn::R1);
    let music = settle(&mut f, &mut c);
    keep(&music, OUT_W, "tabs-music");
    assert!(f.app().music_menu_rows().is_some(), "not on the Music menu");
    let on_music = mark(&music).unwrap();

    press(&mut f, &mut input, Btn::R1);
    let settings = settle(&mut f, &mut c);
    keep(&settings, OUT_W, "tabs-settings");
    assert!(matches!(f.app().phase(), Phase::QuickMenu { .. }));
    let on_settings = mark(&settings).expect("no row over the settings menu");
    assert!(on_settings.0 > on_music.1);
    assert_eq!(at(&settings, OUT_W, 360, 34), HAIRLINE);

    press(&mut f, &mut input, Btn::L1);
    let back = settle(&mut f, &mut c);
    keep(&back, OUT_W, "tabs-back-to-music");
    assert!(matches!(f.app().phase(), Phase::Shelf));
    assert_eq!(mark(&back), Some(on_music));
    assert_eq!(at(&back, OUT_W, 4, OUT_H - 4), [0x10, 0x11, 0x16]);
}

/// A list page with its row at the narrower panel's width. Set SCRATCH_PNG_DIR to write tabs-list-640.png.
#[test]
fn a_list_page_wears_the_row_at_the_narrow_width() {
    let row = TabRow::new(
        &tabs::tabs(
            &[Platform::Gba, Platform::Gbc, Platform::Gb, Platform::Snes],
            true,
        ),
        Some(1),
    );
    let d = ListData {
        console: "Game Boy Advance".into(),
        count: "153 games".into(),
        rows: [
            "Advance Wars",
            "Castlevania: Aria of Sorrow",
            "Final Fantasy VI Advance",
            "Fire Emblem",
            "Golden Sun",
            "Metroid Fusion",
            "Mother 3",
            "The Legend of Zelda: The Minish Cap",
            "WarioWare, Inc.",
            "Wario Land 4",
        ]
        .map(String::from)
        .to_vec(),
        selected: 5,
        detail: Some(Detail {
            title: "Metroid Fusion".into(),
            meta: "2002 · Action adventure · Nintendo".into(),
            synopsis:
                "Samus is sent to a research station overrun by a parasite that can copy any \
                       creature it infects, her included."
                    .into(),
            foot: vec![
                ("Played".into(), "6 h 12 m".into()),
                ("Mark".into(), "Playing".into()),
            ],
            ..Detail::default()
        }),
        empty: None,
        tabs: Some(row),
    };
    for w in [640u32, 720] {
        let px = list_view::render(&d, w, 480);
        keep(&px, w, &format!("tabs-list-{w}"));
        assert_eq!(at(&px, w, w / 2, 34), HAIRLINE);
        // Ten rows fit, the last clear of the foot.
        assert_eq!(list_view::visible_rows(480), 10);
        assert_eq!(at(&px, w, 4, 67 + 10 * 34 + 2), [0x14, 0x15, 0x1B]);
    }
}
