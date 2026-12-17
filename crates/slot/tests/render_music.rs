#![cfg(all(feature = "music", target_os = "macos"))]

mod common;

use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;

use common::{clocked, tmp_root_with_carts};
use slot::app::Phase;
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_store::{scan, write_slot_state, Platform, SlotState};

struct Script(VecDeque<Vec<RawEvent>>);

impl InputSource for Script {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.0.pop_front().unwrap_or_default()
    }
}

fn wav(path: &Path, seconds: f32) {
    let rate = 44_100u32;
    let n = (rate as f32 * seconds) as usize;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let s = (9000.0 * (std::f32::consts::TAU * 330.0 * i as f32 / rate as f32).sin()) as i16;
        data.extend_from_slice(&s.to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, out).unwrap();
}

fn cover(path: &Path, rgb: [u8; 3]) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), 32, 32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let mut data = Vec::new();
    for y in 0..32u8 {
        for x in 0..32u8 {
            let k = if (x / 8 + y / 8) % 2 == 0 { 1.0 } else { 0.7 };
            data.extend(rgb.map(|c| (c as f32 * k) as u8));
        }
    }
    e.write_header().unwrap().write_image_data(&data).unwrap();
}

fn card() -> tempfile::TempDir {
    // These screens are the shelf's; the Home page has tests of its own.
    std::env::set_var("SLOT_NO_HOME", "1");
    let d = tmp_root_with_carts(&[]);
    clocked(d.path());
    for (disc, colour) in [
        ("Kind of Blue", Some([40, 90, 200])),
        ("Loveless", Some([210, 60, 120])),
        ("No Cover", None),
    ] {
        let dir = d.path().join("Music").join(disc);
        for track in ["01 First Song.wav", "02 Second Song.wav", "03 Third.wav"] {
            wav(&dir.join(track), 30.0);
        }
        if let Some(rgb) = colour {
            cover(&dir.join("cover.png"), rgb);
        }
    }
    d
}

fn save(px: &[u8], name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/music-{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn count(px: &[u8], want: impl Fn(&[u8]) -> bool) -> usize {
    px.chunks_exact(4).filter(|p| want(p)).count()
}

#[test]
fn covers_are_cached_once_and_become_the_discs_labels() {
    let d = card();
    let discs = slot_store::music::discs(d.path());
    assert_eq!(discs.len(), 3);
    assert_eq!(slot::music_covers::prepare(d.path(), &[]), 0);
    assert_eq!(slot::music_covers::prepare(d.path(), &discs), 3);
    assert_eq!(
        slot::music_covers::prepare(d.path(), &discs),
        0,
        "covers were made twice"
    );
    let cache = d.path().join("Cache/Music");
    assert!(cache.join("Kind of Blue.png").is_file());
    assert!(!cache.join("No Cover.png").exists());
    let carts = scan(d.path()).unwrap();
    let label = |stem: &str| carts.iter().find(|c| c.stem == stem).unwrap().label.clone();
    assert_eq!(label("Kind of Blue"), Some(cache.join("Kind of Blue.png")));
    assert_eq!(label("No Cover"), None);

    // A cover that turns up later is taken, however old its date, and one taken away is dropped.
    let added = d.path().join("Music/No Cover/folder.png");
    cover(&added, [10, 200, 10]);
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    std::fs::File::options()
        .write(true)
        .open(&added)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert_eq!(
        slot::music_covers::prepare(d.path(), &discs),
        1,
        "a new cover was not picked up"
    );
    assert!(cache.join("No Cover.png").is_file());
    std::fs::remove_file(d.path().join("Music/Loveless/cover.png")).unwrap();
    assert_eq!(slot::music_covers::prepare(d.path(), &discs), 1);
    assert!(
        !cache.join("Loveless.png").exists(),
        "a cover that was taken away stayed on the shelf"
    );
    assert_eq!(slot::music_covers::prepare(d.path(), &discs), 0);
}

#[test]
fn the_music_shelf_and_the_playing_screen_draw() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let d = card();
    slot::music_covers::prepare(d.path(), &slot_store::music::discs(d.path()));
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut c);
    let mut input = Script(VecDeque::new());
    for _ in 0..30 {
        f.advance(&mut input);
        std::thread::sleep(Duration::from_millis(10));
    }
    f.compose(&mut c);
    f.compose(&mut c);
    let shelf = c.read_frame();
    save(&shelf, "shelf");
    assert_eq!(
        f.app().selected_cart().map(|c| c.platform),
        Some(Platform::Music)
    );
    let blue = count(&shelf, |p| p[2] > 140 && p[0] < 90 && p[1] < 130);
    assert!(
        blue > 3000,
        "the cover is not on the shelf: {blue} blue pixels"
    );
    drop(f);

    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Kind of Blue".into()),
            cart_platform: Some(Platform::Music),
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(&mut c);
    for _ in 0..400 {
        f.advance(&mut input);
        f.compose(&mut c);
        std::thread::sleep(Duration::from_millis(10));
        if matches!(f.app().phase(), Phase::Playing { .. }) && f.app().screen_power() >= 1.0 {
            break;
        }
    }
    assert!(
        matches!(f.app().phase(), Phase::Playing { .. }),
        "{:?}",
        f.app().phase()
    );
    for _ in 0..60 {
        f.advance(&mut input);
        f.compose(&mut c);
        std::thread::sleep(Duration::from_millis(10));
    }
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let (w, h) = c.frame_size();
        let file = std::fs::File::create(format!("{dir}/music-playing-{w}x{h}.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&c.read_frame())
            .unwrap();
    }
    let playing = c.read_frame();
    save(&playing, "playing");
    let blue = count(&playing, |p| p[2] > 140 && p[0] < 90 && p[1] < 130);
    assert!(
        blue > 20_000,
        "the cover is not on the playing screen: {blue}"
    );
    let bright = count(&playing, |p| p[0] > 0xd0 && p[1] > 0xd0 && p[2] > 0xd0);
    assert!(bright > 200, "no title on the playing screen");

    // Taken out while it plays, the disc carries on and the shelf says what is playing.
    input
        .0
        .push_back(vec![RawEvent::Down(slot_input::Btn::Menu)]);
    for _ in 0..400 {
        f.advance(&mut input);
        f.compose(&mut c);
        std::thread::sleep(Duration::from_millis(10));
        if matches!(f.app().phase(), Phase::Shelf) {
            break;
        }
    }
    input.0.push_back(vec![RawEvent::Up(slot_input::Btn::Menu)]);
    for _ in 0..80 {
        f.advance(&mut input);
        f.compose(&mut c);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        matches!(f.app().phase(), Phase::Shelf),
        "{:?}",
        f.app().phase()
    );
    assert!(
        f.app().music_background(),
        "the disc stopped when it came out"
    );
    let shelf = c.read_frame();
    save(&shelf, "shelf-playing");
    let strip: Vec<u8> = shelf[..(OUT_W * 40 * 4) as usize].to_vec();
    let said = count(&strip, |p| p[0] > 0xd0 && p[1] > 0xd0 && p[2] > 0xd0);
    assert!(said > 60, "the shelf does not say what is playing: {said}");
}

/// The player's picture is the panel's own shape, so it fills every screen without bars or stretching.
#[test]
fn the_playing_screen_fills_a_4_3_and_a_square_panel() {
    for panel in [(640u32, 480u32), (720, 720)] {
        let Ok(surface) = HeadlessSurface::new() else {
            return;
        };
        let Ok(mut c) = Compositor::new(&surface) else {
            return;
        };
        let d = card();
        write_slot_state(
            d.path(),
            &SlotState {
                cart: Some("Kind of Blue".into()),
                cart_platform: Some(Platform::Music),
                clock_set: true,
                ..SlotState::default()
            },
        )
        .unwrap();
        slot::music_core::set_panel(panel);
        let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
        f.upload_faces(&mut c);
        f.app_mut().set_panel(panel);
        c.fit(panel);
        let mut input = Script(VecDeque::new());
        for _ in 0..400 {
            f.advance(&mut input);
            f.compose(&mut c);
            std::thread::sleep(Duration::from_millis(10));
            if matches!(f.app().phase(), Phase::Playing { .. }) && f.app().screen_power() >= 1.0 {
                break;
            }
        }
        for _ in 0..60 {
            f.advance(&mut input);
            f.compose(&mut c);
            std::thread::sleep(Duration::from_millis(10));
        }
        let (w, h) = c.frame_size();
        let px = c.read_frame();
        if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
            let file = std::fs::File::create(format!("{dir}/music-playing-{w}x{h}.png")).unwrap();
            let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&px).unwrap();
        }
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2]]
        };
        // The top corners are the page's ground and the bottom ones the status bar's fill.
        for (x, y, want) in [
            (2, 2, [0x0D, 0x0F, 0x16]),
            (w - 3, 2, [0x0D, 0x0F, 0x16]),
            (240, h - 3, [0x10, 0x11, 0x16]),
            (w - 240, h - 3, [0x10, 0x11, 0x16]),
        ] {
            assert_eq!(
                at(x, y),
                want,
                "the picture does not reach the corner at {x},{y} of {w}x{h}"
            );
        }
    }
}
