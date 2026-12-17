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

fn dark(f: &UndoFace, x: u32, y: u32) -> bool {
    let i = ((y * f.w + x) * 4) as usize;
    f.rgba[i + 3] > 200
        && (f.rgba[i] as u32 + f.rgba[i + 1] as u32 + f.rgba[i + 2] as u32) < 3 * 140
}

fn ink_rows(f: &UndoFace) -> Vec<u32> {
    (0..f.h)
        .filter(|&y| (0..f.w).any(|x| dark(f, x, y)))
        .collect()
}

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

// The stock look prints dark ink on paper; the plain page has its own tests below.
#[cfg(not(feature = "geist"))]
#[test]
fn qr_starts_forty_down() {
    let f = receipt_face(&modules(URL), &text(None, "192.168.1.42"));
    assert_eq!(ink_rows(&f)[0], 40);
}

// The stock look prints dark ink on paper; the plain page has its own tests below.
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

// The stock look prints dark ink on paper; the plain page has its own tests below.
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

// The stock look prints dark ink on paper; the plain page has its own tests below.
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

    const GROUND: [u8; 3] = [0x0d, 0x0f, 0x16];
    const PANEL: [u8; 3] = [0x1d, 0x1e, 0x25];
    const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
    const QR_ROWS: u32 = 240;

    fn rgb(f: &UndoFace, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * f.w + x) * 4) as usize;
        [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
    }

    fn bounds(f: &UndoFace, colour: [u8; 3], rows: u32) -> (u32, u32, u32, u32) {
        let mut b = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..rows {
            for x in 0..f.w {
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

    #[test]
    fn the_code_is_dark_on_a_light_square() {
        let f = receipt_face(&modules(URL), &text(None, "192.168.1.42"));
        let (lx, ly, hx, hy) = bounds(&f, INK, QR_ROWS);
        assert!(hx > lx && hy > ly, "no light square");
        let (dx, dy, ex, ey) = bounds(&f, GROUND, QR_ROWS);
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
    }

    #[test]
    fn the_light_square_has_round_corners() {
        let f = receipt_face(&modules(URL), &text(None, "192.168.1.42"));
        let (lx, ly, hx, hy) = bounds(&f, INK, QR_ROWS);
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
        // The stop legend at the foot is the app's own button art, so stop above it.
        for y in 0..370 {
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
    fn the_pin_digits_are_drawn() {
        let m = modules(URL);
        let mut a = text(Some("gamebit.local"), "192.168.1.42");
        let mut b = text(Some("gamebit.local"), "192.168.1.42");
        a.pin = "4821".into();
        b.pin = "4822".into();
        let (fa, fb) = (receipt_face(&m, &a), receipt_face(&m, &b));
        assert_ne!(fa.rgba, fb.rgba);
        let differs = (QR_ROWS..407).any(|y| (0..fa.w).any(|x| rgb(&fa, x, y) != rgb(&fb, x, y)));
        assert!(differs, "the PIN did not change anything below the code");
        let above = (0..QR_ROWS).all(|y| (0..fa.w).all(|x| rgb(&fa, x, y) == rgb(&fb, x, y)));
        assert!(above, "the PIN changed the code area");
    }

    #[test]
    fn long_addresses_stay_inside_the_margins() {
        let f = receipt_face(
            &modules(URL),
            &text(Some("gamebit.local:2003"), "192.168.100.200:2003"),
        );
        for y in QR_ROWS..f.h {
            for x in (4..10).chain(216..222) {
                assert!(!marked(&f, x, y), "ink at {x},{y}");
            }
        }
    }

    #[test]
    fn no_host_omits_the_line() {
        let m = modules(URL);
        let with = receipt_face(&m, &text(Some("gamebit.local"), "192.168.1.42"));
        let without = receipt_face(&m, &text(None, "192.168.1.42"));
        let last = |f: &UndoFace| {
            (QR_ROWS..360)
                .rfind(|&y| (10..216).any(|x| marked(f, x, y)))
                .unwrap()
        };
        assert!(last(&without) < last(&with));
    }

    #[test]
    fn blank_page_is_drawn_in_ink() {
        let f = receipt_blank(&["Printing"]);
        assert_eq!((f.w, f.h), (226, 425));
        assert!((0..f.h).any(|y| (0..f.w).any(|x| rgb(&f, x, y) == INK)));
    }
}
