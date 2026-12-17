#![cfg(all(target_os = "macos", feature = "geist"))]

use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_gfx::{Canvas, Compositor, HeadlessSurface};
use slot_ui::{
    hint_face, tick_cap_face, title_face, word_face, Draw, Gauge, Printed, ShotViewer, OUT_H,
    OUT_W, SHOT_HINTS,
};

static GL: Mutex<()> = Mutex::new(());

fn compositor() -> Option<(MutexGuard<'static, ()>, HeadlessSurface, Compositor)> {
    let guard = GL.lock().unwrap_or_else(PoisonError::into_inner);
    let surface = HeadlessSurface::new().ok()?;
    let compositor = Compositor::new(&surface).ok()?;
    Some((guard, surface, compositor))
}

fn write_png(px: &[u8], path: &str) {
    let file = std::fs::File::create(path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .expect("png header")
        .write_image_data(px)
        .expect("png data");
}

fn shot(px: &[u8], name: &str) {
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        write_png(px, &format!("{dir}/{name}.png"));
    }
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

fn viewer(n: usize, c: &mut Compositor) -> ShotViewer {
    let mut v = ShotViewer::new(
        (0..n)
            .map(|i| {
                let stamp = format!("2026-10-22_17-30-{:02}", 59 - i % 60);
                slot_store::ShotEntry {
                    path: format!("{stamp}-{i}.png").into(),
                    stamp,
                }
            })
            .collect(),
    );
    for i in 0..n {
        let (w, h) = (162, 108);
        let tex = c.create_texture(w, h, &picture(w, h, i as u32));
        let path = v.entries[i].path.clone();
        v.set_thumb(&path, Some((tex, w, h)));
    }
    let t = title_face("Screenshots");
    v.set_title_face(Some(c.create_texture(t.w, t.h, &t.rgba)));
    let w = word_face("6 of 38");
    v.set_count_face(Some((c.create_texture(w.w, w.h, &w.rgba), w.w)));
    let k = tick_cap_face();
    v.set_tick_face(Some((c.create_texture(k.w, k.h, &k.rgba), k.w, k.h)));
    let faces = SHOT_HINTS
        .iter()
        .map(|(key, label)| {
            let f = hint_face(key, label);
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
    let canvas = Canvas {
        w: OUT_W as f32,
        h: OUT_H as f32,
    };
    v.draw(canvas, Gauge::default(), None, printed, &mut out);
    c.begin_frame();
    c.draw_list(&out);
    c.read_frame()
}

#[test]
fn the_gallery_and_the_viewer_render() {
    let Some((_guard, _surface, mut c)) = compositor() else {
        return;
    };
    let mut v = viewer(38, &mut c);
    v.grid_move(1, 0, Canvas { w: 720.0, h: 480.0 });
    shot(&render(&v, &mut c), "gallery");
    v.toggle_selecting();
    v.tick_selected();
    v.grid_move(1, 0, Canvas { w: 720.0, h: 480.0 });
    shot(&render(&v, &mut c), "gallery-select");
    let canvas = Canvas { w: 720.0, h: 480.0 };
    for _ in 0..6 {
        v.grid_move(0, 1, canvas);
    }
    let px = render(&v, &mut c);
    shot(&px, "gallery-scrolled");
    assert_eq!(px.len(), (OUT_W * OUT_H * 4) as usize);

    let mut v = viewer(3, &mut c);
    v.open();
    let pic = c.create_texture(720, 480, &picture(720, 480, 4));
    v.set_face(Some((pic, 720, 480)));
    shot(&render(&v, &mut c), "viewer");
    v.zoom_in(canvas);
    v.zoom_in(canvas);
    v.pan_tap(1, 1, canvas);
    shot(&render(&v, &mut c), "viewer-zoomed");
}
