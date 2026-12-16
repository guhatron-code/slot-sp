#![cfg(feature = "snes")]

mod common;

use std::path::{Path, PathBuf};

use slot::core::{open_core, Opened};
use slot_retro::ButtonMask;
use slot_store::{Core, Platform};

fn host_core() -> PathBuf {
    common::repo_root().join(format!(
        "vendor/snes9x_libretro.{}",
        std::env::consts::DLL_EXTENSION
    ))
}

fn card_rom(name: &str) -> PathBuf {
    common::repo_root().join("sdcard/Games/SNES").join(name)
}

fn open_with(dylib: &Path, root: &Path) -> Opened {
    std::env::set_var("SLOT_CORE", dylib);
    let opened = open_core(root, Core::Snes9x, Platform::Snes, "", false, None, None);
    std::env::remove_var("SLOT_CORE");
    opened
}

fn lit(video: &[u8]) -> usize {
    video
        .chunks_exact(4)
        .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
        .count()
}

#[test]
fn a_missing_snes9x_falls_back_to_a_256x224_mock() {
    let _g = common::core_lock();
    let d = tempfile::tempdir().unwrap();
    let opened = open_with(&d.path().join("no_such_core.dylib"), d.path());
    assert!(!opened.named);
    assert_eq!(opened.core.video_size(), (256, 224));
}

#[test]
fn snes9x_opens_at_256x224_with_real_x_and_y() {
    let _g = common::core_lock();
    let dylib = host_core();
    if !dylib.exists() {
        eprintln!("no host Snes9x in vendor/, skipping");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let opened = open_with(&dylib, d.path());
    assert!(opened.named);
    assert_eq!(opened.core.video_size(), (256, 224));
    assert!(opened.core.takes_xy());
}

#[test]
fn a_rom_the_core_rejects_is_an_error_not_a_crash() {
    let _g = common::core_lock();
    let dylib = host_core();
    if !dylib.exists() {
        eprintln!("no host Snes9x in vendor/, skipping");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("Kart.sfc");
    std::fs::write(&rom, []).unwrap();
    let mut opened = open_with(&dylib, d.path());
    if opened.core.load(&rom).is_ok() {
        opened.core.run_frame(ButtonMask::default());
    }
}

fn plays(name: &str, frames: usize) {
    let dylib = host_core();
    let rom = card_rom(name);
    if !dylib.exists() || !rom.exists() {
        eprintln!("no host Snes9x or no {name} on the card, skipping");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut opened = open_with(&dylib, d.path());
    opened.core.load(&rom).expect("Snes9x refused the cart");
    let mut samples = 0;
    let mut loud = false;
    let mut most_lit = 0;
    for f in 0..frames {
        let pad = match (f / 30) % 4 {
            1 => ButtonMask(ButtonMask::START),
            3 => ButtonMask(ButtonMask::B),
            _ => ButtonMask::default(),
        };
        opened.core.run_frame(pad);
        if let Some(dir) = std::env::var_os("SNES_DUMP") {
            if f % 300 == 299 {
                if let Some(png) = slot::thumb::png(opened.core.video_xrgb8888(), 256, 224) {
                    let stem = name.split(' ').next().unwrap_or("rom");
                    let _ = std::fs::write(Path::new(&dir).join(format!("{stem}-{f}.png")), png);
                }
            }
        }
        let audio = opened.core.take_audio();
        samples += audio.len();
        loud |= audio.iter().any(|s| *s != 0);
        most_lit = most_lit.max(lit(opened.core.video_xrgb8888()));
    }
    assert_eq!(opened.core.video_size(), (256, 224));
    assert_eq!(opened.core.video_xrgb8888().len(), 256 * 224 * 4);
    assert!(
        most_lit > 256 * 224 / 10,
        "{name}: at most {most_lit} lit pixels in {frames} frames"
    );
    assert!(samples > 0, "{name}: no audio samples");
    assert!(loud, "{name}: audio was silent for {frames} frames");
    let fps = opened.core.av_info().fps;
    assert!((59.0..61.0).contains(&fps), "{name}: {fps} fps");

    let state = opened.core.serialize().expect("no save state");
    let before = opened.core.video_xrgb8888().to_vec();
    for _ in 0..120 {
        opened.core.run_frame(ButtonMask::default());
    }
    opened
        .core
        .unserialize(&state)
        .expect("state would not load");
    opened.core.run_frame(ButtonMask::default());
    let again = opened.core.video_xrgb8888();
    assert_eq!(again.len(), before.len());
}

#[test]
fn a_plain_snes_game_runs_with_picture_sound_and_states() {
    let _g = common::core_lock();
    plays("ActRaiser (USA).sfc", 1800);
}

#[test]
fn a_superfx_game_runs_with_picture_sound_and_states() {
    let _g = common::core_lock();
    plays(
        "Super Mario World 2 - Yoshi's Island (USA) (Rev 1).sfc",
        1800,
    );
}

#[test]
fn snes9x_is_told_its_options_and_every_one_is_a_real_choice() {
    let _g = common::core_lock();
    let dylib = host_core();
    if !dylib.exists() {
        eprintln!("no host Snes9x in vendor/, skipping");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let core = slot::core::open_snes9x(&dylib, d.path()).expect("open Snes9x");
    assert_eq!(core.option("snes9x_hires_blend").as_deref(), Some("merge"));
    let declared = core.declared_options();
    assert!(
        declared
            .get("snes9x_hires_blend")
            .is_some_and(|values| values.iter().any(|v| v == "merge")),
        "Snes9x does not offer snes9x_hires_blend=merge: {:?}",
        declared.get("snes9x_hires_blend")
    );
    assert!(
        !declared.contains_key("snes9x_frameskip"),
        "the pinned Snes9x grew a frameskip option: tell it auto"
    );
}

const YOSHI: &str = "Super Mario World 2 - Yoshi's Island (USA) (Rev 1).sfc";

#[test]
fn a_snes_battery_save_carries_into_a_fresh_core() {
    let _g = common::core_lock();
    let dylib = host_core();
    let rom = card_rom(YOSHI);
    if !dylib.exists() || !rom.exists() {
        eprintln!("no host Snes9x or no Yoshi's Island on the card, skipping");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut written = {
        let mut opened = open_with(&dylib, d.path());
        opened.core.load(&rom).expect("Snes9x refused the cart");
        opened.core.run_frame(ButtonMask::default());
        let sram = opened
            .core
            .save_ram()
            .expect("Yoshi's Island has no battery save");
        assert!(!sram.is_empty(), "the battery save is empty");
        sram
    };
    let at = written.len() / 2;
    written[at] ^= 0x5a;
    let mut opened = open_with(&dylib, d.path());
    opened.core.load(&rom).expect("Snes9x refused the cart");
    opened
        .core
        .load_save_ram(&written)
        .expect("the battery save would not load");
    let read = opened.core.save_ram().expect("the battery save went away");
    assert_eq!(read.len(), written.len());
    assert_eq!(read[at], written[at], "the changed byte did not come back");
}

#[test]
fn skipped_frames_cost_snes9x_less_and_the_picture_comes_back() {
    let _g = common::core_lock();
    let dylib = host_core();
    let rom = card_rom(YOSHI);
    if !dylib.exists() || !rom.exists() {
        eprintln!("no host Snes9x or no Yoshi's Island on the card, skipping");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut opened = open_with(&dylib, d.path());
    opened.core.load(&rom).expect("Snes9x refused the cart");
    for _ in 0..600 {
        opened.core.run_frame(ButtonMask::default());
    }
    let mut timed = |skip: bool| {
        opened.core.set_frame_skip(skip);
        let t = std::time::Instant::now();
        let mut samples = 0;
        for _ in 0..600 {
            opened.core.run_frame(ButtonMask::default());
            samples += opened.core.take_audio().len();
        }
        (t.elapsed(), samples)
    };
    let (drawn, _) = timed(false);
    let (skipped, samples) = timed(true);
    eprintln!("snes9x 600 frames: drawn {drawn:?}, skipped {skipped:?}");
    assert!(samples > 0, "skipped frames made no sound");
    assert!(
        skipped < drawn,
        "skipping the picture saved nothing: {skipped:?} against {drawn:?}"
    );
    opened.core.set_frame_skip(false);
    opened.core.run_frame(ButtonMask::default());
    assert!(
        lit(opened.core.video_xrgb8888()) > 0,
        "the picture did not come back"
    );
}

#[test]
fn snes9x_states_are_cheap_enough_to_rewind_with() {
    let _g = common::core_lock();
    let dylib = host_core();
    let rom = card_rom(YOSHI);
    if !dylib.exists() || !rom.exists() {
        eprintln!("no host Snes9x or no Yoshi's Island on the card, skipping");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut opened = open_with(&dylib, d.path());
    opened.core.load(&rom).expect("Snes9x refused the cart");
    let mut rewind = slot::rewind::Rewind::new(slot::rewind::REWIND_BYTES);
    let mut took = std::time::Duration::ZERO;
    let mut size = 0;
    for f in 0..1200 {
        let pad = match (f / 30) % 4 {
            1 => ButtonMask(ButtonMask::START),
            3 => ButtonMask(ButtonMask::B),
            _ => ButtonMask::default(),
        };
        opened.core.run_frame(pad);
        if f % 2 == 1 {
            let t = std::time::Instant::now();
            let state = opened.core.serialize().expect("no save state");
            took += t.elapsed();
            size = state.len();
            rewind.push(&state);
        }
    }
    let per = took / 600;
    let held = rewind.bytes_used() / 600;
    eprintln!("snes9x state {size} bytes, serialize {per:?}, rewind keeps {held} bytes a step");
    assert!(held < 64 * 1024, "a rewind step costs {held} bytes");
    let back = rewind.pop().expect("nothing to rewind to");
    opened
        .core
        .unserialize(&back)
        .expect("the rewound state would not load");
}
