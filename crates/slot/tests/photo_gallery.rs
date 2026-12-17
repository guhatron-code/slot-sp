#![cfg(feature = "snes")]

mod common;
mod photo_jpeg;

use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{app_booting_at, clocked, tmp_root_with_carts, CLOCK_IS_SET};
use photo_jpeg::grey_jpeg;
use slot::app::{App, Phase};
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface};
use slot_input::{Action, Btn, InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_store::{write_slot_state, SlotState};
use slot_ui::{QuickRow, ShotMode};

const WINDOW: (u32, u32) = (720, 480);

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join("Photos").join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn small(grey: u8) -> Vec<u8> {
    grey_jpeg(160, 120, None, move |x, y| grey.wrapping_add((x + y) as u8))
}

fn on_shelf(d: &tempfile::TempDir) -> App {
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(matches!(a.phase(), Phase::Shelf));
    a
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn settle(a: &mut App) {
    let by = Instant::now() + Duration::from_secs(5);
    while Instant::now() < by {
        let t = a.now();
        a.tick_ms(t + 2500);
        std::thread::sleep(Duration::from_millis(2));
        if !matches!(a.phase(), Phase::Photos) || a.shot_viewer().is_some_and(|v| !v.is_empty()) {
            return;
        }
    }
}

fn tools(a: &mut App) {
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::Network.position(&a.hidden_rows()) {
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    let t = a.now();
    a.tick_ms(t + 2500);
}

fn rows(a: &App) -> Vec<QuickRow> {
    QuickRow::NETWORK[0].shown(&a.hidden_rows())
}

#[test]
fn the_row_is_left_out_of_the_tools_page_until_the_folder_holds_a_picture() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = on_shelf(&d);
    tools(&mut a);
    assert!(!rows(&a).contains(&QuickRow::Photos));
    put(d.path(), "notes.txt", b"words");
    let t = a.now();
    a.tick_ms(t + 2500);
    assert!(!rows(&a).contains(&QuickRow::Photos), "a text file counts");
    put(d.path(), "one.jpg", &small(40));
    let t = a.now();
    a.tick_ms(t + 2500);
    assert_eq!(rows(&a).last(), Some(&QuickRow::Photos));
    assert_eq!(QuickRow::Photos.label(), "Photos");
}

#[test]
fn photos_open_by_album_and_cannot_be_deleted() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    put(d.path(), "loose.jpg", &small(10));
    for i in 0..3 {
        put(d.path(), &format!("Trip/{i}.jpg"), &small(50 + i * 40));
    }
    put(d.path(), "Family/a.jpg", &small(90));
    let mut a = on_shelf(&d);
    tools(&mut a);
    let to = QuickRow::Photos.position(&a.hidden_rows());
    for _ in 0..to {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Photos), "{:?}", a.phase());
    settle(&mut a);
    let v = a.shot_viewer().unwrap();
    assert!(v.is_photos());
    assert_eq!(v.album_name(), Some("Photos"));
    assert_eq!(v.album_count(), 3);

    press(&mut a, Btn::R1);
    assert_eq!(a.shot_viewer().unwrap().album_name(), Some("Family"));
    press(&mut a, Btn::R1);
    let v = a.shot_viewer().unwrap();
    assert_eq!((v.album_name(), v.entries.len()), (Some("Trip"), 3));
    press(&mut a, Btn::L1);
    assert_eq!(a.shot_viewer().unwrap().album_name(), Some("Family"));

    for btn in [Btn::Y, Btn::Select] {
        press(&mut a, btn);
        assert!(!a.delete_prompt());
        assert!(!a.shot_viewer().unwrap().selecting());
    }
    assert_eq!(a.shot_viewer().unwrap().entries.len(), 1);

    press(&mut a, Btn::A);
    assert_eq!(a.shot_viewer().unwrap().mode(), ShotMode::Full);
    press(&mut a, Btn::Y);
    assert!(!a.delete_prompt());
    assert_eq!(a.shot_viewer().unwrap().entries.len(), 1);
    press(&mut a, Btn::B);
    assert_eq!(a.shot_viewer().unwrap().mode(), ShotMode::Grid);
    press(&mut a, Btn::B);
    assert!(
        matches!(
            a.phase(),
            Phase::QuickMenu {
                row: QuickRow::Photos
            }
        ),
        "{:?}",
        a.phase()
    );
    assert!(a.shot_viewer().is_none());
    for f in fs::read_dir(d.path().join("Photos/Family")).unwrap() {
        assert!(f.unwrap().path().exists());
    }
}

#[test]
fn left_and_right_step_through_the_pictures_of_an_album() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    for i in 0..4 {
        put(d.path(), &format!("p{i}.jpg"), &small(30 + i * 20));
    }
    let mut a = on_shelf(&d);
    tools(&mut a);
    for _ in 0..QuickRow::Photos.position(&a.hidden_rows()) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    settle(&mut a);
    press(&mut a, Btn::A);
    let first = a.shot_viewer().unwrap().selected().unwrap().path.clone();
    press(&mut a, Btn::Right);
    let second = a.shot_viewer().unwrap().selected().unwrap().path.clone();
    assert_ne!(first, second);
    press(&mut a, Btn::Left);
    assert_eq!(a.shot_viewer().unwrap().selected().unwrap().path, first);
}

struct Script(VecDeque<Vec<RawEvent>>);

impl InputSource for Script {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.0.pop_front().unwrap_or_default()
    }
}

struct Rig {
    f: Frontend,
    c: Compositor,
    input: Script,
    _root: tempfile::TempDir,
    _surface: HeadlessSurface,
}

impl Rig {
    fn frame(&mut self) {
        self.f.advance(&mut self.input);
        self.f.render(&mut self.c, WINDOW);
        assert!(
            self.f.gallery_textures() <= 24,
            "{} thumbnail textures alive",
            self.f.gallery_textures()
        );
    }

    fn tap(&mut self, btn: Btn) {
        for ev in [RawEvent::Down(btn), RawEvent::Up(btn)] {
            self.input.0.push_back(vec![ev]);
            self.frame();
        }
    }

    fn run_until(&mut self, what: &str, done: impl Fn(&Frontend) -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        while !done(&self.f) {
            assert!(Instant::now() < until, "timed out waiting for {what}");
            self.frame();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn shot(&mut self, name: &str) {
        self.frame();
        let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
            return;
        };
        let px = self.c.read_frame();
        let file = fs::File::create(format!("{dir}/{name}.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), WINDOW.0, WINDOW.1);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

fn rig() -> Option<Rig> {
    let surface = HeadlessSurface::new().ok()?;
    let mut c = Compositor::new(&surface).ok()?;
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    clocked(d.path());
    for i in 0..60u32 {
        put(
            d.path(),
            &format!("Trip/{i:03}.jpg"),
            &grey_jpeg(800, 600, None, move |x, y| {
                ((x * 3 + y * 2 + i * 9) % 220) as u8 + 20
            }),
        );
    }
    // A phone-sized photo held on its side, and one that is not a picture at all.
    put(
        d.path(),
        "Trip/big.jpg",
        &grey_jpeg(4000, 3000, Some(6), |x, _| if x < 250 { 40 } else { 200 }),
    );
    put(d.path(), "Trip/broken.jpg", b"not a picture");
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut c);
    f.upload_bezel(&mut c, WINDOW);
    let mut r = Rig {
        f,
        c,
        input: Script(VecDeque::new()),
        _root: d,
        _surface: surface,
    };
    for _ in 0..20 {
        r.frame();
    }
    Some(r)
}

#[test]
fn photos_reach_the_screen_through_the_loader_and_stay_bounded() {
    let Some(mut r) = rig() else {
        return;
    };
    r.tap(Btn::Menu);
    let hidden = r.f.app().hidden_rows();
    for _ in 0..QuickRow::Network.position(&hidden) {
        r.tap(Btn::Down);
    }
    r.tap(Btn::A);
    r.run_until("the row", |f| {
        f.app().hidden_rows().iter().all(|h| *h != QuickRow::Photos)
    });
    for _ in 0..QuickRow::Photos.position(&r.f.app().hidden_rows()) {
        r.tap(Btn::Down);
    }
    r.shot("photos-tools-page");
    r.tap(Btn::A);
    r.run_until("the list", |f| {
        f.app().shot_viewer().is_some_and(|v| !v.is_empty())
    });
    let shown = |f: &Frontend| {
        let v = f.app().shot_viewer().unwrap();
        let first = v.top_row() * slot_ui::GRID_COLS;
        (first..(first + 8).min(v.entries.len())).all(|i| v.thumb(i).is_some())
    };
    r.run_until("the thumbnails", shown);
    r.shot("photos-in-the-app-grid");
    for _ in 0..24 {
        r.tap(Btn::Down);
    }
    r.run_until("the thumbnails after scrolling", shown);
    // Newest first: the file made last is first, so walk to the sideways photo and the broken one.
    let v = r.f.app().shot_viewer().unwrap();
    let at = |name: &str| v.entries.iter().position(|e| e.stamp == name).unwrap();
    let (big, broken) = (at("big.jpg"), at("broken.jpg"));
    let canvas = r.f.app().canvas();
    let _ = canvas;
    for target in [big, broken] {
        while r.f.app().shot_viewer().unwrap().index != target {
            let i = r.f.app().shot_viewer().unwrap().index;
            r.tap(if i < target { Btn::Right } else { Btn::Left });
        }
        r.run_until("its thumbnail", shown);
        r.tap(Btn::A);
        r.run_until("the full picture", |f| {
            f.app().shot_viewer().is_some_and(|v| v.has_face())
        });
        r.shot(if target == big {
            "photos-full-upright"
        } else {
            "photos-full-broken"
        });
        r.tap(Btn::B);
    }
    let loaded = r.f.gallery_decodes();
    assert!(loaded < 60 + 2 * 20, "{loaded} pictures read for 62");
}

#[test]
fn setting_up_the_card_makes_the_photos_folder() {
    let d = tempfile::tempdir().unwrap();
    slot::root::ensure(d.path());
    assert!(d.path().join("Photos").is_dir());
}
