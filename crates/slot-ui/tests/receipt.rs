use qrcode::{EcLevel, QrCode, Version};
use slot_ui::{receipt_blank, receipt_face, ReceiptText, UndoFace};

const URL: &str = "http://192.168.1.42/?pin=4821";

fn modules(url: &str) -> Vec<Vec<bool>> {
    let code = QrCode::with_version(url.as_bytes(), Version::Normal(3), EcLevel::M).unwrap();
    let w = code.width();
    code.to_colors()
        .chunks(w)
        .map(|r| r.iter().map(|c| *c == qrcode::Color::Dark).collect())
        .collect()
}

fn text(host: Option<&str>, ip: &str) -> ReceiptText {
    ReceiptText {
        host: host.map(str::to_string),
        ip: ip.to_string(),
        pin: "4821".to_string(),
    }
}

#[cfg(not(feature = "geist"))]
fn dark(f: &UndoFace, x: u32, y: u32) -> bool {
    let i = ((y * f.w + x) * 4) as usize;
    f.rgba[i + 3] > 200
        && (f.rgba[i] as u32 + f.rgba[i + 1] as u32 + f.rgba[i + 2] as u32) < 3 * 140
}

#[cfg(not(feature = "geist"))]
fn ink_rows(f: &UndoFace) -> Vec<u32> {
    (0..f.h)
        .filter(|&y| (0..f.w).any(|x| dark(f, x, y)))
        .collect()
}

// Stock slot's look; the Geist look draws this differently.
#[cfg(not(feature = "geist"))]
#[test]
fn face_is_paper_sized() {
    let f = receipt_face(&modules(URL), &text(None, "192.168.1.42"));
    assert_eq!((f.w, f.h), (226, 425));
    assert_eq!(f.rgba.len(), 226 * 425 * 4);
    assert_eq!(f.rgba[3], 0);
    assert_eq!(f.rgba[((200 * 226 + 113) * 4 + 3) as usize], 255);
    let bottom = ((424 * 226) * 4 + 3) as usize;
    assert_eq!(f.rgba[bottom], 0);
}

#[test]
fn same_input_gives_same_pixels() {
    let m = modules(URL);
    let t = text(Some("GAMEBIT.LOCAL"), "192.168.1.42");
    assert_eq!(receipt_face(&m, &t).rgba, receipt_face(&m, &t).rgba);
}

// Stock slot's look; the Geist look draws this differently.
#[cfg(not(feature = "geist"))]
#[test]
fn qr_starts_forty_down() {
    let f = receipt_face(&modules(URL), &text(None, "192.168.1.42"));
    assert_eq!(ink_rows(&f)[0], 40);
}

// Stock slot's look; the Geist look draws this differently.
#[cfg(not(feature = "geist"))]
#[test]
fn longest_address_stays_inside_the_margins() {
    let f = receipt_face(
        &modules(URL),
        &text(Some("GAMEBIT.LOCAL:2003"), "192.168.100.200:2003"),
    );
    for y in 0..f.h {
        for x in (0..10).chain(216..226) {
            assert!(!dark(&f, x, y), "ink at {x},{y}");
        }
    }
}

// Stock slot's look; the Geist look draws this differently.
#[cfg(not(feature = "geist"))]
#[test]
fn no_host_omits_the_line() {
    let m = modules(URL);
    let with = receipt_face(&m, &text(Some("GAMEBIT.LOCAL"), "192.168.1.42"));
    let without = receipt_face(&m, &text(None, "192.168.1.42"));
    let last = |f: &UndoFace| ink_rows(f).into_iter().rfind(|y| *y < 368).unwrap();
    assert!(last(&without) < last(&with));
}

#[test]
fn a_host_too_long_to_fit_is_left_off() {
    let m = modules(URL);
    let long = format!("{}.LOCAL:2003", "A".repeat(63));
    let with = receipt_face(&m, &text(Some(&long), "192.168.1.42"));
    let without = receipt_face(&m, &text(None, "192.168.1.42"));
    assert_eq!(with.rgba, without.rgba);
}

// Stock slot's look; the Geist look draws this differently.
#[cfg(not(feature = "geist"))]
#[test]
fn padding_below_pin_is_blank() {
    let f = receipt_face(&modules(URL), &text(Some("GAMEBIT.LOCAL"), "192.168.1.42"));
    let last = *ink_rows(&f).last().unwrap();
    assert!(last < 407 - 10);
    for y in last + 1..407 {
        for x in 0..f.w {
            assert!(!dark(&f, x, y));
        }
    }
}

// Stock slot's look; the Geist look draws this differently.
#[cfg(not(feature = "geist"))]
#[test]
fn blank_face_is_paper_sized_with_text() {
    let f = receipt_blank(&["PRINTING"]);
    assert_eq!((f.w, f.h), (226, 425));
    assert!(!ink_rows(&f).is_empty());
}

#[test]
fn qr_decodes_from_the_face() {
    let f = receipt_face(&modules(URL), &text(Some("GAMEBIT.LOCAL"), "192.168.1.42"));
    let mut img =
        rqrr::PreparedImage::prepare_from_greyscale(f.w as usize, f.h as usize, |x, y| {
            let i = (y * f.w as usize + x) * 4;
            let a = f.rgba[i + 3] as u32;
            let g = (f.rgba[i] as u32 * 30 + f.rgba[i + 1] as u32 * 59 + f.rgba[i + 2] as u32 * 11)
                / 100;
            ((g * a + 255 * (255 - a)) / 255) as u8
        });
    let grids = img.detect_grids();
    assert_eq!(grids.len(), 1);
    let (_, content) = grids[0].decode().unwrap();
    assert_eq!(content, URL);
}

#[cfg(feature = "geist")]
mod plain_page {
    use super::*;
    use slot_ui::{PLAIN_PAGE_H, PLAIN_PAGE_W};

    const GROUND: [u8; 3] = [0x0d, 0x0f, 0x16];
    const PANEL: [u8; 3] = [0x1d, 0x1e, 0x25];
    const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
    /// The code stands on the left; the type starts to the right of this column.
    const CODE_COLS: u32 = 225;
    const PAD: u32 = 20;

    fn rgb(f: &UndoFace, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * f.w + x) * 4) as usize;
        [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
    }

    fn bounds(f: &UndoFace, colour: [u8; 3]) -> (u32, u32, u32, u32) {
        let mut b = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..f.h {
            for x in 0..CODE_COLS {
                let i = ((y * f.w + x) * 4) as usize;
                if f.rgba[i + 3] == 255 && rgb(f, x, y) == colour {
                    b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
                }
            }
        }
        b
    }

    fn marked(f: &UndoFace, x: u32, y: u32) -> bool {
        let i = ((y * f.w + x) * 4) as usize;
        f.rgba[i + 3] > 0 && rgb(f, x, y) != PANEL
    }

    fn type_rows(f: &UndoFace) -> Vec<u32> {
        (PAD..f.h - PAD)
            .filter(|&y| (CODE_COLS..f.w - PAD).any(|x| marked(f, x, y)))
            .collect()
    }

    #[test]
    fn the_page_is_wide_and_short_enough_for_the_screen() {
        let f = receipt_face(&modules(URL), &text(Some("gamebit.local"), "192.168.1.42"));
        assert_eq!((f.w, f.h), (PLAIN_PAGE_W, PLAIN_PAGE_H));
        assert_eq!(f.rgba.len(), (f.w * f.h * 4) as usize);
        // 480 high, less the 32 px status bar, with 12 px clear above and below.
        assert!(f.h + 2 * 12 <= 480 - 32, "{} high", f.h);
        assert!(f.w <= 720 - 2 * 12);
        let blank = receipt_blank(&["Printing"]);
        assert_eq!((blank.w, blank.h), (f.w, f.h));
    }

    #[test]
    fn the_code_is_dark_on_a_light_square() {
        let f = receipt_face(&modules(URL), &text(None, "192.168.1.42"));
        let (lx, ly, hx, hy) = bounds(&f, INK);
        assert!(hx > lx && hy > ly, "no light square");
        let (dx, dy, ex, ey) = bounds(&f, GROUND);
        let n = modules(URL).len() as u32;
        let (dw, dh) = (ex - dx + 1, ey - dy + 1);
        assert_eq!(dw, dh);
        assert_eq!(dw % n, 0, "modules are not whole pixels");
        let module = dw / n;
        assert!(module >= 4, "modules are only {module} px");
        let quiet = [dx - lx, dy - ly, hx - ex, hy - ey];
        for q in quiet {
            assert!(
                q >= 4 * module,
                "quiet zone {q} px is under 4 modules of {module} px"
            );
        }
        assert_eq!(lx, PAD, "the code is not on the page's left padding");
        let (above, below) = (ly, f.h - 1 - hy);
        assert!(above.abs_diff(below) <= 1, "{above} above, {below} below");
    }

    #[test]
    fn the_light_square_has_round_corners() {
        let f = receipt_face(&modules(URL), &text(None, "192.168.1.42"));
        let (lx, ly, hx, hy) = bounds(&f, INK);
        for (x, y) in [(lx, ly), (hx, ly), (lx, hy), (hx, hy)] {
            assert_ne!(rgb(&f, x, y), INK, "square corner at {x},{y} is sharp");
        }
    }

    #[test]
    fn the_page_has_round_corners_and_only_the_palette() {
        let f = receipt_face(&modules(URL), &text(Some("gamebit.local"), "192.168.1.42"));
        for (x, y) in [(0, 0), (f.w - 1, 0), (0, f.h - 1), (f.w - 1, f.h - 1)] {
            assert!(
                f.rgba[((y * f.w + x) * 4 + 3) as usize] < 64,
                "corner {x},{y}"
            );
        }
        let inks = [
            [0xf6, 0xf4, 0xef],
            [0xb2, 0xb2, 0xbc],
            [0x86, 0x87, 0x92],
            GROUND,
        ];
        for y in 0..f.h {
            for x in 0..f.w {
                let i = ((y * f.w + x) * 4) as usize;
                if f.rgba[i + 3] != 255 {
                    continue;
                }
                let c = rgb(&f, x, y);
                let near =
                    |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(p, q)| p.abs_diff(q) <= 2);
                let on_a_blend = inks.iter().chain([&PANEL]).any(|ink| {
                    let d: Vec<f32> = (0..3).map(|k| ink[k] as f32 - PANEL[k] as f32).collect();
                    let len2: f32 = d.iter().map(|v| v * v).sum();
                    if len2 == 0.0 {
                        return near(c, PANEL);
                    }
                    let t: f32 = (0..3)
                        .map(|k| (c[k] as f32 - PANEL[k] as f32) * d[k])
                        .sum::<f32>()
                        / len2;
                    let t = t.clamp(0.0, 1.0);
                    (0..3).all(|k| (PANEL[k] as f32 + d[k] * t - c[k] as f32).abs() <= 3.0)
                });
                assert!(on_a_blend, "stray colour {c:?} at {x},{y}");
            }
        }
    }

    #[test]
    fn the_stop_hint_is_left_to_the_status_bar() {
        let f = receipt_face(&modules(URL), &text(Some("gamebit.local"), "192.168.1.42"));
        let last = *type_rows(&f).last().unwrap();
        assert!(last + PAD <= f.h, "type runs into the foot at {last}");
        for y in f.h - PAD..f.h - 8 {
            for x in 8..f.w - 8 {
                assert!(!marked(&f, x, y), "ink at {x},{y}");
            }
        }
    }

    #[test]
    fn the_type_shares_one_left_edge() {
        let f = receipt_face(&modules(URL), &text(Some("gamebit.local"), "192.168.1.42"));
        let rows = type_rows(&f);
        let mut edges = Vec::new();
        let mut y = 0;
        while y < rows.len() {
            let mut end = y;
            while end + 1 < rows.len() && rows[end + 1] == rows[end] + 1 {
                end += 1;
            }
            let left = (CODE_COLS..f.w - PAD)
                .find(|&x| (rows[y]..=rows[end]).any(|r| marked(&f, x, r)))
                .unwrap();
            edges.push(left);
            y = end + 1;
        }
        assert!(edges.len() >= 4, "{edges:?}");
        let (lo, hi) = (*edges.iter().min().unwrap(), *edges.iter().max().unwrap());
        assert!(hi - lo <= 4, "left edges wander: {edges:?}");
    }

    #[test]
    fn the_pin_digits_are_drawn() {
        let m = modules(URL);
        let mut a = text(Some("gamebit.local"), "192.168.1.42");
        let mut b = text(Some("gamebit.local"), "192.168.1.42");
        a.pin = "4821".into();
        b.pin = "4822".into();
        let (fa, fb) = (receipt_face(&m, &a), receipt_face(&m, &b));
        assert_ne!(fa.rgba, fb.rgba);
        let differs =
            (0..fa.h).any(|y| (CODE_COLS..fa.w).any(|x| rgb(&fa, x, y) != rgb(&fb, x, y)));
        assert!(differs, "the PIN did not change anything beside the code");
        let code = (0..fa.h).all(|y| (0..CODE_COLS).all(|x| rgb(&fa, x, y) == rgb(&fb, x, y)));
        assert!(code, "the PIN changed the code area");
    }

    #[test]
    fn long_addresses_stay_inside_the_margins() {
        let f = receipt_face(
            &modules(URL),
            &text(Some("gamebit.local:2003"), "192.168.100.200:2003"),
        );
        for y in PAD..f.h - PAD {
            for x in f.w - PAD..f.w - 4 {
                assert!(!marked(&f, x, y), "ink at {x},{y}");
            }
        }
    }

    #[test]
    fn no_host_omits_the_line() {
        let m = modules(URL);
        let with = receipt_face(&m, &text(Some("gamebit.local"), "192.168.1.42"));
        let without = receipt_face(&m, &text(None, "192.168.1.42"));
        assert!(type_rows(&without).len() < type_rows(&with).len());
        let (a, b) = (type_rows(&with), type_rows(&without));
        // Either way the type block is centred on the page.
        let gap = |r: &[u32]| (r[0], 239 - r[r.len() - 1]);
        assert!(gap(&a).0.abs_diff(gap(&a).1) <= 8, "{:?}", gap(&a));
        assert!(gap(&b).0.abs_diff(gap(&b).1) <= 8, "{:?}", gap(&b));
    }

    #[test]
    fn blank_page_is_drawn_in_ink() {
        let f = receipt_blank(&["Printing"]);
        assert_eq!((f.w, f.h), (PLAIN_PAGE_W, PLAIN_PAGE_H));
        assert!((0..f.h).any(|y| (0..f.w).any(|x| rgb(&f, x, y) == INK)));
    }
}
