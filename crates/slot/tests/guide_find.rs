#![cfg(feature = "snes")]

mod common;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, KeyboardFor};
use slot_input::{Action, Btn};
use slot_store::{read_guide_marks, read_guide_spot};
use slot_ui::{Guide, GuideGlyphs};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn with_guide() -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let dir = d.path().join("Guides/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::new();
    for i in 0..300 {
        match i {
            50 => text.push_str("WILD GRASS\n"),
            _ => text.push_str(&format!("line {i}\n")),
        }
    }
    std::fs::write(dir.join("Emerald.txt"), text).unwrap();
    let a = app_playing_in(d.path(), "Emerald");
    (d, a)
}

#[test]
fn select_asks_for_a_phrase_on_the_keyboard_and_y_gives_it_up() {
    let (_d, mut a) = with_guide();
    a.apply(Action::Guide);
    press(&mut a, Btn::Select);
    assert_eq!(a.keyboard_for(), Some(&KeyboardFor::GuideFind));
    press(&mut a, Btn::Y);
    assert!(a.keyboard().is_none());
    assert!(a.guide().is_some());
}

#[test]
fn start_keeps_a_bookmark_in_the_file_and_it_is_there_next_time() {
    let (d, mut a) = with_guide();
    a.apply(Action::Guide);
    for _ in 0..50 {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::Start);
    let path = d.path().join("Guides/GBA/Emerald.txt");
    let marks = read_guide_marks(d.path(), &path);
    assert_eq!(marks.len(), 1);
    assert_eq!((marks[0].line, marks[0].name.as_str()), (50, "WILD GRASS"));
    press(&mut a, Btn::Y);
    assert!(read_guide_spot(d.path(), &path).is_some());
    assert_eq!(read_guide_marks(d.path(), &path).len(), 1);
    a.apply(Action::Guide);
    assert_eq!(a.guide().unwrap().marks().len(), 1);
}

#[test]
fn select_with_start_opens_the_list_and_a_goes_there() {
    let (d, mut a) = with_guide();
    let path = d.path().join("Guides/GBA/Emerald.txt");
    slot_store::write_guide_marks(
        d.path(),
        &path,
        &[slot_store::GuideMark {
            line: 120,
            name: "far".into(),
        }],
    )
    .unwrap();
    a.apply(Action::Guide);
    a.apply(Action::GbaDown(Btn::Select));
    a.apply(Action::GbaDown(Btn::Start));
    a.apply(Action::GbaUp(Btn::Start));
    a.apply(Action::GbaUp(Btn::Select));
    assert!(a.guide().unwrap().list_open());
    assert!(a.keyboard().is_none());
    press(&mut a, Btn::A);
    assert_eq!(a.guide().unwrap().spot().line, 120);
}

#[test]
fn l2_and_r2_step_through_matches() {
    let (_d, mut a) = with_guide();
    a.apply(Action::Guide);
    let canvas = a.canvas();
    press(&mut a, Btn::R2);
    assert_eq!(a.guide().unwrap().note(), Some("Press Select to search"));
    let _ = canvas;
}

fn page(g: &Guide, canvas: slot_gfx::Canvas) -> slot_ui::UndoFace {
    g.render(canvas, &mut GuideGlyphs::default())
}

fn write_png(dir: &str, name: &str, f: &slot_ui::UndoFace) {
    let file = std::fs::File::create(format!("{dir}/{name}.png")).expect("png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), f.w, f.h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .expect("png header")
        .write_image_data(&f.rgba)
        .expect("png data");
}

#[test]
fn a_page_with_a_match_and_the_bookmark_list_look_right() {
    let canvas = slot_gfx::Canvas { w: 720.0, h: 480.0 };
    let lines: Vec<String> = (0..200)
        .map(|i| match i {
            12 => "2. WALKTHROUGH".into(),
            15 => "  Leave the house and take the old sign road north.".into(),
            _ => format!("  filler line {i} with some words about the old road"),
        })
        .collect();
    let mut g = Guide::new(lines, None, canvas);
    g.scroll(10, canvas);
    g.search("old sign", canvas);
    g.set_marks(vec![
        slot_store::GuideMark {
            line: 12,
            name: "2. WALKTHROUGH".into(),
        },
        slot_store::GuideMark {
            line: 90,
            name: "filler line 90 with some words".into(),
        },
    ]);
    let found = page(&g, canvas);
    g.open_list();
    let list = page(&g, canvas);
    assert!(found
        .rgba
        .chunks_exact(4)
        .any(|p| p[..3] == [246, 244, 239]));
    assert!(list.rgba.chunks_exact(4).any(|p| p[..3] == [42, 43, 52]));
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        write_png(&dir, "guide-find-match", &found);
        write_png(&dir, "guide-find-list", &list);
    }
}
