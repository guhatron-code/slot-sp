//! Reading the owner's own photos at the size the screen needs.
//!
//! A phone photo is twelve megapixels and the screen is 720 by 480, so each picture is reduced once, kept
//! under the card's Cache folder, and the copy is read from then on. A picture that will not open is shown
//! as a plain panel with its file name.

use std::path::Path;

use slot_store::{photo_entry, PhotoCache, PhotoSize};

/// What a picture may be, in pixels, before it is too big to be worth reading.
const MAX_PIXELS: u64 = 100_000_000;

/// How much of a JPEG's start is read to find its orientation.
const HEAD: usize = 128 * 1024;

/// The picture reduced to fit inside `bx`, or a panel with its name when it will not open.
pub fn load(
    cache: &PhotoCache,
    path: &Path,
    size: PhotoSize,
    bx: (u32, u32),
) -> (Vec<u8>, u32, u32) {
    if let Some(done) = reduced(cache, path, size, bx) {
        return done;
    }
    eprintln!("slot: photo decode: {}", path.display());
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    (slot_ui::name_panel(&name, bx.0, bx.1), bx.0, bx.1)
}

fn reduced(
    cache: &PhotoCache,
    path: &Path,
    size: PhotoSize,
    (bw, bh): (u32, u32),
) -> Option<(Vec<u8>, u32, u32)> {
    let entry = photo_entry(path.to_path_buf())?;
    let key = PhotoCache::key(path, entry.size, entry.modified);
    let file = cache.file(key, size, bw, bh);
    if let Some(hit) = slot_ui::decode_png(&file) {
        return Some(hit);
    }
    let (rgba, w, h) = decode(path, bw.max(bh))?;
    let (rgba, w, h) = slot_ui::thumbnail(&rgba, w, h, bw, bh);
    if let Err(e) = keep(&file, &rgba, w, h) {
        eprintln!("slot: photo cache: {}: {e}", file.display());
    }
    Some((rgba, w, h))
}

/// The picture upright, at a size that covers `side` on both edges where its coding allows it.
fn decode(path: &Path, side: u32) -> Option<(Vec<u8>, u32, u32)> {
    let jpeg = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| !e.eq_ignore_ascii_case("png"));
    match jpeg {
        true => jpeg_upright(&std::fs::read(path).ok()?, side),
        false => slot_ui::decode_png(path),
    }
}

fn jpeg_upright(bytes: &[u8], side: u32) -> Option<(Vec<u8>, u32, u32)> {
    let orientation = slot_ui::jpeg_orientation(&bytes[..bytes.len().min(HEAD)]);
    let mut d = jpeg_decoder::Decoder::new(bytes);
    d.read_info().ok()?;
    let info = d.info()?;
    if u64::from(info.width) * u64::from(info.height) > MAX_PIXELS {
        return None;
    }
    let want = side.min(u32::from(u16::MAX)) as u16;
    let (w, h) = d.scale(want, want).ok()?;
    let pixels = d.decode().ok()?;
    let n = usize::from(w) * usize::from(h);
    let mut rgba = vec![255u8; n * 4];
    match d.info()?.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 if pixels.len() >= n * 3 => {
            for (px, rgb) in rgba.chunks_exact_mut(4).zip(pixels.chunks_exact(3)) {
                px[..3].copy_from_slice(rgb);
            }
        }
        jpeg_decoder::PixelFormat::L8 if pixels.len() >= n => {
            for (px, grey) in rgba.chunks_exact_mut(4).zip(&pixels) {
                px[..3].fill(*grey);
            }
        }
        _ => return None,
    }
    Some(slot_ui::orient_rgba(
        rgba,
        u32::from(w),
        u32::from(h),
        orientation,
    ))
}

/// Writes the copy whole or not at all, so a copy cut short never stands for the picture.
fn keep(file: &Path, rgba: &[u8], w: u32, h: u32) -> std::io::Result<()> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()
        .and_then(|mut e| {
            e.write_image_data(rgba)?;
            e.finish()
        })
        .map_err(std::io::Error::other)?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    slot_store::atomic_write(file, &out)
}
