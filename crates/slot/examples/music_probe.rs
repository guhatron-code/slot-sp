//! Plays the start of a disc with no sound card, to see whether its files decode.
//! Usage: music_probe DISC_FOLDER_OR_PLAYLIST

#[cfg(feature = "music")]
fn main() {
    use slot::music_core::MusicCore;
    use slot_retro::{ButtonMask, RetroCore};
    let Some(disc) = std::env::args().nth(1) else {
        eprintln!("usage: music_probe DISC_FOLDER_OR_PLAYLIST");
        std::process::exit(2);
    };
    let mut core = MusicCore::new();
    if let Err(e) = core.load(std::path::Path::new(&disc)) {
        println!("will not load: {e}");
        std::process::exit(1);
    }
    let began = std::time::Instant::now();
    let mut loud = 0usize;
    for _ in 0..300 {
        core.run_frame(ButtonMask::default());
        loud += core.take_audio().iter().filter(|s| s.abs() > 500).count();
    }
    println!(
        "{} tracks, playing track {} \"{}\", at {} ms after 5 s of frames, {} loud samples, cover {}, took {:?}",
        core.track_count(),
        core.track() + 1,
        core.title(),
        core.position_ms(),
        loud,
        core.has_cover(),
        began.elapsed()
    );
}

#[cfg(not(feature = "music"))]
fn main() {
    eprintln!("build with --features music");
}
