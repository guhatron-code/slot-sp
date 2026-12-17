#![cfg_attr(feature = "geist", allow(unused_imports, dead_code))]
use slot_ui::{grid_cell, grid_rows_shown, Canvas, ShotMode, ShotViewer, SHOT_HINTS};

const C720: Canvas = Canvas { w: 720.0, h: 480.0 };

fn viewer(n: usize) -> ShotViewer {
    ShotViewer::new(
        (0..n)
            .map(|i| {
                let stamp = format!("2026-10-22_17-30-{:02}", 59 - i);
                slot_store::ShotEntry {
                    path: format!("{stamp}.png").into(),
                    stamp,
                }
            })
            .collect(),
    )
}

#[test]
fn opens_in_the_grid_on_the_newest() {
    let v = viewer(7);
    assert_eq!(v.mode(), ShotMode::Grid);
    assert_eq!(v.index, 0);
    assert_eq!(v.top_row(), 0);
}

#[test]
fn right_at_a_row_end_goes_to_the_next_row_start() {
    let mut v = viewer(7);
    for _ in 0..3 {
        v.grid_move(1, 0, C720);
    }
    assert_eq!(v.index, 3);
}

#[test]
fn left_and_right_stop_at_the_ends() {
    let mut v = viewer(4);
    v.grid_move(-1, 0, C720);
    assert_eq!(v.index, 0);
    for _ in 0..9 {
        v.grid_move(1, 0, C720);
    }
    assert_eq!(v.index, 3);
}

#[test]
fn up_on_the_top_row_and_down_on_the_bottom_row_do_nothing() {
    let mut v = viewer(5);
    v.grid_move(0, -1, C720);
    assert_eq!(v.index, 0);
    v.index = 4;
    v.grid_move(0, 1, C720);
    assert_eq!(v.index, 4);
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn down_onto_a_shorter_last_row_lands_on_its_last_shot() {
    let mut v = viewer(4);
    v.index = 2;
    v.grid_move(0, 1, C720);
    assert_eq!(v.index, 3);
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn the_grid_scrolls_a_row_at_a_time_to_keep_the_box_shown() {
    let mut v = viewer(12);
    for _ in 0..2 {
        v.grid_move(0, 1, C720);
    }
    assert_eq!(v.top_row(), 1);
    v.grid_move(0, -1, C720);
    assert_eq!(v.top_row(), 1);
    v.grid_move(0, -1, C720);
    assert_eq!(v.top_row(), 0);
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn deleting_at_the_bottom_keeps_the_box_and_scroll_valid() {
    let mut v = viewer(7);
    for _ in 0..2 {
        v.grid_move(0, 1, C720);
    }
    assert_eq!((v.index, v.top_row()), (6, 1));
    v.remove_selected(C720);
    assert_eq!(v.index, 5);
    assert_eq!(v.top_row(), 0);
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn a_opens_full_and_back_returns_to_the_same_shot() {
    let mut v = viewer(9);
    v.index = 7;
    v.open();
    assert_eq!(v.mode(), ShotMode::Full);
    v.step(-1);
    v.to_grid(C720);
    assert_eq!(v.mode(), ShotMode::Grid);
    assert_eq!(v.index, 6);
    assert!(v.top_row() <= 2 && 2 < v.top_row() + 2, "{}", v.top_row());
}

#[test]
fn full_screen_steps_stop_at_either_end() {
    let mut v = viewer(2);
    v.open();
    v.step(-1);
    assert_eq!(v.index, 0);
    v.step(1);
    v.step(1);
    assert_eq!(v.index, 1);
}

#[test]
fn the_count_is_one_based() {
    let mut v = viewer(22);
    v.index = 1;
    assert_eq!(v.count_text(), "2 of 22");
}

fn labels(v: &ShotViewer) -> Vec<&'static str> {
    v.legend().iter().map(|&i| SHOT_HINTS[i].1).collect()
}

#[test]
fn each_mode_has_its_legend() {
    let mut v = viewer(2);
    assert_eq!(labels(&v), ["View", "Back", "Delete", "Multi"]);
    v.open();
    assert_eq!(labels(&v), ["Zoom", "Back", "Delete"]);
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn the_grid_cell_matches_the_mockup() {
    let (w, h) = grid_cell(C720);
    assert!(
        (w - 218.67).abs() < 0.01 && (h - 145.78).abs() < 0.01,
        "{w} {h}"
    );
    let c640 = Canvas { w: 640.0, h: 480.0 };
    assert_eq!(grid_cell(c640), (192.0, 128.0));
    assert_eq!(grid_rows_shown(C720), 2);
    assert_eq!(grid_rows_shown(c640), 2);
}

fn full_of(n: usize, w: u32, h: u32) -> ShotViewer {
    let mut v = viewer(n);
    v.open();
    v.set_face(Some((slot_ui::TexId::from_raw(5), w, h)));
    v
}

fn full(w: u32, h: u32) -> ShotViewer {
    full_of(1, w, h)
}

#[test]
fn zoom_steps_one_to_four_and_back() {
    let mut v = full(720, 480);
    for z in [2, 3, 4, 4] {
        v.zoom_in(C720);
        assert_eq!(v.zoom(), z);
    }
    assert_eq!(v.mode(), ShotMode::Zoomed);
    for z in [3, 2, 1] {
        v.zoom_out(C720);
        assert_eq!(v.zoom(), z);
    }
    assert_eq!(v.mode(), ShotMode::Full);
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn zoom_keeps_the_centre() {
    let mut v = full(720, 480);
    v.zoom_in(C720);
    assert_eq!(v.shot_rect(C720), Some((-360.0, -240.0, 1440.0, 960.0)));
}

#[test]
fn no_zoom_before_the_shot_has_decoded() {
    let mut v = viewer(1);
    v.open();
    v.zoom_in(C720);
    assert_eq!(v.zoom(), 1);
    assert_eq!(v.mode(), ShotMode::Full);
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn a_tap_pans_a_short_step_and_stops_at_the_edge() {
    let mut v = full(720, 480);
    v.zoom_in(C720);
    v.pan_tap(-1, 0, C720);
    assert_eq!(v.shot_rect(C720).unwrap().0, -336.0);
    for _ in 0..40 {
        v.pan_tap(-1, 0, C720);
    }
    assert_eq!(v.shot_rect(C720).unwrap().0, 0.0);
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn holding_pans_a_panel_width_a_second() {
    let mut v = full(720, 480);
    v.zoom_in(C720);
    v.zoom_in(C720);
    v.pan_hold(1, 0, true);
    v.tick(1000, C720);
    v.tick(1250, C720);
    let x = v.shot_rect(C720).unwrap().0;
    assert!((x - (-720.0 - 180.0)).abs() < 0.5, "{x}");
    v.pan_hold(1, 0, false);
    v.tick(2000, C720);
    assert_eq!(v.shot_rect(C720).unwrap().0, x);
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn a_narrower_shot_stays_centred_on_its_bar_axis() {
    let mut v = full(640, 480);
    v.zoom_in(C720);
    let (x, _, w, _) = v.shot_rect(C720).unwrap();
    assert_eq!(w, 1280.0);
    v.pan_tap(-1, 0, C720);
    assert_eq!(v.shot_rect(C720).unwrap().0, (x + 24.0).min(0.0));
    let mut v = full(640, 480);
    assert_eq!(v.shot_rect(C720), Some((40.0, 0.0, 640.0, 480.0)));
    v.pan_tap(-1, 0, C720);
    assert_eq!(v.shot_rect(C720).unwrap().0, 40.0);
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn the_view_fraction_follows_the_zoom() {
    let mut v = full(720, 480);
    assert_eq!(v.view_frac(C720), Some((0.0, 0.0, 1.0, 1.0)));
    v.zoom_in(C720);
    assert_eq!(v.view_frac(C720), Some((0.25, 0.25, 0.5, 0.5)));
}

#[test]
fn stepping_resets_the_zoom() {
    let mut v = full_of(3, 720, 480);
    v.zoom_in(C720);
    v.zoom_out(C720);
    v.zoom_in(C720);
    v.step(1);
    assert_eq!(v.zoom(), 1);
    assert_eq!(v.mode(), ShotMode::Full);
}

use slot_ui::{thumbnail, Draw, Gauge, Printed, TexId};

fn drawn(v: &ShotViewer, canvas: Canvas) -> Vec<Draw> {
    let mut out = Vec::new();
    v.draw(canvas, Gauge::default(), None, Printed::default(), &mut out);
    out
}

fn tex_at(out: &[Draw], tex: TexId) -> Option<(f32, f32, f32, f32)> {
    out.iter().find_map(|d| match *d {
        Draw::Tex {
            x, y, w, h, tex: t, ..
        } if t == tex => Some((x, y, w, h)),
        _ => None,
    })
}

fn near(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.5
        && (a.1 - b.1).abs() < 0.5
        && (a.2 - b.2).abs() < 0.5
        && (a.3 - b.3).abs() < 0.5
}

fn thumbed(n: usize) -> ShotViewer {
    let mut v = viewer(n);
    for i in 0..n {
        let path = v.entries[i].path.clone();
        v.set_thumb(&path, Some((TexId::from_raw(100 + i), 218, 145)));
    }
    v
}

fn white_rects(out: &[Draw]) -> Vec<(f32, f32, f32, f32)> {
    out.iter()
        .filter_map(|d| match *d {
            Draw::Rect {
                x,
                y,
                w,
                h,
                colour: [1.0, 1.0, 1.0, 1.0],
            } => Some((x, y, w, h)),
            _ => None,
        })
        .collect()
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn grid_cells_sit_where_the_mockup_has_them() {
    let v = thumbed(7);
    let out = drawn(&v, C720);
    let (cw, ch) = grid_cell(C720);
    let at = |i: usize| tex_at(&out, TexId::from_raw(100 + i)).expect("thumb not drawn");
    let (x, y, w, h) = at(0);
    assert!((x + w / 2.0 - (16.0 + cw / 2.0)).abs() < 0.5, "{x} {w}");
    assert!((y + h / 2.0 - (56.0 + ch / 2.0)).abs() < 0.5, "{y} {h}");
    let (x, y, w, h) = at(4);
    assert!((x + w / 2.0 - (32.0 + cw * 1.5)).abs() < 0.5, "{x}");
    assert!((y + h / 2.0 - (72.0 + ch * 1.5)).abs() < 0.5, "{y}");
    let (.., w, h) = at(0);
    assert!(
        w <= cw + 0.01 && h <= ch + 0.01 && (w - 218.0).abs() < 1.0,
        "{w} {h}"
    );
}

#[cfg(not(feature = "geist"))]
// Geist draws a 2 px ink ring in place of the white outline.
#[test]
fn the_selected_cell_has_a_white_outline() {
    let mut v = thumbed(4);
    v.index = 1;
    let out = drawn(&v, C720);
    let (cw, ch) = grid_cell(C720);
    let cell_x = 32.0 + cw;
    let rects = white_rects(&out);
    assert_eq!(rects.len(), 4, "{rects:?}");
    let left = rects.iter().map(|r| r.0).fold(f32::MAX, f32::min);
    let right = rects.iter().map(|r| r.0 + r.2).fold(f32::MIN, f32::max);
    let top = rects.iter().map(|r| r.1).fold(f32::MAX, f32::min);
    let bottom = rects.iter().map(|r| r.1 + r.3).fold(f32::MIN, f32::max);
    assert!(near(
        (left, top, right, bottom),
        (cell_x - 5.0, 51.0, cell_x + cw + 5.0, 56.0 + ch + 5.0)
    ));
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn the_scrolled_grid_starts_at_top_row() {
    let mut v = thumbed(12);
    v.grid_move(0, 1, C720);
    v.grid_move(0, 1, C720);
    let out = drawn(&v, C720);
    let (_, ch) = grid_cell(C720);
    let (_, y, _, h) = tex_at(&out, TexId::from_raw(103)).expect("row 1 not drawn");
    assert!((y + h / 2.0 - (56.0 + ch / 2.0)).abs() < 0.5, "{y}");
    assert!(
        tex_at(&out, TexId::from_raw(100)).is_none(),
        "row 0 still drawn"
    );
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn a_wider_shot_is_fitted_with_bars() {
    let c640 = Canvas { w: 640.0, h: 480.0 };
    let tex = TexId::from_raw(5);
    let mut v = viewer(1);
    v.open();
    v.set_face(Some((tex, 720, 480)));
    assert!(near(
        tex_at(&drawn(&v, c640), tex).unwrap(),
        (0.0, 26.67, 640.0, 426.67)
    ));
    v.set_face(Some((tex, 640, 480)));
    assert!(near(
        tex_at(&drawn(&v, c640), tex).unwrap(),
        (0.0, 0.0, 640.0, 480.0)
    ));
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn before_the_shot_decodes_full_screen_shows_its_thumb() {
    let mut v = viewer(1);
    let path = v.entries[0].path.clone();
    v.set_thumb(&path, Some((TexId::from_raw(9), 216, 144)));
    v.open();
    assert!(near(
        tex_at(&drawn(&v, C720), TexId::from_raw(9)).unwrap(),
        (0.0, 0.0, 720.0, 480.0)
    ));
}

#[cfg(not(feature = "geist"))]
// Geist keeps the count off the bar and puts the position box on the picture.
#[test]
fn zoomed_shows_the_position_box_not_the_count() {
    let mut v = full(720, 480);
    v.set_count_face(Some((TexId::from_raw(11), 90)));
    let out = drawn(&v, C720);
    let (x, ..) = tex_at(&out, TexId::from_raw(11)).expect("no count in full screen");
    assert!((x + 90.0 - 704.0).abs() < 0.5, "{x}");
    v.zoom_in(C720);
    let out = drawn(&v, C720);
    assert!(tex_at(&out, TexId::from_raw(11)).is_none());
    let boxed = out.iter().any(|d| matches!(*d, Draw::Rect { x, w, h, .. } if (x - 656.0).abs() < 0.5 && w == 48.0 && h == 32.0));
    assert!(boxed, "no 48x32 position box at x 656");
}

#[test]
fn the_zoomed_legend_drops_zoom_at_four() {
    let mut v = full(720, 480);
    v.zoom_in(C720);
    assert_eq!(labels(&v), ["Pan", "Zoom", "Zoom Out"]);
    v.zoom_in(C720);
    v.zoom_in(C720);
    assert_eq!(labels(&v), ["Pan", "Zoom Out"]);
}

#[test]
fn thumbnail_fits_whole_and_averages() {
    let px = [255u8, 0, 0, 255, 0, 0, 255, 255].repeat(2);
    let (t, w, h) = thumbnail(&px, 2, 2, 1, 1);
    assert_eq!((w, h), (1, 1));
    assert_eq!(&t[..3], &[128, 0, 128]);
    let (_, w, h) = thumbnail(&vec![0; 720 * 480 * 4], 720, 480, 218, 145);
    assert_eq!((w, h), (217, 145));
    let (_, w, h) = thumbnail(&[0; 4 * 4 * 4], 4, 4, 218, 145);
    assert_eq!((w, h), (4, 4));
}

#[test]
fn the_pan_hint_is_drawn_at_its_arrows_width() {
    let mut v = full(720, 480);
    v.set_hint_faces((0..9).map(|i| TexId::from_raw(200 + i)).collect());
    v.zoom_in(C720);
    let out = drawn(&v, C720);
    let (.., w, _) = tex_at(&out, TexId::from_raw(204)).expect("no pan hint");
    assert_eq!(w, slot_ui::pad_hint_width("Pan") as f32);
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn rolling_between_two_held_directions_keeps_panning() {
    let mut v = full(720, 480);
    v.zoom_in(C720);
    v.zoom_in(C720);
    v.pan_hold(1, 0, true);
    v.pan_hold(0, -1, true);
    v.pan_hold(0, -1, false);
    v.tick(1000, C720);
    v.tick(1100, C720);
    let x = v.shot_rect(C720).unwrap().0;
    assert!(x < -720.0, "the right pan stopped: {x}");
}

#[cfg(not(feature = "geist"))]
// Geist fits the shot above the status bar, not the whole screen.
#[test]
fn holding_vertically_crosses_the_panel_height_in_a_second() {
    let mut v = full(720, 480);
    v.zoom_in(C720);
    v.zoom_in(C720);
    v.pan_hold(0, 1, true);
    v.tick(1000, C720);
    v.tick(1250, C720);
    let y = v.shot_rect(C720).unwrap().1;
    assert!((y - (-480.0 - 120.0)).abs() < 0.5, "{y}");
}

#[test]
fn select_toggles_multi_select_in_the_grid_only() {
    let mut v = viewer(5);
    v.toggle_selecting();
    assert!(v.selecting());
    v.toggle_selecting();
    assert!(!v.selecting());
    v.open();
    v.toggle_selecting();
    assert!(!v.selecting());
}

#[test]
fn a_ticks_and_unticks_and_the_count_says_how_many() {
    let mut v = viewer(5);
    v.toggle_selecting();
    v.tick_selected();
    v.grid_move(1, 0, C720);
    v.tick_selected();
    assert_eq!(v.ticked_count(), 2);
    assert_eq!(v.count_text(), "2 selected");
    v.tick_selected();
    assert_eq!(v.ticked_count(), 1);
    assert!(v.is_ticked(0) && !v.is_ticked(1));
}

#[test]
fn leaving_multi_select_clears_the_ticks() {
    let mut v = viewer(3);
    v.toggle_selecting();
    v.tick_selected();
    v.toggle_selecting();
    assert_eq!(v.ticked_count(), 0);
    assert_eq!(v.count_text(), "1 of 3");
}

#[test]
fn removing_the_ticked_keeps_the_rest_and_leaves_multi_select() {
    let mut v = viewer(7);
    let keep: Vec<String> = [0, 2, 3, 6]
        .iter()
        .map(|&i| v.entries[i].stamp.clone())
        .collect();
    v.toggle_selecting();
    for i in [1, 4, 5] {
        v.index = i;
        v.tick_selected();
    }
    let gone = v.remove_ticked(C720);
    assert_eq!(gone.len(), 3);
    assert_eq!(
        v.entries
            .iter()
            .map(|e| e.stamp.clone())
            .collect::<Vec<_>>(),
        keep
    );
    assert!(!v.selecting());
    assert_eq!(v.index, 1);
    assert_eq!(v.ticked_count(), 0);
}

#[test]
fn the_multi_select_legend() {
    let mut v = viewer(3);
    assert_eq!(labels(&v), ["View", "Back", "Delete", "Multi"]);
    v.toggle_selecting();
    assert_eq!(labels(&v), ["Tick", "Delete", "Done"]);
}

#[test]
fn ticked_cells_wear_the_tick_badge() {
    let mut v = thumbed(4);
    v.set_tick_face(Some((TexId::from_raw(77), 20, 20)));
    v.toggle_selecting();
    v.grid_move(1, 0, C720);
    v.tick_selected();
    let out = drawn(&v, C720);
    let badges: Vec<_> = out
        .iter()
        .filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == TexId::from_raw(77)))
        .collect();
    assert_eq!(badges.len(), 1);
    let (x, y, ..) = tex_at(&out, TexId::from_raw(77)).unwrap();
    let (cw, _) = grid_cell(C720);
    assert!(
        x > 32.0 + cw && x < 32.0 + 2.0 * cw && (56.0..90.0).contains(&y),
        "{x} {y}"
    );
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn the_thumb_window_is_the_visible_rows_and_one_either_side() {
    let mut v = viewer(30);
    assert_eq!(v.thumb_window(C720), 0..12);
    for _ in 0..5 {
        v.grid_move(0, 1, C720);
    }
    assert_eq!(v.top_row(), 4);
    assert_eq!(v.thumb_window(C720), 9..24);
    let v = viewer(4);
    assert_eq!(v.thumb_window(C720), 0..4);
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn thumbs_load_on_screen_rows_first() {
    let mut v = viewer(30);
    for _ in 0..5 {
        v.grid_move(0, 1, C720);
    }
    let order = v.thumb_order(C720);
    assert_eq!(order.len(), 15);
    assert_eq!(&order[..9], &[12, 13, 14, 15, 16, 17, 18, 19, 20]);
    let mut rest = order[9..].to_vec();
    rest.sort();
    assert_eq!(rest, [9, 10, 11, 21, 22, 23]);
}

#[test]
fn thumbs_follow_their_shots_through_a_mass_delete() {
    let mut v = thumbed(6);
    v.toggle_selecting();
    for i in [0, 2, 4] {
        v.index = i;
        v.tick_selected();
    }
    v.remove_ticked(C720);
    let kept: Vec<_> = (0..3).map(|i| v.thumb(i).map(|t| t.0)).collect();
    assert_eq!(kept, [101, 103, 105].map(|i| Some(TexId::from_raw(i))));
}

#[cfg(not(feature = "geist"))]
// Geist lays the grid out in four columns of its own size.
#[test]
fn deleting_uses_the_panel_it_is_given_to_scroll() {
    let tall = Canvas { w: 720.0, h: 960.0 };
    let mut v = viewer(30);
    v.index = 21;
    v.remove_selected(tall);
    assert_eq!(v.top_row(), 7 + 1 - grid_rows_shown(tall));
}

#[cfg(feature = "geist")]
mod geist {
    use super::*;
    use slot_ui::{footer_y, HINT_GAP};

    const BAR_H: f32 = 32.0;

    const INK: [f32; 4] = [246.0 / 255.0, 244.0 / 255.0, 239.0 / 255.0, 1.0];

    fn thumb_index(t: TexId) -> Option<usize> {
        (0..100).find(|&i| TexId::from_raw(100 + i) == t)
    }

    fn is_hint(t: TexId) -> bool {
        (200..209).any(|i| TexId::from_raw(i) == t)
    }

    fn thumbs(out: &[Draw]) -> Vec<(usize, f32, f32, f32, f32)> {
        out.iter()
            .filter_map(|d| match *d {
                Draw::Part {
                    x, y, w, h, tex, ..
                }
                | Draw::Tex {
                    x, y, w, h, tex, ..
                } => thumb_index(tex).map(|i| (i, x, y, w, h)),
                _ => None,
            })
            .collect()
    }

    fn ring(out: &[Draw]) -> Vec<(f32, f32, f32, f32)> {
        out.iter()
            .filter_map(|d| match *d {
                Draw::Rect { x, y, w, h, colour } if colour == INK => Some((x, y, w, h)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_gallery_draws_plain_axis_aligned_pictures_in_the_columns() {
        let v = thumbed(14);
        let out = drawn(&v, C720);
        let (cw, _) = grid_cell(C720);
        assert!(out.iter().all(|d| !matches!(
            d,
            Draw::Quad { .. } | Draw::Turned { .. } | Draw::Paper { .. }
        )));
        let pics = thumbs(&out);
        assert!(!pics.is_empty());
        for (i, x, _, w, _) in pics {
            let col = i % 4;
            let want = 20.0 + col as f32 * (cw + 10.0);
            assert!(
                (x - want).abs() < 0.01 && (w - cw).abs() < 0.01,
                "{i} {x} {w}"
            );
            assert!(x >= 20.0 && x + w <= 700.01);
        }
    }

    #[test]
    fn the_gallery_has_four_columns_from_y_56() {
        let v = thumbed(14);
        let out = drawn(&v, C720);
        let row0: Vec<_> = thumbs(&out).into_iter().filter(|t| t.0 < 4).collect();
        assert_eq!(row0.len(), 4);
        assert!(row0.iter().all(|t| (t.2 - 56.0).abs() < 0.01));
        let fifth = thumbs(&out).into_iter().find(|t| t.0 == 4).unwrap();
        assert!((fifth.1 - 20.0).abs() < 0.01 && fifth.2 > 56.0 + 100.0);
    }

    #[test]
    fn the_one_in_hand_has_the_ring_and_right_moves_it_one_cell() {
        let mut v = thumbed(8);
        let (cw, ch) = grid_cell(C720);
        let first = ring(&drawn(&v, C720));
        assert_eq!(first.len(), 4);
        let left = |r: &[(f32, f32, f32, f32)]| r.iter().map(|r| r.0).fold(f32::MAX, f32::min);
        let top = |r: &[(f32, f32, f32, f32)]| r.iter().map(|r| r.1).fold(f32::MAX, f32::min);
        assert!((left(&first) - 18.0).abs() < 0.01 && (top(&first) - 54.0).abs() < 0.01);
        v.grid_move(1, 0, C720);
        let next = ring(&drawn(&v, C720));
        assert_eq!(next.len(), 4);
        assert!((left(&next) - left(&first) - (cw + 10.0)).abs() < 0.01);
        v.grid_move(0, 1, C720);
        let down = ring(&drawn(&v, C720));
        assert!((top(&down) - top(&next) - (ch + 10.0)).abs() < 0.01);
    }

    #[test]
    fn the_hints_are_centred_in_the_bar() {
        let mut v = thumbed(4);
        v.set_hint_faces((0..9).map(|i| TexId::from_raw(200 + i)).collect());
        for mode in 0..3 {
            if mode == 1 {
                v.open();
                v.set_face(Some((TexId::from_raw(5), 720, 480)));
            }
            if mode == 2 {
                v.zoom_in(C720);
            }
            let out = drawn(&v, C720);
            let mut hints: Vec<_> = out
                .iter()
                .filter_map(|d| match *d {
                    Draw::Tex { x, y, w, tex, .. } if is_hint(tex) => Some((x, y, w)),
                    _ => None,
                })
                .collect();
            assert!(hints.len() >= 2);
            hints.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (first, last) = (hints[0], hints[hints.len() - 1]);
            let mid = (first.0 + last.0 + last.2) / 2.0;
            assert!((mid - 360.0).abs() < 2.0, "{mid}");
            for pair in hints.windows(2) {
                assert!((pair[1].0 - (pair[0].0 + pair[0].2) - HINT_GAP).abs() < 0.01);
            }
            assert!(hints.iter().all(|h| (h.1 - footer_y(C720)).abs() < 0.01));
        }
    }

    #[test]
    fn nothing_but_the_bar_is_drawn_below_it() {
        let mut v = thumbed(30);
        v.set_hint_faces((0..9).map(|i| TexId::from_raw(200 + i)).collect());
        let bar = 480.0 - BAR_H;
        let below = |out: &[Draw]| {
            out.iter().skip(1).any(|d| match *d {
                Draw::Rect { y, h, .. } | Draw::Tex { y, h, .. } | Draw::Part { y, h, .. } => {
                    y + h > bar + 0.01 && y < bar - 0.01
                }
                _ => false,
            })
        };
        for _ in 0..4 {
            assert!(!below(&drawn(&v, C720)));
            v.grid_move(0, 1, C720);
        }
        v.open();
        v.set_face(Some((TexId::from_raw(5), 720, 480)));
        assert!(!below(&drawn(&v, C720)));
        v.zoom_in(C720);
        v.zoom_in(C720);
        v.pan_tap(1, 1, C720);
        assert!(!below(&drawn(&v, C720)));
    }

    #[test]
    fn a_long_gallery_scrolls_to_reach_the_last_picture() {
        let mut v = thumbed(40);
        assert!(!thumbs(&drawn(&v, C720)).iter().any(|t| t.0 == 39));
        for _ in 0..10 {
            v.grid_move(0, 1, C720);
        }
        assert_eq!(v.index, 36);
        v.grid_move(1, 0, C720);
        v.grid_move(1, 0, C720);
        v.grid_move(1, 0, C720);
        assert_eq!(v.index, 39);
        let out = drawn(&v, C720);
        assert!(thumbs(&out).iter().any(|t| t.0 == 39));
        assert!(!thumbs(&out).iter().any(|t| t.0 == 0));
        assert_eq!(ring(&out).len(), 4);
    }

    #[test]
    fn the_shot_is_fitted_above_the_bar() {
        let tex = TexId::from_raw(5);
        let mut v = viewer(1);
        v.open();
        v.set_face(Some((tex, 720, 480)));
        let (x, y, w, h) = tex_at(&drawn(&v, C720), tex).unwrap();
        assert!(
            (y - 0.0).abs() < 0.01 && (h - 448.0).abs() < 0.01,
            "{y} {h}"
        );
        assert!((x + w / 2.0 - 360.0).abs() < 0.01);
    }
}
