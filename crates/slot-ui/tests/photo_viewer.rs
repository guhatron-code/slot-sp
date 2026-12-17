#![cfg(feature = "snes")]

use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_gfx::{Compositor, HeadlessSurface};
use slot_store::ShotEntry;
use slot_ui::{
    hint_face, name_panel, pad_hint_face, tick_cap_face, title_face, word_face, Canvas, Draw,
    Gauge, Printed, ShotMode, ShotViewer, OUT_H, OUT_W, PAN_KEY, SHOT_HINTS,
};

const C720: Canvas = Canvas { w: 720.0, h: 480.0 };

fn album(name: &str, n: usize) -> (String, Vec<ShotEntry>) {
    let shots = (0..n)
        .map(|i| ShotEntry {
            stamp: format!("{name} {i}.jpg"),
            path: format!("Photos/{name}/{name} {i}.jpg").into(),
        })
        .collect();
    (name.to_string(), shots)
}

fn labels(v: &ShotViewer) -> Vec<&'static str> {
    v.legend().iter().map(|&i| SHOT_HINTS[i].1).collect()
}

#[test]
fn the_heading_is_the_name_of_the_album() {
    let mut v = ShotViewer::photos(vec![album("Photos", 3), album("Trip", 5)]);
    assert!(v.is_photos());
    assert_eq!(v.album_name(), Some("Photos"));
    assert_eq!(v.title("", false), "Photos");
    assert_eq!(v.count_text(), "1 of 3");
    v.step_album(1, C720);
    assert_eq!(v.title("", false), "Trip");
    assert_eq!(v.count_text(), "1 of 5");
}

#[test]
fn stepping_between_albums_wraps_and_starts_each_at_the_first_picture() {
    let mut v = ShotViewer::photos(vec![album("A", 9), album("B", 2), album("C", 4)]);
    v.grid_move(1, 0, C720);
    v.grid_move(0, 1, C720);
    assert!(v.index > 0);
    assert!(v.step_album(1, C720));
    assert_eq!(v.album_name(), Some("B"));
    assert_eq!((v.index, v.top_row(), v.entries.len()), (0, 0, 2));
    assert!(v.step_album(1, C720));
    assert!(v.step_album(1, C720));
    assert_eq!(v.album_name(), Some("A"));
    assert!(v.step_album(-1, C720));
    assert_eq!(v.album_name(), Some("C"));
    assert_eq!(v.entries.len(), 4);
    assert!(
        (0..4).all(|i| v.thumb(i).is_none()),
        "old thumbnails carried over"
    );
}

#[test]
fn one_album_cannot_be_stepped_and_the_hint_is_left_out() {
    let mut v = ShotViewer::photos(vec![album("Photos", 3)]);
    assert!(!v.step_album(1, C720));
    assert_eq!(labels(&v), ["View", "Back"]);
    v.fill_photos(vec![album("Photos", 3), album("Trip", 1)]);
    assert_eq!(labels(&v), ["View", "Back", "Album"]);
}

#[test]
fn albums_are_not_stepped_while_a_picture_is_open() {
    let mut v = ShotViewer::photos(vec![album("A", 3), album("B", 3)]);
    v.open();
    assert!(!v.step_album(1, C720));
    assert_eq!(v.album_name(), Some("A"));
}

#[test]
fn no_legend_offers_to_delete_or_to_pick_many() {
    let mut v = ShotViewer::photos(vec![album("A", 3), album("B", 3)]);
    let mut seen = labels(&v);
    v.toggle_selecting();
    assert!(!v.selecting(), "photos cannot be ticked");
    v.open();
    seen.extend(labels(&v));
    assert_eq!(labels(&v), ["Zoom", "Back", "Browse"]);
    v.set_face(Some((slot_gfx::TexId::from_raw(1), 720, 480)));
    v.zoom_in(C720);
    seen.extend(labels(&v));
    for word in ["Delete", "Multi", "Tick"] {
        assert!(!seen.contains(&word), "{word} is offered for a photo");
    }
    assert_eq!(v.mode(), ShotMode::Zoomed);
}

#[test]
fn the_screenshot_viewer_keeps_its_own_legend() {
    let v = ShotViewer::new(album("x", 2).1);
    assert!(!v.is_photos());
    assert_eq!(labels(&v), ["View", "Back", "Delete", "Multi"]);
}

#[test]
fn the_name_panel_is_the_panel_colour_with_the_name_in_lighter_ink() {
    let px = name_panel("IMG_20260101_120000.jpg", 162, 112);
    assert_eq!(px.len(), 162 * 112 * 4);
    assert_eq!(&px[..4], &[29, 30, 37, 255]);
    assert!(px.chunks_exact(4).any(|p| p[0] > 120));
}

static GL: Mutex<()> = Mutex::new(());

fn compositor() -> Option<(MutexGuard<'static, ()>, HeadlessSurface, Compositor)> {
    let guard = GL.lock().unwrap_or_else(PoisonError::into_inner);
    let surface = HeadlessSurface::new().ok()?;
    let compositor = Compositor::new(&surface).ok()?;
    Some((guard, surface, compositor))
}

fn picture(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let r = (x * 255 / w + seed * 37) as u8;
            let g = (y * 255 / h + seed * 91) as u8;
            let b = ((x + y) * 255 / (w + h) + seed * 17) as u8;
            px.extend([r, g, b, 255]);
        }
    }
    px
}

fn shot(px: &[u8], name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .expect("png header")
        .write_image_data(px)
        .expect("png data");
}

fn dressed(c: &mut Compositor, albums: Vec<(String, Vec<ShotEntry>)>) -> ShotViewer {
    let mut v = ShotViewer::photos(albums);
    for i in 0..v.entries.len() {
        let path = v.entries[i].path.clone();
        let (w, h) = match i == 2 {
            true => (162, 108),
            false => (90, 120),
        };
        let tex = c.create_texture(w, h, &picture(w, h, i as u32));
        v.set_thumb(&path, Some((tex, w, h)));
    }
    // One picture would not open: its thumbnail is the panel with its name.
    let path = v.entries[4].path.clone();
    let panel = name_panel("IMG_0412.jpg", 162, 112);
    v.set_thumb(&path, Some((c.create_texture(162, 112, &panel), 162, 112)));
    let t = title_face(v.album_name().unwrap_or("Photos"));
    v.set_title_face(Some(c.create_texture(t.w, t.h, &t.rgba)));
    let n = word_face(&v.count_text());
    v.set_count_face(Some((c.create_texture(n.w, n.h, &n.rgba), n.w)));
    let k = tick_cap_face();
    v.set_tick_face(Some((c.create_texture(k.w, k.h, &k.rgba), k.w, k.h)));
    let faces = SHOT_HINTS
        .iter()
        .map(|(key, label)| {
            let f = match *key == PAN_KEY {
                true => pad_hint_face(label),
                false => hint_face(key, label),
            };
            c.create_texture(f.w, f.h, &f.rgba)
        })
        .collect();
    v.set_hint_faces(faces);
    v
}

fn render(v: &ShotViewer, c: &mut Compositor) -> Vec<u8> {
    let clock = word_face("5:42 pm");
    let printed = Printed::new(c.create_texture(clock.w, clock.h, &clock.rgba), clock.w);
    let mut out: Vec<Draw> = Vec::new();
    v.draw(C720, Gauge::default(), None, printed, &mut out);
    c.begin_frame();
    c.draw_list(&out);
    c.read_frame()
}

#[test]
fn the_photo_grid_and_the_full_picture_render() {
    let Some((_guard, _surface, mut c)) = compositor() else {
        return;
    };
    let mut v = dressed(
        &mut c,
        vec![album("Photos", 14), album("Trip to Lisbon", 9)],
    );
    v.grid_move(1, 0, C720);
    let grid = render(&v, &mut c);
    assert_eq!(grid.len(), (OUT_W * OUT_H * 4) as usize);
    shot(&grid, "photos-grid");
    v.step_album(1, C720);
    let mut v = dressed_again(&mut c, v);
    shot(&render(&v, &mut c), "photos-grid-second-album");
    v.open();
    let pic = c.create_texture(720, 448, &picture(720, 448, 4));
    v.set_face(Some((pic, 720, 448)));
    shot(&render(&v, &mut c), "photos-full");
    v.zoom_in(C720);
    v.zoom_in(C720);
    v.pan_tap(1, 1, C720);
    shot(&render(&v, &mut c), "photos-zoomed");
}

fn dressed_again(c: &mut Compositor, v: ShotViewer) -> ShotViewer {
    let name = v.album_name().unwrap_or("Photos").to_string();
    let n = v.entries.len();
    dressed(c, vec![album(&name, n.max(5))])
}
