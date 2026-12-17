use std::path::{Path, PathBuf};

use slot_retro::{LibretroCore, MockCore, RetroCore};
use slot_store::{Core, GbColors, Platform};

use crate::root;

pub use slot_store::SUNLIGHT_MAX;

const CORE_ENV: &str = "SLOT_CORE";

pub const SUNLIGHT_OPTION: &str = "mgba_solar_sensor_level";
const SUNLIGHT_NOON: i64 = 8;

pub fn dylib_name(core: Core) -> String {
    #[cfg(feature = "nds")]
    if core == Core::Dsperate {
        return format!("slot_ds.{}", std::env::consts::DLL_EXTENSION);
    }
    format!(
        "{}_libretro.{}",
        core.as_str(),
        std::env::consts::DLL_EXTENSION
    )
}

fn candidates(root: &Path, core: Core) -> Vec<PathBuf> {
    if let Some(named) = std::env::var_os(CORE_ENV) {
        return vec![PathBuf::from(named)];
    }
    let name = dylib_name(core);
    let mut paths = vec![root.join("System").join(&name)];
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        paths.push(dir.join(&name));
        paths.push(dir.join("vendor").join(&name));
    }
    paths.push(Path::new("vendor").join(&name));
    paths
}

pub struct Opened {
    pub core: Box<dyn RetroCore>,
    pub named: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn open_core(
    root: &Path,
    core: Core,
    platform: Platform,
    serial: &str,
    colour: bool,
    palette: Option<GbColors>,
    link: Option<u8>,
) -> Opened {
    let paths = candidates(root, core);
    #[cfg(feature = "nds")]
    if core == Core::Dsperate {
        return open_ds(root, &paths);
    }
    #[cfg(feature = "snes")]
    if core == Core::Snes9x {
        return open_snes(root, &paths);
    }
    #[cfg(feature = "music")]
    if core == Core::Music {
        return Opened {
            core: Box::new(crate::music_core::MusicCore::new()),
            named: true,
        };
    }
    match open_named(root, core, platform, serial, colour, palette, link, &paths) {
        Some(core) => Opened { core, named: true },
        None => {
            report_missing(core, &paths);
            Opened {
                core: Box::new(MockCore::new()),
                named: false,
            }
        }
    }
}

#[cfg(feature = "nds")]
fn open_ds(root: &Path, paths: &[PathBuf]) -> Opened {
    let bios = root::bios_dir(root);
    for path in paths.iter().filter(|p| p.exists()) {
        match slot_retro::DsperateCore::open(path, &bios) {
            Ok(core) => {
                eprintln!("slot: core {}", path.display());
                return Opened {
                    core: Box::new(core),
                    named: true,
                };
            }
            Err(e) => eprintln!("slot: {}: {e}", path.display()),
        }
    }
    report_missing(Core::Dsperate, paths);
    Opened {
        core: Box::new(MockCore::with_size(slot_retro::DS_W, slot_retro::DS_H)),
        named: false,
    }
}

#[cfg(feature = "snes")]
pub const SNES_W: u32 = 256;
#[cfg(feature = "snes")]
pub const SNES_H: u32 = 224;

/// Snes9x from one dylib, told its options before it loads, drawing into a 256x224 canvas and taking X and Y.
#[cfg(feature = "snes")]
pub fn open_snes9x(dylib: &Path, root: &Path) -> Result<LibretroCore, slot_retro::CoreError> {
    let (bios, saves) = (root::bios_dir(root), root::saves_dir(root));
    LibretroCore::open_preset(dylib, &bios, &saves, init_options(Core::Snes9x)).map(|core| {
        core.with_canvas(SNES_W, SNES_H)
            .with_xy(true)
            .with_video_skip()
    })
}

#[cfg(feature = "snes")]
fn open_snes(root: &Path, paths: &[PathBuf]) -> Opened {
    for path in paths.iter().filter(|p| p.exists()) {
        match open_snes9x(path, root) {
            Ok(opened) => {
                eprintln!("slot: core {}", path.display());
                return Opened {
                    core: Box::new(opened),
                    named: true,
                };
            }
            Err(e) => eprintln!("slot: {}: {e}", path.display()),
        }
    }
    report_missing(Core::Snes9x, paths);
    Opened {
        core: Box::new(MockCore::with_size(SNES_W, SNES_H)),
        named: false,
    }
}

pub fn open_core_for(
    root: &Path,
    core: Core,
    serial: &str,
    colour: bool,
    paths: &[PathBuf],
) -> Box<dyn RetroCore> {
    open_core_for_palette(root, core, Platform::Gba, serial, colour, None, paths)
}

pub fn open_core_for_palette(
    root: &Path,
    core: Core,
    platform: Platform,
    serial: &str,
    colour: bool,
    palette: Option<GbColors>,
    paths: &[PathBuf],
) -> Box<dyn RetroCore> {
    open_named(root, core, platform, serial, colour, palette, None, paths).unwrap_or_else(|| {
        report_missing(core, paths);
        Box::new(MockCore::new())
    })
}

#[allow(clippy::too_many_arguments)]
fn open_named(
    root: &Path,
    core: Core,
    platform: Platform,
    serial: &str,
    colour: bool,
    palette: Option<GbColors>,
    link: Option<u8>,
    paths: &[PathBuf],
) -> Option<Box<dyn RetroCore>> {
    let bios = root::bios_dir(root);
    let saves = root::saves_dir(root);
    for path in paths {
        if !path.exists() {
            continue;
        }
        match LibretroCore::open_preset(path, &bios, &saves, init_options(core)) {
            Ok(mut opened) => {
                apply_core_options(
                    &mut opened,
                    core,
                    platform,
                    serial,
                    root::has_real_bios(root),
                    colour,
                    palette,
                );
                apply_blending_off(&mut opened, core);
                if let Some(player) = link {
                    apply_link_options(&mut opened, core, player);
                }
                eprintln!("slot: core {}", path.display());
                return Some(Box::new(opened));
            }
            Err(e) => eprintln!("slot: {}: {e}", path.display()),
        }
    }
    None
}

pub fn palette_for(
    chosen: GbColors,
    platform: Platform,
    rom: &Path,
    link: Option<u8>,
) -> Option<GbColors> {
    #[cfg(feature = "snes")]
    if platform == Platform::Snes {
        return None;
    }
    (link.is_none() && platform.hardware() != Platform::Gba && dmg_only(rom)).then_some(chosen)
}

pub fn dmg_only(rom: &Path) -> bool {
    use std::io::Read;
    let mut header = [0u8; 0x150];
    std::fs::File::open(rom)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok_and(|_| header[0x143] & 0x80 == 0)
}

fn report_missing(core: Core, paths: &[PathBuf]) {
    eprintln!(
        "slot: no {} core found, running the mock test pattern instead. Looked in: {}",
        core.as_str(),
        paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
}

pub fn colour_option(
    which: Core,
    platform: Platform,
    on: bool,
) -> Option<(&'static str, &'static str)> {
    match which {
        #[cfg(feature = "nds")]
        Core::Dsperate => None,
        #[cfg(feature = "snes")]
        Core::Snes9x => None,
        #[cfg(feature = "music")]
        Core::Music => None,
        Core::Mgba => Some((
            "mgba_color_correction",
            if on && platform == Platform::Gb {
                "GBC"
            } else if on {
                "Auto"
            } else {
                "OFF"
            },
        )),
        Core::Gpsp => Some((
            "gpsp_color_correction",
            if on { "enabled" } else { "disabled" },
        )),
        Core::Gambatte => Some((
            "gambatte_gbc_color_correction",
            if !on {
                "disabled"
            } else if platform == Platform::Gb {
                "always"
            } else {
                "GBC only"
            },
        )),
    }
}

pub fn game_boy_player(platform: Platform, rom: &Path) -> bool {
    platform == Platform::Gba
        && !slot_store::header_code(rom).is_some_and(|code| code.starts_with('M'))
}

pub fn apply_game_boy_player(
    core: &mut dyn RetroCore,
    which: Core,
    platform: Platform,
    rom: &Path,
) {
    if which == Core::Mgba {
        let on = game_boy_player(platform, rom);
        core.set_option("mgba_force_gbp", if on { "ON" } else { "OFF" });
    }
}

/// Whether the cartridge has a tilt or turn sensor in it: WarioWare: Twisted and Yoshi's Universal
/// Gravitation on the Game Boy Advance, and a Game Boy Color mapper with an accelerometer.
#[cfg(feature = "snes")]
pub fn has_tilt_sensor(platform: Platform, rom: &Path) -> bool {
    const TWISTED_AND_YOSHI: [&str; 2] = ["RZW", "KYG"];
    const GB_ACCELEROMETER_MAPPER: u8 = 0x22;
    match platform {
        Platform::Gba => slot_store::header_code(rom)
            .is_some_and(|code| TWISTED_AND_YOSHI.iter().any(|p| code.starts_with(p))),
        Platform::Gb | Platform::Gbc => std::fs::read(rom)
            .ok()
            .and_then(|bytes| bytes.get(0x147).copied())
            .is_some_and(|kind| kind == GB_ACCELEROMETER_MAPPER),
        _ => false,
    }
}

/// Tells mGBA it may ask for tilt and turn sensors, only for a cartridge that has them, so no other
/// game finds the stick taken from its D-pad.
#[cfg(feature = "snes")]
pub fn offer_tilt_sensors(core: &mut dyn RetroCore, which: Core, platform: Platform, rom: &Path) {
    if which == Core::Mgba && has_tilt_sensor(platform, rom) {
        core.offer_sensors();
    }
}

/// What the stick gives a game as tilt: nothing inside the dead zone, then a ramp up to full tilt at
/// the stick's edge. Stick right is tilted right and stick up is tilted away, which a game reads as a
/// negative y, as a tilt towards the player is positive.
#[cfg(feature = "snes")]
pub fn tilt_from_stick(x: f32, y: f32) -> (f32, f32) {
    const DEAD_ZONE: f32 = 0.15;
    let ramp = |v: f32| match v.abs() {
        a if a <= DEAD_ZONE => 0.0,
        a => v.signum() * ((a - DEAD_ZONE) / (1.0 - DEAD_ZONE)).min(1.0),
    };
    (ramp(x), ramp(y))
}

pub fn sunlight_at(local_secs: i64) -> u8 {
    sunlight_for(local_secs, 360)
}

/// The sun's strength for the local time and date, with a day that is longer in summer than in
/// winter. Every zone is taken to sit at a mid latitude of the north, as the zone list has no
/// positions.
pub fn sunlight_on(local_secs: i64) -> u8 {
    sunlight_for(local_secs, half_day_minutes(local_secs.div_euclid(86_400)))
}

fn sunlight_for(local_secs: i64, half_day: i64) -> u8 {
    let from_noon = (local_secs.rem_euclid(86_400) / 60 - 720).abs();
    (SUNLIGHT_NOON * (half_day - from_noon) / half_day).max(0) as u8
}

fn half_day_minutes(days: i64) -> i64 {
    const LATITUDE: f64 = 40.0;
    let (year, ..) = slot_store::civil_from_days(days);
    let day_of_year = (days - slot_store::days_from_civil(year, 1, 1)) as f64;
    let tilt =
        23.44f64.to_radians() * (std::f64::consts::TAU * (day_of_year - 79.0) / 365.25).sin();
    let arc = (-LATITUDE.to_radians().tan() * tilt.tan())
        .clamp(-1.0, 1.0)
        .acos();
    (arc.to_degrees() * 4.0).round() as i64
}

pub fn blending_off(which: Core) -> (&'static str, &'static str) {
    match which {
        Core::Mgba => ("mgba_interframe_blending", "OFF"),
        Core::Gpsp => ("gpsp_frame_mixing", "disabled"),
        Core::Gambatte => ("gambatte_mix_frames", "disabled"),
        #[cfg(feature = "nds")]
        Core::Dsperate => ("dsperate_blending", "off"),
        #[cfg(feature = "snes")]
        Core::Snes9x => ("", ""),
        #[cfg(feature = "music")]
        Core::Music => ("", ""),
    }
}

pub fn apply_blending_off(core: &mut LibretroCore, which: Core) {
    #[cfg(feature = "snes")]
    if which == Core::Snes9x {
        return;
    }
    let (key, value) = blending_off(which);
    core.set_option(key, value);
}

pub fn apply_link_options(core: &mut LibretroCore, which: Core, player: u8) {
    if which != Core::Mgba {
        return;
    }
    core.set_option("mgba_link", "on");
    core.set_option("mgba_link_player", &player.to_string());
    eprintln!("slot: core: link mode on, player {player}");
}

pub fn palette_options(which: Core, colors: GbColors) -> Vec<(&'static str, &'static str)> {
    match (which, colors) {
        (Core::Gambatte, GbColors::Palette(p)) => vec![
            ("gambatte_gb_colorization", "internal"),
            ("gambatte_gb_internal_palette", p.gambatte_name()),
        ],
        (Core::Gambatte, GbColors::Auto) => vec![("gambatte_gb_colorization", "GBC")],
        _ => vec![("mgba_gb_colors", colors.core_name())],
    }
}

fn init_options(core: Core) -> &'static [(&'static str, &'static str)] {
    match core {
        Core::Gambatte => &[
            ("gambatte_gb_bootloader", "enabled"),
            ("gambatte_rumble_level", "10"),
        ],
        // The pinned Snes9x has no frameskip option: it skips drawing through the frontend's
        // audio/video-enable answer instead. Merge halves a 512-wide hi-res frame to 256 by averaging
        // pixel pairs, so the transparency hi-res games fake survives the 256x224 canvas.
        #[cfg(feature = "snes")]
        Core::Snes9x => &[("snes9x_hires_blend", "merge")],
        #[cfg(feature = "music")]
        Core::Music => &[],
        _ => &[],
    }
}

/// Whether the core has a frameskip to put on auto. Gambatte, Snes9x and the music player declare none.
fn has_frameskip(which: Core) -> bool {
    match which {
        Core::Gambatte => false,
        #[cfg(feature = "snes")]
        Core::Snes9x => false,
        #[cfg(feature = "music")]
        Core::Music => false,
        _ => true,
    }
}

pub fn apply_core_options(
    core: &mut LibretroCore,
    which: Core,
    platform: Platform,
    serial: &str,
    bios: bool,
    colour: bool,
    palette: Option<GbColors>,
) {
    if has_frameskip(which) {
        core.set_option(&format!("{}_frameskip", which.as_str()), "auto");
    }
    if which == Core::Mgba {
        core.set_option("mgba_sgb_borders", "OFF");
        match palette {
            Some(p) => {
                core.set_option("mgba_gb_model", "Game Boy");
                core.set_option("mgba_gb_colors_preset", "0");
                core.set_option("mgba_gb_colors", p.core_name());
            }
            None => {
                core.set_option("mgba_gb_model", "Autodetect");
                core.set_option("mgba_gb_colors_preset", "1");
                core.set_option("mgba_gb_colors", "GBC Dark Green →A");
            }
        }
        if let Some((key, value)) = colour_option(which, platform, colour) {
            core.set_option(key, value);
        }
    }
    if which == Core::Gambatte {
        core.set_option("gambatte_gb_hwmode", "Auto");
        for (key, value) in palette_options(which, palette.unwrap_or(GbColors::Auto)) {
            core.set_option(key, value);
        }
        if let Some((key, value)) = colour_option(which, platform, colour) {
            core.set_option(key, value);
        }
    }
    if which == Core::Gpsp {
        core.set_option("gpsp_serial", serial);
        core.set_option("gpsp_rtc_time_source", "system");
        if bios {
            core.set_option("gpsp_boot_mode", "bios");
        }
        if let Some((key, value)) = colour_option(which, platform, colour) {
            core.set_option(key, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn palette_options_are_spelled_per_core() {
        let p = slot_store::GbPalette::parse("SGB 1-A").unwrap();
        assert_eq!(
            palette_options(Core::Mgba, GbColors::Palette(p)),
            vec![("mgba_gb_colors", "SGB 1-A")]
        );
        assert_eq!(
            palette_options(Core::Mgba, GbColors::Auto),
            vec![("mgba_gb_colors", "Auto")]
        );
        assert_eq!(
            palette_options(Core::Gambatte, GbColors::Palette(p)),
            vec![
                ("gambatte_gb_colorization", "internal"),
                ("gambatte_gb_internal_palette", "SGB - 1A")
            ]
        );
        assert_eq!(
            palette_options(Core::Gambatte, GbColors::Auto),
            vec![("gambatte_gb_colorization", "GBC")]
        );
    }

    #[test]
    fn gambatte_spells_blending_off_and_color_correction() {
        assert_eq!(
            blending_off(Core::Gambatte),
            ("gambatte_mix_frames", "disabled")
        );
        assert_eq!(
            colour_option(Core::Gambatte, Platform::Gbc, true),
            Some(("gambatte_gbc_color_correction", "GBC only"))
        );
        assert_eq!(
            colour_option(Core::Gambatte, Platform::Gb, true),
            Some(("gambatte_gbc_color_correction", "always"))
        );
        assert_eq!(
            colour_option(Core::Gambatte, Platform::Gb, false),
            Some(("gambatte_gbc_color_correction", "disabled"))
        );
    }

    #[test]
    fn each_core_spells_frame_blending_off_its_own_way() {
        assert_eq!(
            blending_off(Core::Mgba),
            ("mgba_interframe_blending", "OFF")
        );
        assert_eq!(blending_off(Core::Gpsp), ("gpsp_frame_mixing", "disabled"));
    }

    #[test]
    fn each_core_spells_colour_correction_its_own_way() {
        assert_eq!(
            colour_option(Core::Mgba, Platform::Gba, true),
            Some(("mgba_color_correction", "Auto"))
        );
        assert_eq!(
            colour_option(Core::Mgba, Platform::Gba, false),
            Some(("mgba_color_correction", "OFF"))
        );
        assert_eq!(
            colour_option(Core::Gpsp, Platform::Gba, true),
            Some(("gpsp_color_correction", "enabled"))
        );
        assert_eq!(
            colour_option(Core::Gpsp, Platform::Gba, false),
            Some(("gpsp_color_correction", "disabled"))
        );
    }

    #[test]
    fn mgba_uses_gbc_correction_for_game_boy_games() {
        assert_eq!(
            colour_option(Core::Mgba, Platform::Gb, true),
            Some(("mgba_color_correction", "GBC"))
        );
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn candidates_search_the_named_cores_own_filename_only() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);

        let root = Path::new("/root");
        let mgba = candidates(root, Core::Mgba);
        let gpsp = candidates(root, Core::Gpsp);
        assert_ne!(mgba, gpsp, "the two cores searched the same paths");
        assert!(!mgba.is_empty());
        assert!(!gpsp.is_empty());
        for path in &mgba {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("mgba_libretro"), "{name} is not mGBA's");
        }
        for path in &gpsp {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("gpsp_libretro"), "{name} is not gpSP's");
        }
    }

    #[test]
    fn candidates_search_the_roots_own_system_directory() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);
        let root = Path::new("/some/content/root");
        assert_eq!(
            candidates(root, Core::Gpsp)[0],
            root.join("System").join(dylib_name(Core::Gpsp)),
        );
    }

    #[test]
    fn the_env_override_ignores_which_core_was_asked_for() {
        let _g = lock();
        std::env::set_var(CORE_ENV, "/dev/null/named-core");
        let root = Path::new("/root");
        let mgba = candidates(root, Core::Mgba);
        let gpsp = candidates(root, Core::Gpsp);
        std::env::remove_var(CORE_ENV);
        assert_eq!(mgba, vec![PathBuf::from("/dev/null/named-core")]);
        assert_eq!(
            mgba, gpsp,
            "the override stopped winning for one of the cores"
        );
    }
}
