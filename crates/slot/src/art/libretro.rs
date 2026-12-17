//! Art from the libretro thumbnails collection, which names each picture after the game's file. Stock
//! slot's own art server knows only the Game Boy systems, so Super Nintendo labels come from here, and so
//! does box art for every system the collection has.

use slot_store::Platform;

/// The longest side a saved box picture may have.
pub const BOX_MAX: u32 = 512;
const ROOT: &str = "https://raw.githubusercontent.com/libretro-thumbnails/";

pub const BASE: &str = "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Super_Nintendo_Entertainment_System/master/";
pub const BOXARTS: &str = "Named_Boxarts";
pub const LOGOS: &str = "Named_Logos";
/// A pointer file names another picture; a real picture is never this small.
const POINTER_MAX: usize = 512;

/// The collection's name for a game: its file name with the characters a file system may refuse swapped out.
pub fn thumb_name(stem: &str) -> String {
    stem.chars()
        .map(|c| match c {
            '&' | '*' | '/' | ':' | '`' | '<' | '>' | '?' | '\\' | '|' | '"' => '_',
            c => c,
        })
        .collect()
}

fn encoded(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len() * 3);
    for b in segment.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Where the picture named `name` (with no `.png`) lives in `folder`.
pub fn url(folder: &str, name: &str) -> String {
    format!("{BASE}{folder}/{}.png", encoded(name))
}

/// The collection's repository for a system's pictures, when it has one.
pub fn repo(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Gba => Some("Nintendo_-_Game_Boy_Advance"),
        Platform::Gb => Some("Nintendo_-_Game_Boy"),
        Platform::Gbc => Some("Nintendo_-_Game_Boy_Color"),
        #[cfg(feature = "snes")]
        Platform::Snes => Some("Nintendo_-_Super_Nintendo_Entertainment_System"),
        _ => None,
    }
}

/// Where the picture named `name` (with no `.png`) lives in `folder` of one system's repository.
pub fn url_for(platform: Platform, folder: &str, name: &str) -> Option<String> {
    let repo = repo(platform)?;
    Some(format!(
        "{ROOT}{repo}/master/{folder}/{}.png",
        encoded(name)
    ))
}

/// The names to try for a game, most exact first: as it is, then without its revision and other trailing
/// notes, keeping its region.
pub fn candidates(stem: &str) -> Vec<String> {
    let exact = thumb_name(stem);
    let mut names = vec![exact.clone()];
    // Square-bracket notes (a translation's credits, a dump's flags) are never part of the collection's name.
    let mut bare = String::with_capacity(exact.len());
    let mut depth = 0u32;
    for c in exact.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    let bare = bare.split_whitespace().collect::<Vec<_>>().join(" ");
    if bare != exact && !bare.is_empty() {
        names.push(bare.clone());
    }
    let exact = bare;
    let mut groups: Vec<&str> = Vec::new();
    let mut rest = exact.as_str().trim_end();
    while rest.ends_with(')') {
        let Some(open) = rest.rfind(" (") else {
            break;
        };
        groups.push(&rest[open..]);
        rest = rest[..open].trim_end();
    }
    if let Some(region) = groups.last() {
        let plain = format!("{rest}{region}");
        if !names.contains(&plain) {
            names.push(plain);
        }
    }
    names
}

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// The picture a pointer file names, when `bytes` is one: a short line of text ending in `.png`, with no
/// folders in it.
pub fn pointed(bytes: &[u8]) -> Option<String> {
    if bytes.len() > POINTER_MAX || is_png(bytes) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    let name = text.strip_suffix(".png")?;
    (!name.is_empty() && !name.contains(['/', '\\', '\n']) && name != "." && name != "..")
        .then(|| name.to_string())
}

/// A picture re-saved as a PNG whose long side is at most `BOX_MAX`, or as it came when it already is.
pub fn shrunk(bytes: &[u8]) -> Option<Vec<u8>> {
    let bytes = super::make::as_png(bytes)?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(&bytes[..]));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (sw, sh) = (info.width, info.height);
    if sw == 0 || sh == 0 {
        return None;
    }
    if sw.max(sh) <= BOX_MAX {
        return Some(bytes.into_owned());
    }
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return None,
    };
    let scale = f64::from(BOX_MAX) / f64::from(sw.max(sh));
    let dw = ((f64::from(sw) * scale).round() as u32).max(1);
    let dh = ((f64::from(sh) * scale).round() as u32).max(1);
    let mut out = Vec::with_capacity((dw * dh * 4) as usize);
    for y in 0..dh {
        let (y0, y1) = span(y, dh, sh);
        for x in 0..dw {
            let (x0, x1) = span(x, dw, sw);
            let mut sum = [0u64; 4];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let at = ((yy * sw + xx) * 4) as usize;
                    for (s, v) in sum.iter_mut().zip(&rgba[at..at + 4]) {
                        *s += u64::from(*v);
                    }
                }
            }
            let n = u64::from((y1 - y0) * (x1 - x0));
            out.extend(sum.iter().map(|s| ((s + n / 2) / n) as u8));
        }
    }
    let mut png_out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_out, dw, dh);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&out).ok()?;
    }
    Some(png_out)
}

/// The source pixels `from..to` that the destination pixel `at` of `dest` covers out of `src`.
fn span(at: u32, dest: u32, src: u32) -> (u32, u32) {
    let from = (u64::from(at) * u64::from(src) / u64::from(dest)) as u32;
    let to = (u64::from(at + 1) * u64::from(src) / u64::from(dest)) as u32;
    (from.min(src - 1), to.clamp(from + 1, src))
}
