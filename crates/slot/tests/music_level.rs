#![cfg(feature = "music")]

mod common;

use std::path::{Path, PathBuf};

use slot::music_core::MusicCore;
use slot_retro::{ButtonMask, RetroCore};

const RATE: u32 = 48_000;

/// A sine tone as a 16-bit stereo WAV, with an ID3v2 tag in front when `gain` is given.
fn wav(path: &Path, amplitude: f32, seconds: f32, gain: Option<&str>) {
    let n = (RATE as f32 * seconds) as usize;
    let mut data = Vec::with_capacity(n * 4);
    for i in 0..n {
        let s = (amplitude * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin()) as i16;
        data.extend_from_slice(&s.to_le_bytes());
        data.extend_from_slice(&s.to_le_bytes());
    }
    let mut out = Vec::new();
    if let Some(gain) = gain {
        let mut body = vec![0u8];
        body.extend_from_slice(b"REPLAYGAIN_TRACK_GAIN\0");
        body.extend_from_slice(gain.as_bytes());
        let mut frame = b"TXXX".to_vec();
        frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frame.extend_from_slice(&[0, 0]);
        frame.extend_from_slice(&body);
        out.extend_from_slice(b"ID3\x03\x00\x00");
        let size = frame.len() as u32;
        out.extend_from_slice(&[
            (size >> 21) as u8 & 0x7f,
            (size >> 14) as u8 & 0x7f,
            (size >> 7) as u8 & 0x7f,
            size as u8 & 0x7f,
        ]);
        out.extend_from_slice(&frame);
    }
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

/// The menu's setting is one for the whole program, so the tests that play take turns.
fn serialised() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn player(dir: &Path, cache: Option<PathBuf>) -> MusicCore {
    let mut core = MusicCore::new();
    core.set_level_cache(cache);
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

fn rms_db(samples: &[i16]) -> f32 {
    let mean = samples
        .iter()
        .map(|s| (*s as f64 / 32768.0).powi(2))
        .sum::<f64>()
        / samples.len() as f64;
    10.0 * (mean.max(1e-12) as f32).log10()
}

fn peak(samples: &[i16]) -> i32 {
    samples.iter().map(|s| (*s as i32).abs()).max().unwrap_or(0)
}

#[test]
fn a_loud_track_and_a_quiet_one_come_out_within_three_decibels_after_a_few_seconds() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Mix");
    wav(&dir.join("01 loud.wav"), 16000.0, 9.0, None);
    wav(&dir.join("02 quiet.wav"), 4000.0, 9.0, None);
    let mut core = player(&dir, None);
    let loud = run(&mut core, 8 * 60);
    let loud_end = &loud[loud.len() - 2 * RATE as usize..];
    // The second track begins during this run; its last second is the one measured.
    let quiet = run(&mut core, 9 * 60);
    let quiet_end = &quiet[quiet.len() - 2 * RATE as usize..];
    assert_eq!(core.track(), 1);
    let (a, b) = (rms_db(loud_end), rms_db(quiet_end));
    assert!((a - b).abs() < 3.0, "loud {a:.1} dB, quiet {b:.1} dB");
}

#[test]
fn the_gain_moves_slowly_and_never_boosts_by_more_than_six_decibels() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Quiet");
    wav(&dir.join("a.wav"), 400.0, 8.0, None);
    let mut core = player(&dir, None);
    let first = run(&mut core, 6);
    let all = run(&mut core, 7 * 60);
    let start = rms_db(&first);
    let end = rms_db(&all[all.len() - RATE as usize..]);
    let source = 20.0 * (400.0f32 / 32768.0 / 2f32.sqrt()).log10();
    assert!((start - source).abs() < 0.5, "it began at {start:.1} dB");
    assert!(end - source <= 6.1, "boosted by {:.1} dB", end - source);
    assert!(end - source > 5.0, "a very quiet track was not lifted");
    // No half-second step in the level is anything like a jump.
    let steps: Vec<f32> = all.chunks(RATE as usize).map(rms_db).collect();
    for pair in steps.windows(2) {
        assert!(
            (pair[1] - pair[0]).abs() < 3.0,
            "the level jumped: {steps:?}"
        );
    }
}

#[test]
fn a_file_with_a_replaygain_tag_is_scaled_by_it() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Tagged");
    wav(&dir.join("a.wav"), 12000.0, 2.0, Some("-6.00 dB"));
    let mut core = player(&dir, None);
    let out = run(&mut core, 60);
    let p = peak(&out) as f32;
    let want = 12000.0 * 10f32.powf(-6.0 / 20.0);
    assert!((p - want).abs() < want * 0.03, "peak {p}, wanted {want}");
    // The tag's gain is there from the first frame, not eased in.
    let early = rms_db(&out[2000..9000]);
    let late = rms_db(&out[out.len() - 7000..]);
    assert!((early - late).abs() < 0.3, "{early} then {late}");
}

#[test]
fn a_boosted_peak_is_rounded_off_short_of_full_scale() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Hot");
    wav(&dir.join("a.wav"), 23000.0, 2.0, Some("+6.00 dB"));
    let mut core = player(&dir, None);
    let out = run(&mut core, 90);
    assert!(peak(&out) <= 32767);
    let flat = out.iter().filter(|s| s.unsigned_abs() >= 32767).count();
    assert!(
        flat * 100 < out.len(),
        "{flat} of {} samples sit at full scale",
        out.len()
    );
    assert!(peak(&out) > 30000, "the peak was squashed");
}

#[test]
fn with_levelling_off_the_samples_are_the_files_own() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Plain");
    wav(&dir.join("a.wav"), 3000.0, 3.0, Some("-12.00 dB"));
    let mut core = player(&dir, None);
    core.set_levelling(false);
    let out = run(&mut core, 120);
    for (i, frame) in out.chunks_exact(2).take(RATE as usize).enumerate() {
        let s = (3000.0 * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin()) as i16;
        let want = ((s as f32 / 32768.0).clamp(-1.0, 1.0) * 32767.0) as i16;
        assert_eq!(frame, [want, want], "frame {i}");
    }
}

#[test]
fn the_menu_setting_turns_levelling_off_for_every_player() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Setting");
    wav(&dir.join("a.wav"), 3000.0, 3.0, Some("-12.00 dB"));
    assert!(slot::music_level::on(), "levelling is not on by default");
    slot::music_level::set_on(false);
    let mut core = player(&dir, None);
    let out = run(&mut core, 30);
    slot::music_level::set_on(true);
    let want = ((3000.0f32 * (std::f32::consts::TAU * 440.0 * 5.0 / RATE as f32).sin()) as i16
        as f32
        / 32768.0
        * 32767.0) as i16;
    assert_eq!(out[10], want);
}

#[test]
fn a_measured_gain_is_kept_and_the_second_play_starts_at_the_right_level() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Kept");
    wav(&dir.join("a.wav"), 4000.0, 10.0, None);
    let cache = d.path().join("Cache/Music");
    let source = 20.0 * (4000.0f32 / 32768.0 / 2f32.sqrt()).log10();
    let mut core = player(&dir, Some(cache.clone()));
    let first = run(&mut core, 6);
    let cold = rms_db(&first);
    assert!(
        (cold - source).abs() < 0.5,
        "the first play began at {cold:.1}"
    );
    run(&mut core, 9 * 60);
    drop(core);
    let kept = std::fs::read_to_string(cache.join("levels.tsv")).expect("nothing was kept");
    assert!(kept.contains("a.wav"), "{kept}");

    let mut again = player(&dir, Some(cache.clone()));
    let start = rms_db(&run(&mut again, 6));
    assert!(
        start - cold > 4.0,
        "the second play began at {start:.1} dB, the first at {cold:.1} dB"
    );
    assert!(start - cold <= 6.1);
}

#[test]
fn a_file_that_has_changed_is_measured_afresh() {
    let _guard = serialised();
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Music/Changed");
    wav(&dir.join("a.wav"), 4000.0, 10.0, None);
    let cache = d.path().join("Cache/Music");
    let mut core = player(&dir, Some(cache.clone()));
    run(&mut core, 9 * 60);
    drop(core);
    wav(&dir.join("a.wav"), 4000.0, 11.0, None);
    let mut again = player(&dir, Some(cache));
    let start = rms_db(&run(&mut again, 6));
    let source = 20.0 * (4000.0f32 / 32768.0 / 2f32.sqrt()).log10();
    assert!((start - source).abs() < 0.5, "it began at {start:.1} dB");
}
