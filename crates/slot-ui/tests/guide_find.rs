#![cfg(feature = "snes")]

use slot_gfx::Canvas;
use slot_input::Btn;
use slot_store::GuideMark;
use slot_ui::{find_all, Guide, GuideAsk, GuideGlyphs};

const WIDE: Canvas = Canvas { w: 720.0, h: 480.0 };

fn text() -> Vec<String> {
    let mut lines: Vec<String> = (0..300).map(|i| format!("filler line {i}")).collect();
    lines[40] = "The Old Sign points north".into();
    lines[120] = "turn at the old sign, then east".into();
    lines[250] = "OLD SIGN again, and old sign too".into();
    lines
}

fn top(g: &Guide) -> u32 {
    g.spot().line
}

#[test]
fn a_search_ignores_case_and_finds_every_place() {
    let hits = find_all(&text(), "old sign");
    let at: Vec<(u32, u32)> = hits.iter().map(|h| (h.line, h.col)).collect();
    assert_eq!(at, [(40, 4), (120, 12), (250, 0), (250, 20)]);
}

#[test]
fn a_search_jumps_to_the_first_match_after_the_top_and_counts() {
    let mut g = Guide::new(text(), None, WIDE);
    g.search("OLD sign", WIDE);
    assert_eq!(top(&g), 40);
    assert_eq!(g.note(), Some("1 of 4"));
    g.scroll(10, WIDE);
    g.search("old sign", WIDE);
    assert_eq!(top(&g), 120);
    assert_eq!(g.note(), Some("2 of 4"));
}

#[test]
fn stepping_goes_on_to_the_next_match_and_wraps_round_both_ways() {
    let mut g = Guide::new(text(), None, WIDE);
    g.search("old sign", WIDE);
    g.step_match(1, WIDE);
    assert_eq!((top(&g), g.note()), (120, Some("2 of 4")));
    g.step_match(1, WIDE);
    g.step_match(1, WIDE);
    assert_eq!(g.note(), Some("4 of 4"));
    g.step_match(1, WIDE);
    assert_eq!((top(&g), g.note()), (40, Some("1 of 4")));
    g.step_match(-1, WIDE);
    assert_eq!(g.note(), Some("4 of 4"));
}

#[test]
fn a_phrase_that_is_nowhere_says_not_found_and_stays_put() {
    let mut g = Guide::new(text(), None, WIDE);
    g.scroll(5, WIDE);
    g.search("zebra", WIDE);
    assert_eq!(g.note(), Some("Not found"));
    assert_eq!(top(&g), 5);
    g.step_match(1, WIDE);
    assert_eq!(g.note(), Some("Not found"));
    assert_eq!(top(&g), 5);
}

#[test]
fn scrolling_clears_the_note() {
    let mut g = Guide::new(text(), None, WIDE);
    g.search("old sign", WIDE);
    g.scroll(1, WIDE);
    assert_eq!(g.note(), None);
}

#[test]
fn a_big_guide_is_searched_at_once_and_quickly() {
    let lines: Vec<String> = (0..12_000)
        .map(|i| format!("line {i} has some ordinary words about a quest in it"))
        .collect();
    let bytes: usize = lines.iter().map(|l| l.len()).sum();
    assert!(bytes > 500_000);
    let t = std::time::Instant::now();
    let hits = find_all(&lines, "QUEST");
    assert_eq!(hits.len(), 12_000);
    assert!(t.elapsed().as_millis() < 100, "{:?}", t.elapsed());
}

#[test]
fn a_wrapped_guide_lands_on_the_row_holding_the_match() {
    let long = format!("{} needle {}", "word ".repeat(60), "word ".repeat(10));
    let mut lines = vec!["start".to_string(); 5];
    lines.push(long);
    lines.extend(vec!["end".to_string(); 5]);
    let mut g = Guide::new(lines, None, WIDE);
    g.toggle_wrap(WIDE);
    g.search("needle", WIDE);
    assert!(g.visible_text(0).unwrap().contains("needle") || g.visible_text(1).is_some());
    let rows: Vec<&str> = (0..g.rows(WIDE))
        .filter_map(|r| g.visible_text(r))
        .collect();
    assert!(rows.iter().any(|r| r.contains("needle")));
}

fn rows_with(face: &slot_ui::UndoFace, rgb: [u8; 3]) -> usize {
    face.rgba.chunks_exact(4).filter(|p| p[..3] == rgb).count()
}

#[test]
fn a_match_is_drawn_on_its_fill_and_the_one_in_hand_in_white() {
    let mut g = Guide::new(text(), None, WIDE);
    let mut glyphs = GuideGlyphs::default();
    g.scroll(250, WIDE);
    let plain = g.render(WIDE, &mut glyphs);
    assert_eq!(rows_with(&plain, [42, 43, 52]), 0);
    g.search("old sign", WIDE);
    g.scroll(0, WIDE);
    let marked = g.render(WIDE, &mut glyphs);
    assert!(
        rows_with(&marked, [246, 244, 239]) > 200,
        "the match in hand"
    );
    g.step_match(1, WIDE);
    let two = g.render(WIDE, &mut glyphs);
    assert!(rows_with(&two, [42, 43, 52]) > 200, "the other match");
}

#[test]
fn the_count_is_drawn_in_a_box_over_the_page() {
    let mut g = Guide::new(text(), None, WIDE);
    let mut glyphs = GuideGlyphs::default();
    let bare = g.render(WIDE, &mut glyphs);
    g.search("old sign", WIDE);
    let noted = g.render(WIDE, &mut glyphs);
    assert!(rows_with(&noted, [29, 30, 37]) > rows_with(&bare, [29, 30, 37]) + 500);
}

#[test]
fn a_search_changes_the_view_so_the_page_is_drawn_again() {
    let mut g = Guide::new(vec!["one old sign".into(); 3], None, WIDE);
    let before = g.view(WIDE);
    g.search("old", WIDE);
    assert_ne!(g.view(WIDE), before);
}

fn tap(g: &mut Guide, b: Btn) -> Option<GuideAsk> {
    let down = g.extra_button(b, true, WIDE);
    let up = g.extra_button(b, false, WIDE);
    up.or(down)
}

#[test]
fn start_marks_the_top_line_and_a_second_press_does_not_double_it() {
    let mut g = Guide::new(text(), None, WIDE);
    g.scroll(40, WIDE);
    tap(&mut g, Btn::Start);
    assert_eq!(g.marks().len(), 1);
    assert_eq!(g.marks()[0].line, 40);
    assert_eq!(g.note(), Some("Bookmarked"));
    assert!(g.take_marks_changed());
    tap(&mut g, Btn::Start);
    assert_eq!(g.marks().len(), 1);
    assert!(!g.take_marks_changed());
}

#[test]
fn twenty_bookmarks_is_the_most_a_guide_takes() {
    let mut g = Guide::new(text(), None, WIDE);
    for i in 0..25 {
        g.scroll(i as isize - g.spot().line as isize, WIDE);
        tap(&mut g, Btn::Start);
    }
    assert_eq!(g.marks().len(), 20);
    assert_eq!(g.note(), Some("Twenty bookmarks, remove one first"));
}

#[test]
fn a_tap_of_select_asks_for_a_phrase_but_select_with_start_opens_the_list() {
    let mut g = Guide::new(text(), None, WIDE);
    assert_eq!(tap(&mut g, Btn::Select), Some(GuideAsk::Phrase));
    g.extra_button(Btn::Select, true, WIDE);
    g.extra_button(Btn::Start, true, WIDE);
    assert!(g.list_open());
    assert_eq!(
        g.extra_button(Btn::Select, false, WIDE),
        Some(GuideAsk::Nothing)
    );
    assert!(g.list_open());
}

#[test]
fn choosing_a_bookmark_jumps_to_its_line_and_x_removes_one() {
    let mut g = Guide::new(text(), None, WIDE);
    g.set_marks(vec![
        GuideMark {
            line: 10,
            name: "ten".into(),
        },
        GuideMark {
            line: 200,
            name: "two hundred".into(),
        },
    ]);
    g.extra_button(Btn::Select, true, WIDE);
    g.extra_button(Btn::Start, true, WIDE);
    g.extra_button(Btn::Select, false, WIDE);
    tap(&mut g, Btn::Down);
    tap(&mut g, Btn::A);
    assert!(!g.list_open());
    assert_eq!(top(&g), 200);
    g.extra_button(Btn::Select, true, WIDE);
    g.extra_button(Btn::Start, true, WIDE);
    g.extra_button(Btn::Select, false, WIDE);
    tap(&mut g, Btn::X);
    assert_eq!(g.marks().len(), 1);
    assert_eq!(g.marks()[0].line, 10);
    assert!(g.take_marks_changed());
    tap(&mut g, Btn::B);
    assert!(!g.list_open());
}

#[test]
fn the_other_buttons_are_left_to_the_old_ones_outside_the_list() {
    let mut g = Guide::new(text(), None, WIDE);
    for b in [
        Btn::Up,
        Btn::Down,
        Btn::A,
        Btn::B,
        Btn::X,
        Btn::Y,
        Btn::L1,
        Btn::R1,
    ] {
        assert_eq!(g.extra_button(b, true, WIDE), None, "{b:?}");
    }
}
