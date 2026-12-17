use crate::plate::UndoFace;
use crate::quick_menu::print_stop_legend;
use crate::text;

const PW: usize = 226;
const PH: usize = 425;
const CUT: usize = 407;
const TOP_PAD: usize = 40;
const MODULE: usize = 7;
const FIT_W: f32 = 204.0;
const MIN_PX: f32 = 8.0;
const STOP_Y: usize = 368;
const STOP_LIGHT: f32 = 0.62;
const STOP_DARK: f32 = 0.5;
const TOOTH_W: usize = 6;
const TOOTH_H: f32 = 5.0;
const PAPER: [f32; 3] = [0.945, 0.955, 0.945];
const INK: [f32; 3] = [0.10, 0.145, 0.125];

const GROUND: [u8; 3] = [0x0d, 0x0f, 0x16];
const PANEL: [u8; 3] = [0x1d, 0x1e, 0x25];
const PAGE_INK: [u8; 3] = [0xf6, 0xf4, 0xef];
const DIM: [u8; 3] = [0xb2, 0xb2, 0xbc];
const FAINT: [u8; 3] = [0x86, 0x87, 0x92];
const PAGE_R: f32 = 4.0;
const QUIET: usize = 4;
const PIN_TRACK: f32 = 8.0;
const GW: usize = PLAIN_PAGE_W as usize;
const GH: usize = PLAIN_PAGE_H as usize;
const PAGE_PAD: usize = 20;
const QR_BOX: usize = 200;
const COLUMN_GAP: usize = 28;
const PIN_GAP: usize = 14;

/// The plain page in the Geist look: the code on the left, the address and PIN on the right.
pub const PLAIN_PAGE_W: u32 = 520;
pub const PLAIN_PAGE_H: u32 = 240;

pub struct ReceiptText {
    pub host: Option<String>,
    pub ip: String,
    pub pin: String,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 + 0.5) / 16_777_216.0
    }

    fn gauss(&mut self) -> f32 {
        let a = self.next();
        let b = self.next();
        (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos()
    }

    fn field(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.gauss()).collect()
    }
}

fn kernel(sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil() as i32;
    let mut k: Vec<f32> = (-r..=r)
        .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= sum);
    k
}

fn blur_line(src: &[f32], dst: &mut [f32], stride: usize, n: usize, k: &[f32]) {
    let r = (k.len() / 2) as i32;
    for i in 0..n as i32 {
        let mut acc = 0.0;
        for (j, w) in k.iter().enumerate() {
            let at = (i + j as i32 - r).clamp(0, n as i32 - 1) as usize;
            acc += src[at * stride] * w;
        }
        dst[i as usize * stride] = acc;
    }
}

fn blur(buf: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let k = kernel(sigma);
    let mut mid = vec![0.0; w * h];
    for y in 0..h {
        blur_line(&buf[y * w..], &mut mid[y * w..], 1, w, &k);
    }
    let mut out = vec![0.0; w * h];
    for x in 0..w {
        blur_line(&mid[x..], &mut out[x..], w, h, &k);
    }
    out
}

struct Line {
    text: String,
    px: f32,
    gap: usize,
}

fn fitted(font: &fontdue::Font, text: &str, px: f32, fit_w: f32, min_px: f32) -> f32 {
    let mut px = px;
    while px > min_px && text::line_width(font, text, px, 0.0) > fit_w {
        px -= 0.5;
    }
    px
}

fn fits(line: &str, width: f32) -> bool {
    text::label_font()
        .is_none_or(|font| text::line_width(font, &text::cased(line), MIN_PX, 0.0) <= width)
}

fn raster(lines: &[Line], top: usize, w: usize, h: usize, fit_w: f32, min_px: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    let Some(font) = text::label_font() else {
        return out;
    };
    let mut y = top as f32;
    for line in lines {
        let px = fitted(font, &line.text, line.px, fit_w, min_px);
        let Some(vm) = font.horizontal_line_metrics(px) else {
            continue;
        };
        let base = y + vm.ascent;
        let mut pen = (w as f32 - text::line_width(font, &line.text, px, 0.0)) / 2.0;
        for ch in line.text.chars() {
            let (m, cov) = font.rasterize(ch, px);
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (base - (m.height as f32 + m.ymin as f32)).round() as i32;
            for r in 0..m.height {
                for c in 0..m.width {
                    let (dx, dy) = (gx + c as i32, gy + r as i32);
                    if dx < 0 || dy < 0 || dx >= w as i32 || dy >= h as i32 {
                        continue;
                    }
                    let at = dy as usize * w + dx as usize;
                    out[at] = out[at].max(cov[r * m.width + c] as f32 / 255.0);
                }
            }
            pen += m.advance_width;
        }
        y += line.gap as f32;
    }
    out
}

fn type_ink(lines: &[Line], top: usize) -> Vec<f32> {
    let smooth = raster(lines, top, PW, CUT, FIT_W, MIN_PX);
    let half: Vec<Line> = lines
        .iter()
        .map(|l| Line {
            text: l.text.clone(),
            px: l.px / 2.0,
            gap: l.gap / 2,
        })
        .collect();
    let low = raster(
        &half,
        top / 2,
        PW / 2,
        CUT / 2 + 1,
        FIT_W / 2.0,
        MIN_PX / 2.0,
    );
    let lw = PW / 2;
    let mut out = vec![0.0f32; PW * PH];
    for (i, v) in smooth.iter().enumerate() {
        out[i] = *v * 0.5;
    }
    for (i, v) in low.iter().enumerate() {
        if *v > 90.0 / 255.0 {
            let (lx, ly) = (i % lw, i / lw);
            for (oy, ox) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let at = (ly * 2 + oy) * PW + lx * 2 + ox;
                if at < PW * CUT {
                    out[at] += 0.5;
                }
            }
        }
    }
    out
}

fn stamp_stop(typed: &mut [f32]) {
    let legend = print_stop_legend([0, 0, 0]);
    let (w, h) = (legend.w as usize, legend.h as usize);
    let ox = PW.saturating_sub(w) / 2;
    for y in 0..h {
        for x in 0..w.min(PW) {
            let px = &legend.rgba[(y * w + x) * 4..][..4];
            let lum = (px[0] as f32 + px[1] as f32 + px[2] as f32) / 765.0;
            let at = (STOP_Y + y) * PW + ox + x;
            let dark = ((STOP_LIGHT - lum) / (STOP_LIGHT - STOP_DARK)).clamp(0.0, 1.0);
            typed[at] = typed[at].max(dark * px[3] as f32 / 255.0);
        }
    }
}

fn tooth_cut(x: usize, y: usize) -> bool {
    let t = (x % TOOTH_W) as f32 + 0.5;
    let depth = TOOTH_H * (1.0 - (t - 3.0).abs() / 3.0);
    let from_top = y as f32 + 0.5;
    let from_bottom = PH as f32 - from_top;
    from_top < depth || from_bottom < depth
}

fn print(ink: &[f32], type_ink: &[f32]) -> UndoFace {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15 ^ 3);
    let head_noise = {
        let row = rng.field(PW);
        let mut out = vec![0.0; PW];
        blur_line(&row, &mut out, 1, PW, &kernel(1.2));
        out
    };
    let phase = rng.next() * 3.0;
    let mottle = blur(&rng.field(PW * PH), PW, PH, 0.8);
    let grain = blur(&rng.field(PW * PH), PW, PH, 1.1);
    let mut rgba = vec![0u8; PW * PH * 4];
    for y in 0..PH {
        let v = y as f32 / (PH - 1) as f32;
        let curl =
            1.0 - 0.09 * (-(v / 0.055).powi(2)).exp() - 0.05 * (-((1.0 - v) / 0.045).powi(2)).exp();
        let band = 0.97 + 0.03 * (y as f32 / 3.7 + phase).sin().signum();
        for (x, head_n) in head_noise.iter().enumerate() {
            let at = y * PW + x;
            if tooth_cut(x, y) {
                continue;
            }
            let head = 0.95 + 0.05 * head_n * 2.2;
            let grid = if y % 2 == 0 || x % 2 == 0 { 1.0 } else { 0.0 };
            let mot = 1.0 + mottle[at] * 0.16;
            let press = (head * band * mot * (0.90 + 0.10 * grid)).clamp(0.0, 1.0);
            let u = (x as f32 / (PW - 1) as f32 - 0.5) * 2.0;
            let roll = 0.90 + 0.10 * (u * 1.35).cos();
            let sheen = 0.075 * (-((u + 0.34) / 0.20).powi(2)).exp();
            let press_t = 1.0 - (1.0 - press) * 2.0 / 3.0;
            let a = (ink[at] * press).max(type_ink[at] * press_t);
            for c in 0..3 {
                let paper = PAPER[c] * (1.0 + grain[at] * 0.012);
                let col = paper * (1.0 - a) + INK[c] * a;
                let col = col * roll * curl + sheen;
                rgba[at * 4 + c] = (col.clamp(0.0, 1.0) * 255.0) as u8;
            }
            rgba[at * 4 + 3] = 255;
        }
    }
    UndoFace {
        rgba,
        w: PW as u32,
        h: PH as u32,
    }
}

fn stamp_code(ink: &mut [f32], modules: &[Vec<bool>]) -> usize {
    let n = modules.len();
    let ox = PW.saturating_sub(n * MODULE) / 2;
    for (r, row) in modules.iter().enumerate() {
        for (c, on) in row.iter().enumerate() {
            if !*on {
                continue;
            }
            for dy in 0..MODULE {
                for dx in 0..MODULE {
                    let (x, y) = (ox + c * MODULE + dx, TOP_PAD + r * MODULE + dy);
                    if x < PW && y < CUT {
                        ink[y * PW + x] = 1.0;
                    }
                }
            }
        }
    }
    n * MODULE
}

fn over(dst: &mut [u8], src: [u8; 3], a: u32) {
    let under = dst[3] as u32 * (255 - a) / 255;
    let out = a + under;
    if out == 0 {
        return;
    }
    for c in 0..3 {
        dst[c] = ((src[c] as u32 * a + dst[c] as u32 * under + out / 2) / out) as u8;
    }
    dst[3] = out as u8;
}

fn rounded_cover(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    (0.5 - (outside + qx.max(qy).min(0.0) - r)).clamp(0.0, 1.0)
}

fn fill_rounded(rgba: &mut [u8], at: (usize, usize), size: (usize, usize), colour: [u8; 3]) {
    for y in 0..size.1 {
        for x in 0..size.0 {
            let cover = rounded_cover(
                x as f32 + 0.5,
                y as f32 + 0.5,
                size.0 as f32,
                size.1 as f32,
                PAGE_R,
            );
            let a = (cover * 255.0).round() as u32;
            let o = ((at.1 + y) * GW + at.0 + x) * 4;
            over(&mut rgba[o..o + 4], colour, a);
        }
    }
}

/// One line of type on the plain page, `h` tall at `top`, between `left` and `left + width`.
struct Row<'a> {
    text: &'a str,
    px: f32,
    tracking: f32,
    ink: [u8; 3],
    top: usize,
    h: usize,
    left: usize,
    width: usize,
    centred: bool,
}

fn put_row(rgba: &mut [u8], row: &Row) {
    let Some(font) = text::label_font() else {
        return;
    };
    let mut px = row.px;
    while px > MIN_PX && text::line_width(font, row.text, px, row.tracking) > row.width as f32 {
        px -= 0.5;
    }
    let layout = text::Layout {
        lines: vec![row.text.to_string()],
        px,
        tracking: row.tracking,
    };
    let (w, h) = (row.width as u32, row.h as u32);
    let cover = match row.centred {
        true => text::coverage(w, h, &layout),
        false => text::coverage_left(w, h, &layout, 0.0),
    };
    for ry in 0..row.h {
        for rx in 0..row.width {
            let a = cover[ry * row.width + rx] as u32;
            if a > 0 && row.top + ry < GH && row.left + rx < GW {
                let o = ((row.top + ry) * GW + row.left + rx) * 4;
                over(&mut rgba[o..o + 4], row.ink, a);
            }
        }
    }
}

fn page() -> Vec<u8> {
    let mut rgba = vec![0u8; GW * GH * 4];
    fill_rounded(&mut rgba, (0, 0), (GW, GH), PANEL);
    rgba
}

fn geist_face(modules: &[Vec<bool>], text: &ReceiptText) -> UndoFace {
    let mut rgba = page();
    let n = modules.len();
    let module = (QR_BOX / (n + 2 * QUIET)).max(1);
    let side = (n + 2 * QUIET) * module;
    let top = GH.saturating_sub(side) / 2;
    fill_rounded(&mut rgba, (PAGE_PAD, top), (side, side), PAGE_INK);
    for (r, row) in modules.iter().enumerate() {
        for (c, on) in row.iter().enumerate() {
            if !*on {
                continue;
            }
            for dy in 0..module {
                for dx in 0..module {
                    let x = PAGE_PAD + (QUIET + c) * module + dx;
                    let y = top + (QUIET + r) * module + dy;
                    let o = (y * GW + x) * 4;
                    rgba[o..o + 4].copy_from_slice(&[GROUND[0], GROUND[1], GROUND[2], 255]);
                }
            }
        }
    }
    let left = PAGE_PAD + side + COLUMN_GAP;
    let width = GW.saturating_sub(left + PAGE_PAD);
    let host = text.host.as_ref().filter(|h| fits(h, width as f32));
    // (text, size, tracking, ink, height, space before)
    let mut rows = vec![("Scan, or go to", 14.0, 0.0, DIM, 18, 0)];
    if let Some(host) = host {
        rows.push((host.as_str(), 26.0, 0.0, PAGE_INK, 32, 0));
    }
    rows.push((text.ip.as_str(), 17.0, 0.0, DIM, 24, 0));
    rows.push(("PIN", 14.0, 0.0, FAINT, 18, PIN_GAP));
    rows.push((text.pin.as_str(), 34.0, PIN_TRACK, PAGE_INK, 40, 0));
    let total: usize = rows.iter().map(|r| r.4 + r.5).sum();
    let mut y = GH.saturating_sub(total) / 2;
    for (text, px, tracking, ink, h, before) in rows {
        y += before;
        let at = Row {
            text,
            px,
            tracking,
            ink,
            top: y,
            h,
            left,
            width,
            centred: false,
        };
        put_row(&mut rgba, &at);
        y += h;
    }
    UndoFace {
        rgba,
        w: GW as u32,
        h: GH as u32,
    }
}

fn geist_blank(lines: &[&str]) -> UndoFace {
    let mut rgba = page();
    let h = 32;
    let mut y = GH.saturating_sub(h * lines.len()) / 2;
    for line in lines {
        let row = Row {
            text: line,
            px: 24.0,
            tracking: 0.0,
            ink: PAGE_INK,
            top: y,
            h,
            left: PAGE_PAD,
            width: GW - 2 * PAGE_PAD,
            centred: true,
        };
        put_row(&mut rgba, &row);
        y += h;
    }
    UndoFace {
        rgba,
        w: GW as u32,
        h: GH as u32,
    }
}

pub fn receipt_face(modules: &[Vec<bool>], text: &ReceiptText) -> UndoFace {
    if cfg!(feature = "geist") {
        return geist_face(modules, text);
    }
    let mut ink = vec![0.0; PW * PH];
    let side = stamp_code(&mut ink, modules);
    let mut lines = vec![Line {
        text: match cfg!(feature = "geist") {
            true => "Scan or go to".into(),
            false => "SCAN OR GO TO".into(),
        },
        px: 18.0,
        gap: 24,
    }];
    if let Some(host) = text.host.as_ref().filter(|h| fits(h, FIT_W)) {
        lines.push(Line {
            text: text::cased(host),
            px: 26.0,
            gap: 28,
        });
    }
    lines.push(Line {
        text: text::cased(&text.ip),
        px: 22.0,
        gap: 28,
    });
    lines.push(Line {
        text: format!("PIN  {}", text.pin),
        px: 24.0,
        gap: 0,
    });
    let mut typed = type_ink(&lines, (TOP_PAD + side + 12) / 2 * 2);
    stamp_stop(&mut typed);
    print(&ink, &typed)
}

pub fn receipt_blank(lines: &[&str]) -> UndoFace {
    if cfg!(feature = "geist") {
        return geist_blank(lines);
    }
    let rows: Vec<Line> = lines
        .iter()
        .map(|l| Line {
            text: text::cased(l),
            px: 24.0,
            gap: 32,
        })
        .collect();
    let mut typed = type_ink(&rows, TOP_PAD);
    stamp_stop(&mut typed);
    print(&vec![0.0; PW * PH], &typed)
}
