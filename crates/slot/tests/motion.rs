#![cfg(all(feature = "snes", feature = "home"))]

mod common;

use slot::motion::{ease_out, part_in, Glide, Motion, CONSOLE_MS, ROW_MS};
use slot_gfx::{Draw, TexId};

#[test]
fn easing_starts_at_nothing_ends_at_all_and_is_quick_at_first() {
    assert_eq!(ease_out(0.0), 0.0);
    assert_eq!(ease_out(1.0), 1.0);
    assert!(ease_out(0.5) > 0.8, "{}", ease_out(0.5));
    assert_eq!(ease_out(2.0), 1.0, "it stops at the end");
    assert_eq!(ease_out(-1.0), 0.0);
}

#[test]
fn a_glide_is_at_its_start_then_on_its_way_then_at_its_end() {
    let g = Glide::new([10.0, 0.0, 0.0, 0.0], [110.0, 0.0, 0.0, 0.0], 1000, 100);
    assert_eq!(g.at(1000)[0], 10.0);
    let mid = g.at(1050)[0];
    assert!(mid > 60.0 && mid < 110.0, "{mid}");
    assert_eq!(g.at(1100)[0], 110.0);
    assert_eq!(g.at(5000)[0], 110.0);
    assert!(!g.done(1099));
    assert!(g.done(1100));
}

#[test]
fn a_press_part_way_sets_off_from_where_things_are() {
    let g = Glide::new([0.0; 4], [100.0; 4], 0, 100);
    let here = g.at(40);
    let next = g.retarget(40, [300.0; 4], 100);
    assert_eq!(next.at(40), here, "it jumped when it was turned");
    assert_eq!(next.at(140), [300.0; 4]);
}

#[test]
fn a_second_slide_carries_on_from_the_first() {
    let mut m = Motion::default();
    m.slide(1, 1.0, 720.0, 0, CONSOLE_MS);
    assert_eq!(
        m.slide.unwrap().glide.at(0)[0],
        720.0,
        "the new page starts off the right edge"
    );
    let x = m.slide.unwrap().glide.at(40)[0];
    assert!(x > 0.0 && x < 720.0, "{x}");
    // A second press while it slides: the page that was coming in is now the one going, from where it was.
    m.slide(2, 1.0, 720.0, 40, CONSOLE_MS);
    let s = m.slide.unwrap();
    assert_eq!(s.glide.at(40)[0], x + 720.0);
    assert_eq!(s.from, 2);
    // Back the other way: the new page comes from the left.
    m.slide(3, -1.0, 720.0, 2000, CONSOLE_MS);
    assert_eq!(m.slide.unwrap().glide.at(2000)[0], -720.0);
}

#[test]
fn a_slide_or_a_row_move_lets_go_once_it_has_run() {
    let mut m = Motion::default();
    m.slide(1, 1.0, 720.0, 0, CONSOLE_MS);
    m.settle(CONSOLE_MS - 1);
    assert!(m.slide.is_some());
    m.settle(CONSOLE_MS);
    assert!(m.slide.is_none());
    assert!(ROW_MS < CONSOLE_MS);
}

#[test]
fn part_of_a_texture_is_cut_to_its_box() {
    let tex = TexId::from_raw(7);
    let mut out = Vec::new();
    // A 100 by 50 picture laid at (10, -20), cut to the box from (0, 0), 60 by 100.
    part_in(
        &mut out,
        tex,
        (100.0, 50.0),
        (10.0, -20.0),
        (0.0, 0.0, 60.0, 100.0),
        0.5,
    );
    assert_eq!(
        out,
        vec![Draw::Part {
            x: 10.0,
            y: 0.0,
            w: 50.0,
            h: 30.0,
            tex,
            alpha: 0.5,
            uv: [0.0, 0.4, 0.5, 0.6],
        }]
    );
    out.clear();
    part_in(
        &mut out,
        tex,
        (100.0, 50.0),
        (200.0, 0.0),
        (0.0, 0.0, 60.0, 100.0),
        1.0,
    );
    assert!(out.is_empty(), "a picture outside its box draws nothing");
}

#[cfg(target_os = "macos")]
mod frames {
    use super::common::{clocked, tmp_root_with_carts, write_gb_cart};
    use slot::frontend::Frontend;
    use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
    use slot_input::{Action, Btn};
    use slot_power::SimPlatform;
    use slot_store::{
        format_stamp, read_slot_state, write_slot_state, Core, Platform, Recent, SlotState,
        StateRing,
    };

    /// Home and the shelf say which to open on through the same environment variable, so these take turns.
    static TURNS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    const SIDE: [u8; 3] = [0x14, 0x15, 0x1B];
    const HAND: [u8; 3] = [0x2A, 0x2B, 0x34];
    const GROUND: [u8; 3] = [0x0D, 0x0F, 0x16];

    fn at(px: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * OUT_W + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    }

    /// Set SCRATCH_PNG_DIR to write each frame looked at.
    fn keep(px: &[u8], name: &str) {
        let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
            return;
        };
        let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        // The screen shows colour alone; a faded draw leaves the frame's own alpha below full.
        let opaque: Vec<u8> = px
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2], 0xFF])
            .collect();
        e.write_header().unwrap().write_image_data(&opaque).unwrap();
    }

    /// Moves the app's clock on by `ms` and draws a frame.
    fn frame(f: &mut Frontend, c: &mut Compositor, ms: f32) -> Vec<u8> {
        f.app_mut().update(ms / 1000.0);
        f.compose(c);
        c.read_frame()
    }

    fn list_root() -> tempfile::TempDir {
        let d = tmp_root_with_carts(&[
            "Advance Wars",
            "Golden Sun",
            "Metroid Fusion",
            "Pokemon Emerald",
            "Zero Mission",
        ]);
        write_gb_cart(&d, "Tetris", "TETRIS");
        write_gb_cart(&d, "Kirby", "KIRBY");
        clocked(d.path());
        slot_store::ini::write(d.path(), "Config/look.txt", "shelf", "list").unwrap();
        d
    }

    fn settle(f: &mut Frontend, c: &mut Compositor) -> Vec<u8> {
        for _ in 0..4 {
            frame(f, c, 100.0);
        }
        frame(f, c, 100.0)
    }

    #[test]
    fn the_fill_glides_to_the_next_row_and_settles_on_it() {
        let _turn = TURNS.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(surface) = HeadlessSurface::new() else {
            return;
        };
        let Ok(mut c) = Compositor::new(&surface) else {
            return;
        };
        std::env::set_var("SLOT_NO_HOME", "1");
        let d = list_root();
        let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
        f.upload_faces(&mut c);
        let before = settle(&mut f, &mut c);
        // The rows start under the row of tabs, at 67, and are 34 tall.
        assert_eq!(at(&before, 15, 85), HAND, "the first row is not in hand");
        f.app_mut().apply(Action::GbaDown(Btn::Down));
        f.app_mut().apply(Action::GbaUp(Btn::Down));
        let start = frame(&mut f, &mut c, 0.0);
        keep(&start, "row-start");
        assert_eq!(at(&start, 15, 85), HAND, "the fill left before it moved");
        assert_eq!(at(&start, 15, 125), SIDE);
        let mid = frame(&mut f, &mut c, 30.0);
        keep(&mid, "row-mid");
        // A third of the way in time and most of the way there: the fill spans both rows' bands.
        assert_eq!(
            at(&mid, 15, 75),
            SIDE,
            "the fill did not leave the first row"
        );
        assert_eq!(at(&mid, 15, 95), HAND, "the fill is not on its way");
        assert_eq!(at(&mid, 15, 129), SIDE, "the fill got there at once");
        let after = settle(&mut f, &mut c);
        keep(&after, "row-settled");
        assert_eq!(at(&after, 15, 85), SIDE);
        assert_eq!(
            at(&after, 15, 125),
            HAND,
            "the fill did not settle on the second row"
        );
        // Settled, the page is drawn as one picture again, as it was before there was movement.
        let mut draws = Vec::new();
        f.app().draw(&mut draws);
        let parts = draws
            .iter()
            .filter(|d| matches!(d, slot_gfx::Draw::Part { y, .. } if *y < 400.0))
            .count();
        assert_eq!(parts, 0, "something is still laid over the page: {draws:?}");
    }

    #[test]
    fn a_new_console_slides_in_the_way_the_shoulder_points() {
        let _turn = TURNS.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(surface) = HeadlessSurface::new() else {
            return;
        };
        let Ok(mut c) = Compositor::new(&surface) else {
            return;
        };
        std::env::set_var("SLOT_NO_HOME", "1");
        let d = list_root();
        let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
        f.upload_faces(&mut c);
        let before = settle(&mut f, &mut c);
        // Looked at along y 235, under the picture beside the list and over the title.
        assert_eq!(at(&before, 4, 235), SIDE);
        f.app_mut().apply(Action::NextShelf);
        frame(&mut f, &mut c, 0.0);
        let mid = frame(&mut f, &mut c, 40.0);
        keep(&mid, "console-mid");
        // A quarter of the time in, the new page's left edge is a little left of the middle; to its left
        // is the right-hand side of the page going out.
        let edge = (0..OUT_W)
            .find(|x| at(&mid, *x, 235) == SIDE && at(&mid, x.saturating_sub(1), 235) != SIDE)
            .expect("no page edge in the frame");
        assert!((200..420).contains(&edge), "the new page is at {edge}");
        assert_eq!(
            at(&mid, 4, 235),
            GROUND,
            "the old page did not move out to the left"
        );
        assert_eq!(
            at(&mid, 4, OUT_H - 4),
            at(&before, 4, OUT_H - 4),
            "the bar moved"
        );
        let after = settle(&mut f, &mut c);
        keep(&after, "console-settled");
        assert_eq!(
            at(&after, 4, 235),
            SIDE,
            "the new page did not settle in place"
        );
        assert_ne!(after, before, "the console did not change");
    }

    #[test]
    fn homes_lit_edge_glides_from_tile_to_tile() {
        let _turn = TURNS.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(surface) = HeadlessSurface::new() else {
            return;
        };
        let Ok(mut c) = Compositor::new(&surface) else {
            return;
        };
        let d = tmp_root_with_carts(&["Pokemon Emerald", "Metroid Fusion", "Zero Mission"]);
        clocked(d.path());
        let now = read_slot_state(d.path());
        write_slot_state(
            d.path(),
            &SlotState {
                recents: ["Metroid Fusion", "Zero Mission", "Pokemon Emerald"]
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
        let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Zero Mission");
        let px = vec![0x40u8; 240 * 160 * 4];
        let thumb = slot::thumb::png(&px, 240, 160).unwrap();
        ring.push(b"state", &thumb, &format_stamp(1_790_784_000))
            .unwrap();
        std::env::remove_var("SLOT_NO_HOME");
        let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
        std::env::set_var("SLOT_NO_HOME", "1");
        f.upload_faces(&mut c);
        assert!(f.app().home_open(), "slot did not open on Home");
        let white = |p: [u8; 3]| p.iter().all(|c| *c > 0xE8);
        let before = settle(&mut f, &mut c);
        // Continue is lit; the game beside it, from (541, 16), 163 by 95, is not.
        assert!(white(at(&before, 15, 100)), "Continue is not lit");
        assert!(!white(at(&before, 540, 60)));
        f.app_mut().apply(Action::GbaDown(Btn::Right));
        // A movement is timed from the frame that first shows it, which is the one after the press.
        frame(&mut f, &mut c, 0.0);
        frame(&mut f, &mut c, 0.0);
        let mid = frame(&mut f, &mut c, 30.0);
        keep(&mid, "home-mid");
        assert!(!white(at(&mid, 15, 100)), "Continue's edge stayed");
        assert!(!white(at(&mid, 540, 60)), "the edge got there at once");
        let lit = |px: &[u8]| (100..440).filter(|x| white(at(px, *x, 25))).count();
        assert!(
            lit(&mid) >= lit(&before) + 2,
            "no edge on its way between the tiles"
        );
        let after = settle(&mut f, &mut c);
        keep(&after, "home-settled");
        assert!(
            white(at(&after, 540, 60)),
            "the edge did not settle on the new tile"
        );
        assert!(!white(at(&after, 15, 100)));
    }
}
