#![cfg(feature = "snes")]
use slot_store::{Core, Platform, Scale, SlotState};
use std::path::Path;

#[test]
fn snes_platform_facts() {
    let p = Platform::Snes;
    assert_eq!(p.name(), "Super Nintendo");
    assert_eq!(p.dir_name(), "SNES");
    assert_eq!(p.picture(), (256, 224));
    assert_eq!(p.hardware(), Platform::Snes);
    let after_snes = Platform::ALL.iter().position(|p| *p == Platform::Snes);
    assert_eq!(after_snes, Some(4), "SNES follows the Game Boy shelves");
    assert_eq!(Platform::ALL[0], Platform::Gba);
}

#[test]
fn snes_accepts_only_its_extensions_in_any_case() {
    for ok in ["a.sfc", "a.smc", "A.SFC", "b.Smc"] {
        assert!(Platform::Snes.accepts(Path::new(ok)), "{ok}");
    }
    for no in ["a.srm", "a.zip", "a.gba", "a", "a.sfc.bak"] {
        assert!(!Platform::Snes.accepts(Path::new(no)), "{no}");
    }
    assert!(!Platform::Gba.accepts(Path::new("a.sfc")));
}

#[test]
fn snes9x_is_the_only_snes_core() {
    assert_eq!(Core::Snes9x.as_str(), "snes9x");
    assert_eq!(Core::Snes9x.text(), "Snes9x");
    assert_eq!(Core::parse("SNES9X"), Some(Core::Snes9x));
    assert_eq!(Core::pair(Platform::Snes), [Core::Snes9x, Core::Snes9x]);
    for c in Core::ALL {
        assert_eq!(c.runs(Platform::Snes), c == Core::Snes9x, "{c:?}");
    }
    for p in Platform::ALL {
        assert_eq!(Core::Snes9x.runs(p), p == Platform::Snes, "{p:?}");
    }
}

#[test]
fn snes_defaults_to_snes9x_even_with_a_stale_choice() {
    let d = tempfile::tempdir().unwrap();
    slot_store::write_selected_core(d.path(), Platform::Snes, "Kart", Core::Mgba).unwrap();
    assert_eq!(
        slot_store::core_for_platform(d.path(), "Kart", Platform::Snes, Core::Gambatte),
        Core::Snes9x
    );
}

#[test]
fn scale_snes_defaults_to_fit_and_round_trips() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    assert_eq!(SlotState::default().scale_snes, Scale::Fit);
    let s = SlotState {
        scale_snes: Scale::Integer,
        cart: Some("Kart".into()),
        cart_platform: Some(Platform::Snes),
        ..SlotState::default()
    };
    slot_store::write_slot_state(d.path(), &s).unwrap();
    let back = slot_store::read_slot_state(d.path());
    assert_eq!(back.scale_snes, Scale::Integer);
    assert_eq!(back.cart_platform, Some(Platform::Snes));
}

#[test]
fn scanning_lists_snes_roms_and_ignores_the_rest() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Games/SNES");
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["Kart.sfc", "Zelda.SMC", "Kart.srm", "pack.zip"] {
        std::fs::write(dir.join(f), [0u8; 16]).unwrap();
    }
    let carts = slot_store::scan_platform(d.path(), Platform::Snes).unwrap();
    let mut stems: Vec<_> = carts.iter().map(|c| c.stem.clone()).collect();
    stems.sort();
    assert_eq!(stems, ["Kart", "Zelda"]);
}

#[test]
fn reading_a_snes_header_leaves_the_title_alone() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Games/SNES");
    std::fs::create_dir_all(&dir).unwrap();
    let mut rom = vec![0u8; 0x200];
    rom[0x134..0x13c].copy_from_slice(b"GBTITLE\0");
    std::fs::write(dir.join("Kart.sfc"), rom).unwrap();
    let mut cart = slot_store::scan_platform(d.path(), Platform::Snes)
        .unwrap()
        .remove(0);
    let before = cart.title.clone();
    cart.read_header();
    assert_eq!(cart.title, before);
    assert_ne!(cart.title, "GBTITLE");
}

#[test]
fn every_platform_is_listed_once_with_a_folder_of_its_own() {
    for (i, a) in Platform::ALL.iter().enumerate() {
        for b in &Platform::ALL[i + 1..] {
            assert_ne!(a, b, "{a:?} is listed twice");
            assert_ne!(a.dir_name(), b.dir_name(), "{a:?} and {b:?} share a folder");
        }
    }
}
