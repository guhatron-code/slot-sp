use slot_gfx::{
    Compositor, HeadlessSurface, ScreenEffect, OUT_H, OUT_W, SRC_H, SRC_W, WHOLE_TEXTURE,
};
use std::sync::{Mutex, MutexGuard, PoisonError};

static GL: Mutex<()> = Mutex::new(());

fn compositor() -> Option<(MutexGuard<'static, ()>, HeadlessSurface, Compositor)> {
    let guard = GL.lock().unwrap_or_else(PoisonError::into_inner);
    let surface = HeadlessSurface::new().ok()?;
    let compositor = Compositor::new(&surface).ok()?;
    Some((guard, surface, compositor))
}

fn px(frame: &[u8], x: usize, y: usize) -> [u8; 3] {
    let o = (y * OUT_W as usize + x) * 4;
    [frame[o], frame[o + 1], frame[o + 2]]
}

fn split(w: u32, h: u32, left: [u8; 3], right: [u8; 3]) -> Vec<u8> {
    (0..(w * h) as usize)
        .flat_map(|i| {
            let rgb = if ((i % w as usize) as u32) < w / 2 {
                left
            } else {
                right
            };
            [rgb[2], rgb[1], rgb[0], 0]
        })
        .collect()
}

fn shown(c: &mut Compositor, xrgb: &[u8]) -> Vec<u8> {
    c.set_screen_effect(ScreenEffect::None);
    c.set_screen_power(1.0);
    c.set_game_source_rect(WHOLE_TEXTURE);
    c.begin_frame();
    c.upload_game(xrgb);
    c.draw_game();
    c.read_frame()
}

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

#[test]
fn source_size_starts_at_240x160() {
    let Some((_g, _s, c)) = compositor() else {
        return;
    };
    assert_eq!(c.game_source_size(), (240, 160));
    assert_eq!((SRC_W, SRC_H), (240, 160));
}

#[test]
fn a_256x224_frame_draws_after_resizing() {
    let Some((_g, _s, mut c)) = compositor() else {
        return;
    };
    c.set_game_source_size(256, 224);
    assert_eq!(c.game_source_size(), (256, 224));
    let frame = shown(&mut c, &split(256, 224, RED, BLUE));
    let (w, h) = (OUT_W as usize, OUT_H as usize);
    assert_eq!(px(&frame, w / 4, h / 2), RED, "25% across is not red");
    assert_eq!(px(&frame, w * 3 / 4, h / 2), BLUE, "75% across is not blue");
    assert_ne!(px(&frame, 0, 0), [0, 0, 0], "top left is black");
    assert_ne!(
        px(&frame, w - 1, h - 1),
        [0, 0, 0],
        "bottom right is black: only part of the source is shown"
    );
}

#[test]
fn a_short_buffer_is_ignored_at_the_new_size() {
    let Some((_g, _s, mut c)) = compositor() else {
        return;
    };
    c.set_game_source_size(256, 224);
    let before = shown(&mut c, &split(256, 224, RED, BLUE));
    let after = shown(&mut c, &split(SRC_W, SRC_H, BLUE, RED));
    assert!(
        after == before,
        "a 240x160 buffer replaced the 256x224 picture"
    );
}

#[test]
fn resizing_back_restores_240x160() {
    let Some((_g, _s, mut c)) = compositor() else {
        return;
    };
    let gba: Vec<u8> = (0..(SRC_W * SRC_H) as usize)
        .flat_map(|i| {
            let (x, y) = (i % SRC_W as usize, i / SRC_W as usize);
            [
                (x * 31 + y * 11) as u8,
                (x * 13 + y * 29) as u8,
                (x * 7 + y * 3) as u8,
                0,
            ]
        })
        .collect();
    let before = shown(&mut c, &gba);

    c.set_game_source_size(256, 224);
    shown(&mut c, &split(256, 224, RED, BLUE));
    c.set_game_source_size(SRC_W, SRC_H);
    assert_eq!(c.game_source_size(), (240, 160));
    let after = shown(&mut c, &gba);
    assert!(
        after == before,
        "a 240x160 upload draws differently after a round trip"
    );
}
