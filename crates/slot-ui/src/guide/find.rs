use slot_gfx::Canvas;
use slot_input::Btn;
use slot_store::{guide_mark_name, GuideMark, MAX_GUIDE_MARKS};

use super::{cell, mono_font, page_box, Guide, GuideGlyphs};
use crate::plate::UndoFace;

const GROUND: [u8; 3] = [13, 15, 22];
const PANEL: [u8; 3] = [29, 30, 37];
const HAND: [u8; 3] = [42, 43, 52];
const WHITE: [u8; 3] = [246, 244, 239];
const DIM: [u8; 3] = [178, 178, 188];
const FAINT: [u8; 3] = [134, 135, 146];
const NOTE_PX: f32 = 16.0;
const LIST_PX: f32 = 16.0;
const PAD: f32 = 12.0;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Hit {
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug)]
struct Find {
    phrase: String,
    len: u32,
    hits: Vec<Hit>,
    cur: Option<usize>,
}

/// What a button press asks of the app beyond changing the guide.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum GuideAsk {
    Nothing,
    Phrase,
}

#[derive(Default)]
pub(super) struct Extra {
    find: Option<Find>,
    marks: Vec<GuideMark>,
    list: Option<usize>,
    note: Option<String>,
    rev: u32,
    changed: bool,
    select_down: bool,
    chorded: bool,
}

impl Extra {
    pub(super) fn rev(&self) -> u32 {
        self.rev
    }

    pub(super) fn moved(&mut self) {
        if self.note.take().is_some() {
            self.rev = self.rev.wrapping_add(1);
        }
    }

    fn touch(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }

    fn say(&mut self, text: impl Into<String>) {
        self.note = Some(text.into());
        self.touch();
    }
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Every place the phrase occurs, ignoring case, found in one pass over the text.
pub fn find_all(lines: &[String], phrase: &str) -> Vec<Hit> {
    let want: Vec<char> = phrase.chars().map(fold).collect();
    let mut hits = Vec::new();
    if want.is_empty() {
        return hits;
    }
    let mut folded: Vec<char> = Vec::new();
    for (line, text) in lines.iter().enumerate() {
        folded.clear();
        folded.extend(text.chars().map(fold));
        let mut at = 0;
        while at + want.len() <= folded.len() {
            if folded[at..at + want.len()] == want[..] {
                hits.push(Hit {
                    line: line as u32,
                    col: at as u32,
                });
                at += want.len();
            } else {
                at += 1;
            }
        }
    }
    hits
}

impl Guide {
    pub fn set_marks(&mut self, marks: Vec<GuideMark>) {
        self.extra.marks = marks.into_iter().take(MAX_GUIDE_MARKS).collect();
        self.extra.touch();
    }

    pub fn marks(&self) -> &[GuideMark] {
        &self.extra.marks
    }

    pub fn take_marks_changed(&mut self) -> bool {
        std::mem::take(&mut self.extra.changed)
    }

    pub fn phrase(&self) -> Option<&str> {
        self.extra.find.as_ref().map(|f| f.phrase.as_str())
    }

    pub fn set_phrase(&mut self, phrase: &str, canvas: Canvas) {
        self.extra.find = None;
        if !phrase.is_empty() {
            self.find_phrase(phrase, canvas, false);
        }
    }

    pub fn note(&self) -> Option<&str> {
        self.extra.note.as_deref()
    }

    pub fn match_count(&self) -> usize {
        self.extra.find.as_ref().map_or(0, |f| f.hits.len())
    }

    pub fn list_open(&self) -> bool {
        self.extra.list.is_some()
    }

    pub fn list_pick(&self) -> Option<usize> {
        self.extra.list
    }

    /// Looks the phrase up once and jumps to the first match at or after the top line.
    pub fn search(&mut self, phrase: &str, canvas: Canvas) {
        if phrase.is_empty() {
            return;
        }
        self.find_phrase(phrase, canvas, true);
    }

    fn find_phrase(&mut self, phrase: &str, canvas: Canvas, jump: bool) {
        let hits = find_all(&self.lines, phrase);
        let top = (self.anchor().0, 0);
        let cur = hits
            .iter()
            .position(|h| (h.line, h.col) >= top)
            .or((!hits.is_empty()).then_some(0));
        self.extra.find = Some(Find {
            phrase: phrase.to_string(),
            len: phrase.chars().count() as u32,
            hits,
            cur: cur.filter(|_| jump),
        });
        if jump {
            self.show_match(canvas);
        }
        self.extra.touch();
    }

    pub fn step_match(&mut self, by: isize, canvas: Canvas) {
        let Some(find) = self.extra.find.as_mut() else {
            return self.extra.say("Press Select to search");
        };
        let n = find.hits.len() as isize;
        if n == 0 {
            return self.extra.say("Not found");
        }
        let from = find.cur.map_or(if by > 0 { -1 } else { 0 }, |c| c as isize);
        find.cur = Some((from + by).rem_euclid(n) as usize);
        self.show_match(canvas);
    }

    fn show_match(&mut self, canvas: Canvas) {
        let Some(find) = &self.extra.find else {
            return;
        };
        let Some(hit) = find.cur.and_then(|c| find.hits.get(c)).copied() else {
            return self.extra.say("Not found");
        };
        let note = format!("{} of {}", find.cur.unwrap_or(0) + 1, find.hits.len());
        let len = find.len as usize;
        self.show_line(hit.line as usize, hit.col as usize, len, canvas);
        self.extra.say(note);
    }

    /// Puts the line at the top of the page, panning only if the text would be off to the side.
    fn show_line(&mut self, line: usize, col: usize, len: usize, canvas: Canvas) {
        if self.wrap {
            let byte = self
                .lines
                .get(line)
                .and_then(|t| t.char_indices().nth(col))
                .map_or(0, |(b, _)| b);
            self.line = self
                .wrapped
                .partition_point(|r| (r.line as usize, r.from as usize) <= (line, byte))
                .saturating_sub(1);
        } else {
            self.line = line;
            let cols = self.cols(canvas);
            if col < self.col || col + len > self.col + cols {
                self.col = col.saturating_sub(cols / 4);
            }
        }
        self.clamp(canvas);
    }

    pub fn add_mark(&mut self, canvas: Canvas) {
        let _ = canvas;
        let line = self.anchor().0;
        if self.extra.marks.iter().any(|m| m.line == line) {
            return self.extra.say("Already bookmarked");
        }
        if self.extra.marks.len() >= MAX_GUIDE_MARKS {
            return self.extra.say("Twenty bookmarks, remove one first");
        }
        let name = guide_mark_name(&self.lines, line as usize);
        self.extra.marks.push(GuideMark { line, name });
        self.extra.marks.sort_by_key(|m| m.line);
        self.extra.changed = true;
        self.extra.say("Bookmarked");
    }

    pub fn open_list(&mut self) {
        let at = self.anchor().0;
        let near = self
            .extra
            .marks
            .iter()
            .rposition(|m| m.line <= at)
            .unwrap_or(0);
        self.extra.list = Some(near);
        self.extra.touch();
    }

    pub fn close_list(&mut self) {
        self.extra.list = None;
        self.extra.touch();
    }

    /// Takes the guide's extra buttons. `None` leaves the press to the old ones.
    pub fn extra_button(&mut self, btn: Btn, down: bool, canvas: Canvas) -> Option<GuideAsk> {
        if btn == Btn::Select {
            if down {
                self.extra.select_down = true;
                self.extra.chorded = false;
                return Some(GuideAsk::Nothing);
            }
            let tapped = self.extra.select_down && !self.extra.chorded;
            self.extra.select_down = false;
            return Some(match tapped {
                true => GuideAsk::Phrase,
                false => GuideAsk::Nothing,
            });
        }
        if !down {
            return None;
        }
        if btn == Btn::Start {
            if self.extra.select_down {
                self.extra.chorded = true;
                match self.extra.list {
                    Some(_) => self.close_list(),
                    None => self.open_list(),
                }
            } else if self.extra.list.is_none() {
                self.add_mark(canvas);
            }
            return Some(GuideAsk::Nothing);
        }
        if let Some(pick) = self.extra.list {
            let n = self.extra.marks.len();
            match btn {
                Btn::Up if n > 0 => self.extra.list = Some((pick + n - 1) % n),
                Btn::Down if n > 0 => self.extra.list = Some((pick + 1) % n),
                Btn::A => {
                    if let Some(mark) = self.extra.marks.get(pick).cloned() {
                        self.show_line(mark.line as usize, 0, 0, canvas);
                        self.extra.note = None;
                        self.extra.list = None;
                    }
                }
                Btn::X if pick < n => {
                    self.extra.marks.remove(pick);
                    self.extra.changed = true;
                    let n = self.extra.marks.len();
                    self.extra.list = Some(pick.min(n.saturating_sub(1)));
                }
                Btn::B => self.extra.list = None,
                Btn::Y => return None,
                _ => {}
            }
            self.extra.touch();
            return Some(GuideAsk::Nothing);
        }
        match btn {
            Btn::L2 => self.step_match(-1, canvas),
            Btn::R2 => self.step_match(1, canvas),
            _ => return None,
        }
        Some(GuideAsk::Nothing)
    }

    /// The spans of one row's text that are matches, as character positions in the row.
    pub(super) fn row_spans(&self, at: usize, text_chars: usize) -> Vec<(usize, usize, bool)> {
        let Some(find) = &self.extra.find else {
            return Vec::new();
        };
        let (line, start) = self.row_origin(at);
        let first = find.hits.partition_point(|h| (h.line as usize) < line);
        let len = find.len as usize;
        find.hits[first..]
            .iter()
            .take_while(|h| h.line as usize == line)
            .enumerate()
            .filter_map(|(i, h)| {
                let (s, e) = (h.col as usize, h.col as usize + len);
                if e <= start || s >= start + text_chars {
                    return None;
                }
                let is_cur = find.cur == Some(first + i);
                Some((
                    s.max(start) - start,
                    e.min(start + text_chars) - start,
                    is_cur,
                ))
            })
            .collect()
    }

    fn row_origin(&self, at: usize) -> (usize, usize) {
        match self.wrap.then(|| self.wrapped.get(at)).flatten() {
            Some(r) => (
                r.line as usize,
                self.lines[r.line as usize][..r.from as usize]
                    .chars()
                    .count(),
            ),
            None => (at, 0),
        }
    }

    pub(super) fn paint_note(&self, rgba: &mut [u8], w: u32, h: u32, glyphs: &mut GuideGlyphs) {
        let Some(note) = &self.extra.note else {
            return;
        };
        let Some(font) = mono_font() else {
            return;
        };
        let (adv, line_h) = cell(NOTE_PX);
        let box_w = (note.chars().count() as f32 * adv + 2.0 * PAD).min(w as f32);
        let box_h = line_h + 10.0;
        let (x, y) = (w as f32 - box_w, h as f32 - box_h);
        fill(rgba, w, h, x, y, box_w, box_h, PANEL);
        let ascent = font
            .horizontal_line_metrics(NOTE_PX)
            .map_or(NOTE_PX, |m| m.ascent);
        put_text(
            rgba,
            w,
            h,
            glyphs,
            NOTE_PX,
            x + PAD,
            y + 5.0 + ascent,
            note,
            WHITE,
        );
    }

    pub(super) fn render_list(&self, canvas: Canvas, glyphs: &mut GuideGlyphs) -> UndoFace {
        let (_, _, w, h) = page_box(canvas);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        fill(&mut rgba, w, h, 0.0, 0.0, w as f32, h as f32, GROUND);
        rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        let Some(font) = mono_font() else {
            return UndoFace { rgba, w, h };
        };
        let (adv, line_h) = cell(LIST_PX);
        let ascent = font
            .horizontal_line_metrics(LIST_PX)
            .map_or(LIST_PX, |m| m.ascent);
        let row_h = line_h + 6.0;
        let marks = &self.extra.marks;
        let title = format!("Bookmarks  {} of {}", marks.len(), MAX_GUIDE_MARKS);
        put_text(
            &mut rgba,
            w,
            h,
            glyphs,
            LIST_PX,
            PAD,
            PAD + ascent,
            &title,
            WHITE,
        );
        let top = PAD + row_h + 6.0;
        let foot_y = h as f32 - PAD - line_h;
        let fit = (((foot_y - top - 6.0) / row_h) as usize).max(1);
        let cols = ((w as f32 - 2.0 * PAD) / adv) as usize;
        if marks.is_empty() {
            let msg = "No bookmarks yet. Press Start to bookmark the top line.";
            put_text(
                &mut rgba,
                w,
                h,
                glyphs,
                LIST_PX,
                PAD,
                top + ascent,
                msg,
                DIM,
            );
        }
        let pick = self.extra.list.unwrap_or(0);
        let first = pick
            .saturating_sub(fit - 1)
            .min(marks.len().saturating_sub(fit));
        for (i, mark) in marks.iter().enumerate().skip(first).take(fit) {
            let y = top + (i - first) as f32 * row_h;
            let hot = i == pick;
            if hot {
                fill(&mut rgba, w, h, PAD / 2.0, y, w as f32 - PAD, row_h, HAND);
            }
            let text: String = format!("{:>7}  {}", mark.line + 1, mark.name)
                .chars()
                .take(cols)
                .collect();
            let ink = if hot { WHITE } else { DIM };
            put_text(
                &mut rgba,
                w,
                h,
                glyphs,
                LIST_PX,
                PAD,
                y + 3.0 + ascent,
                &text,
                ink,
            );
        }
        let help = "A Go to   X Remove   B Back";
        put_text(
            &mut rgba,
            w,
            h,
            glyphs,
            LIST_PX,
            PAD,
            foot_y + ascent,
            help,
            FAINT,
        );
        UndoFace { rgba, w, h }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill(dst: &mut [u8], dw: u32, dh: u32, x: f32, y: f32, w: f32, h: f32, c: [u8; 3]) {
    let x0 = x.round().max(0.0) as u32;
    let y0 = y.round().max(0.0) as u32;
    let x1 = ((x + w).round().max(0.0) as u32).min(dw);
    let y1 = ((y + h).round().max(0.0) as u32).min(dh);
    for py in y0..y1 {
        for px in x0..x1 {
            let i = (py * dw + px) as usize * 4;
            dst[i..i + 3].copy_from_slice(&c);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn put_text(
    dst: &mut [u8],
    w: u32,
    h: u32,
    glyphs: &mut GuideGlyphs,
    px: f32,
    x: f32,
    baseline: f32,
    text: &str,
    colour: [u8; 3],
) {
    let Some(font) = mono_font() else {
        return;
    };
    let (adv, _) = cell(px);
    for (i, ch) in text.chars().enumerate() {
        if ch == ' ' {
            continue;
        }
        let (m, cov) = glyphs.get(font, ch, px);
        let gx = (x + i as f32 * adv).round() as i32 + m.xmin;
        let gy = (baseline - (m.height as f32 + m.ymin as f32)).round() as i32;
        super::ink_as(
            dst,
            w,
            h,
            gx,
            gy,
            cov,
            m.width as u32,
            m.height as u32,
            colour,
        );
    }
}
