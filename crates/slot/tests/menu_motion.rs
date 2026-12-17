#![cfg(all(feature = "snes", feature = "home"))]

mod common;

use slot::motion::{MenuAt, MenuSpot, Motion, MENU_FADE_MS, MENU_PAGE_MS, ROW_MS};
use slot_gfx::{Draw, TexId};
use slot_ui::menu_hand::{clipped, rounded_box};

const PITCH: f32 = 38.0;

fn page(key: u64, depth: i32) -> MenuAt {
    MenuAt::Page { key, depth }
}

fn spot(row: usize, start: usize) -> Option<MenuSpot> {
    Some(MenuSpot {
        box_y: 42.0 + PITCH * (row - start) as f32,
        start,
        pitch: PITCH,
    })
}

/// A motion that has seen the menu on `at` with the row in hand at `spot`, at time 0.
fn seen_on(at: MenuAt, spot: Option<MenuSpot>) -> Motion {
    let mut m = Motion::default();
    m.menu_seen(0, at, spot, 720.0, Vec::new);
    m
}

fn rows_old() -> Vec<Draw> {
    vec![Draw::Rect {
        x: 0.0,
        y: 0.0,
        w: 10.0,
        h: 10.0,
        colour: [1.0; 4],
    }]
}

#[test]
fn the_box_is_on_the_old_row_at_the_start_between_in_the_middle_and_on_the_new_row_at_the_end() {
    let mut m = seen_on(page(1, 0), spot(0, 0));
    m.menu_seen(1000, page(1, 0), spot(1, 0), 720.0, Vec::new);
    let g = m.menu_rows.expect("the box does not glide");
    assert_eq!(g.at(1000)[0], 42.0);
    assert_eq!(
        g.at(1000)[1],
        0.0,
        "the rows moved though the window did not"
    );
    let mid = g.at(1000 + ROW_MS / 2)[0];
    assert!(mid > 42.0 + PITCH / 2.0 && mid < 42.0 + PITCH, "{mid}");
    assert_eq!(g.at(1000 + ROW_MS)[0], 42.0 + PITCH);
    assert!(ROW_MS <= 100, "a held press would fall behind");
}

#[test]
fn a_press_part_way_sets_the_box_off_again_from_where_it_is() {
    let mut m = seen_on(page(1, 0), spot(0, 0));
    m.menu_seen(1000, page(1, 0), spot(1, 0), 720.0, Vec::new);
    let here = m.menu_rows.unwrap().at(1030)[0];
    m.menu_seen(1030, page(1, 0), spot(2, 0), 720.0, Vec::new);
    let g = m.menu_rows.unwrap();
    assert_eq!(
        g.at(1030)[0],
        here,
        "the box jumped when the next press came"
    );
    assert_eq!(g.at(1030 + ROW_MS)[0], 42.0 + 2.0 * PITCH);
}

#[test]
fn a_page_that_scrolls_moves_its_rows_by_a_row_and_not_at_once() {
    let mut m = seen_on(page(1, 0), spot(5, 1));
    // The window moves down a row: the box stays where it was in the window, the rows move up.
    m.menu_seen(1000, page(1, 0), spot(6, 2), 720.0, Vec::new);
    let g = m.menu_rows.unwrap();
    assert_eq!(
        g.at(1000)[1],
        PITCH,
        "the rows did not start where they were"
    );
    let mid = g.at(1000 + ROW_MS / 3)[1];
    assert!(mid > 0.0 && mid < PITCH, "{mid}");
    assert_eq!(g.at(1000 + ROW_MS)[1], 0.0);
    // And up the other way.
    let mut m = seen_on(page(1, 0), spot(5, 2));
    m.menu_seen(1000, page(1, 0), spot(4, 1), 720.0, Vec::new);
    assert_eq!(m.menu_rows.unwrap().at(1000)[1], -PITCH);
}

#[test]
fn nothing_moves_when_nothing_changes_place() {
    let mut m = seen_on(page(1, 0), spot(3, 0));
    m.menu_seen(500, page(1, 0), spot(3, 0), 720.0, Vec::new);
    assert!(m.menu_rows.is_none() && m.menu_slide.is_none() && m.menu_fade.is_none());
}

#[test]
fn opening_a_page_brings_it_in_from_the_right_and_going_back_from_the_left() {
    let mut m = seen_on(page(1, 0), spot(1, 0));
    m.menu_seen(1000, page(2, 1), spot(0, 0), 720.0, rows_old);
    let s = m.menu_slide.clone().expect("no slide on opening a page");
    assert_eq!(s.dir, 1.0);
    assert_eq!(
        s.glide.at(1000)[0],
        720.0,
        "the new page does not start off the right edge"
    );
    assert_eq!(s.glide.at(1000 + MENU_PAGE_MS)[0], 0.0);
    assert_eq!(
        s.old,
        rows_old(),
        "the page that leaves is not the one that was drawn"
    );
    assert!(
        m.menu_rows.is_none(),
        "the box glides as well as the page sliding"
    );
    m.menu_seen(2000, page(1, 0), spot(1, 0), 720.0, rows_old);
    let s = m.menu_slide.clone().unwrap();
    assert_eq!(s.dir, -1.0);
    assert_eq!(
        s.glide.at(2000)[0],
        -720.0,
        "the page before does not come from the left"
    );
}

#[test]
fn a_page_opened_part_way_through_a_slide_carries_on_from_where_it_is() {
    let mut m = seen_on(page(1, 0), spot(1, 0));
    m.menu_seen(1000, page(2, 1), spot(0, 0), 720.0, rows_old);
    let x = m.menu_slide.clone().unwrap().glide.at(1040)[0];
    m.menu_seen(1040, page(3, 2), spot(0, 0), 720.0, rows_old);
    let s = m.menu_slide.unwrap();
    assert_eq!(s.glide.at(1040)[0], x + 720.0);
}

#[test]
fn a_menu_fades_in_as_it_opens_and_its_rows_fade_out_as_it_closes() {
    let mut m = seen_on(MenuAt::Scene, None);
    m.menu_seen(1000, page(1, 0), spot(0, 0), 720.0, Vec::new);
    let f = m.menu_fade.clone().expect("no fade on opening");
    assert!(f.old.is_none());
    assert_eq!(f.glide.at(1000)[0], 0.0);
    assert_eq!(f.glide.at(1000 + MENU_FADE_MS)[0], 1.0);
    m.menu_seen(3000, MenuAt::Scene, None, 720.0, rows_old);
    let f = m.menu_fade.clone().expect("no fade on closing");
    assert_eq!(f.old, Some(rows_old()));
    assert_eq!(f.glide.at(3000)[0], 1.0);
    assert_eq!(f.glide.at(3000 + MENU_FADE_MS)[0], 0.0);
}

#[test]
fn a_screen_of_its_own_is_changed_to_and_from_at_once() {
    let mut m = seen_on(page(1, 0), spot(0, 0));
    m.menu_seen(1000, MenuAt::Other, None, 720.0, Vec::new);
    assert!(m.menu_slide.is_none() && m.menu_fade.is_none() && m.menu_rows.is_none());
    m.menu_seen(2000, page(1, 0), spot(0, 0), 720.0, Vec::new);
    assert!(m.menu_slide.is_none() && m.menu_fade.is_none() && m.menu_rows.is_none());
}

#[test]
fn a_movement_is_timed_from_the_frame_that_first_shows_it() {
    let mut m = seen_on(page(1, 0), spot(0, 0));
    m.menu_seen(1000, page(1, 0), spot(1, 0), 720.0, Vec::new);
    m.frame(1100);
    m.frame(1200);
    assert_eq!(m.menu_rows.unwrap().start, 1200);
}

#[test]
fn a_box_with_smoothed_corners_leaves_its_corner_pixel_bare_and_fills_the_rest() {
    let mut out = Vec::new();
    rounded_box(&mut out, (16.0, 10.0, 100.0, 36.0), 4.0, [0x2a, 0x2b, 0x34]);
    // What each pixel of the box gets: the strongest layer over it, summed as coverage.
    let mut cover = vec![0.0f32; 100 * 36];
    for d in &out {
        let Draw::Rect { x, y, w, h, colour } = *d else {
            panic!("{d:?}");
        };
        assert_eq!(x.fract() + y.fract() + w.fract() + h.fract(), 0.0, "{d:?}");
        for yy in y as usize..(y + h) as usize {
            for xx in x as usize..(x + w) as usize {
                let c = &mut cover[(yy - 10) * 100 + xx - 16];
                *c = *c + colour[3] * (1.0 - *c);
            }
        }
    }
    let at = |x: usize, y: usize| cover[y * 100 + x];
    for (x, y) in [(0, 0), (99, 0), (0, 35), (99, 35)] {
        assert_eq!(at(x, y), 0.0, "the corner pixel at {x},{y} is filled");
    }
    for (x, y) in [
        (3, 3),
        (96, 3),
        (3, 32),
        (96, 32),
        (50, 0),
        (50, 35),
        (0, 18),
    ] {
        assert!(at(x, y) > 0.99, "{x},{y} is not filled: {}", at(x, y));
    }
    let edge = at(1, 0);
    assert!(edge > 0.0 && edge < 1.0, "the edge is not smoothed: {edge}");
    assert_eq!(at(0, 1), edge, "the corner is not the same turned about");
    assert_eq!(at(98, 0), edge);
}

#[test]
fn a_texture_is_cut_to_the_box_it_may_show_in() {
    let tex = TexId::from_raw(3);
    let d = Draw::Tex {
        x: -20.0,
        y: 10.0,
        w: 100.0,
        h: 20.0,
        tex,
        alpha: 0.5,
    };
    assert_eq!(
        clipped(d, (0.0, 0.0, 60.0, 100.0)),
        Some(Draw::Part {
            x: 0.0,
            y: 10.0,
            w: 60.0,
            h: 20.0,
            tex,
            alpha: 0.5,
            uv: [0.2, 0.0, 0.6, 1.0],
        })
    );
    assert_eq!(clipped(d, (200.0, 0.0, 60.0, 100.0)), None);
    let whole = Draw::Tex {
        x: 5.0,
        y: 5.0,
        w: 10.0,
        h: 10.0,
        tex,
        alpha: 1.0,
    };
    assert_eq!(clipped(whole, (0.0, 0.0, 720.0, 480.0)), Some(whole));
}

#[cfg(target_os = "macos")]
mod frames {
    use super::common::{app_playing_in, clocked, tmp_root_with_carts};
    use slot::frontend::Frontend;
    use slot::wifi::{Fake, Wifi};
    use slot_gfx::{Compositor, Draw, HeadlessSurface};
    use slot_input::{Action, Btn};
    use slot_power::SimPlatform;
    use slot_ui::{quick_row_top, QuickRow};

    const HAND: [u8; 3] = [0x2A, 0x2B, 0x34];
    const GROUND: [u8; 3] = [0x0D, 0x0F, 0x16];
    const BOX_H: usize = 36;

    struct Rig {
        _d: tempfile::TempDir,
        f: Frontend,
        c: Compositor,
        _s: HeadlessSurface,
    }

    fn rig(panel: (u32, u32)) -> Option<Rig> {
        std::env::set_var("SLOT_NO_HOME", "1");
        let s = HeadlessSurface::new().ok()?;
        let mut c = Compositor::new(&s).ok()?;
        let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
        clocked(d.path());
        std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
        let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
        f.upload_faces(&mut c);
        f.app_mut().set_wifi(Wifi::inline(Box::new(Fake::demo())));
        f.app_mut().set_panel(panel);
        c.fit(panel);
        let mut r = Rig { _d: d, f, c, _s: s };
        r.settle();
        Some(r)
    }

    impl Rig {
        fn press(&mut self, btn: Btn) {
            self.f.app_mut().apply(Action::GbaDown(btn));
            self.f.app_mut().apply(Action::GbaUp(btn));
        }

        /// Runs the clock on by `ms` and draws a frame.
        fn frame(&mut self, ms: f32) -> Vec<u8> {
            self.f.app_mut().update(ms / 1000.0);
            self.f.compose(&mut self.c);
            self.c.read_frame()
        }

        fn settle(&mut self) -> Vec<u8> {
            for _ in 0..6 {
                self.frame(100.0);
            }
            self.frame(100.0)
        }

        /// A movement just begun is timed from the frame that first shows it: show it, then let `ms` pass.
        fn after(&mut self, ms: f32) -> Vec<u8> {
            for _ in 0..3 {
                self.frame(0.0);
            }
            self.frame(ms)
        }

        fn width(&self) -> usize {
            self.c.frame_size().0 as usize
        }

        fn px(&self, frame: &[u8], x: usize, y: usize) -> [u8; 3] {
            let o = (y * self.width() + x) * 4;
            [frame[o], frame[o + 1], frame[o + 2]]
        }

        fn keep(&self, frame: &[u8], name: &str) {
            let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
                return;
            };
            let (w, h) = self.c.frame_size();
            let file = std::fs::File::create(format!("{dir}/menu-{name}-{w}.png")).unwrap();
            let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let opaque: Vec<u8> = frame
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2], 0xFF])
                .collect();
            e.write_header().unwrap().write_image_data(&opaque).unwrap();
        }

        /// The top of the box round the row in hand in the quick menu.
        fn box_top(&self) -> usize {
            let row = self.f.app().quick_menu().expect("the menu is not open");
            quick_row_top(self.f.app().canvas(), row, &self.f.app().hidden_rows()) as usize
        }
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1)
    }

    fn corners(r: &Rig, frame: &[u8], top: usize, what: &str) {
        let (x0, x1) = (16, r.width() - 16);
        for (x, y) in [
            (x0, top),
            (x1 - 1, top),
            (x0, top + BOX_H - 1),
            (x1 - 1, top + BOX_H - 1),
        ] {
            assert_eq!(
                r.px(frame, x, y),
                GROUND,
                "{what}: the corner at {x},{y} is filled"
            );
        }
        for (x, y) in [
            (x0 + 3, top + 3),
            (x1 - 4, top + 3),
            (x0 + 3, top + BOX_H - 4),
            (x1 - 4, top + BOX_H - 4),
            (x0 + 30, top),
            (x0 + 30, top + BOX_H - 1),
            (x0, top + 18),
        ] {
            assert!(
                near(r.px(frame, x, y), HAND),
                "{what}: {x},{y} is {:?}, not the fill",
                r.px(frame, x, y)
            );
        }
        assert_eq!(
            r.px(frame, x0 + 30, top - 1),
            GROUND,
            "{what}: above the box"
        );
        assert_eq!(
            r.px(frame, x0 + 30, top + BOX_H),
            GROUND,
            "{what}: below the box"
        );
    }

    #[test]
    fn the_row_in_hand_has_rounded_corners_at_every_width() {
        for panel in [(720, 480), (640, 480)] {
            let Some(mut r) = rig(panel) else {
                return;
            };
            r.f.app_mut().apply(Action::QuickMenu);
            let px = r.settle();
            r.keep(&px, "settled");
            let top = r.box_top();
            corners(&r, &px, top, &format!("{panel:?}"));
            // Another page, so a box at another row is round too.
            r.press(Btn::Down);
            r.press(Btn::A);
            let px = r.settle();
            let top = r.box_top();
            corners(&r, &px, top, &format!("{panel:?} on a page"));
        }
    }

    #[test]
    fn a_settled_menu_is_drawn_whole_with_nothing_laid_over_it() {
        let Some(mut r) = rig((720, 480)) else {
            return;
        };
        r.f.app_mut().apply(Action::QuickMenu);
        r.settle();
        let mut draws = Vec::new();
        r.f.app().draw(&mut draws);
        assert!(
            !draws.iter().any(|d| matches!(d, Draw::Part { .. })),
            "something is cut out of the settled menu"
        );
        assert!(
            draws
                .iter()
                .all(|d| !matches!(d, Draw::Tex { alpha, .. } if *alpha < 1.0)),
            "something is faint in the settled menu"
        );
    }

    #[test]
    fn the_box_glides_between_rows_and_a_held_press_goes_on_from_where_it_is() {
        let Some(mut r) = rig((720, 480)) else {
            return;
        };
        r.f.app_mut().apply(Action::QuickMenu);
        r.settle();
        let first = r.box_top();
        r.press(Btn::Down);
        let start = r.frame(0.0);
        assert!(
            near(r.px(&start, 400, first + 4), HAND),
            "the box left before it moved"
        );
        let mid = r.after(30.0);
        r.keep(&mid, "move-mid");
        assert_eq!(
            r.px(&mid, 400, first + 2),
            GROUND,
            "the box did not leave the first row"
        );
        assert!(
            near(r.px(&mid, 400, first + 50), HAND),
            "the box is not on its way"
        );
        assert_eq!(
            r.px(&mid, 400, first + 38 + BOX_H + 2),
            GROUND,
            "the box got to the second row at once"
        );
        // Another press at once sets off from there, and the box ends on the third row.
        r.press(Btn::Down);
        r.frame(10.0);
        let after = r.settle();
        let third = r.box_top();
        assert_eq!(third, first + 2 * 38);
        assert!(near(r.px(&after, 400, third + 4), HAND));
        assert_eq!(r.px(&after, 400, first + 4), GROUND);
        corners(&r, &after, third, "settled after two presses");
    }

    #[test]
    fn a_page_slides_in_from_the_right_and_back_out_to_the_right() {
        let Some(mut r) = rig((720, 480)) else {
            return;
        };
        r.f.app_mut().apply(Action::QuickMenu);
        let main = r.settle();
        r.press(Btn::Down);
        let main_top = r.box_top();
        r.settle();
        let bar = r.px(&main, 300, 480 - 12);
        r.press(Btn::A);
        let page_top = r.box_top();
        let mid = r.after(40.0);
        r.keep(&mid, "slide-mid");
        // The new page's box is on its way in from the right; the old one is on its way out to the left.
        assert!(
            near(r.px(&mid, 600, page_top + 4), HAND),
            "the new page is not coming in from the right"
        );
        assert_eq!(
            r.px(&mid, 40, page_top + 4),
            GROUND,
            "the new page is already at its place"
        );
        assert!(
            near(r.px(&mid, 100, main_top + 4), HAND),
            "the old page did not leave to the left"
        );
        assert_eq!(r.px(&mid, 300, 480 - 12), bar, "the status bar moved");
        let done = r.settle();
        assert!(near(r.px(&done, 40, page_top + 4), HAND));
        // Back: the page before comes from the left, so its box has not reached the right edge yet.
        r.press(Btn::B);
        let mid = r.after(40.0);
        r.keep(&mid, "slide-back-mid");
        assert_eq!(
            r.px(&mid, 650, main_top + 4),
            GROUND,
            "the page before did not come in from the left"
        );
        assert!(near(r.px(&mid, 300, main_top + 4), HAND));
        let done = r.settle();
        assert!(near(r.px(&done, 650, main_top + 4), HAND));
    }

    #[test]
    fn the_rows_fade_in_as_the_menu_opens_and_out_as_it_closes() {
        let Some(mut r) = rig((720, 480)) else {
            return;
        };
        r.f.app_mut().apply(Action::QuickMenu);
        let top = r.box_top();
        let mid = r.after(30.0);
        r.keep(&mid, "open-mid");
        let p = r.px(&mid, 40, top + 4);
        assert!(
            p != HAND && p != GROUND && p[0] > GROUND[0],
            "the box is not part-way in: {p:?}"
        );
        let done = r.settle();
        assert!(near(r.px(&done, 40, top + 4), HAND));
        // Closing leaves the rows fading over the shelf for a moment, then nothing.
        r.f.app_mut().apply(Action::QuickMenu);
        assert!(r.f.app().quick_menu().is_none(), "the menu did not close");
        r.frame(0.0);
        let mut draws = Vec::new();
        r.f.app().draw(&mut draws);
        let faint = |d: &[Draw]| {
            d.iter()
                .any(|d| matches!(d, Draw::Tex { alpha, .. } if *alpha > 0.0 && *alpha < 1.0))
        };
        r.frame(0.0);
        r.frame(0.0);
        r.frame(30.0);
        draws.clear();
        r.f.app().draw(&mut draws);
        assert!(
            faint(&draws),
            "the rows did not fade out: {:?}",
            &draws[draws.len().saturating_sub(8)..]
        );
        r.settle();
        draws.clear();
        r.f.app().draw(&mut draws);
        assert!(
            !faint(&draws),
            "rows are still fading after the menu closed"
        );
    }

    fn open_networks(r: &mut Rig) {
        r.f.app_mut().wifi_send(slot::wifi::Cmd::Join {
            ssid: "Home".into(),
            password: "password".into(),
            hidden: false,
        });
        for _ in 0..4 {
            let t = r.f.app().now();
            r.f.app_mut().tick_ms(t + 1_000);
        }
        assert!(r.f.app().wifi_up());
        r.f.app_mut().apply(Action::QuickMenu);
        for row in [QuickRow::System, QuickRow::Wifi, QuickRow::Networks] {
            for _ in 0..12 {
                if r.f.app().quick_menu() == Some(row) {
                    break;
                }
                r.press(Btn::Down);
            }
            assert_eq!(r.f.app().quick_menu(), Some(row));
            if row != QuickRow::Networks {
                r.press(Btn::A);
            }
        }
        r.press(Btn::A);
        r.settle();
    }

    fn net_top(r: &Rig) -> usize {
        let s = r.f.app().network_screen().expect("no network screen");
        let count = s.lines.len() + s.message.is_some() as usize;
        slot_ui::net_row_top(r.f.app().canvas(), count, s.selected, s.selected) as usize
    }

    #[test]
    fn the_networks_list_and_a_network_page_have_round_boxes_that_glide_and_slide() {
        for panel in [(720, 480), (640, 480)] {
            let Some(mut r) = rig(panel) else {
                return;
            };
            open_networks(&mut r);
            let px = r.settle();
            r.keep(&px, "networks-settled");
            let top = net_top(&r);
            corners(&r, &px, top, &format!("{panel:?} networks"));
            r.press(Btn::Down);
            let mid = r.after(30.0);
            r.keep(&mid, "networks-move-mid");
            assert_eq!(
                r.px(&mid, 400, top + 2),
                GROUND,
                "{panel:?}: the box did not leave the first network"
            );
            assert!(
                near(r.px(&mid, 400, top + 50), HAND),
                "{panel:?}: the box is not on its way"
            );
            let px = r.settle();
            let next = net_top(&r);
            assert!(next > top);
            corners(&r, &px, next, &format!("{panel:?} second network"));
            // A saved network opens its page, which slides in from the right.
            r.press(Btn::Up);
            r.settle();
            r.press(Btn::A);
            assert!(
                matches!(r.f.app().phase(), slot::app::Phase::NetworkPage { .. }),
                "{:?}",
                r.f.app().phase()
            );
            let mid = r.after(40.0);
            r.keep(&mid, "networks-page-mid");
            let page_top = net_top(&r);
            assert!(
                near(r.px(&mid, r.width() - 80, page_top + 4), HAND),
                "{panel:?}: the network page is not coming in from the right"
            );
            let px = r.settle();
            corners(&r, &px, page_top, &format!("{panel:?} network page"));
        }
    }

    #[test]
    fn the_menu_over_a_game_draws_a_round_box_and_moves_it() {
        let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
        let mut a = app_playing_in(d.path(), "Emerald");
        fake_faces(&mut a);
        for _ in 0..40 {
            a.update(0.1);
        }
        a.apply(Action::QuickMenu);
        for _ in 0..5 {
            a.update(0.1);
        }
        let fill = |a: &slot::app::App| {
            let mut draws = Vec::new();
            a.draw(&mut draws);
            draws
                .iter()
                .filter_map(|d| match d {
                    Draw::Rect {
                        x, y, w, colour, ..
                    } if (colour[0] - 0x2a as f32 / 255.0).abs() < 0.001
                        && (colour[1] - 0x2b as f32 / 255.0).abs() < 0.001 =>
                    {
                        Some((*x, *y, *w, colour[3]))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let still = fill(&a);
        assert!(
            still.len() > 8,
            "the box is not drawn as a smoothed box: {still:?}"
        );
        let top = still.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        assert!(
            still.iter().any(|b| b.3 < 1.0),
            "no corner of the box is smoothed"
        );
        a.apply(Action::GbaDown(Btn::Down));
        a.apply(Action::GbaUp(Btn::Down));
        for _ in 0..3 {
            a.update(0.0);
        }
        a.update(0.03);
        let moving = fill(&a);
        let now = moving.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        assert!(now > top && now < top + 38.0, "{top} -> {now}");
        for _ in 0..5 {
            a.update(0.1);
        }
        let settled = fill(&a);
        let end = settled.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        assert_eq!(end, top + 38.0);
    }

    fn fake_faces(a: &mut slot::app::App) {
        use slot_ui::{QuickMenuFaces, TexId};
        let id = TexId::from_raw;
        let legend = [
            (id(400), 70),
            (id(401), 110),
            (id(402), 80),
            (id(403), 90),
            (id(404), 85),
            (id(405), 75),
            (id(406), 95),
            (id(407), 90),
        ];
        a.set_quick_menu_faces(QuickMenuFaces {
            labels: (0..QuickRow::ALL.len())
                .map(|i| [(id(100 + i), 80, 28), (id(130 + i), 80, 28)])
                .collect(),
            pointer: (id(700), 16, 28),
            values: Vec::new(),
            legend,
            legend_light: legend,
            descriptions: [(id(500), 100, 20), (id(501), 100, 20)],
        });
    }
}
