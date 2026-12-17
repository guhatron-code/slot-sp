#![cfg(all(feature = "snes", feature = "home"))]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use slot::packed::{self, Packed};
use slot::trip::{backup, run, stamp, Net, Options};
use slot::update::UpdateFail;
use slot_store::Platform;

fn png_bytes() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, 4, 4);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&[200u8; 64])
            .unwrap();
    }
    out
}

/// A card with two Game Boy Advance games and some saves, laid out as slot makes one.
fn card() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for sub in slot::root::DIRS {
        std::fs::create_dir_all(d.path().join(sub)).unwrap();
    }
    for (i, name) in ["Alpha", "Beta"].iter().enumerate() {
        let mut rom = vec![i as u8 + 1; 0x200];
        rom[0xa0..0xa5].copy_from_slice(b"GAMES");
        std::fs::write(d.path().join(format!("Games/GBA/{name}.gba")), rom).unwrap();
    }
    std::fs::write(d.path().join("Saves/GBA/Alpha.sav"), b"alpha save").unwrap();
    std::fs::create_dir_all(d.path().join("States/GBA/Alpha")).unwrap();
    std::fs::write(d.path().join("States/GBA/Alpha/1.state"), b"state one").unwrap();
    d
}

fn read(path: PathBuf) -> String {
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn the_first_backup_copies_every_save_and_state_into_a_dated_folder() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    let done = backup(d.path(), b.path(), "2026-12-18");
    assert_eq!((done.copied, done.unchanged), (2, 0));
    let day = b.path().join("2026-12-18");
    assert_eq!(read(day.join("Saves/GBA/Alpha.sav")), "alpha save");
    assert_eq!(read(day.join("States/GBA/Alpha/1.state")), "state one");
}

#[test]
fn a_second_backup_of_an_unchanged_card_copies_nothing() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    backup(d.path(), b.path(), "2026-12-18");
    let again = backup(d.path(), b.path(), "2026-12-19");
    assert_eq!((again.copied, again.unchanged), (0, 2));
    assert!(
        !b.path().join("2026-12-19").exists(),
        "an empty dated folder was made"
    );
}

#[test]
fn a_backup_takes_what_is_new_or_changed_and_leaves_older_ones_alone() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    backup(d.path(), b.path(), "2026-12-18");
    std::fs::write(d.path().join("Saves/GBA/Alpha.sav"), b"alpha save, later").unwrap();
    std::fs::write(d.path().join("Saves/GBA/Beta.sav"), b"beta").unwrap();
    let done = backup(d.path(), b.path(), "2026-12-19");
    assert_eq!((done.copied, done.unchanged), (2, 1));
    let (old, new) = (b.path().join("2026-12-18"), b.path().join("2026-12-19"));
    assert_eq!(read(old.join("Saves/GBA/Alpha.sav")), "alpha save");
    assert_eq!(read(new.join("Saves/GBA/Alpha.sav")), "alpha save, later");
    assert_eq!(read(new.join("Saves/GBA/Beta.sav")), "beta");
    assert!(!new.join("States/GBA/Alpha/1.state").exists());
    // A file that was backed up on an earlier day and is still the same counts as backed up.
    let third = backup(d.path(), b.path(), "2026-12-20");
    assert_eq!((third.copied, third.unchanged), (0, 3));
}

#[test]
fn a_backup_never_deletes_from_the_card_or_from_an_older_backup() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    backup(d.path(), b.path(), "2026-12-18");
    std::fs::remove_file(d.path().join("Saves/GBA/Alpha.sav")).unwrap();
    let done = backup(d.path(), b.path(), "2026-12-19");
    assert_eq!(done.copied, 0);
    assert!(b.path().join("2026-12-18/Saves/GBA/Alpha.sav").is_file());
    assert!(d.path().join("States/GBA/Alpha/1.state").is_file());
    assert!(d.path().join("Games/GBA/Alpha.gba").is_file());
}

#[test]
fn the_note_on_the_card_reads_back_as_it_was_written() {
    let p = Packed {
        time: 1_790_784_000,
        games: 40,
        albums: 3,
        pictures_added: 7,
        synopses_added: 9,
        saves_backed_up: 12,
        free_bytes: Some(15_400_000_000),
    };
    assert_eq!(Packed::parse(&p.text("2026-12-18 21:04")), Some(p.clone()));
    let d = tempfile::tempdir().unwrap();
    slot::trip::write_note(d.path(), &p, "2026-12-18 21:04").unwrap();
    assert_eq!(Packed::load(d.path()), Some(p));
}

#[test]
fn a_missing_or_broken_note_reads_as_none() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(Packed::load(d.path()), None);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    for text in [
        &b"garbage"[..],
        b"time=soon\n",
        b"games=3\n",
        b"\xff\xfe\x00",
    ] {
        std::fs::write(d.path().join(packed::FILE), text).unwrap();
        assert_eq!(Packed::load(d.path()), None);
    }
}

#[test]
fn the_age_of_the_note_is_said_in_days() {
    let p = Packed {
        free_bytes: Some(15_400_000_000),
        ..Default::default()
    };
    assert_eq!(p.line(0), "Packed today · 15 GB free");
    assert_eq!(p.line(1), "Packed yesterday · 15 GB free");
    assert_eq!(p.line(2), "Packed 2 days ago · 15 GB free");
    assert_eq!(p.line(-1), "Packed today · 15 GB free");
    assert_eq!(Packed::default().line(3), "Packed 3 days ago");
    assert_eq!(packed::size(4_250_000_000), "4.2 GB");
    assert_eq!(packed::size(630_000_000), "630 MB");
}

#[test]
fn the_date_and_time_follow_the_clock_given() {
    assert_eq!(
        stamp(1_790_784_000, 0),
        ("2026-09-30".into(), "16:00".into())
    );
    assert_eq!(
        stamp(1_790_784_000, 9 * 3600 + 1800),
        ("2026-10-01".into(), "01:30".into())
    );
    assert_eq!(stamp(0, 0), ("1970-01-01".into(), "00:00".into()));
    assert_eq!(stamp(951_782_400, 0).0, "2000-02-29");
}

/// The internet, stood in for: every call is counted.
#[derive(Default)]
struct Stand {
    calls: AtomicUsize,
    box_error: bool,
    database: Option<PathBuf>,
}

impl Net for Stand {
    fn box_png(&self, _: Platform, stem: &str) -> Result<Option<Vec<u8>>, UpdateFail> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match (self.box_error, stem) {
            (true, _) => Err(UpdateFail::Offline),
            (_, "Alpha") => Ok(Some(png_bytes())),
            _ => Ok(None),
        }
    }

    fn art(&self, _: &str) -> Result<Vec<u8>, UpdateFail> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(UpdateFail::Offline)
    }

    fn database(&self, _: &Path) -> Result<PathBuf, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.database.clone().ok_or_else(|| "no database".into())
    }
}

fn database(dir: &Path) -> PathBuf {
    let path = dir.join("Metadata.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("Metadata.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(
        b"<LaunchBox>\n<Game>\n<Name>Alpha</Name>\n<Platform>Nintendo Game Boy Advance</Platform>\n\
<ReleaseDate>2001-06-11T00:00:00-07:00</ReleaseDate>\n<Overview>A fine game.</Overview>\n</Game>\n</LaunchBox>\n",
    )
    .unwrap();
    zip.finish().unwrap();
    path
}

fn options(d: &Path, b: &Path, offline: bool) -> Options {
    Options {
        root: d.to_path_buf(),
        backup: b.to_path_buf(),
        cache: b.join("cache"),
        offline,
        now: 1_790_784_000,
        utc_offset: 0,
    }
}

#[test]
fn offline_makes_no_request_and_still_backs_up_and_leaves_its_note() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    let net = Stand::default();
    let report = run(&options(d.path(), b.path(), true), &net, &mut |_| {});
    assert_eq!(net.calls.load(Ordering::SeqCst), 0);
    assert!(!report.failed(), "{}", report.summary());
    assert!(b.path().join("2026-09-30/Saves/GBA/Alpha.sav").is_file());
    let note = Packed::load(d.path()).expect("no note");
    assert_eq!((note.games, note.albums), (2, 0));
    assert_eq!((note.pictures_added, note.synopses_added), (0, 0));
    assert_eq!(note.saves_backed_up, 2);
    assert!(note.free_bytes.is_some());
    assert!(read(d.path().join(packed::FILE)).starts_with("Packed 2026-09-30 16:00\n"));
    assert!(!d.path().join("Boxart/GBA/Alpha.png").exists());
}

#[test]
fn a_run_adds_the_missing_pictures_and_synopses_and_says_how_many() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    let net = Stand {
        database: Some(database(b.path())),
        ..Default::default()
    };
    let report = run(&options(d.path(), b.path(), false), &net, &mut |_| {});
    assert!(!report.failed(), "{}", report.summary());
    assert!(d.path().join("Boxart/GBA/Alpha.png").is_file());
    assert!(!d.path().join("Boxart/GBA/Beta.png").exists());
    let blurbs = slot::blurb::blurbs(d.path(), Platform::Gba);
    assert_eq!(blurbs["Alpha"].year, "2001");
    assert!(!blurbs.contains_key("Beta"));
    let note = Packed::load(d.path()).unwrap();
    assert_eq!((note.pictures_added, note.synopses_added), (1, 1));
    // A second run finds the picture and the synopsis already there and adds none.
    let again = run(&options(d.path(), b.path(), false), &net, &mut |_| {});
    let note = Packed::load(d.path()).unwrap();
    assert_eq!((note.pictures_added, note.synopses_added), (0, 0));
    assert_eq!(note.saves_backed_up, 0);
    assert!(again.summary().contains("Packed 2026-09-30"));
}

#[test]
fn a_step_that_fails_is_reported_and_the_others_still_run() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    let net = Stand {
        box_error: true,
        ..Default::default()
    };
    let report = run(&options(d.path(), b.path(), false), &net, &mut |_| {});
    assert!(report.failed());
    let named = |n: &str| report.steps.iter().find(|s| s.name == n).unwrap();
    assert!(named("Box art").result.is_err());
    assert!(named("Synopses").result.is_err());
    assert!(named("Backup").result.is_ok());
    assert!(named("Note on the card").result.is_ok());
    assert!(report.summary().contains("failed"));
    assert!(b.path().join("2026-09-30/Saves/GBA/Alpha.sav").is_file());
    assert!(Packed::load(d.path()).is_some());
}

#[test]
fn a_run_never_changes_the_games_or_saves_on_the_card() {
    let (d, b) = (card(), tempfile::tempdir().unwrap());
    let before = slot::trip::precious_files(d.path());
    let net = Stand {
        database: Some(database(b.path())),
        ..Default::default()
    };
    run(&options(d.path(), b.path(), false), &net, &mut |_| {});
    assert_eq!(slot::trip::precious_files(d.path()), before);
    assert_eq!(read(d.path().join("Saves/GBA/Alpha.sav")), "alpha save");
    assert!(d.path().join("Games/GBA/Beta.gba").is_file());
}
