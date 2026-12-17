//! The "Your play" page's place in the app: it is worked out from the log when opened, shown as one
//! picture through Home's texture, and B goes back to the System page.

use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_ui::QuickRow;

use super::{App, Phase};
use crate::sessions;
use crate::your_play::{self, Entry, YourPlay};

pub(super) struct YourPlayView {
    page: Vec<u8>,
    size: (u32, u32),
    version: u64,
    /// Opened from Home's play tile, where B goes back to.
    from_home: bool,
}

impl App {
    pub(super) fn your_play_data(&self) -> YourPlay {
        let log = self.root.as_deref().map(sessions::read).unwrap_or_default();
        let stats = sessions::stats(&log, self.utc_secs(), self.state.zone);
        let named = |tops: &[sessions::Top]| -> Vec<Entry> {
            tops.iter()
                .map(|t| Entry {
                    name: slot_store::clean_label(&t.stem),
                    secs: t.secs,
                })
                .collect()
        };
        YourPlay {
            games: named(&stats.games),
            albums: named(&stats.albums),
            stats,
        }
    }

    pub(super) fn open_your_play(&mut self) {
        let data = self.your_play_data();
        let size = (self.canvas().w as u32, self.canvas().h as u32);
        let mut page = your_play::render(&data, size.0, size.1);
        crate::bar::paint(&mut page, size.0, size.1, &[("B", "Back")]);
        self.home_version += 1;
        self.your_play = Some(YourPlayView {
            page,
            size,
            version: self.home_version,
            from_home: false,
        });
        self.phase = Phase::YourPlay;
    }

    /// Opens the page from Home's play tile; Home stays open under it, to come back to.
    pub(super) fn open_your_play_from_home(&mut self) {
        self.open_your_play();
        if let Some(v) = &mut self.your_play {
            v.from_home = true;
        }
    }

    pub(super) fn your_play_input(&mut self, action: Action) {
        if action == Action::GbaDown(Btn::B) || action == Action::QuickMenu {
            let home = self.your_play.take().is_some_and(|v| v.from_home);
            self.phase = match home && action == Action::GbaDown(Btn::B) {
                true => Phase::Shelf,
                false => Phase::QuickMenu {
                    row: QuickRow::YourPlay,
                },
            };
        }
    }

    /// The page as a picture for the frontend to upload, with Home's.
    pub(super) fn your_play_picture(&self) -> Option<(u64, &[u8], u32, u32)> {
        let v = self.your_play.as_ref()?;
        matches!(self.phase, Phase::YourPlay)
            .then(|| (v.version, v.page.as_slice(), v.size.0, v.size.1))
    }

    pub(super) fn draw_your_play(&self, out: &mut Vec<Draw>) {
        if let (Some(tex), Some(v)) = (self.home_face, &self.your_play) {
            out.push(Draw::Tex {
                x: 0.0,
                y: 0.0,
                w: v.size.0 as f32,
                h: v.size.1 as f32,
                tex,
                alpha: 1.0,
            });
        }
        self.draw_status_footer(out);
        if self.wifi_up() {
            slot_ui::draw_wifi_icon(self.canvas(), self.gauge(), self.wifi_face(), out);
        }
        self.hud.draw(self.canvas(), self.now(), out);
    }

    /// Feeds the session log: which game is seated, and whether it is being played this moment.
    pub(super) fn tick_sessions(&mut self, dt: f32) {
        let now = self.utc_secs();
        if self.powering_off {
            return self.sessions.end();
        }
        let game = match &self.phase {
            Phase::Playing { cart } | Phase::Polaroids { cart } => Some(cart.clone()),
            _ => None,
        };
        let playing = matches!(self.phase, Phase::Playing { .. });
        #[cfg(feature = "music")]
        let disc = self.platform == slot_store::Platform::Music;
        #[cfg(not(feature = "music"))]
        let disc = false;
        let counting = match disc {
            #[cfg(feature = "music")]
            true => playing && self.music_sounding(),
            _ => playing && self.in_game_menu.is_none() && !self.game_menu_open(),
        };
        self.sessions.tick(
            now,
            game.as_deref().map(|g| (self.platform, g)),
            counting,
            dt,
        );
    }
}
