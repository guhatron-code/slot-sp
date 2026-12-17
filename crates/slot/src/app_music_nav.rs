//! The Music console's menu in the app: when shelves are shown as lists, the Music shelf is a menu of
//! Playlists, Artists, Albums and Songs instead of one list of discs. The discs are still the shelf's
//! carts underneath, so a choice here puts one in as the shelf would.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use slot_input::{Action, Btn};
use slot_store::Platform;
use slot_ui::Millis;

use super::{App, Phase};
use crate::list_view::{self, Detail, ListData};
use crate::music_nav::{self, Disc, Go, Level, Library, Nav};

/// How long a held Up or Down waits before it repeats, and how often it then does.
const HOLD_FIRST_MS: Millis = 350;
const HOLD_EVERY_MS: Millis = 70;

#[derive(Default)]
pub(super) struct MusicMenu {
    nav: Nav,
    lib: Library,
    incoming: Option<Receiver<Library>>,
    discs: Vec<Disc>,
    /// How many carts the Music shelf had when `discs` was made.
    discs_of: Option<usize>,
    /// Counts every change to what the menu shows, so the page knows to redraw.
    pub(super) version: u64,
    /// The disc playing behind the shelf.
    now: Option<String>,
    /// The disc a choice put in, and the track it is to start at.
    start: Option<(String, String)>,
    /// Whether the player in the slot has its track list open, when B closes that and nothing more.
    list_open: bool,
    /// Up or Down held: which way, when it went down, and when it last moved the row in hand.
    held: Option<(isize, Millis, Millis)>,
}

impl App {
    /// Starts reading the library on a thread of its own: a big one opens thousands of files.
    pub(super) fn music_menu_begin(&mut self, root: PathBuf, discs: Vec<(String, PathBuf)>) {
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new()
            .name("music-library".into())
            .spawn(move || {
                let cache = slot_store::music::cover_cache_dir(&root);
                let lib = music_nav::read_library(&cache, &discs, &crate::music_core::read_tags);
                let _ = tx.send(lib);
            });
        match spawned {
            Ok(_) => self.music_menu.incoming = Some(rx),
            Err(e) => eprintln!("slot: music: no library thread: {e}"),
        }
    }

    fn on_music_shelf(&self) -> bool {
        self.shelf()
            .carts
            .first()
            .is_some_and(|c| c.platform == Platform::Music)
    }

    /// Whether the Music shelf is being shown as its menu.
    pub(super) fn music_menu_shown(&self) -> bool {
        self.list_shown() && self.on_music_shelf()
    }

    fn music_disc_list(&self) -> Vec<Disc> {
        let mut discs: Vec<Disc> = self
            .shelf()
            .carts
            .iter()
            .map(|c| Disc {
                stem: c.stem.clone(),
                name: slot_ui::label_text(c),
                playlist: slot_store::music::is_playlist(&c.rom),
                cover: c.label.clone(),
            })
            .collect();
        discs.sort_by_key(|d| d.name.to_lowercase());
        discs
    }

    fn music_discs(&mut self) {
        let n = self.shelf().carts.len();
        if self.music_menu.discs_of != Some(n) {
            self.music_menu.discs = self.music_disc_list();
            self.music_menu.discs_of = Some(n);
        }
    }

    /// The menu's heading and the rows under it, when the Music shelf is being shown as its menu.
    pub fn music_menu_rows(&self) -> Option<(String, Vec<String>)> {
        if !self.music_menu_shown() {
            return None;
        }
        let (discs, m) = (self.music_disc_list(), &self.music_menu);
        let rows = m.nav.rows(&discs, &m.lib, m.now.as_deref());
        Some((
            m.nav.title(&discs),
            rows.into_iter().map(|r| r.label).collect(),
        ))
    }

    /// Whether the card's music has been read, so that Songs and Artists have their rows.
    pub fn music_library_ready(&self) -> bool {
        self.music_menu.incoming.is_none()
    }

    pub fn set_music_now(&mut self, stem: Option<&str>) {
        if self.music_menu.now.as_deref() != stem {
            self.music_menu.now = stem.map(str::to_string);
            self.music_menu.version += 1;
        }
    }

    pub fn set_music_list_open(&mut self, open: bool) {
        self.music_menu.list_open = open;
    }

    /// The track the disc `stem` is to start at, if the menu just put it in for one. Asked once.
    pub fn take_music_start(&mut self, stem: &str) -> Option<String> {
        match self.music_menu.start.take() {
            Some((disc, file)) if disc == stem => Some(file),
            _ => None,
        }
    }

    /// Takes in the library when its thread has read it, and moves the row in hand while Up or Down is held.
    pub(super) fn music_menu_tick(&mut self) {
        let got = match &self.music_menu.incoming {
            Some(rx) => match rx.try_recv() {
                Ok(lib) => Some(Some(lib)),
                Err(TryRecvError::Disconnected) => Some(None),
                Err(TryRecvError::Empty) => None,
            },
            None => None,
        };
        if let Some(lib) = got {
            self.music_menu.incoming = None;
            if let Some(lib) = lib {
                self.music_menu.lib = lib;
                self.music_menu.version += 1;
            }
        }
        if !self.music_menu_shown() || !matches!(self.phase, Phase::Shelf) {
            self.music_menu.held = None;
            return;
        }
        let now = self.now();
        if let Some((by, since, last)) = self.music_menu.held {
            if now.saturating_sub(since) >= HOLD_FIRST_MS
                && now.saturating_sub(last) >= HOLD_EVERY_MS
            {
                self.music_menu.held = Some((by, since, now));
                self.music_menu_move(by);
            }
        }
    }

    fn music_rows(&mut self) -> Vec<music_nav::Row> {
        self.music_discs();
        let m = &self.music_menu;
        m.nav.rows(&m.discs, &m.lib, m.now.as_deref())
    }

    fn music_menu_move(&mut self, by: isize) {
        let len = self.music_rows().len();
        let before = self.music_menu.nav.cursor();
        self.music_menu.nav.move_by(by, len);
        if self.music_menu.nav.cursor() != before {
            self.music_menu.version += 1;
        }
    }

    /// How deep the menu is and which row of the level is in hand, for the page to know a new level from
    /// a new row.
    pub(super) fn music_menu_place(&self) -> (usize, usize) {
        let nav = &self.music_menu.nav;
        (nav.depth(), nav.cursor())
    }

    /// The menu as the list page draws it: the level's rows on the left, the row in hand on the right.
    pub(super) fn music_list_data(&mut self, h: u32) -> ListData {
        let rows = self.music_rows();
        self.music_menu.nav.settle(rows.len());
        let m = &self.music_menu;
        let cursor = m.nav.cursor();
        let (start, len) = list_view::window(rows.len(), cursor, list_view::visible_rows(h));
        let detail = rows.get(cursor).map(|row| {
            let disc = row
                .disc
                .as_ref()
                .and_then(|stem| m.discs.iter().find(|d| &d.stem == stem));
            // An album or a playlist in hand lists what is on it.
            let tracks = match (m.nav.level(), &row.disc) {
                (Level::Albums | Level::Playlists, Some(stem)) => m.lib.titles_of(stem),
                _ => Vec::new(),
            };
            Detail {
                title: row.label.clone(),
                meta: row.note.clone(),
                art: disc.and_then(|d| d.cover.clone()),
                tracks,
                no_synopsis_expected: true,
                ..Detail::default()
            }
        });
        let reading = m.incoming.is_some();
        let empty = rows.is_empty().then(|| match reading {
            true => (
                "Reading your music".to_string(),
                "The first time takes a little while. The lists fill in when it is done."
                    .to_string(),
            ),
            false => (
                "Nothing here".to_string(),
                "Put albums in the Music folder on the card, each in a folder of its own."
                    .to_string(),
            ),
        });
        ListData {
            console: m.nav.title(&m.discs),
            count: m.nav.counted(rows.len()),
            rows: rows[start..start + len]
                .iter()
                .map(|r| r.label.clone())
                .collect(),
            selected: cursor.saturating_sub(start),
            detail,
            empty,
            tabs: self.list_tabs(),
        }
    }

    /// The hints for the bar under the menu.
    pub(super) fn music_menu_hints(&self) -> &'static [(&'static str, &'static str)] {
        let leaf = matches!(
            self.music_menu.nav.level(),
            Level::Songs | Level::Disc(_) | Level::Artist(_)
        );
        match (leaf, self.music_menu.nav.depth() > 1) {
            (true, _) => &[("A", "Play"), ("B", "Back")],
            (false, true) => &[("A", "Open"), ("B", "Back")],
            (false, false) if cfg!(feature = "snes") => &[("A", "Open"), ("L R", "Tabs")],
            (false, false) => &[("A", "Open"), ("L R", "Console")],
        }
    }

    /// Puts the disc `stem` in, as choosing it on the shelf would, to start at `file` when one is named.
    fn music_play(&mut self, stem: &str, file: Option<String>) {
        let Some(at) = self.shelf().carts.iter().position(|c| c.stem == stem) else {
            return;
        };
        self.shelf_mut().select(at);
        self.music_menu.start = file.map(|f| (stem.to_string(), f));
        if !self.unwrap_seated() {
            self.insert(false);
            self.skip_insert_animation();
        }
    }

    /// Takes a press while the menu is up. Returns whether it was the menu's to take.
    pub(super) fn music_menu_input(&mut self, action: Action) -> bool {
        let now = self.now();
        let page = list_view::visible_rows(self.canvas().h as u32).max(1) as isize;
        match action {
            Action::GbaDown(Btn::Up) => {
                self.music_menu.held = Some((-1, now, now));
                self.music_menu_move(-1);
            }
            Action::GbaDown(Btn::Down) => {
                self.music_menu.held = Some((1, now, now));
                self.music_menu_move(1);
            }
            Action::GbaUp(Btn::Up) | Action::GbaUp(Btn::Down) => self.music_menu.held = None,
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => self.music_menu_move(-page),
            Action::GbaDown(Btn::Right) | Action::ShelfRight => self.music_menu_move(page),
            Action::GbaUp(Btn::Left) | Action::GbaUp(Btn::Right) => {}
            Action::GbaDown(Btn::A) => {
                self.music_discs();
                let m = &mut self.music_menu;
                let go = m.nav.enter(&m.discs, &m.lib, m.now.as_deref());
                m.version += 1;
                match go {
                    Go::Stay => {}
                    Go::Play { disc, file } => self.music_play(&disc, file),
                    Go::NowPlaying => {
                        if let Some(stem) = self.music_menu.now.clone() {
                            self.music_play(&stem, None);
                        }
                    }
                }
            }
            Action::GbaUp(Btn::A) => {}
            Action::GbaDown(Btn::B) => {
                if self.music_menu.nav.back() {
                    self.music_menu.version += 1;
                }
            }
            Action::GbaUp(Btn::B) => {}
            Action::SelectHold | Action::SelectTap | Action::FavoriteHold => {}
            _ => return false,
        }
        true
    }

    /// B on the playing screen takes the disc out, back to the menu it was chosen from; the disc plays on
    /// behind it. With the player's track list open, B is the player's, to close the list.
    pub(super) fn music_back_from_player(&mut self, action: Action) -> bool {
        let playing = matches!(self.phase, Phase::Playing { .. }) && self.music_playing();
        if !playing || !self.list_on || self.music_menu.list_open || self.in_game_menu.is_some() {
            return false;
        }
        if action == Action::GbaDown(Btn::B) {
            self.eject();
            return true;
        }
        false
    }
}
