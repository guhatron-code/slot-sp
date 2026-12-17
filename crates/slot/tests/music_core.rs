#![cfg(feature = "music")]

mod common;

use std::path::{Path, PathBuf};

use slot::music_core::{MusicCore, Repeat, OUT_RATE};

const W: u32 = 720;
const H: u32 = 480;
use slot_retro::{ButtonMask, RetroCore};

/// A sine tone as a 16-bit WAV.
fn wav(path: &Path, rate: u32, channels: u16, hz: f32, seconds: f32) {
    let n = (rate as f32 * seconds) as usize;
    let mut data = Vec::with_capacity(n * channels as usize * 2);
    for i in 0..n {
        let s = (12000.0 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin()) as i16;
        for _ in 0..channels {
            data.extend_from_slice(&s.to_le_bytes());
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, out).unwrap();
}

fn disc(tracks: &[(&str, f32)]) -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Album");
    for (name, seconds) in tracks {
        wav(&dir.join(name), 44_100, 2, 440.0, *seconds);
    }
    (d, dir)
}

fn loaded(dir: &Path) -> MusicCore {
    let mut core = MusicCore::new();
    core.set_seed(7);
    core.load(dir).expect("the disc would not load");
    core
}

fn run(core: &mut MusicCore, frames: usize) -> Vec<i16> {
    let mut all = Vec::new();
    for _ in 0..frames {
        core.run_frame(ButtonMask::default());
        all.extend(core.take_audio());
    }
    all
}

fn tap(core: &mut MusicCore, button: u16) {
    core.run_frame(ButtonMask(button));
    core.take_audio();
    core.run_frame(ButtonMask::default());
    core.take_audio();
}

fn crossings(samples: &[i16], channel: usize) -> usize {
    let one: Vec<i16> = samples.iter().skip(channel).step_by(2).copied().collect();
    one.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count()
}

fn lit(video: &[u8]) -> usize {
    video
        .chunks_exact(4)
        .filter(|p| p[0] > 0xc0 && p[1] > 0xc0 && p[2] > 0xc0)
        .count()
}

#[test]
fn a_disc_plays_sound_and_shows_a_picture() {
    let (_d, dir) = disc(&[("01 one.wav", 3.0)]);
    let mut core = loaded(&dir);
    assert_eq!(core.video_size(), (W, H));
    assert_eq!(core.av_info().sample_rate, OUT_RATE as f64);
    assert!(core.takes_xy());
    core.run_frame(ButtonMask::default());
    let audio = core.take_audio();
    assert_eq!(audio.len(), (OUT_RATE / 60 * 2) as usize);
    let audio = run(&mut core, 59);
    assert!(audio.iter().any(|s| s.abs() > 8000), "the disc is silent");
    assert_eq!(core.video_xrgb8888().len(), (W * H * 4) as usize);
    assert!(lit(core.video_xrgb8888()) > 100, "no title on the picture");
    assert_eq!(core.title(), "01 one");
    assert!(
        (900..1100).contains(&core.position_ms()),
        "{}",
        core.position_ms()
    );
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let png = slot::thumb::png(core.video_xrgb8888(), W, H).unwrap();
        std::fs::write(Path::new(&dir).join("music-now-playing.png"), png).unwrap();
        tap(&mut core, ButtonMask::DOWN);
        let png = slot::thumb::png(core.video_xrgb8888(), W, H).unwrap();
        std::fs::write(Path::new(&dir).join("music-track-list.png"), png).unwrap();
    }
}

#[test]
fn a_mono_file_at_another_rate_keeps_its_pitch_in_both_ears() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Mono");
    wav(&dir.join("a.wav"), 22_050, 1, 440.0, 3.0);
    let mut core = loaded(&dir);
    run(&mut core, 6);
    let second = run(&mut core, 60);
    for channel in [0, 1] {
        let n = crossings(&second, channel);
        assert!(
            (436..=444).contains(&n),
            "channel {channel} crossed {n} times a second"
        );
    }
    assert_eq!(
        second.iter().step_by(2).collect::<Vec<_>>(),
        second.iter().skip(1).step_by(2).collect::<Vec<_>>(),
        "the two ears differ"
    );
}

#[test]
fn flac_and_m4a_play_at_pitch() {
    for name in ["tone.flac", "tone.m4a"] {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("Music/Al");
        std::fs::create_dir_all(&dir).unwrap();
        let fixture = common::repo_root()
            .join("crates/slot/tests/fixtures/music")
            .join(name);
        std::fs::copy(fixture, dir.join(name)).unwrap();
        let mut core = loaded(&dir);
        run(&mut core, 12);
        let second = run(&mut core, 60);
        let n = crossings(&second, 0);
        assert!(
            (430..=450).contains(&n),
            "{name} crossed {n} times a second"
        );
        assert!(second.iter().any(|s| s.abs() > 6000), "{name} is quiet");
    }
}

#[test]
fn tracks_follow_each_other_and_the_disc_stops_at_its_end() {
    let (_d, dir) = disc(&[("01.wav", 0.5), ("02.wav", 0.5)]);
    let mut core = loaded(&dir);
    assert_eq!(core.track_count(), 2);
    run(&mut core, 40);
    assert_eq!(core.track(), 1, "the second track did not follow the first");
    assert!(!core.finished());
    let rest = run(&mut core, 60);
    assert!(core.finished() && core.paused());
    assert!(!core.sounding());
    assert_eq!(
        rest.len(),
        60 * (OUT_RATE / 60 * 2) as usize,
        "a frame came up short"
    );
    assert!(
        run(&mut core, 10).iter().all(|s| *s == 0),
        "a finished disc still sounds"
    );
    tap(&mut core, ButtonMask::A);
    assert_eq!(core.track(), 0, "A did not start the disc again");
    assert!(core.sounding());
}

#[test]
fn repeat_wraps_the_disc_or_holds_the_track() {
    let (_d, dir) = disc(&[("01.wav", 0.4), ("02.wav", 0.4)]);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::Y);
    assert_eq!(core.repeat(), Repeat::Disc);
    run(&mut core, 60);
    assert_eq!(core.track(), 0, "the disc did not wrap");
    assert!(core.sounding());
    tap(&mut core, ButtonMask::Y);
    assert_eq!(core.repeat(), Repeat::Track);
    run(&mut core, 90);
    assert_eq!(core.track(), 0, "repeat one let the track go");
    tap(&mut core, ButtonMask::Y);
    assert_eq!(core.repeat(), Repeat::Off);
}

#[test]
fn the_shoulders_skip_and_previous_restarts_a_track_that_is_under_way() {
    let (_d, dir) = disc(&[("01.wav", 8.0), ("02.wav", 8.0), ("03.wav", 8.0)]);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::R);
    assert_eq!(core.track(), 1);
    tap(&mut core, ButtonMask::L);
    assert_eq!(
        core.track(),
        0,
        "previous did not go back from the start of a track"
    );
    tap(&mut core, ButtonMask::R);
    run(&mut core, 200);
    assert!(core.position_ms() > 3000);
    tap(&mut core, ButtonMask::L);
    assert_eq!(core.track(), 1, "previous left a track that was under way");
    assert!(
        core.position_ms() < 200,
        "previous did not restart the track"
    );
    tap(&mut core, ButtonMask::R);
    tap(&mut core, ButtonMask::R);
    assert_eq!(
        core.track(),
        0,
        "next from the last track did not wrap by hand"
    );
    core.run_frame(ButtonMask(ButtonMask::R));
    core.run_frame(ButtonMask(ButtonMask::R));
    assert_eq!(core.track(), 1, "a held button skipped twice");
}

#[test]
fn left_and_right_seek_ten_seconds_and_a_pauses() {
    let (_d, dir) = disc(&[("01.wav", 40.0)]);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::RIGHT);
    tap(&mut core, ButtonMask::RIGHT);
    let at = core.position_ms();
    assert!(
        (19_500..21_500).contains(&at),
        "two seeks forward reached {at} ms"
    );
    tap(&mut core, ButtonMask::LEFT);
    let at = core.position_ms();
    assert!((9_500..11_500).contains(&at), "a seek back reached {at} ms");
    assert!(
        run(&mut core, 6).iter().any(|s| s.abs() > 8000),
        "silent after a seek"
    );
    tap(&mut core, ButtonMask::A);
    assert!(core.paused());
    let held = core.position_ms();
    assert!(
        run(&mut core, 30).iter().all(|s| *s == 0),
        "a paused disc sounds"
    );
    assert_eq!(core.position_ms(), held);
    tap(&mut core, ButtonMask::A);
    assert!(core.sounding());
    for _ in 0..6 {
        tap(&mut core, ButtonMask::RIGHT);
    }
    assert!(core.position_ms() <= 40_000, "a seek ran past the end");
    run(&mut core, 120);
    assert!(
        core.finished(),
        "the track did not end after seeking to its tail"
    );
}

#[test]
fn shuffle_keeps_the_track_playing_and_still_plays_every_track_once() {
    let names: Vec<String> = (1..=8).map(|i| format!("{i:02}.wav")).collect();
    let tracks: Vec<(&str, f32)> = names.iter().map(|n| (n.as_str(), 0.3)).collect();
    let (_d, dir) = disc(&tracks);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::R);
    tap(&mut core, ButtonMask::X);
    assert!(core.shuffle());
    assert_eq!(core.track(), 1, "shuffling changed the track");
    let mut heard = vec![core.track()];
    for _ in 0..7 {
        tap(&mut core, ButtonMask::R);
        heard.push(core.track());
    }
    let mut sorted = heard.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        (0..8).collect::<Vec<_>>(),
        "shuffle repeated or dropped a track"
    );
    assert_ne!(
        heard,
        [1, 2, 3, 4, 5, 6, 7, 0],
        "shuffle played straight through"
    );
    tap(&mut core, ButtonMask::X);
    let here = core.track();
    tap(&mut core, ButtonMask::R);
    assert_eq!(
        core.track(),
        (here + 1) % 8,
        "turning shuffle off lost the place"
    );
}

#[test]
fn the_track_list_picks_a_track() {
    let (_d, dir) = disc(&[("01.wav", 5.0), ("02.wav", 5.0), ("03.wav", 5.0)]);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::DOWN);
    assert!(core.list_open());
    tap(&mut core, ButtonMask::LEFT);
    assert!(
        core.position_ms() < 500,
        "left sought while the list was open"
    );
    tap(&mut core, ButtonMask::DOWN);
    tap(&mut core, ButtonMask::DOWN);
    tap(&mut core, ButtonMask::A);
    assert!(!core.list_open());
    assert_eq!(core.track(), 2);
    assert!(core.sounding());
    tap(&mut core, ButtonMask::UP);
    tap(&mut core, ButtonMask::B);
    assert!(!core.list_open());
    assert_eq!(core.track(), 2);
}

#[test]
fn a_disc_comes_back_where_it_was_left() {
    let (_d, dir) = disc(&[("01.wav", 30.0), ("02.wav", 30.0), ("03.wav", 30.0)]);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::R);
    tap(&mut core, ButtonMask::RIGHT);
    tap(&mut core, ButtonMask::Y);
    tap(&mut core, ButtonMask::X);
    let (track, at) = (core.track(), core.position_ms());
    let state = core.serialize().unwrap();

    let mut again = loaded(&dir);
    again.unserialize(&state).unwrap();
    assert_eq!(again.track(), track);
    assert!(
        again.position_ms().abs_diff(at) < 1500,
        "{} against {at}",
        again.position_ms()
    );
    assert_eq!(again.repeat(), Repeat::Disc);
    assert!(again.shuffle());
    assert!(again.sounding());
    assert!(run(&mut again, 6).iter().any(|s| s.abs() > 8000));
}

#[test]
fn a_state_for_a_track_that_has_gone_or_that_is_nonsense_leaves_the_disc_playing() {
    let (_d, dir) = disc(&[("01.wav", 5.0)]);
    let mut core = loaded(&dir);
    core.unserialize(b"track=99 gone.wav\npos_ms=4000\n")
        .unwrap();
    assert_eq!(core.track(), 0);
    assert!(core.unserialize(&[0xff, 0xfe, 0x00]).is_err());
    assert!(core.unserialize(b"").is_err());
    core.unserialize(b"track=01.wav\npos_ms=not a number\nrepeat=sideways\n")
        .unwrap();
    assert!(core.sounding());
    assert!(run(&mut core, 6).iter().any(|s| s.abs() > 8000));
}

#[test]
fn a_file_that_will_not_play_is_skipped() {
    let (_d, dir) = disc(&[("02 good.wav", 2.0), ("04 good.wav", 2.0)]);
    std::fs::write(dir.join("01 empty.mp3"), b"").unwrap();
    std::fs::write(dir.join("03 junk.flac"), vec![0x5a; 4096]).unwrap();
    let mut wrong = std::fs::read(dir.join("02 good.wav")).unwrap();
    wrong.truncate(200);
    std::fs::write(dir.join("05 short.ogg"), wrong).unwrap();
    let mut core = loaded(&dir);
    assert_eq!(core.track_count(), 5);
    assert_eq!(core.track(), 1, "the empty first track was not skipped");
    assert!(run(&mut core, 6).iter().any(|s| s.abs() > 8000));
    tap(&mut core, ButtonMask::R);
    assert_eq!(core.track(), 3, "the junk track was not skipped");
    // The cut-short file still holds a sliver of sound: it plays that and the disc ends.
    tap(&mut core, ButtonMask::R);
    assert_eq!(core.track(), 4);
    run(&mut core, 30);
    assert!(
        core.finished(),
        "the disc did not end after its cut-short last track"
    );
}

#[test]
fn a_disc_with_nothing_playable_is_an_error_not_a_crash() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Bad");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("01.mp3"), b"").unwrap();
    std::fs::write(dir.join("02.flac"), vec![1u8; 300]).unwrap();
    assert!(MusicCore::new().load(&dir).is_err());
    assert!(MusicCore::new()
        .load(&d.path().join("Music/Missing"))
        .is_err());
    let mut core = MusicCore::new();
    core.run_frame(ButtonMask(ButtonMask::A | ButtonMask::R | ButtonMask::DOWN));
    assert_eq!(core.take_audio().len(), (OUT_RATE / 60 * 2) as usize);
}

fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = rgb.repeat((w * h) as usize);
    e.write_header().unwrap().write_image_data(&data).unwrap();
    out
}

#[test]
fn a_cover_file_is_shown_and_a_monstrous_one_is_refused() {
    let (_d, dir) = disc(&[("01.wav", 1.0)]);
    assert!(!loaded(&dir).has_cover());
    std::fs::write(dir.join("cover.png"), png(64, 64, [200, 30, 30])).unwrap();
    let mut core = loaded(&dir);
    assert!(core.has_cover());
    core.run_frame(ButtonMask::default());
    let reds = core
        .video_xrgb8888()
        .chunks_exact(4)
        .filter(|p| p[2] > 150 && p[1] < 80 && p[0] < 80)
        .count();
    assert!(
        reds > 10_000,
        "the cover is not on the picture: {reds} red pixels"
    );

    let mut huge = png(8, 8, [1, 2, 3]);
    huge[16..20].copy_from_slice(&5000u32.to_be_bytes());
    huge[20..24].copy_from_slice(&5000u32.to_be_bytes());
    std::fs::write(dir.join("cover.png"), &huge).unwrap();
    assert!(slot::music_core::cover_square(&huge, 120).is_none());
    assert!(!loaded(&dir).has_cover());
    std::fs::write(dir.join("cover.png"), b"not a picture").unwrap();
    assert!(!loaded(&dir).has_cover());
}

#[test]
fn a_file_far_above_the_output_rate_plays_at_pitch() {
    for rate in [96_000, 176_400, 192_000, 352_800] {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("Music/HiRes");
        wav(&dir.join("a.wav"), rate, 2, 440.0, 3.0);
        let mut core = loaded(&dir);
        run(&mut core, 6);
        let second = run(&mut core, 60);
        let n = crossings(&second, 0);
        assert!(
            (434..=446).contains(&n),
            "{rate} Hz crossed {n} times a second"
        );
    }
}

/// A WAV with a header and no sound in it.
fn hollow(path: &Path) {
    wav(path, 44_100, 2, 440.0, 0.0);
}

#[test]
fn a_disc_of_tracks_with_no_sound_in_them_ends_instead_of_spinning() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Hollow");
    hollow(&dir.join("01.wav"));
    hollow(&dir.join("02.wav"));
    for repeat in 0..3 {
        let mut core = MusicCore::new();
        if core.load(&dir).is_err() {
            return;
        }
        for _ in 0..repeat {
            tap(&mut core, ButtonMask::Y);
        }
        let began = std::time::Instant::now();
        let audio = run(&mut core, 30);
        assert!(
            began.elapsed() < std::time::Duration::from_secs(5),
            "the player spun"
        );
        assert!(audio.iter().all(|s| *s == 0));
        assert!(
            core.finished(),
            "repeat {:?} never gave up on a hollow disc",
            core.repeat()
        );
    }
}

#[test]
fn a_disc_whose_last_tracks_will_not_play_ends_rather_than_starting_over() {
    let (_d, dir) = disc(&[("01.wav", 0.3), ("02.wav", 0.3)]);
    std::fs::write(dir.join("03 empty.mp3"), b"").unwrap();
    std::fs::write(dir.join("04 junk.flac"), vec![9u8; 2000]).unwrap();
    let mut core = loaded(&dir);
    run(&mut core, 90);
    assert!(core.finished(), "the disc went round again");
    assert_eq!(core.track(), 1);
}

#[test]
fn moving_about_a_finished_disc_starts_it_playing() {
    let (_d, dir) = disc(&[("01.wav", 0.3), ("02.wav", 4.0)]);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::R);
    tap(&mut core, ButtonMask::RIGHT);
    run(&mut core, 30);
    assert!(core.finished());
    tap(&mut core, ButtonMask::L);
    assert!(core.sounding(), "previous left the finished disc paused");
    assert!(run(&mut core, 6).iter().any(|s| s.abs() > 8000));
}

#[test]
fn a_big_jpeg_cover_is_read_small_and_quickly() {
    let fixture = common::repo_root().join("crates/slot/tests/fixtures/solid_scan.jpg");
    let bytes = std::fs::read(fixture).unwrap();
    let cover = slot::music_core::cover_square(&bytes, 120).expect("the JPEG was refused");
    assert_eq!(cover.len(), 120 * 120 * 4);
    assert!(cover.chunks_exact(4).all(|p| p[3] == 255));
}

#[test]
fn the_visualiser_follows_the_music_and_falls_still_when_it_stops() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Tones");
    wav(&dir.join("01 low.wav"), 44_100, 2, 157.0, 5.0);
    wav(&dir.join("02 high.wav"), 44_100, 2, 4_580.0, 5.0);
    let mut core = loaded(&dir);
    assert!(core.levels().iter().all(|l| *l == 0.0));
    run(&mut core, 30);
    let loudest = |levels: &[f32]| {
        (0..levels.len())
            .max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
            .unwrap()
    };
    let low = *core.levels();
    assert!(
        low[loudest(&low)] > 0.5,
        "a loud tone barely moved the bars: {low:?}"
    );
    assert_eq!(loudest(&low), 2, "157 Hz lit the wrong bar: {low:?}");
    let before = core.video_xrgb8888().to_vec();
    tap(&mut core, ButtonMask::R);
    run(&mut core, 30);
    let high = *core.levels();
    assert_eq!(loudest(&high), 9, "4580 Hz lit the wrong bar: {high:?}");
    assert_ne!(
        before,
        core.video_xrgb8888(),
        "the bars did not move on the picture"
    );

    tap(&mut core, ButtonMask::A);
    run(&mut core, 120);
    assert!(
        core.levels().iter().all(|l| *l == 0.0),
        "the bars hung in the air: {:?}",
        core.levels()
    );
}

#[test]
fn a_playlist_plays_its_tracks_in_its_own_order() {
    let d = tempfile::tempdir().unwrap();
    let music = d.path().join("Music");
    wav(&music.join("A/one.wav"), 44_100, 2, 440.0, 0.3);
    wav(&music.join("B/two.wav"), 44_100, 2, 440.0, 5.0);
    let list = music.join("Mix.m3u");
    std::fs::write(&list, "#EXTM3U\nB/two.wav\nA/one.wav\nA/gone.wav\n").unwrap();
    let mut core = loaded(&list);
    assert_eq!(core.track_count(), 2);
    assert_eq!(core.title(), "two");
    tap(&mut core, ButtonMask::R);
    assert_eq!(core.title(), "one");
    run(&mut core, 40);
    assert!(
        core.finished(),
        "the playlist did not end after its last track"
    );
    assert!(MusicCore::new()
        .load(&{
            let empty = music.join("Empty.m3u");
            std::fs::write(&empty, "#EXTM3U\n").unwrap();
            empty
        })
        .is_err());
}

#[test]
fn x_in_the_track_list_lines_tracks_up_to_play_next() {
    let (_d, dir) = disc(&[
        ("01.wav", 0.4),
        ("02.wav", 5.0),
        ("03.wav", 5.0),
        ("04.wav", 5.0),
    ]);
    let mut core = loaded(&dir);
    tap(&mut core, ButtonMask::DOWN);
    for _ in 0..3 {
        tap(&mut core, ButtonMask::DOWN);
    }
    tap(&mut core, ButtonMask::X);
    tap(&mut core, ButtonMask::UP);
    tap(&mut core, ButtonMask::X);
    assert_eq!(core.queued(), [3, 2]);
    assert!(!core.shuffle(), "X in the list shuffled the disc");
    tap(&mut core, ButtonMask::X);
    assert_eq!(
        core.queued(),
        [3],
        "X on a queued track did not take it out"
    );
    tap(&mut core, ButtonMask::X);
    tap(&mut core, ButtonMask::B);
    assert!(!core.list_open());

    run(&mut core, 40);
    assert_eq!(
        core.track(),
        3,
        "the queue did not come before the disc's order"
    );
    assert_eq!(core.queued(), [2]);
    tap(&mut core, ButtonMask::R);
    assert_eq!(core.track(), 2);
    assert!(core.queued().is_empty());
    tap(&mut core, ButtonMask::R);
    assert_eq!(
        core.track(),
        1,
        "the disc did not carry on from where it was before the queue"
    );
    tap(&mut core, ButtonMask::X);
    assert!(core.shuffle(), "X no longer shuffles on the playing screen");
}

/// The picture's ground in the core's own byte order (B, G, R, X).
const GROUND_BGR: [u8; 3] = [0x16, 0x0F, 0x0D];

/// The playing picture and then the track list's, for a panel of this size.
fn both_pictures(panel: (u32, u32), cover: bool) -> (Vec<u8>, Vec<u8>) {
    slot::music_core::set_panel(panel);
    let (_d, dir) = disc(&[
        ("01 One.wav", 5.0),
        ("02 Two.wav", 5.0),
        ("03 Three.wav", 5.0),
    ]);
    if cover {
        std::fs::write(dir.join("cover.png"), png(64, 64, [200, 30, 30])).unwrap();
    }
    let mut core = loaded(&dir);
    assert_eq!(core.video_size(), panel);
    run(&mut core, 20);
    let playing = core.video_xrgb8888().to_vec();
    tap(&mut core, ButtonMask::DOWN);
    tap(&mut core, ButtonMask::DOWN);
    tap(&mut core, ButtonMask::X);
    let list = core.video_xrgb8888().to_vec();
    (playing, list)
}

#[test]
fn the_bottom_strip_of_both_pictures_is_the_status_bar() {
    for panel in [(720u32, 480u32), (640, 480)] {
        for cover in [false, true] {
            let (playing, list) = both_pictures(panel, cover);
            for (name, picture) in [("playing", playing), ("list", list)] {
                // The strip is the status bar: its fill at both ends, where the app lays the battery and
                // the clock, and the button hints in the middle.
                let from = ((panel.1 - 32) * panel.0 * 4) as usize;
                let fill = [0x16, 0x11, 0x10];
                let row = |y: u32| {
                    let at = (y * panel.0 * 4) as usize;
                    &picture[at..at + (panel.0 * 4) as usize]
                };
                for y in panel.1 - 30..panel.1 {
                    let ends = row(y)
                        .chunks_exact(4)
                        .enumerate()
                        .filter(|(x, _)| *x < 150 || *x as u32 >= panel.0 - 90)
                        .filter(|(_, p)| p[..3] != fill)
                        .count();
                    assert_eq!(
                        ends, 0,
                        "{name} picture at {panel:?} draws at the bar's ends"
                    );
                }
                let hints = picture[from..]
                    .chunks_exact(4)
                    .filter(|p| p[0] > 0xd0 && p[1] > 0xd0 && p[2] > 0xd0)
                    .count();
                assert!(
                    hints > 40,
                    "{name} picture at {panel:?} has no hints: {hints}"
                );
                let above = picture[..from]
                    .chunks_exact(4)
                    .filter(|p| p[..3] != GROUND_BGR)
                    .count();
                assert!(above > 1000, "{name} picture at {panel:?} is empty");
            }
        }
    }
}

#[test]
fn nothing_on_either_picture_is_gold() {
    for cover in [false, true] {
        let (playing, list) = both_pictures((720, 480), cover);
        for picture in [playing, list] {
            let gold = picture
                .chunks_exact(4)
                .filter(|p| p[..3] == [0x3C, 0xB8, 0xE8])
                .count();
            assert_eq!(gold, 0, "gold on the picture");
        }
    }
}

#[test]
fn the_list_says_which_track_plays_and_which_are_queued() {
    let names: Vec<String> = (1..=12).map(|n| format!("{n:02} Song.wav")).collect();
    let tracks: Vec<(&str, f32)> = names.iter().map(|n| (n.as_str(), 5.0)).collect();
    let (_d, dir) = disc(&tracks);
    let mut core = loaded(&dir);
    run(&mut core, 5);
    tap(&mut core, ButtonMask::DOWN);
    tap(&mut core, ButtonMask::DOWN);
    tap(&mut core, ButtonMask::DOWN);
    tap(&mut core, ButtonMask::DOWN);
    let plain = core.video_xrgb8888().to_vec();
    tap(&mut core, ButtonMask::X);
    assert_eq!(core.queued(), [3]);
    let queued = core.video_xrgb8888().to_vec();
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        tap(&mut core, ButtonMask::DOWN);
        tap(&mut core, ButtonMask::X);
        let png = slot::thumb::png(core.video_xrgb8888(), W, H).unwrap();
        std::fs::write(Path::new(&dir).join("music-track-list-queued.png"), png).unwrap();
    }

    // Rows are 34 pixels high from y = 72; the labels sit in the right 140 pixels.
    let label = |picture: &[u8], row: u32| {
        let mut px = Vec::new();
        for y in 72 + row * 34..72 + (row + 1) * 34 {
            let from = ((y * W + W - 140) * 4) as usize;
            px.extend_from_slice(&picture[from..from + 130 * 4]);
        }
        px
    };
    let bright = |px: &[u8]| {
        px.chunks_exact(4)
            .filter(|p| p[0] > 0xd0 && p[1] > 0xd0 && p[2] > 0xd0)
            .count()
    };
    assert!(
        bright(&label(&plain, 0)) > 20,
        "the playing track is not labelled"
    );
    assert_eq!(bright(&label(&plain, 1)), 0, "an idle track is labelled");
    assert_ne!(
        label(&plain, 3),
        label(&queued, 3),
        "the queued track is not labelled"
    );
    assert_eq!(
        label(&plain, 1),
        label(&queued, 1),
        "an idle row changed when another was queued"
    );
}

#[test]
fn a_number_a_file_name_begins_with_is_not_printed_twice() {
    let list = |names: &[&str]| {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("Music/Album");
        for name in names {
            wav(&dir.join(name), 44_100, 2, 440.0, 3.0);
        }
        let mut core = loaded(&dir);
        tap(&mut core, ButtonMask::DOWN);
        core.video_xrgb8888().to_vec()
    };
    let bare = list(&["Alpha.wav", "Beta.wav", "Gamma.wav"]);
    for numbered in [
        ["01 Alpha.wav", "02 Beta.wav", "03 Gamma.wav"],
        ["01 - Alpha.wav", "02 - Beta.wav", "03 - Gamma.wav"],
        ["01. Alpha.wav", "02. Beta.wav", "03. Gamma.wav"],
    ] {
        assert!(
            bare == list(&numbered),
            "{numbered:?} prints its numbers twice"
        );
    }
    assert!(lit(&bare) > 100);
}
