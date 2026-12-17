#![cfg(feature = "snes")]

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::{App, Phase};
use slot::audio::{AudioSink, StubSink};
use slot::emu::{EmuHandle, Speed};
use slot::persist::Snapshot;
use slot_input::{Action, Btn};
use slot_retro::{CheatCall, MockCore, RetroCore};
use slot_store::write_slot_state;
use slot_ui::QuickRow;
use tempfile::TempDir;

const FILE: &str = "cheats = 3\n\
    cheat0_desc = \"Infinite Health\"\ncheat0_code = \"7E0DBF63\"\n\
    cheat1_desc = \"Max Money\"\ncheat1_code = \"7E09C0FF+7E09C1FF\"\n\
    cheat2_desc = \"Walk through walls\"\ncheat2_code = \"83A1F6D4\"\n";

type Sets = Arc<Mutex<Vec<Vec<String>>>>;

struct Recording {
    sets: Sets,
}

impl Snapshot for Recording {
    fn state(&self) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
    fn set_cheats(&self, codes: Vec<String>) {
        self.sets.lock().expect("sets").push(codes);
    }
}

fn root_with(file: Option<&str>) -> TempDir {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    if let Some(text) = file {
        std::fs::write(d.path().join("Cheats/GBA/Emerald.cht"), text).expect("write cht");
    }
    d
}

fn start(d: &TempDir) -> (App, Sets) {
    write_slot_state(
        d.path(),
        &slot_store::SlotState {
            cart: Some("Emerald".into()),
            clock_set: true,
            ..Default::default()
        },
    )
    .expect("slot.state");
    let sets = Sets::default();
    let mut a = App::boot(d.path());
    a.set_snapshot(Box::new(Recording { sets: sets.clone() }));
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "{:?}",
        a.phase()
    );
    (a, sets)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_cheats(a: &mut App) {
    a.apply(Action::QuickMenu);
    for _ in 0..12 {
        if a.in_game_menu() == Some(QuickRow::Cheats) {
            break;
        }
        press(a, Btn::Down);
    }
    assert_eq!(a.in_game_menu(), Some(QuickRow::Cheats));
    press(a, Btn::A);
}

fn last(sets: &Sets) -> Vec<String> {
    sets.lock()
        .expect("sets")
        .last()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn the_row_is_absent_without_a_cheat_file_and_present_with_one() {
    let d = root_with(None);
    let (a, sets) = start(&d);
    assert!(a.in_game_hidden().contains(&QuickRow::Cheats));
    assert!(!a.has_cheats());
    assert!(
        sets.lock().expect("sets").is_empty(),
        "the core was bothered"
    );

    let d = root_with(Some(FILE));
    let (a, _) = start(&d);
    assert!(a.has_cheats());
    assert!(!a.in_game_hidden().contains(&QuickRow::Cheats));
}

#[test]
fn a_file_with_no_cheat_in_it_gives_no_row() {
    let d = root_with(Some("cheats = 0\n"));
    let (a, _) = start(&d);
    assert!(a.in_game_hidden().contains(&QuickRow::Cheats));
}

#[test]
fn the_remembered_set_goes_to_the_core_when_the_game_starts() {
    let d = root_with(Some(FILE));
    slot_store::write_cheat_set(
        d.path(),
        slot_store::Platform::Gba,
        "Emerald",
        &["Max Money".to_string(), "Gone from the file".to_string()],
    )
    .expect("remember");
    let (_a, sets) = start(&d);
    assert_eq!(last(&sets), ["7E09C0FF+7E09C1FF"]);
}

#[test]
fn flipping_a_row_sends_the_whole_enabled_set_at_once_and_remembers_it() {
    let d = root_with(Some(FILE));
    let (mut a, sets) = start(&d);
    open_cheats(&mut a);
    press(&mut a, Btn::A);
    assert_eq!(last(&sets), ["7E0DBF63"]);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Right);
    assert_eq!(last(&sets), ["7E0DBF63", "83A1F6D4"]);
    press(&mut a, Btn::Left);
    assert_eq!(last(&sets), ["7E0DBF63"]);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    assert_eq!(last(&sets), Vec::<String>::new());
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!(
        slot_store::read_cheat_set(d.path(), slot_store::Platform::Gba, "Emerald"),
        Some(vec!["Max Money".to_string()])
    );
    let kept = std::fs::read_to_string(d.path().join("Cheats/GBA/Emerald.cht")).expect("read");
    assert_eq!(kept, FILE, "the owner's file was rewritten");
}

#[test]
fn b_leaves_the_page_for_the_menu_and_the_choice_is_there_next_start() {
    let d = root_with(Some(FILE));
    {
        let (mut a, _) = start(&d);
        open_cheats(&mut a);
        press(&mut a, Btn::A);
        press(&mut a, Btn::B);
        assert_eq!(a.in_game_menu(), Some(QuickRow::Cheats));
        press(&mut a, Btn::B);
        assert_eq!(a.in_game_menu(), None);
    }
    let (_a, sets) = start(&d);
    assert_eq!(last(&sets), ["7E0DBF63"]);
}

#[test]
fn the_row_goes_while_linked_and_connecting_switches_the_cheats_off() {
    let d = root_with(Some(FILE));
    slot_store::write_cheat_set(
        d.path(),
        slot_store::Platform::Gba,
        "Emerald",
        &["Infinite Health".to_string()],
    )
    .expect("remember");
    let (mut a, sets) = start(&d);
    assert_eq!(last(&sets), ["7E0DBF63"]);
    a.begin_link(1);
    assert!(!a.has_cheats());
    assert!(a.in_game_hidden().contains(&QuickRow::Cheats));
    assert_eq!(last(&sets), Vec::<String>::new());
    assert_eq!(
        slot_store::read_cheat_set(d.path(), slot_store::Platform::Gba, "Emerald"),
        Some(vec!["Infinite Health".to_string()]),
        "what the owner chose was thrown away"
    );
}

fn core_on_a_thread() -> (EmuHandle, Arc<Mutex<Vec<CheatCall>>>) {
    let mut sink = StubSink::new();
    sink.open(32_768).expect("the stub refused to open");
    let drain = sink.clone();
    std::thread::spawn(move || loop {
        drain.device_drain();
        std::thread::sleep(Duration::from_millis(2));
    });
    let core = MockCore::new();
    let log = core.cheat_log();
    let emu = EmuHandle::spawn(
        Box::new(core),
        PathBuf::from("mock"),
        sink.ring(),
        None,
        None,
    );
    emu.set_speed(Speed::Normal);
    (emu, log)
}

fn wait_for(cond: impl Fn() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn set(index: usize, code: &str) -> CheatCall {
    CheatCall::Set {
        index,
        enabled: true,
        code: code.into(),
    }
}

#[test]
fn the_core_is_reset_then_given_each_cheat_and_is_given_them_again_after_a_load_or_a_reset() {
    let (emu, log) = core_on_a_thread();
    let seen = |n: usize| wait_for(|| log.lock().expect("log").len() >= n);
    assert!(
        log.lock().expect("log").is_empty(),
        "cheats nobody asked for"
    );
    emu.set_cheats(vec!["AAAA".into(), "BBBB+CCCC".into()]);
    assert!(seen(3));
    let want = vec![CheatCall::Reset, set(0, "AAAA"), set(1, "BBBB+CCCC")];
    assert_eq!(*log.lock().expect("log"), want);

    let state = emu.snapshot().state().expect("a state");
    emu.snapshot().load(state);
    assert!(seen(6));
    assert_eq!(
        log.lock().expect("log")[3..],
        want[..],
        "not given after a load"
    );

    emu.snapshot().reset();
    assert!(seen(9));
    assert_eq!(
        log.lock().expect("log")[6..],
        want[..],
        "not given after a reset"
    );

    emu.set_cheats(Vec::new());
    assert!(seen(10));
    assert_eq!(log.lock().expect("log")[9..], [CheatCall::Reset]);
    emu.snapshot().reset();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        log.lock().expect("log").len(),
        10,
        "an empty set was given again"
    );
}

#[test]
fn a_core_that_was_never_asked_for_cheats_is_left_alone_by_a_load() {
    let (emu, log) = core_on_a_thread();
    let state = emu.snapshot().state().expect("a state");
    emu.snapshot().load(state);
    emu.snapshot().reset();
    std::thread::sleep(Duration::from_millis(100));
    assert!(log.lock().expect("log").is_empty());
}

#[test]
fn the_vendored_core_takes_a_known_code_without_crashing() {
    let _one = common::core_lock();
    let Some(dylib) = common::vendored_core() else {
        return;
    };
    let rom = common::gba_rom();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("test.gba");
    std::fs::write(&path, rom).expect("rom");
    let mut core = slot_retro::LibretroCore::open(&dylib).expect("open the core");
    core.load(&path).expect("load");
    core.cheat_reset();
    core.cheat_set(0, true, "82000000 0001");
    core.cheat_set(1, true, "12345678 9ABCDEF0+12345679 00000001");
    for _ in 0..5 {
        core.run_frame(slot_retro::ButtonMask::default());
    }
    core.cheat_reset();
    core.run_frame(slot_retro::ButtonMask::default());
}
