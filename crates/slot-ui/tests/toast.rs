#![cfg_attr(feature = "geist", allow(unused_imports, dead_code))]

use slot_store::{GbColors, GbPalette};
use slot_ui::{
    toast_face, toast_face_text, toast_rect, Canvas, Draw, Hud, HudKind, Icon, QuickRow, TexId,
    Toast, ALARM_BAND_H, OUT_H, OUT_W, PLATE_H,
};

#[cfg(feature = "geist")]
const LEVEL_GLYPHS: usize = 16;

#[test]
fn saving_and_loading_say_which_one_happened() {
    assert_eq!(Toast::StateSaved.text(), "State Saved");
    assert_eq!(Toast::StateLoaded.text(), "State Loaded");
}

#[test]
fn the_link_shortcut_on_the_wrong_core_says_to_switch() {
    assert_eq!(Toast::NeedsGpsp.text(), "Please switch to gpSP");
    let f = toast_face(Toast::NeedsGpsp);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn sunlight_on_gpsp_says_to_switch_to_mgba() {
    assert_eq!(Toast::NeedsMgba.text(), "Please switch to mGBA");
    let f = toast_face(Toast::NeedsMgba);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn a_cart_gpsp_cannot_link_says_there_is_no_link() {
    assert_eq!(Toast::NoLink.text(), "No link support");
    assert_eq!(Toast::NoWifi.text(), "This device has no Wi-Fi");
    let f = toast_face(Toast::NoLink);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn the_link_ending_says_who_ended_it() {
    assert_eq!(Toast::LinkEnded.text(), "Link ended");
    assert_eq!(Toast::PeerEnded.text(), "Your friend unplugged");
}

#[test]
fn the_banner_says_what_happened_and_never_what_is_on_screen() {
    let all = Toast::all();
    assert_eq!(
        all[..32],
        [
            Toast::StateSaved,
            Toast::StateLoaded,
            Toast::GameReset,
            Toast::ShotCaptured,
            Toast::ShotFailed,
            Toast::NeedsGpsp,
            Toast::NeedsMgba,
            Toast::NoLink,
            Toast::NoWifi,
            Toast::LinkEnded,
            Toast::PeerEnded,
            Toast::BiosMismatch,
            Toast::ColourOn,
            Toast::ColourOff,
            Toast::ShaderOff,
            Toast::ShaderLcd3x,
            Toast::ShaderGrid,
            Toast::ShaderDot,
            Toast::ShaderSimpletex,
            Toast::ShaderShimmerless,
            Toast::CardUnwritable,
            Toast::CardRepair,
            Toast::CardRepairCharge,
            Toast::CardRepaired,
            Toast::CardRepairFailed,
            Toast::Forgotten,
            Toast::Collection,
            Toast::KidUnlocked,
            Toast::TintOff,
            Toast::TintLow,
            Toast::TintMedium,
            Toast::TintHigh,
        ],
        "a banner was added or dropped: every face is uploaded by its place in this list"
    );
    // The personal build adds one fixed banner, for the low battery.
    #[cfg(feature = "snes")]
    {
        assert_eq!(all[32], Toast::BatteryLow);
        assert_eq!(all[33], Toast::TimesUp);
    }
    let fixed = 32 + 2 * cfg!(feature = "snes") as usize;
    let palettes = GbColors::all().count();
    assert_eq!(palettes, 49);
    assert_eq!(
        all[fixed..fixed + palettes],
        GbColors::all().map(Toast::Palette).collect::<Vec<_>>()[..],
        "the palette banners do not follow the fixed ones in palette order"
    );
    // The Geist look ends the list with 16 pieces of type for the level panel.
    #[cfg(feature = "geist")]
    let all = &all[..all.len() - LEVEL_GLYPHS];
    // The SNES build ends the list with its own two warnings, which name X and Y.
    #[cfg(feature = "snes")]
    let all = &all[..all.len() - QuickRow::SNES_RENAMED.len()];
    assert_eq!(
        all[fixed + palettes..],
        QuickRow::ALL
            .into_iter()
            .filter(|r| r.binds())
            .map(Toast::Duplicate)
            .collect::<Vec<_>>()[..],
        "the duplicate warnings do not follow the palettes in row order"
    );
    for (i, t) in all.iter().enumerate() {
        assert_eq!(t.index(), i, "{t:?} does not answer to its own place");
        let f = toast_face(*t);
        assert!(
            f.rgba.chunks(4).any(|p| p[3] > 0),
            "{t:?} rastered to a blank banner"
        );
    }
}

// Measures the ink of capitals, which the Geist look does not set.
#[cfg(not(feature = "geist"))]
#[test]
fn no_toast_is_shrunk_to_fit_its_box() {
    let rows = |t: Toast| {
        let f = toast_face(t);
        let (w, h) = (f.w as usize, f.h as usize);
        let ink = |x: usize, y: usize| f.rgba[(y * w + x) * 4 + 3] > 0;
        let mut from = 0;
        if t.icon().is_some() {
            let cols: Vec<usize> = (0..w).filter(|x| (0..h).any(|y| ink(*x, y))).collect();
            let gap = cols
                .windows(2)
                .position(|p| p[1] - p[0] > 3)
                .expect("no icon gap");
            from = cols[gap + 1];
        }
        let inked: Vec<usize> = (0..h).filter(|y| (from..w).any(|x| ink(x, *y))).collect();
        let first = *inked.first().expect("the banner is blank");
        let last = *inked.last().expect("the banner is blank");
        (first, last)
    };
    let (top, bottom) = rows(Toast::StateSaved);
    for t in Toast::all().into_iter().filter(|t| !t.alarm()) {
        let (a, b) = rows(t);
        assert!(
            a.abs_diff(top) <= 1 && b.abs_diff(bottom) <= 1,
            "{t:?} sits on rows {a}..{b} where the others sit on {top}..{bottom}, so it was shrunk to fit"
        );
    }
}

#[test]
fn a_toast_fades_on_the_same_curve_as_the_bar() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    assert!(h.toast_visible(2_499));
    assert!(!h.toast_visible(2_500));
}

#[test]
fn saying_the_same_thing_twice_re_shows_it_rather_than_stacking() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    h.toast(Toast::StateSaved, 2_400);
    assert_eq!(h.said(3_400), Some(Toast::StateSaved), "it did not re-show");
    assert_eq!(h.said(3_900), None, "it never faded");
}

#[test]
fn a_second_banner_replaces_the_first() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    h.toast(Toast::LinkEnded, 1_100);
    assert_eq!(h.said(1_200), Some(Toast::LinkEnded));
}

#[test]
fn a_toast_is_centred() {
    let (x, _, w, _) = toast_rect(Canvas::FRAMED, Toast::StateSaved);
    assert_eq!(x + w / 2.0, OUT_W as f32 / 2.0);
}

#[test]
fn a_toast_carries_its_own_halo() {
    let f = toast_face(Toast::StateSaved);
    let dark = f
        .rgba
        .chunks(4)
        .any(|p| p[3] > 0 && p[0] < 0x40 && p[1] < 0x40 && p[2] < 0x40);
    assert!(dark, "there is nothing dark behind the type");
}

// The Geist look draws a panel and no full-width plate.
#[cfg(not(feature = "geist"))]
#[test]
fn a_toast_sits_in_the_plate_band_and_is_backed_by_it() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 0);
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut out);

    let plate = out
        .iter()
        .find(|d| matches!(d, Draw::Rect { w, .. } if *w == OUT_W as f32))
        .expect("the toast has nothing to be read against");
    let Draw::Rect { colour, h: ph, .. } = plate else {
        unreachable!()
    };
    assert!(colour[3] > 0.6, "the plate is too faint to give contrast");
    assert!((*ph - PLATE_H).abs() < 0.01, "the plate is not the band");

    let (_, y, _, th) = toast_rect(Canvas::FRAMED, Toast::StateSaved);
    assert!(
        y >= 0.0 && y + th <= PLATE_H,
        "the toast at {y} is outside the band"
    );
}

#[test]
fn a_toast_takes_the_band_from_the_bar() {
    let mut h = Hud::new();
    h.show(HudKind::Volume, 50, false, 0);
    let mut bar_only = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut bar_only);
    let bars = bar_only.len();

    h.toast(Toast::StateSaved, 0);
    let mut both = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut both);
    assert!(
        both.len() < bars,
        "the bar is still drawn underneath the toast"
    );
}

#[test]
fn a_palette_banner_names_the_palette_without_its_boot_combo() {
    let p = GbPalette::parse("GBC Dark Green →A").unwrap();
    assert_eq!(
        Toast::Palette(GbColors::Palette(p)).text(),
        "GBC Dark Green"
    );
    assert_eq!(Toast::Palette(GbColors::Auto).text(), "Auto");
}

fn band(h: &Hud, now: u64) -> Option<(f32, f32, [f32; 4])> {
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, now, &mut out);
    out.iter().rev().find_map(|d| match d {
        Draw::Rect {
            y, w, h, colour, ..
        } if *w == OUT_W as f32 && *h == ALARM_BAND_H => Some((*y, *h, *colour)),
        _ => None,
    })
}

#[test]
fn the_card_alarm_stays_up_until_it_is_cleared() {
    let mut h = Hud::new();
    h.set_alarm(true, 1_000);
    assert!(
        band(&h, 3_600_000).is_some(),
        "the alarm went away by itself"
    );
    h.set_alarm(false, 3_600_001);
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 3_600_002, &mut out);
    assert!(out.is_empty(), "the alarm outlived a write that landed");
}

#[test]
fn the_card_alarm_is_a_red_band_across_the_middle_that_pulses() {
    let mut h = Hud::new();
    h.set_alarm(true, 0);
    let (y, bh, bright) = band(&h, 0).expect("no alarm band");
    let middle = OUT_H as f32 / 2.0;
    assert!(
        (y + bh / 2.0 - middle).abs() < 0.5,
        "the band is not centred"
    );
    assert!(
        bright[0] > 2.0 * bright[1] && bright[0] > 2.0 * bright[2],
        "{bright:?} is not red"
    );
    let (_, _, dim) = band(&h, 250).unwrap();
    assert!(
        dim[0] < bright[0] - 0.2,
        "the band did not pulse: {bright:?} then {dim:?}"
    );
}

#[test]
fn a_second_failure_does_not_restart_the_pulse() {
    let mut h = Hud::new();
    h.set_alarm(true, 0);
    h.set_alarm(true, 250);
    let mut fresh = Hud::new();
    fresh.set_alarm(true, 0);
    assert_eq!(band(&h, 500), band(&fresh, 500));
}

#[test]
fn the_card_alarm_text_is_large_and_inside_its_band() {
    let alarm = toast_face(Toast::CardUnwritable);
    let toast = toast_face(Toast::StateSaved);
    assert!(alarm.h > toast.h && alarm.w > toast.w);
    let (x, y, w, th) = toast_rect(Canvas::FRAMED, Toast::CardUnwritable);
    let top = (OUT_H as f32 - ALARM_BAND_H) / 2.0;
    assert!(
        y >= top && y + th <= top + ALARM_BAND_H,
        "the alarm text overhangs its band"
    );
    assert_eq!(x + w / 2.0, OUT_W as f32 / 2.0);
}

#[test]
fn the_card_alarm_is_drawn_over_the_volume_bar() {
    let mut h = Hud::new();
    h.set_alarm(true, 0);
    h.show(HudKind::Volume, 50, false, 1_000);
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 1_100, &mut out);
    let alarm = out
        .iter()
        .position(|d| matches!(d, Draw::Rect { h, .. } if *h == ALARM_BAND_H))
        .expect("the bar hid the alarm");
    assert!(alarm > 0, "the bar was not drawn under the alarm");
    assert!(
        out[alarm + 1..]
            .iter()
            .all(|d| matches!(d, Draw::Tex { .. })),
        "something was drawn over the alarm band"
    );
}

#[test]
fn the_card_alarm_says_what_failed_and_what_it_costs() {
    assert_eq!(Toast::CardUnwritable.text(), "Can't write to SD card");
    assert_eq!(
        Toast::CardUnwritable.detail(),
        Some("Progress is not being saved")
    );
    assert_eq!(Toast::StateSaved.detail(), None);
}

#[test]
fn the_card_alarm_inks_both_of_its_lines() {
    let f = toast_face(Toast::CardUnwritable);
    let inked = |rows: std::ops::Range<u32>| {
        rows.into_iter()
            .any(|y| (0..f.w).any(|x| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x80))
    };
    let half = f.h / 2;
    assert!(inked(0..half), "the first line is blank");
    assert!(inked(half + 8..f.h), "the second line is blank");
}

#[test]
fn a_card_that_can_be_repaired_says_how() {
    assert!(Toast::CardRepair.alarm());
    assert_eq!(Toast::CardRepair.text(), Toast::CardUnwritable.text());
    assert_eq!(
        Toast::CardRepair.detail(),
        Some("Press SELECT + START to repair")
    );
    assert!(!Toast::CardRepaired.alarm());
    assert!(!Toast::CardRepairFailed.alarm());
}

#[test]
fn the_alarm_band_carries_the_banner_it_was_given() {
    let ids: Vec<TexId> = (0..Toast::all().len()).map(TexId::from_raw).collect();
    let alarm_tex = |h: &Hud| {
        let mut out = Vec::new();
        h.draw(Canvas::FRAMED, 0, &mut out);
        out.iter().find_map(|d| match d {
            Draw::Tex { tex, .. } => Some(*tex),
            _ => None,
        })
    };
    let mut h = Hud::new();
    h.set_toasts(ids.clone());
    h.set_alarm(true, 0);
    assert_eq!(alarm_tex(&h), Some(ids[Toast::CardUnwritable.index()]));
    h.set_alarm_toast(Toast::CardRepair);
    assert_eq!(alarm_tex(&h), Some(ids[Toast::CardRepair.index()]));
}

// Measures the ink of capitals, which the Geist look does not set.
#[cfg(not(feature = "geist"))]
#[test]
fn the_repair_prompt_line_keeps_every_word() {
    let f = slot_ui::menu_detail_face("slot restarts when it is done.");
    let inked: Vec<bool> = (0..f.w as usize)
        .map(|x| (0..f.h as usize).any(|y| f.rgba[(y * f.w as usize + x) * 4 + 3] > 0))
        .collect();
    let first = inked.iter().position(|i| *i).expect("blank line");
    let last = inked.iter().rposition(|i| *i).unwrap();
    let mut gaps = 0;
    let mut run = 0;
    for i in &inked[first..=last] {
        if *i {
            if run >= 7 {
                gaps += 1;
            }
            run = 0;
        } else {
            run += 1;
        }
    }
    assert_eq!(gaps + 1, 6, "the line kept {} of its 6 words", gaps + 1);
}

#[test]
fn a_repair_result_stays_up_longer_than_a_toast() {
    for t in [Toast::CardRepaired, Toast::CardRepairFailed] {
        let mut h = Hud::new();
        h.toast(t, 1_000);
        assert!(h.toast_visible(6_999), "{t:?} went before it could be read");
        assert!(!h.toast_visible(7_000), "{t:?} never went");
    }
}

#[test]
fn the_shot_toast_says_screenshot_captured_beside_a_camera() {
    assert_eq!(Toast::ShotCaptured.text(), "Screenshot Captured");
    assert_eq!(Toast::ShotCaptured.icon(), Some(Icon::Camera));
    let f = toast_face(Toast::ShotCaptured);
    let beside = toast_face(Toast::Duplicate(QuickRow::ScSave));
    assert_eq!(
        (f.w, f.h),
        (beside.w, beside.h),
        "the camera is not laid out beside the words"
    );
    let warning = f
        .rgba
        .chunks(4)
        .any(|p| p[3] > 0xc0 && p[0] > 0xf0 && (0xa0..0xd0).contains(&p[1]) && p[2] < 0x50);
    assert!(!warning, "the camera is inked like a warning");
}

#[test]
fn a_failed_shot_says_so_beside_the_alert() {
    assert_eq!(Toast::ShotFailed.text(), "Screenshot Failed");
    assert_eq!(Toast::ShotFailed.icon(), Some(Icon::Alert));
}

fn ink_bands(f: &slot_ui::CartFace) -> Vec<(u32, u32, u32)> {
    let lit = |x: u32, y: u32| {
        let p = &f.rgba[((y * f.w + x) * 4) as usize..][..4];
        p[3] > 0x80 && p[0] > 0x80
    };
    let mut bands = Vec::new();
    let mut open: Option<u32> = None;
    for y in 0..=f.h {
        let inked = y < f.h && (0..f.w).any(|x| lit(x, y));
        match (inked, open) {
            (true, None) => open = Some(y),
            (false, Some(top)) => {
                let cols: Vec<u32> = (0..f.w)
                    .filter(|x| (top..y).any(|yy| lit(*x, yy)))
                    .collect();
                bands.push((
                    top,
                    y - top,
                    cols.last().unwrap() - cols.first().unwrap() + 1,
                ));
                open = None;
            }
            _ => {}
        }
    }
    bands
}

#[test]
fn a_short_toast_stays_on_one_line() {
    let f = toast_face_text(Toast::Collection, "Added 2 to Pokemon");
    assert_eq!(ink_bands(&f).len(), 1, "{:?}", ink_bands(&f));
}

// Measures the ink of capitals, which the Geist look does not set.
#[cfg(not(feature = "geist"))]
#[test]
fn a_long_toast_wraps_onto_two_even_lines_at_full_size() {
    let short = ink_bands(&toast_face(Toast::StateSaved));
    let f = toast_face_text(
        Toast::Collection,
        match cfg!(feature = "geist") {
            // Geist sets more on a line, so the personal look needs a longer name to wrap.
            true => "Removed from A Very Long Collection Name That Goes On And On",
            false => "Removed from A Very Long Collection Name",
        },
    );
    let bands = ink_bands(&f);
    assert_eq!(bands.len(), 2, "{bands:?}");
    for (_, h, _) in &bands {
        assert_eq!(
            *h, short[0].1,
            "a wrapped line was shrunk: {bands:?} against {short:?}"
        );
    }
    let (a, b) = (bands[0].2, bands[1].2);
    assert!(
        a.min(b) * 10 >= a.max(b) * 6,
        "the lines are {a} and {b} px wide"
    );
}

// The Geist toast is a panel set smaller than the shelf title.
#[cfg(not(feature = "geist"))]
#[test]
fn a_toast_is_set_the_size_of_the_shelf_title() {
    let toast = ink_bands(&toast_face(Toast::StateSaved))[0].1;
    let heading = slot_ui::heading_text_face("State Saved", true);
    let title = ink_bands(&slot_ui::CartFace {
        rgba: heading.rgba,
        w: heading.w,
        h: heading.h,
    })[0]
        .1;
    assert_eq!(toast, title);
}

// The Geist look grows the panel, not a band.
#[cfg(not(feature = "geist"))]
#[test]
fn a_two_line_toast_deepens_the_band_to_hold_it() {
    let mut h = Hud::new();
    h.set_toasts((0..Toast::all().len()).map(TexId::from_raw).collect());
    h.toast_saying(
        Toast::Collection,
        "Removed from A Very Long Collection Name That Goes On And On",
        0,
    );
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut out);
    let band = out
        .iter()
        .find_map(|d| match d {
            Draw::Rect { w, h, .. } if *w == OUT_W as f32 => Some(*h),
            _ => None,
        })
        .unwrap();
    let (y, th) = out
        .iter()
        .find_map(|d| match d {
            Draw::Tex { y, h, .. } => Some((*y, *h)),
            _ => None,
        })
        .unwrap();
    assert!(band > PLATE_H, "the band stayed {band} px");
    assert!(
        y >= 0.0 && y + th <= band,
        "the toast at {y}+{th} spills out of a {band} px band"
    );
}

// The Geist toast is a panel set smaller than the heading.
#[cfg(not(feature = "geist"))]
#[test]
fn an_edit_heading_is_set_the_size_of_a_toast() {
    let toast = ink_bands(&toast_face(Toast::StateSaved))[0].1;
    let heading = slot_ui::heading_text_face("State Saved", false);
    let set = ink_bands(&slot_ui::CartFace {
        rgba: heading.rgba,
        w: heading.w,
        h: heading.h,
    })[0]
        .1;
    assert_eq!(set, toast);
}

#[test]
fn the_kid_mode_unlock_toast_stays_on_one_line() {
    let f = toast_face(Toast::KidUnlocked);
    assert_eq!(ink_bands(&f).len(), 1, "{:?}", ink_bands(&f));
    assert_eq!(Toast::KidUnlocked.text(), "Kid Mode is off until restart");
}

#[test]
fn the_lcd_shader_toast_says_lcd_on_every_panel() {
    assert_eq!(Toast::ShaderLcd3x.text(), "Shader: LCD");
}

#[cfg(feature = "geist")]
mod geist_look {
    use super::*;
    use slot_ui::CartFace;

    const PANEL: [u8; 3] = [0x1d, 0x1e, 0x25];
    const LONG: &str = "Removed from A Very Long Collection Name That Goes On And On";

    // The box of the face's opaque pixels: left, top, right and bottom, inclusive.
    fn panel_box(f: &CartFace) -> (u32, u32, u32, u32) {
        let mut b = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..f.h {
            for x in 0..f.w {
                if f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0 {
                    b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
                }
            }
        }
        b
    }

    fn alpha(f: &CartFace, x: u32, y: u32) -> u8 {
        f.rgba[((y * f.w + x) * 4 + 3) as usize]
    }

    fn faces() -> Vec<TexId> {
        (0..Toast::all().len()).map(TexId::from_raw).collect()
    }

    #[test]
    fn a_toast_is_a_panel_centred_and_twenty_pixels_from_the_top() {
        for t in [Toast::StateSaved, Toast::KidUnlocked, Toast::NoWifi] {
            let f = toast_face(t);
            let (x, y, _, _) = toast_rect(Canvas::FRAMED, t);
            let (l, top, r, bottom) = panel_box(&f);
            let (left, right) = (x + l as f32, x + r as f32 + 1.0);
            assert_eq!((left + right) / 2.0, OUT_W as f32 / 2.0, "{t:?}");
            assert_eq!(y + top as f32, 20.0, "{t:?} is not 20 px from the top");
            assert_eq!(bottom - top + 1, 40, "{t:?} is not 40 px tall");
            assert!(right - left <= OUT_W as f32 - 40.0, "{t:?} is too wide");
            assert!(right - left >= 200.0, "{t:?} is narrower than 200 px");
        }
    }

    #[test]
    fn a_toast_panel_is_its_text_plus_twenty_pixels_each_side() {
        let w = |s: &str| {
            let (l, _, r, _) = panel_box(&toast_face_text(Toast::Collection, s));
            r - l + 1
        };
        let (a, b) = (
            w("Added 2 to Pokemon"),
            w("Added 2 to Pokemon and a few more"),
        );
        assert!(b > a, "a longer line did not widen the panel");
        assert_eq!(w("OK"), 200, "a short toast is not 200 px wide");
    }

    #[test]
    fn a_toast_panel_has_see_through_corners_and_a_solid_middle() {
        let f = toast_face(Toast::StateSaved);
        let (l, t, r, b) = panel_box(&f);
        for (x, y) in [(l, t), (r, t), (l, b), (r, b)] {
            assert_eq!(alpha(&f, x, y), 0, "the corner at {x},{y} is solid");
        }
        assert_eq!(alpha(&f, l + 2, t), 0xff);
        let at = ((t + 2) * f.w + l + 4) as usize * 4;
        assert_eq!(f.rgba[at..at + 3], PANEL, "not the panel colour");
        assert_eq!(f.rgba[at + 3], 0xff);
    }

    #[test]
    fn a_toast_draws_a_panel_and_no_plate() {
        let mut h = Hud::new();
        h.set_toasts(faces());
        h.toast(Toast::StateSaved, 0);
        let mut out = Vec::new();
        h.draw(Canvas::FRAMED, 0, &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(matches!(out[0], Draw::Tex { y, .. } if y == 20.0));
    }

    #[test]
    fn a_two_line_toast_is_taller_and_still_holds_its_text() {
        let one = toast_face_text(Toast::Collection, "Added 2 to Pokemon");
        let two = toast_face_text(Toast::Collection, LONG);
        let (_, one_top, _, one_bottom) = panel_box(&one);
        let (l, top, r, bottom) = panel_box(&two);
        assert!(
            bottom - top > one_bottom - one_top,
            "the panel did not grow"
        );
        assert!(
            r - l < OUT_W - 40,
            "the panel is wider than the screen less 40"
        );
        let rows: Vec<u32> = (top..=bottom)
            .filter(|y| {
                (l..=r).any(|x| {
                    let at = ((y * two.w + x) * 4) as usize;
                    two.rgba[at] > 0xc0 && two.rgba[at + 3] == 0xff
                })
            })
            .collect();
        let (first, last) = (rows[0], *rows.last().unwrap());
        assert!(
            first >= top + 4 && last + 4 <= bottom,
            "text touches the edge"
        );
        let gaps = rows.windows(2).filter(|p| p[1] - p[0] > 1).count();
        assert_eq!(gaps, 1, "the text is not two lines: {rows:?}");

        let mut h = Hud::new();
        h.set_toasts(faces());
        h.toast_saying(Toast::Collection, LONG, 0);
        let mut out = Vec::new();
        h.draw(Canvas::FRAMED, 0, &mut out);
        assert!(matches!(out[0], Draw::Tex { h, .. } if h >= two.h as f32));
    }

    // Composites a draw list onto a dark 720x480 picture, as the screen would show it.
    // The face of `said` is set as the app sets it, with the words that were really said.
    fn paint(out: &[Draw], said: Option<(Toast, &str)>) -> Vec<u8> {
        let faces: Vec<CartFace> = Toast::all()
            .into_iter()
            .map(|t| match said {
                Some((s, words)) if s == t => toast_face_text(t, words),
                _ => toast_face(t),
            })
            .collect();
        let mut px: Vec<[f32; 3]> = vec![[0.05, 0.05, 0.07]; (OUT_W * OUT_H) as usize];
        let mut put = |x: i32, y: i32, c: [f32; 3], a: f32| {
            if x >= 0 && y >= 0 && (x as u32) < OUT_W && (y as u32) < OUT_H {
                let p = &mut px[(y as u32 * OUT_W + x as u32) as usize];
                for i in 0..3 {
                    p[i] = p[i] * (1.0 - a) + c[i] * a;
                }
            }
        };
        for d in out {
            match *d {
                Draw::Rect { x, y, w, h, colour } => {
                    for yy in y as i32..(y + h) as i32 {
                        for xx in x as i32..(x + w) as i32 {
                            put(xx, yy, [colour[0], colour[1], colour[2]], colour[3]);
                        }
                    }
                }
                Draw::Tex {
                    x, y, tex, alpha, ..
                } => {
                    let f = &faces[(0..faces.len())
                        .find(|i| TexId::from_raw(*i) == tex)
                        .unwrap()];
                    for fy in 0..f.h {
                        for fx in 0..f.w {
                            let at = ((fy * f.w + fx) * 4) as usize;
                            let c = std::array::from_fn(|i| f32::from(f.rgba[at + i]) / 255.0);
                            let a = f32::from(f.rgba[at + 3]) / 255.0 * alpha;
                            put(x as i32 + fx as i32, y as i32 + fy as i32, c, a);
                        }
                    }
                }
                _ => {}
            }
        }
        px.iter()
            .flat_map(|p| p.map(|c| (c * 255.0).round() as u8))
            .collect()
    }

    fn write(name: &str, rgb: &[u8]) {
        let Some(dir) = std::env::var_os("SCRATCH_PNG_DIR") else {
            return;
        };
        let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(rgb).unwrap();
    }

    #[test]
    fn the_new_overlays_can_be_looked_at() {
        let draw = |h: &Hud, said| {
            let mut out = Vec::new();
            h.draw(Canvas::FRAMED, 0, &mut out);
            paint(&out, said)
        };
        let mut h = Hud::new();
        h.set_toasts(faces());
        h.toast(Toast::StateSaved, 0);
        write("toast-one-line.png", &draw(&h, None));
        h.toast_saying(Toast::Collection, LONG, 0);
        write(
            "toast-two-lines.png",
            &draw(&h, Some((Toast::Collection, LONG))),
        );
        h.toast(Toast::ShotCaptured, 0);
        write("toast-icon.png", &draw(&h, None));
        let mut h = Hud::new();
        h.set_toasts(faces());
        h.show(HudKind::Volume, 62, false, 0);
        write("volume.png", &draw(&h, None));
        h.show(HudKind::Brightness, 3, false, 0);
        write("brightness.png", &draw(&h, None));
    }
}
