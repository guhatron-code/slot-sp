#![cfg(all(feature = "home", feature = "snes"))]

mod common;

use common::{clocked, tmp_root_with_carts};
use slot::app::App;
use slot::home::{render, Game, HomeData};
use slot::packed::{self, Packed};
use slot_store::Platform;

/// Set SCRATCH_PNG_DIR to write home-packed.png and home-unpacked.png.
fn page(root: &std::path::Path) -> Vec<u8> {
    // The suite is run with Home turned off; these are about Home.
    std::env::remove_var("SLOT_NO_HOME");
    let a = App::boot(root);
    assert!(a.home_open(), "slot did not open on Home");
    a.home_page().unwrap().1.to_vec()
}

fn card() -> tempfile::TempDir {
    let d = tmp_root_with_carts(&["Fusion", "Emerald"]);
    clocked(d.path());
    d
}

fn write_png(name: &str, px: &[u8]) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), 720, 480);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn note(root: &std::path::Path, time: i64) {
    let p = Packed {
        time,
        games: 2,
        free_bytes: Some(15_400_000_000),
        ..Default::default()
    };
    slot::trip::write_note(root, &p, "then").unwrap();
}

#[test]
fn home_shows_a_line_in_the_play_time_tile_once_the_card_has_been_packed() {
    let d = card();
    let bare = page(d.path());
    note(d.path(), now() - 2 * 86_400);
    let with = page(d.path());
    write_png("home-unpacked", &bare);
    write_png("home-packed", &with);
    let changed = bare
        .chunks_exact(4)
        .zip(with.chunks_exact(4))
        .filter(|(x, y)| x != y)
        .count();
    assert!(changed > 100, "the line did not draw");
    // Only the play-time tile, the lower right of the page, changes.
    for (i, _) in bare
        .chunks_exact(4)
        .zip(with.chunks_exact(4))
        .enumerate()
        .filter(|(_, (x, y))| x != y)
    {
        let (col, row) = (i as u32 % 720, i as u32 / 720);
        assert!(
            col >= 238 && row >= 300,
            "pixel ({col},{row}) changed outside the tile"
        );
    }
}

#[test]
fn home_is_as_before_when_the_note_is_missing_or_cannot_be_read() {
    let d = card();
    let bare = page(d.path());
    for text in [&b"nonsense"[..], b"time=later\n", b"\xff\xfe\x00"] {
        std::fs::write(d.path().join(packed::FILE), text).unwrap();
        assert!(page(d.path()) == bare, "a broken note changed the page");
    }
    std::fs::remove_file(d.path().join(packed::FILE)).unwrap();
    assert!(page(d.path()) == bare);
}

#[test]
fn the_line_is_drawn_in_the_tile_when_the_data_carries_one() {
    let game = Game {
        platform: Platform::Gba,
        stem: "Emerald".into(),
        title: "Emerald".into(),
    };
    let data = |packed: Option<String>| HomeData {
        last: Some((game.clone(), None, 600)),
        recents: Vec::new(),
        recents_all: Vec::new(),
        last_art: None,
        recents_art: Vec::new(),
        saves: Vec::new(),
        album: None,
        games: 12,
        played_secs: 31 * 3600,
        packed,
        pick: None,
        ..HomeData::default()
    };
    let bare = render(&data(None), None, 720, 480);
    let with = render(
        &data(Some("Packed 2 days ago · 15 GB free".into())),
        None,
        720,
        480,
    );
    write_png("home-line", &with);
    assert!(bare != with);
}
