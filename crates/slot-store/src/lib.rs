macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

#[cfg(all(feature = "snes", feature = "nds"))]
compile_error!("the snes and nds features cannot be combined");
#[cfg(all(feature = "music", feature = "nds"))]
compile_error!("the music and nds features cannot be combined");

mod atomic;
mod bindings;
pub mod cart_shell;
#[cfg(feature = "snes")]
mod cheats;
mod collections;
mod config;
mod core;
pub mod gb;
mod gb_palette;
mod gba;
mod guides;
pub mod header_index;
pub mod ini;
#[cfg(feature = "music")]
pub mod music;
#[cfg(feature = "nds")]
mod nds_header;
pub mod overlay;
#[cfg(feature = "snes")]
mod photos;
mod platform;
mod ring;
mod scan;
mod shots;
mod slot_state;
mod stamp;
mod zone;

pub use atomic::{atomic_write, sweep_temps};
pub use bindings::{
    read_carousel, read_controls, read_shortcuts, write_carousel, write_controls, write_shortcuts,
    Binding, CarouselAction, CarouselKeys, Controls, Device, GameButton, Modifier, Shortcut,
    ShortcutKeys, COLLECTION_ACTIONS, SHELF_ACTIONS,
};
pub use cart_shell::{Outline, ShellChoice, ShellFinish, CART_SHELL_FILE, LABELS_SHELL_FILE};
#[cfg(feature = "snes")]
pub use cheats::{
    find_cheats, parse_cheats, read_cheat_set, read_cheats, write_cheat_set, Cheat, CHEATS_DIR,
    CHEAT_SET_FILE, MAX_CHEATS,
};
pub use collections::{
    delete_collection, name_ok, read_collections, write_collection, write_order, Collection,
    COLLECTIONS_DIR, ORDER_FILE,
};
pub use config::{move_config, CONFIG_DIR};
pub use core::{
    core_for_platform, read_selected_cores, write_selected_core, Core, SELECTED_CORE_FILE,
};
pub use gb_palette::{GbColors, GbPalette};
pub use gba::{header_clean, header_code, header_title, header_title_code};
pub use guides::{
    decode_guide, find_guide, read_guide, read_guide_spot, write_guide_spot, GuideSpot, GUIDES_DIR,
    GUIDE_SPOTS_FILE,
};
#[cfg(feature = "snes")]
pub use guides::{
    guide_mark_name, read_guide_marks, write_guide_marks, GuideMark, MAX_GUIDE_MARKS,
};
#[cfg(feature = "nds")]
pub use nds_header::{read_banner, NdsBanner};
pub use overlay::{overlay_entries, OverlayEntry, OverlayPart};
#[cfg(feature = "snes")]
pub use photos::{
    any_photo, is_picture, photo_albums, photo_entry, photos_dir, PhotoAlbum, PhotoCache,
    PhotoEntry, PhotoSize, PHOTOS_DIR,
};
pub use platform::Platform;
pub use ring::{is_stamp, StateEntry, StateRing, RING_MAX};
pub use scan::{
    clean_label, initial, is_hidden, label_tags, listing, scan, scan_platform, sort_key, Cart,
    StoreError,
};
pub use shots::{shot_stamp, ShotDir, ShotEntry, SCREENSHOTS_DIR};
pub use slot_state::{
    bezel_for_scale, bezel_scale, legacy_turbo_off, read_slot_state, write_slot_state, Appearance,
    BatteryDisplay, BezelPick, Blending, KidMode, Recent, Scale, Shader, ShelfMode, SlotState,
    Stretch, WallpaperPick, WallpaperTint, BLUE_LIGHT_MAX, BRIGHTNESS_MAX, CONTRAST_MAX, DIM_MAX,
    FF_SPEEDS, FF_SPEED_DEFAULT, KID_SHELF_ALL, LID_OFF_MIN, RECENTS_MAX, SATURATION_MAX,
    SUNLIGHT_MAX, VOLUME_MAX,
};
#[cfg(feature = "snes")]
pub use slot_state::{BatteryShows, TravelBack, NIGHT_HOURS};
pub use stamp::{
    civil_from_days, days_from_civil, days_in_month, format_stamp, parse_stamp, stamp_now,
};
pub use zone::Zone;
