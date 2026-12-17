macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

pub mod app;
pub mod art;
pub mod audio;
#[cfg(any(feature = "home", feature = "music"))]
pub mod bar;
pub mod baseos;
pub mod bezel;
pub mod ble;
#[cfg(feature = "home")]
pub mod blurb;
pub mod boot_time;
pub mod bootlogo;
pub mod box_art;
pub mod build_info;
pub mod cable;
pub mod card_log;
pub mod cart_faces;
pub mod core;
pub mod core_picker;
#[cfg(unix)]
pub mod crash;
#[cfg(not(unix))]
pub mod crash {
    pub fn install() {}
}
pub mod drc;
pub mod ds_view;
pub mod editing;
pub mod emu;
pub mod face_builder;
pub mod fetch_art;
pub mod fetch_faces;
pub mod frames;
pub mod frontend;
#[cfg(feature = "home")]
pub mod home;
pub mod input;
pub mod invite;
pub mod invite_card;
pub mod invite_find;
pub mod kid;
pub mod label_cache;
pub mod latency;
pub mod link_art_builder;
pub mod link_kind;
pub mod link_net;
pub mod link_radio;
pub mod link_screen;
pub mod link_start;
pub mod link_state;
#[cfg(feature = "home")]
pub mod list_view;
pub mod loading_mark;
#[cfg(all(feature = "snes", feature = "home"))]
pub mod marks;
#[cfg(feature = "home")]
pub mod motion;
#[cfg(feature = "music")]
pub mod music_core;
#[cfg(feature = "music")]
pub mod music_covers;
#[cfg(feature = "music")]
pub mod music_level;
#[cfg(feature = "music")]
pub mod music_lyrics;
#[cfg(feature = "music")]
pub mod music_nav;
pub mod network_faces;
pub mod networks;
#[cfg(feature = "snes")]
pub mod night;
pub mod overlay;
pub mod pacer;
#[cfg(feature = "snes")]
pub mod packed;
pub mod panel_turn;
pub mod persist;
#[cfg(feature = "snes")]
pub mod photo_load;
#[cfg(all(feature = "snes", feature = "home"))]
pub mod pick;
#[cfg(feature = "home")]
pub mod playtime;
pub mod prefetch;
pub mod print_scene;
pub mod resample;
pub mod rewind;
pub mod romm;
pub mod root;
pub mod screen;
pub mod server;
pub mod session;
#[cfg(feature = "snes")]
pub mod sessions;
pub mod shot_loader;
pub mod shot_writer;
pub mod state_writer;
pub mod studio;
pub mod studio_faces;
pub mod studio_view;
#[cfg(feature = "home")]
pub mod synopsis;
#[cfg(feature = "home")]
pub mod tabs;
pub mod thumb;
#[cfg(all(feature = "snes", feature = "home"))]
pub mod trip;
pub mod unwrap_scene;
pub mod update;
pub mod video_mode;
#[cfg(feature = "snes")]
pub mod wake_me;
pub mod wallpaper;
pub mod wifi;
#[cfg(all(feature = "snes", feature = "home"))]
pub mod your_play;
