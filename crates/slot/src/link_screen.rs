use slot_ui::{
    ease, text, Canvas, Draw, Millis, TexId, UndoFace, ADAPTER_BASE_X, ADAPTER_BASE_Y, ARCS,
    ARROW_LEFT_X, ARROW_RIGHT_X, ARROW_Y, BAR_H, CLICKS_X, CLICKS_Y, OUT_W, PLUG_H, PLUG_TIP_X,
    PORT_Y,
};

use crate::app::{GameMenu, LinkRow};
use crate::link_kind::LinkKind;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub tex: TexId,
    pub w: u32,
    pub h: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LinkSprites {
    pub port: Sprite,
    pub plug_host: Sprite,
    pub plug_join: Sprite,
    pub adapter: Sprite,
    pub arcs_right: [Sprite; 3],
    pub arcs_left: [Sprite; 3],
    pub clicks: Sprite,
    pub arrow_left: Sprite,
    pub arrow_right: Sprite,
}

/// How far the seated tip sits below the top of the port. The port used to start at y=388 with the tip at 419.
const PLUG_IN_PORT: f32 = 31.0;
const SEATED_TIP: f32 = PORT_Y + PLUG_IN_PORT;
const FAILED_TIP: f32 = 276.0;
const FAILED_TURN_DEG: f32 = 14.0;
const FAILED_ALPHA: f32 = 0.45;
const DROP_MS: Millis = 200;
const SEAT_MS: Millis = 160;
const LIFT_MS: Millis = 250;
const UNPLUG_MS: Millis = 260;
const PICK_BASE: f32 = 336.0;
/// The plug's bottom is its tip. The adapter's connector hangs `PLUG_IN_PORT` below its base, so this puts the two bottoms level.
const PICK_TIP: f32 = PICK_BASE + PLUG_IN_PORT;
const ARC_MS: f32 = 1200.0;
const ARC_STAGGER_MS: f32 = 300.0;
const ARROW_ALPHA: f32 = 0.7;

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    if t >= 1.0 {
        b
    } else {
        a + (b - a) * t
    }
}

fn eased(now: Millis, since: Millis, ms: Millis) -> f32 {
    ease((now.saturating_sub(since) as f32 / ms as f32).clamp(0.0, 1.0))
}

fn working_tip(since: Millis, now: Millis) -> f32 {
    lerp(PICK_TIP, SEATED_TIP, eased(now, since, DROP_MS))
}

fn working_base(since: Millis, now: Millis) -> f32 {
    lerp(PICK_BASE, PORT_Y, eased(now, since, DROP_MS))
}

fn working_arcs(since: Millis, now: Millis) -> [f32; 3] {
    let t = now.saturating_sub(since);
    let mut out = [0.0; 3];
    if t < DROP_MS {
        return out;
    }
    for (i, a) in out.iter_mut().enumerate() {
        let u = (t - DROP_MS) as f32 - ARC_STAGGER_MS * i as f32;
        if u >= 0.0 {
            let phase = (u / ARC_MS).fract();
            *a = 1.0 - (2.0 * phase - 1.0).abs();
        }
    }
    out
}

pub fn plug_tip(menu: GameMenu, now: Millis) -> f32 {
    match menu {
        GameMenu::Pick(_) => PICK_TIP,
        GameMenu::Working { since, .. } => working_tip(since, now),
        GameMenu::Linked { worked, since, .. } => lerp(
            working_tip(worked, since),
            SEATED_TIP,
            eased(now, since, SEAT_MS),
        ),
        GameMenu::Failed { worked, since, .. } => lerp(
            working_tip(worked, since),
            FAILED_TIP,
            eased(now, since, LIFT_MS),
        ),
        GameMenu::Unplug { since, .. } => lerp(SEATED_TIP, PICK_TIP, eased(now, since, UNPLUG_MS)),
    }
}

pub fn plug_turn(menu: GameMenu, now: Millis) -> f32 {
    match menu {
        GameMenu::Failed { since, .. } => FAILED_TURN_DEG.to_radians() * eased(now, since, LIFT_MS),
        _ => 0.0,
    }
}

pub fn art_alpha(menu: GameMenu, now: Millis) -> f32 {
    match menu {
        GameMenu::Failed { since, .. } => lerp(1.0, FAILED_ALPHA, eased(now, since, LIFT_MS)),
        _ => 1.0,
    }
}

pub fn adapter_base(menu: GameMenu, now: Millis) -> f32 {
    match menu {
        GameMenu::Pick(_) => PICK_BASE,
        GameMenu::Working { since, .. } => working_base(since, now),
        GameMenu::Linked { worked, since, .. } => lerp(
            working_base(worked, since),
            PORT_Y,
            eased(now, since, SEAT_MS),
        ),
        GameMenu::Failed { worked, since, .. } => working_base(worked, since),
        GameMenu::Unplug { since, .. } => lerp(PORT_Y, PICK_BASE, eased(now, since, UNPLUG_MS)),
    }
}

pub fn arc_alphas(menu: GameMenu, now: Millis) -> [f32; 3] {
    match menu {
        GameMenu::Pick(_) => [0.0; 3],
        GameMenu::Working { since, .. } => working_arcs(since, now),
        GameMenu::Linked { worked, since, .. } => {
            let from = working_arcs(worked, since);
            let t = eased(now, since, SEAT_MS);
            [
                lerp(from[0], 1.0, t),
                lerp(from[1], 1.0, t),
                lerp(from[2], 1.0, t),
            ]
        }
        GameMenu::Failed { worked, since, .. } => {
            let from = working_arcs(worked, since);
            let fade = 1.0 - eased(now, since, LIFT_MS);
            [from[0] * fade, from[1] * fade, from[2] * fade]
        }
        GameMenu::Unplug { since, .. } => {
            let fade = 1.0 - eased(now, since, UNPLUG_MS);
            [fade; 3]
        }
    }
}

pub fn clicks_alpha(menu: GameMenu, now: Millis) -> f32 {
    match menu {
        GameMenu::Linked { since, .. } if now.saturating_sub(since) >= SEAT_MS => 1.0,
        _ => 0.0,
    }
}

fn role_of(menu: GameMenu) -> LinkRow {
    match menu {
        GameMenu::Pick(role)
        | GameMenu::Working { role, .. }
        | GameMenu::Linked { role, .. }
        | GameMenu::Failed { role, .. }
        | GameMenu::Unplug { role, .. } => role,
    }
}

fn tex(out: &mut Vec<Draw>, s: Sprite, x: f32, y: f32, alpha: f32) {
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: s.w as f32,
        h: s.h as f32,
        tex: s.tex,
        alpha,
    });
}

pub fn draw_link_art(
    canvas: Canvas,
    menu: GameMenu,
    kind: LinkKind,
    now: Millis,
    s: &LinkSprites,
    out: &mut Vec<Draw>,
) {
    let start = out.len();
    let host = role_of(menu) == LinkRow::Host;
    let alpha = art_alpha(menu, now);
    let dx = canvas.centred(OUT_W as f32);
    let centre = canvas.w / 2.0;
    match kind {
        LinkKind::Cable => {
            let tip = plug_tip(menu, now);
            let plug = if host { s.plug_host } else { s.plug_join };
            let (x, y) = ((centre - PLUG_TIP_X).round(), (tip - PLUG_H as f32).round());
            let turn = plug_turn(menu, now);
            if turn == 0.0 {
                tex(out, plug, x, y, alpha);
            } else {
                out.push(Draw::Turned {
                    x,
                    y,
                    w: plug.w as f32,
                    h: plug.h as f32,
                    tex: plug.tex,
                    alpha,
                    turn,
                });
            }
            tex(out, s.port, dx, PORT_Y, 1.0);
            let clicks = clicks_alpha(menu, now);
            if clicks > 0.0 {
                tex(out, s.clicks, CLICKS_X + dx, CLICKS_Y, clicks);
            }
        }
        LinkKind::Wireless => {
            let base = adapter_base(menu, now);
            tex(
                out,
                s.adapter,
                centre - ADAPTER_BASE_X,
                base - ADAPTER_BASE_Y,
                alpha,
            );
            tex(out, s.port, dx, PORT_Y, 1.0);
            let dy = base - PORT_Y;
            for (i, a) in arc_alphas(menu, now).into_iter().enumerate() {
                if a <= 0.0 {
                    continue;
                }
                let (x, y, w, _) = ARCS[i];
                tex(out, s.arcs_right[i], x + dx, y + dy, a);
                tex(
                    out,
                    s.arcs_left[i],
                    OUT_W as f32 - x - w as f32 + dx,
                    y + dy,
                    a,
                );
            }
        }
    }
    if matches!(menu, GameMenu::Pick(_)) {
        tex(out, s.arrow_left, ARROW_LEFT_X + dx, ARROW_Y, ARROW_ALPHA);
        tex(out, s.arrow_right, ARROW_RIGHT_X + dx, ARROW_Y, ARROW_ALPHA);
    }
    crate::app::shift_down(&mut out[start..], canvas.h - slot_gfx::OUT_H as f32);
}

/// The Geist look: the setup screen is one plain panel on the plain ground, above the status bar.
pub const PLAIN_PANEL_W: u32 = 360;
pub const PLAIN_PANEL_H: u32 = 180;
const PLAIN_PAD: u32 = 20;
const PLAIN_TEXT_W: u32 = PLAIN_PANEL_W - 2 * PLAIN_PAD;
const PLAIN_RADIUS: f32 = 4.0;
const PLAIN_PANEL: [u8; 3] = [0x1d, 0x1e, 0x25];
pub const PLAIN_INK: [u8; 3] = [0xf6, 0xf4, 0xef];
pub const PLAIN_DIM: [u8; 3] = [0xb2, 0xb2, 0xbc];
pub const PLAIN_FAINT: [u8; 3] = [0x86, 0x87, 0x92];
const STATE_PX: f32 = 20.0;
const SMALL_PX: f32 = 14.0;
const STATE_H: u32 = 28;
const SMALL_H: u32 = 20;
const LABEL_MID: f32 = 30.0;
const STATE_MID: f32 = 62.0;
const HARDWARE_MID: f32 = 94.0;
const HINT_MID: f32 = 116.0;
const ARROW_W: u32 = 8;
const ARROW_H: u32 = 12;
const ARROW_GAP: f32 = 8.0;

/// Faces the plain panel draws itself, in the order of `LinkPlain::from_faces`.
pub fn plain_faces() -> Vec<UndoFace> {
    vec![
        plain_panel_face(),
        plain_line("Link play", SMALL_PX, PLAIN_FAINT),
        plain_line("Link cable", SMALL_PX, PLAIN_DIM),
        plain_line("Wireless adapter", SMALL_PX, PLAIN_DIM),
        plain_arrow(false),
        plain_arrow(true),
    ]
}

/// One left-aligned line at the panel's padding, `px` high type in `ink`, shrunk to fit the panel.
pub fn plain_line(label: &str, px: f32, ink: [u8; 3]) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let fitted = text::fit(font, label, PLAIN_TEXT_W as f32, 1, px, SMALL_PX.min(px));
    let width = text::line_width(font, label, fitted.px, fitted.tracking);
    let w = (width.ceil() as u32).clamp(1, PLAIN_TEXT_W);
    let h = if px > SMALL_PX { STATE_H } else { SMALL_H };
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    text::draw_left(&mut rgba, w, h, &fitted, 0.0, ink);
    UndoFace { rgba, w, h }
}

pub fn plain_state_line(label: &str) -> UndoFace {
    plain_line(label, STATE_PX, PLAIN_INK)
}

pub fn plain_hint_line(label: &str) -> UndoFace {
    plain_line(label, SMALL_PX, PLAIN_FAINT)
}

fn plain_panel_face() -> UndoFace {
    let (w, h) = (PLAIN_PANEL_W, PLAIN_PANEL_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let r = PLAIN_RADIUS;
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let qx = (fx - w as f32 / 2.0).abs() - (w as f32 / 2.0 - r);
            let qy = (fy - h as f32 / 2.0).abs() - (h as f32 / 2.0 - r);
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            let a = ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u8;
            let o = ((y * w + x) * 4) as usize;
            rgba[o..o + 3].copy_from_slice(&PLAIN_PANEL);
            rgba[o + 3] = a;
        }
    }
    UndoFace { rgba, w, h }
}

/// A small ink triangle, anti-aliased by supersampling.
fn plain_arrow(right: bool) -> UndoFace {
    let (w, h) = (ARROW_W, ARROW_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    const N: u32 = 4;
    for y in 0..h {
        for x in 0..w {
            let mut hit = 0;
            for sy in 0..N {
                for sx in 0..N {
                    let u = (x as f32 + (sx as f32 + 0.5) / N as f32) / w as f32;
                    let u = if right { u } else { 1.0 - u };
                    let v = ((y as f32 + (sy as f32 + 0.5) / N as f32) / h as f32 - 0.5).abs();
                    // The point is at u = 1; the base is the full height at u = 0.
                    if v <= 0.5 * (1.0 - u) {
                        hit += 1;
                    }
                }
            }
            let a = (hit * 255 / (N * N)) as u8;
            let o = ((y * w + x) * 4) as usize;
            rgba[o..o + 3].copy_from_slice(&PLAIN_INK);
            rgba[o + 3] = a;
        }
    }
    UndoFace { rgba, w, h }
}

pub type PlainFace = (TexId, u32, u32);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LinkPlain {
    pub panel: PlainFace,
    pub label: PlainFace,
    pub cable: PlainFace,
    pub wireless: PlainFace,
    pub arrow_left: PlainFace,
    pub arrow_right: PlainFace,
}

impl LinkPlain {
    pub fn from_faces(faces: &[PlainFace]) -> Option<LinkPlain> {
        let [panel, label, cable, wireless, arrow_left, arrow_right] = *faces else {
            return None;
        };
        Some(LinkPlain {
            panel,
            label,
            cable,
            wireless,
            arrow_left,
            arrow_right,
        })
    }
}

/// How much of the panel shows: the whole of it, until an ended link lets it go.
pub fn panel_alpha(menu: GameMenu, now: Millis) -> f32 {
    match menu {
        GameMenu::Unplug { since, .. } => 1.0 - eased(now, since, UNPLUG_MS),
        _ => 1.0,
    }
}

/// The panel's top-left: centred across, and centred in the room above the status bar.
pub fn plain_origin(canvas: Canvas) -> (f32, f32) {
    let x = canvas.centred(PLAIN_PANEL_W as f32).round();
    let y = ((canvas.h - BAR_H - PLAIN_PANEL_H as f32) / 2.0).floor();
    (x, y)
}

/// The panel with its label, state line, hardware and hint; arrows while the role is picked.
pub fn draw_plain_panel(
    canvas: Canvas,
    menu: GameMenu,
    kind: LinkKind,
    now: Millis,
    plain: Option<&LinkPlain>,
    (line, hint): (Option<PlainFace>, Option<PlainFace>),
    out: &mut Vec<Draw>,
) {
    let alpha = panel_alpha(menu, now);
    let (px, py) = plain_origin(canvas);
    let left = px + PLAIN_PAD as f32;
    let mut put = |(tex, w, h): PlainFace, x: f32, mid: f32| {
        out.push(Draw::Tex {
            x,
            y: (py + mid - h as f32 / 2.0).round(),
            w: w as f32,
            h: h as f32,
            tex,
            alpha,
        });
    };
    if let Some(art) = plain {
        put(art.panel, px, PLAIN_PANEL_H as f32 / 2.0);
        put(art.label, left, LABEL_MID);
    }
    if let Some(line) = line {
        put(line, left, STATE_MID);
    }
    if let Some(art) = plain {
        let hardware = match kind {
            LinkKind::Cable => art.cable,
            LinkKind::Wireless => art.wireless,
        };
        put(hardware, left, HARDWARE_MID);
    }
    if let Some(hint) = hint {
        put(hint, left, HINT_MID);
    }
    if let (Some(art), GameMenu::Pick(_)) = (plain, menu) {
        let right = px + (PLAIN_PANEL_W - PLAIN_PAD) as f32;
        put(art.arrow_right, right - ARROW_W as f32, STATE_MID);
        let x = right - 2.0 * ARROW_W as f32 - ARROW_GAP;
        put(art.arrow_left, x, STATE_MID);
    }
}
