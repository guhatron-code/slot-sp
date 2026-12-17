#![cfg(feature = "music")]

use std::path::Path;

use slot::music_core::MusicCore;
use slot::music_lyrics::Lyrics;
use slot_retro::{ButtonMask, RetroCore};

const RATE: u32 = 48_000;

fn wav(path: &Path, seconds: f32) {
    let n = (RATE as f32 * seconds) as usize;
    let mut data = Vec::with_capacity(n * 4);
    for i in 0..n {
        let s = (8000.0 * (std::f32::consts::TAU * 330.0 * i as f32 / RATE as f32).sin()) as i16;
        data.extend_from_slice(&s.to_le_bytes());
        data.extend_from_slice(&s.to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, out).unwrap();
}

const SONG: &str = "[ar:Somebody]\n[ti:A song]\n[00:05.00]First line\n[00:10.50]Second line\n[00:20.00]Third line\n";

fn run_to(core: &mut MusicCore, ms: u64) {
    while core.position_ms() < ms {
        core.run_frame(ButtonMask::default());
        core.take_audio();
    }
}

fn tap(core: &mut MusicCore, button: u16) {
    core.run_frame(ButtonMask(button));
    core.take_audio();
    core.run_frame(ButtonMask::default());
    core.take_audio();
}

fn now(core: &MusicCore) -> Option<String> {
    core.lyric_lines().and_then(|l| l.0)
}

fn next(core: &MusicCore) -> Option<String> {
    core.lyric_lines().and_then(|l| l.1)
}

#[test]
fn the_parser_reads_stamps_in_any_order_with_several_to_a_line() {
    let l = Lyrics::parse("[00:12.00][00:02.50]Chorus\n[00:07.25]Verse\n");
    assert_eq!(l.len(), 3);
    assert_eq!(l.at(2_000), (None, Some("Chorus")));
    assert_eq!(l.at(2_500), (Some("Chorus"), Some("Verse")));
    assert_eq!(l.at(7_250), (Some("Verse"), Some("Chorus")));
    assert_eq!(l.at(99_000), (Some("Chorus"), None));
}

#[test]
fn the_parser_reads_stamps_with_one_or_three_digits_after_the_point() {
    let l = Lyrics::parse("[1:02.5]a\n[01:03.125]b\n[01:04]c\n");
    assert_eq!(l.at(62_500).0, Some("a"));
    assert_eq!(l.at(63_124).0, Some("a"));
    assert_eq!(l.at(63_125).0, Some("b"));
    assert_eq!(l.at(64_000).0, Some("c"));
}

#[test]
fn the_parser_shifts_every_line_by_the_offset_tag() {
    let l = Lyrics::parse("[offset:+1000]\n[00:05.00]Early\n");
    assert_eq!(l.at(3_999).0, None);
    assert_eq!(l.at(4_000).0, Some("Early"));
    let late = Lyrics::parse("[offset:-500]\n[00:05.00]Late\n");
    assert_eq!(late.at(5_499).0, None);
    assert_eq!(late.at(5_500).0, Some("Late"));
    let low = Lyrics::parse("[offset:9000]\n[00:05.00]Clamped\n");
    assert_eq!(low.at(0).0, Some("Clamped"));
}

#[test]
fn the_parser_ignores_other_tags_bad_lines_and_word_stamps() {
    let l = Lyrics::parse(
        "\u{feff}[ar:Band]\n[al:Album]\n[by:me]\nno stamp here\n[xx:yy]nonsense\n[00:61.00]bad\n[00:03.00]<00:03.00>Hel<00:03.50>lo  there\n[00:04.00\nbroken\n",
    );
    assert_eq!(l.len(), 1);
    assert_eq!(l.at(3_000).0, Some("Hello there"));
    assert!(Lyrics::parse("just words\n[ti:x]\n").is_empty());
}

#[test]
fn an_empty_stamped_line_is_a_gap_in_the_singing() {
    let l = Lyrics::parse("[00:01.00]One\n[00:03.00]\n[00:09.00]Two\n");
    assert_eq!(l.at(2_000), (Some("One"), Some("Two")));
    assert_eq!(l.at(4_000), (None, Some("Two")));
}

#[test]
fn a_track_shows_the_line_for_the_time_it_has_reached() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Words");
    wav(&dir.join("Song.wav"), 30.0);
    std::fs::write(dir.join("Song.lrc"), SONG).unwrap();
    let mut core = MusicCore::new();
    core.load(&dir).unwrap();
    run_to(&mut core, 1_000);
    assert_eq!((now(&core), next(&core)), (None, Some("First line".into())));
    run_to(&mut core, 6_000);
    assert_eq!(
        (now(&core), next(&core)),
        (Some("First line".into()), Some("Second line".into()))
    );
    run_to(&mut core, 21_000);
    assert_eq!((now(&core), next(&core)), (Some("Third line".into()), None));
}

#[test]
fn seeking_keeps_the_lines_in_step() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Words");
    wav(&dir.join("Song.wav"), 40.0);
    std::fs::write(dir.join("Song.lrc"), SONG).unwrap();
    let mut core = MusicCore::new();
    core.load(&dir).unwrap();
    run_to(&mut core, 11_000);
    assert_eq!(now(&core), Some("Second line".into()));
    tap(&mut core, ButtonMask::RIGHT);
    assert!(core.position_ms() >= 20_000, "{}", core.position_ms());
    assert_eq!(now(&core), Some("Third line".into()));
    tap(&mut core, ButtonMask::LEFT);
    tap(&mut core, ButtonMask::LEFT);
    assert!(core.position_ms() < 5_000, "{}", core.position_ms());
    assert_eq!(now(&core), None);
    assert_eq!(next(&core), Some("First line".into()));
}

#[test]
fn skipping_to_another_track_shows_its_own_lyrics_or_none() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Words");
    wav(&dir.join("01 One.wav"), 30.0);
    wav(&dir.join("02 Two.wav"), 30.0);
    wav(&dir.join("03 Three.wav"), 30.0);
    std::fs::write(dir.join("01 One.lrc"), SONG).unwrap();
    std::fs::write(dir.join("03 Three.lrc"), "[00:01.00]Other song\n").unwrap();
    let mut core = MusicCore::new();
    core.load(&dir).unwrap();
    run_to(&mut core, 6_000);
    assert_eq!(now(&core), Some("First line".into()));
    tap(&mut core, ButtonMask::R);
    assert_eq!(core.track(), 1);
    assert!(
        core.lyric_lines().is_none(),
        "a track with no .lrc has lyrics"
    );
    tap(&mut core, ButtonMask::R);
    run_to(&mut core, 2_000);
    assert_eq!(now(&core), Some("Other song".into()));
    tap(&mut core, ButtonMask::L);
    tap(&mut core, ButtonMask::L);
    assert_eq!(core.track(), 0);
    assert_eq!(now(&core), None);
    assert_eq!(next(&core), Some("First line".into()));
}

fn playing_screen(dir: &Path, panel: (u32, u32), at_ms: u64) -> Vec<u8> {
    slot::music_core::set_panel(panel);
    let mut core = MusicCore::new();
    core.set_seed(3);
    core.load(dir).unwrap();
    run_to(&mut core, at_ms);
    core.run_frame(ButtonMask::default());
    core.video_xrgb8888().to_vec()
}

#[test]
fn the_playing_screen_with_lyrics_differs_only_below_the_title_and_cover() {
    let d = tempfile::tempdir().unwrap();
    let e = tempfile::tempdir().unwrap();
    let plain = d.path().join("Music/Album");
    let words = e.path().join("Music/Album");
    for dir in [&plain, &words] {
        wav(&dir.join("Song.wav"), 12.0);
    }
    std::fs::write(
        words.join("Song.lrc"),
        "[00:01.00]A fairly long line of words that has to wrap over to a second line on a narrow column\n[00:09.00]And the one that follows it\n",
    )
    .unwrap();
    let (w, h) = (720u32, 480u32);
    let a = playing_screen(&plain, (w, h), 3_000);
    let b = playing_screen(&words, (w, h), 3_000);
    assert_ne!(a, b, "the lyrics were not drawn");
    let rows = |picture: &[u8], from: u32, to: u32| {
        picture[(from * w * 4) as usize..(to * w * 4) as usize].to_vec()
    };
    // The cover, the track number, title, artist and album name sit above y = 170 and are untouched.
    assert_eq!(rows(&a, 0, 160), rows(&b, 0, 160));
    // So is everything from the progress line down.
    assert_eq!(rows(&a, 330, h), rows(&b, 330, h));
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        for (name, panel) in [("720x480", (720, 480)), ("640x480", (640, 480))] {
            let pic = playing_screen(&words, panel, 3_000);
            let png = slot::thumb::png(&pic, panel.0, panel.1).unwrap();
            std::fs::write(
                Path::new(&dir).join(format!("music-lyrics-{name}.png")),
                png,
            )
            .unwrap();
        }
        let png = slot::thumb::png(&a, w, h).unwrap();
        std::fs::write(Path::new(&dir).join("music-no-lyrics-720x480.png"), png).unwrap();
    }
    slot::music_core::set_panel((720, 480));
}

#[test]
fn a_track_without_a_lrc_file_is_drawn_as_it_always_was() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Bare");
    wav(&dir.join("Song.wav"), 8.0);
    // A lyrics file for some other track, or with nothing timed in it, changes nothing.
    std::fs::write(dir.join("Other.lrc"), SONG).unwrap();
    let a = playing_screen(&dir, (720, 480), 2_000);
    std::fs::write(dir.join("Song.lrc"), "only words, no stamps\n").unwrap();
    let b = playing_screen(&dir, (720, 480), 2_000);
    assert_eq!(a, b);
}
