//! The Home page's place in the app: when it opens, what its tiles do, and how play time is counted.

use std::path::PathBuf;

use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{Cart, Platform, StateRing};
use slot_ui::TexId;

use super::{App, Phase};
use crate::home::{self, Dir, Game, HomeData, Save, Tile};
use crate::motion::{self, Glide, MenuAt, MenuSpot, Motion, Ring};
use slot_ui::menu_hand::{self, Hand};
use slot_ui::{QuickRow, QUICK_PITCH, TYPE_DROP};

/// How many recent games are looked through for the latest saves.
const SAVE_SEARCH: usize = 8;

/// Where the length Home's pick was last asked for is kept.
#[cfg(feature = "snes")]
const PICK_FILE: &str = "Config/pick.txt";

/// A save newer than this many days counts as recent when a short game is wanted.
#[cfg(feature = "snes")]
const RECENT_SAVE_DAYS: i64 = 21;

pub(super) struct HomeView {
    data: HomeData,
    cursor: Option<Tile>,
    page: Vec<u8>,
    size: (u32, u32),
    version: u64,
}

fn is_music(platform: Platform) -> bool {
    #[cfg(feature = "music")]
    if platform == Platform::Music {
        return true;
    }
    let _ = platform;
    false
}

fn music() -> Option<Platform> {
    #[cfg(feature = "music")]
    return Some(Platform::Music);
    #[cfg(not(feature = "music"))]
    None
}

/// The wide picture made for Home's tiles, when the card has one: `Thumbs/<console>/<game>.png`.
#[cfg(feature = "snes")]
pub fn home_thumb(root: &std::path::Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let path = root
        .join("Thumbs")
        .join(platform.dir_name())
        .join(format!("{stem}.png"));
    path.is_file().then_some(path)
}

fn game_of(cart: &Cart) -> Game {
    Game {
        platform: cart.platform,
        stem: cart.stem.clone(),
        title: slot_ui::label_text(cart),
    }
}

impl App {
    pub fn home_open(&self) -> bool {
        self.home.is_some()
    }

    pub fn home_cursor(&self) -> Option<Tile> {
        self.home.as_ref().and_then(|v| v.cursor)
    }

    /// The page's picture and the count that changes whenever it is redrawn, for the frontend to upload.
    pub fn home_page(&self) -> Option<(u64, &[u8], u32, u32)> {
        // Home stays open under "Your play" and the Settings tab when they were opened from it, so those
        // come first when they are on screen.
        #[cfg(feature = "snes")]
        if let Some(page) = self
            .your_play_picture()
            .or_else(|| self.settings_tab_picture())
        {
            return Some(page);
        }
        self.home
            .as_ref()
            .map(|v| (v.version, v.page.as_slice(), v.size.0, v.size.1))
            .or_else(|| self.list_picture())
    }

    pub fn set_home_face(&mut self, tex: TexId) {
        self.home_face = Some(tex);
    }

    /// The texture that holds the page shown before the present one, Home's or the list's, and which redraw
    /// it is: what a movement moves away from.
    pub fn set_home_back(&mut self, back: Option<(TexId, u64)>) {
        self.motion.page_back = back;
    }

    pub fn played_secs(&self, platform: Platform, stem: &str) -> u64 {
        self.playtime.of(platform, stem)
    }

    fn home_size(&self) -> (u32, u32) {
        (self.canvas().w as u32, self.canvas().h as u32)
    }

    /// The carts the shelves now show, each once: what kid mode or a collections-only card hides is not
    /// Home's to show either.
    fn home_carts(&self) -> Vec<&Cart> {
        let mut seen = std::collections::HashSet::new();
        (0..self.shelves.len())
            .filter(|at| self.row_target(*at).is_some())
            .flat_map(|at| self.shelves[at].1.carts.iter())
            .filter(|c| seen.insert((c.platform, c.stem.as_str())))
            .collect()
    }

    /// Something is up over the shelf that Home must not hide or take presses from.
    pub(super) fn home_gives_way(&self) -> bool {
        self.repair_prompt
            || self.forget_prompt
            || self.kid_prompt.is_some()
            || self.keyboard.is_some()
            || self.update.is_some()
            || self.fetch_art.is_some()
            || self.studio.is_some()
    }

    pub(super) fn open_home(&mut self) {
        // A locked kid mode keeps to its shelf: Home would be a way round it, and a place to get stuck.
        if !matches!(self.phase, Phase::Shelf) || self.kid_locked() {
            return;
        }
        self.playtime.flush();
        // Home sits before the first shelf, so a list on screen makes way to the right.
        let shown = self.list_picture().map(|(version, ..)| version);
        if Motion::on() && shown == Some(self.motion.latest) {
            let (now, w) = (self.now(), self.home_size().0 as f32);
            self.motion
                .slide(self.motion.latest, -1.0, w, now, motion::HOME_MS);
        }
        self.motion.cue = None;
        let data = self.home_data();
        let cursor = data.first();
        let size = self.home_size();
        self.home_version += 1;
        self.motion.latest = self.home_version;
        self.home = Some(HomeView {
            page: home::render(&data, cursor, size.0, size.1),
            data,
            cursor,
            size,
            version: self.home_version,
        });
    }

    pub(super) fn close_home(&mut self) {
        self.home = None;
    }

    /// Leaves Home for the shelf, the list sliding in from the right when it is the list that shows.
    pub(super) fn leave_home(&mut self) {
        let version = self.home.as_ref().map(|v| v.version);
        if Motion::on() && self.list_on && version == Some(self.motion.latest) {
            let (now, w) = (self.now(), self.home_size().0 as f32);
            self.motion
                .slide(self.motion.latest, 1.0, w, now, motion::HOME_MS);
        }
        self.motion.cue = None;
        self.close_home();
    }

    /// Sets Home's lit edge moving from the tile `from` to the tile `to`, from wherever it is now.
    fn ring_moves(&mut self, from: Tile, to: Tile) {
        let Some(view) = self.home.as_ref().filter(|_| Motion::on()) else {
            return;
        };
        if view.version != self.motion.latest {
            return;
        }
        let rect = |t: Tile| {
            home::tile_rect(&view.data, t, view.size.0, view.size.1)
                .map(|(x, y, w, h)| [x as f32, y as f32, w as f32, h as f32])
        };
        let (Some(a), Some(b)) = (rect(from), rect(to)) else {
            return;
        };
        let now = self.now();
        let start = match self.motion.ring {
            Some(r) if !r.glide.done(now) => r.glide.at(now),
            _ => a,
        };
        self.motion.ring = Some(Ring {
            from: view.version,
            glide: Glide::new(start, b, now, motion::TILE_MS),
        });
        self.motion.slide = None;
        self.motion.began();
    }

    fn redraw_home(&mut self) {
        let size = self.home_size();
        self.home_version += 1;
        self.motion.latest = self.home_version;
        let version = self.home_version;
        if let Some(view) = &mut self.home {
            view.size = size;
            view.page = home::render(&view.data, view.cursor, size.0, size.1);
            view.version = version;
        }
    }

    pub(super) fn ring_of(&self, cart: &Cart) -> Option<StateRing> {
        let root = self.root.as_ref()?;
        let core =
            slot_store::core_for_platform(root, &cart.stem, cart.platform, self.state.gb_core);
        Some(StateRing::new(root, cart.platform, core, &cart.stem))
    }

    fn home_data(&self) -> HomeData {
        let shown = self.home_carts();
        let recents: Vec<&Cart> = self
            .state
            .recents
            .iter()
            .filter_map(|r| {
                shown
                    .iter()
                    .copied()
                    .find(|c| c.platform == r.platform && c.stem == r.stem)
            })
            .collect();
        let games: Vec<&Cart> = recents
            .iter()
            .copied()
            .filter(|c| !is_music(c.platform))
            .collect();
        let now = self.wall_secs();
        let mut saves: Vec<(i64, Save)> = games
            .iter()
            .take(SAVE_SEARCH)
            .filter_map(|cart| {
                let newest = self.ring_of(cart)?.list().ok()?.into_iter().next()?;
                let at = slot_store::parse_stamp(&newest.stamp)?;
                Some((
                    at,
                    Save {
                        game: game_of(cart),
                        state: newest.state,
                        thumb: newest.thumb,
                        age: home::age(now, at),
                    },
                ))
            })
            .collect();
        saves.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        let last = games.first().map(|cart| {
            let thumb = saves
                .iter()
                .find(|(_, s)| s.game.stem == cart.stem && s.game.platform == cart.platform)
                .map(|(_, s)| s.thumb.clone());
            (
                game_of(cart),
                thumb,
                self.playtime.of(cart.platform, &cart.stem),
            )
        });
        // Continue has the last game; the tiles beside it show other games, each once.
        let same = |g: &Game, cart: &Cart| g.platform == cart.platform && g.stem == cart.stem;
        let first = games.first().copied();
        let saves: Vec<Save> = saves
            .into_iter()
            .map(|(_, s)| s)
            .filter(|s| first.is_none_or(|cart| !same(&s.game, cart)))
            .take(home::SAVES_SHOWN)
            .collect();
        let face = |cart: &&Cart| (game_of(cart), slot_ui::cart_face(cart));
        // A tile is filled with the game's box art when the card has it, and failing that its label.
        let art = |cart: &Cart| {
            self.root
                .as_deref()
                .and_then(|root| crate::blurb::box_art(root, cart.platform, &cart.stem))
                .or_else(|| cart.label.clone())
        };
        let beside: Vec<&Cart> = games
            .iter()
            .skip(1)
            .filter(|cart| !saves.iter().any(|s| same(&s.game, cart)))
            .take(home::RECENTS_SHOWN)
            .copied()
            .collect();
        let data = HomeData {
            last,
            last_art: games.first().and_then(|cart| art(cart)),
            recents_art: beside.iter().map(|cart| art(cart)).collect(),
            recents: beside.iter().map(face).collect(),
            recents_all: games.iter().take(1).map(face).collect(),
            saves,
            album: recents
                .iter()
                .find(|c| is_music(c.platform))
                .map(|disc| (game_of(disc), disc.label.clone())),
            games: shown.iter().filter(|c| !is_music(c.platform)).count(),
            played_secs: self.playtime.total_but(music()),
            packed: self.packed_line(now),
            pick: self.pick_tile(),
            ..HomeData::default()
        };
        #[cfg(feature = "snes")]
        let data = {
            let mut data = data;
            self.home_plain(&mut data, &games, now);
            data
        };
        data
    }

    /// What the personal build's Home shows beyond the rest: the pictures and lines of Continue and of the
    /// games to pick up again, the week's play, and the row of tabs.
    #[cfg(feature = "snes")]
    fn home_plain(&self, data: &mut HomeData, games: &[&Cart], now: i64) {
        let newest = |cart: &Cart| {
            let entry = self.ring_of(cart)?.list().ok()?.into_iter().next()?;
            let at = slot_store::parse_stamp(&entry.stamp)?;
            Some((at, entry.thumb))
        };
        let picture = |cart: &Cart, save: Option<&std::path::PathBuf>| {
            let root = self.root.as_deref();
            root.and_then(|root| home_thumb(root, cart.platform, &cart.stem))
                .or_else(|| save.filter(|p| p.is_file()).cloned())
                .or_else(|| root.and_then(|r| crate::blurb::box_art(r, cart.platform, &cart.stem)))
                .or_else(|| cart.label.clone())
        };
        if let Some(cart) = games.first() {
            let save = newest(cart);
            data.last_picture = picture(cart, save.as_ref().map(|(_, p)| p));
            let secs = self.playtime.of(cart.platform, &cart.stem);
            let mut note = format!(
                "{} · {} played",
                cart.platform.name(),
                crate::playtime::spoken(secs)
            );
            if let Some((at, _)) = &save {
                note.push_str(&format!(" · saved {}", home::ago(now, *at)));
            }
            data.last_note = note;
        }
        data.again = games
            .iter()
            .skip(1)
            .take(home::AGAIN_SHOWN)
            .map(|cart| {
                let save = newest(cart);
                home::Again {
                    game: game_of(cart),
                    picture: picture(cart, save.as_ref().map(|(_, p)| p)),
                    note: match &save {
                        Some((at, _)) => format!("Saved {}", home::ago(now, *at)),
                        None => cart.platform.name().to_string(),
                    },
                }
            })
            .collect();
        data.week = self.week_tile(data.played_secs, data.packed.clone());
        // Home is worked out before it opens, so its own tab, the first, is lit here.
        data.tabs = self.tab_row().map(|row| crate::tabs::TabRow {
            lit: Some(0),
            ..row
        });
    }

    /// The play tile's two lines: the hours played this week, and the days in a row, else when the card was
    /// packed, else the time played in all.
    #[cfg(feature = "snes")]
    fn week_tile(&self, played: u64, packed: Option<String>) -> Option<(String, String)> {
        let log = self
            .root
            .as_deref()
            .map(crate::sessions::read)
            .unwrap_or_default();
        let stats = crate::sessions::stats(&log, self.utc_secs(), self.state.zone);
        let name = format!("{} this week", crate::your_play::figure(stats.week));
        let note = match stats.streak {
            0 => packed
                .unwrap_or_else(|| format!("{} played in all", crate::playtime::spoken(played))),
            1 => "1 day in a row".to_string(),
            n => format!("{n} days in a row"),
        };
        Some((name, note))
    }

    /// The Random tile's question and its small line, for the personal build.
    #[cfg(all(feature = "snes", feature = "home"))]
    fn pick_tile(&self) -> Option<(String, String)> {
        let running = self
            .home_carts()
            .into_iter()
            .filter(|c| !is_music(c.platform))
            .filter(|c| !crate::marks::Mark::leaves_out(self.marks.get(c.platform, &c.stem)))
            .count();
        let line = match (&self.pick_last, running) {
            (Some(last), _) => format!("Last pick: {last}"),
            (None, 1) => "1 game in the running".to_string(),
            (None, n) => format!("{n} games in the running"),
        };
        Some((self.pick_length.question().to_string(), line))
    }

    #[cfg(not(all(feature = "snes", feature = "home")))]
    fn pick_tile(&self) -> Option<(String, String)> {
        None
    }

    #[cfg(feature = "snes")]
    pub(super) fn load_pick_length(&mut self) {
        let word = self
            .root
            .as_ref()
            .and_then(|root| slot_store::ini::value(root, PICK_FILE, "length"));
        if let Some(length) = word.as_deref().and_then(crate::pick::Length::from_word) {
            self.pick_length = length;
        }
    }

    /// Moves the Random tile on to the next length and remembers it.
    #[cfg(feature = "snes")]
    fn next_pick_length(&mut self) {
        self.pick_length = self.pick_length.next();
        if let Some(root) = &self.root {
            let _ = slot_store::ini::write(root, PICK_FILE, "length", self.pick_length.word());
        }
        let tile = self.pick_tile();
        if let Some(view) = &mut self.home {
            if let (Some((ask, _)), Some(pick)) = (&tile, &mut view.data.pick) {
                pick.0 = ask.clone();
            }
        }
        self.redraw_home();
    }

    /// How long ago the card was packed on the Mac, as the play-time tile says it. `None` without a note.
    #[cfg(feature = "snes")]
    fn packed_line(&self, now: i64) -> Option<String> {
        let packed = crate::packed::Packed::load(self.root.as_ref()?)?;
        let then = self.state.zone.local(packed.time);
        Some(packed.line(now.div_euclid(86_400) - then.div_euclid(86_400)))
    }

    #[cfg(not(feature = "snes"))]
    fn packed_line(&self, _now: i64) -> Option<String> {
        None
    }

    /// The first shelf of the carousel: one more press of the left shoulder leads Home.
    pub(super) fn at_first_shelf(&self) -> bool {
        self.next_shelf(-1).is_none_or(|to| to >= self.shelf_at)
    }

    /// Takes a press while Home is open. Returns whether it was Home's to take.
    pub(super) fn home_input(&mut self, action: Action) -> bool {
        if self.home_gives_way() {
            return false;
        }
        let Some(view) = &self.home else {
            return false;
        };
        let dir = match action {
            Action::GbaDown(Btn::Up) => Some(Dir::Up),
            Action::GbaDown(Btn::Down) => Some(Dir::Down),
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => Some(Dir::Left),
            Action::GbaDown(Btn::Right) | Action::ShelfRight => Some(Dir::Right),
            _ => None,
        };
        if let (Some(dir), Some(at)) = (dir, view.cursor) {
            let to = view.data.step(at, dir);
            if to != at {
                self.ring_moves(at, to);
                if let Some(view) = &mut self.home {
                    view.cursor = Some(to);
                }
                self.redraw_home();
            }
            return true;
        }
        match action {
            Action::QuickMenu => return false,
            Action::GbaDown(Btn::A) => {
                if let Some(tile) = view.cursor {
                    self.home_act(tile);
                }
            }
            #[cfg(feature = "snes")]
            Action::GbaDown(Btn::X) if view.cursor == Some(Tile::Random) => self.next_pick_length(),
            Action::GbaDown(Btn::B) | Action::PreviousShelf => self.leave_home(),
            // The right shoulder goes on to the first shelf of the carousel.
            Action::NextShelf => {
                self.leave_home();
                if let Some(first) = (0..self.shelves.len()).find_map(|at| self.row_target(at)) {
                    if first != self.shelf_at {
                        self.land_on(first);
                        self.note_shelf();
                    }
                }
            }
            _ => {}
        }
        true
    }

    /// Lands on the shelf that holds `game`, with it selected.
    fn go_to(&mut self, game: &Game) -> bool {
        let holds = |at: usize| {
            self.shelves[at]
                .1
                .carts
                .iter()
                .position(|c| c.platform == game.platform && c.stem == game.stem)
        };
        let own = self.rack_at(super::Rack::Of(game.platform));
        let found = own
            .into_iter()
            .chain(0..self.shelves.len())
            .filter(|at| self.row_target(*at).is_some())
            .find_map(|at| holds(at).map(|i| (at, i)));
        let Some((at, i)) = found else {
            return false;
        };
        self.land_on(at);
        self.shelves[at].1.select(i);
        self.note_shelf();
        true
    }

    fn home_act(&mut self, tile: Tile) {
        let Some(view) = &self.home else {
            return;
        };
        let plain = cfg!(feature = "geist");
        let (game, play, load): (Option<Game>, bool, Option<PathBuf>) = match tile {
            Tile::Continue => (view.data.last.as_ref().map(|l| l.0.clone()), true, None),
            // The personal build's games beside Continue go straight in, as Continue does.
            Tile::Recent(i) if plain => {
                (view.data.again.get(i).map(|a| a.game.clone()), true, None)
            }
            Tile::Recent(i) => (view.data.recents.get(i).map(|r| r.0.clone()), false, None),
            Tile::Save(i) => match view.data.saves.get(i) {
                Some(save) => (Some(save.game.clone()), true, Some(save.state.clone())),
                None => (None, false, None),
            },
            Tile::Album => (view.data.album.as_ref().map(|a| a.0.clone()), true, None),
            Tile::Random => (self.random_game(), false, None),
            Tile::Play => {
                #[cfg(feature = "snes")]
                self.open_your_play_from_home();
                return;
            }
        };
        let Some(game) = game else {
            return;
        };
        if !self.go_to(&game) {
            return self.refuse();
        }
        self.close_home();
        // A wrapped gift is unwrapped first, as it is from the shelf.
        if play && !self.unwrap_seated() {
            self.home_load = load;
            self.insert(false);
            self.skip_insert_animation();
        }
    }

    #[cfg(feature = "snes")]
    fn random_game(&mut self) -> Option<Game> {
        use crate::pick::{self, Candidate, Dice};
        let carts: Vec<Cart> = self
            .home_carts()
            .into_iter()
            .filter(|c| !is_music(c.platform))
            .cloned()
            .collect();
        let now = self.wall_secs();
        let mut candidates = Vec::with_capacity(carts.len());
        for cart in &carts {
            let mark = self.marks.get(cart.platform, &cart.stem);
            let mut c = Candidate {
                mark,
                ..Candidate::default()
            };
            // What is left out is never looked into: a save is only read for the games that may be picked.
            if pick::in_the_running(&c) {
                c.genre = self.genre_of(cart);
                let newest = self
                    .ring_of(cart)
                    .and_then(|ring| ring.list().ok())
                    .and_then(|all| all.into_iter().next())
                    .and_then(|e| slot_store::parse_stamp(&e.stamp));
                c.started = newest.is_some() || self.playtime.of(cart.platform, &cart.stem) > 0;
                c.recent_save = newest.is_some_and(|at| now - at <= RECENT_SAVE_DAYS * 86_400);
            }
            candidates.push(c);
        }
        if self.home_seed == 0 {
            self.home_seed = (self.wall_secs() as u64) ^ (self.clock.to_bits()) | 1;
        }
        let mut dice = Dice::new(self.home_seed);
        let chosen = pick::pick(self.pick_length, &candidates, &mut dice);
        self.home_seed = dice.roll();
        let game = game_of(&carts[chosen?]);
        self.pick_last = Some(game.title.clone());
        Some(game)
    }

    /// The genre the synopsis file gives a game; empty when it gives none.
    #[cfg(feature = "snes")]
    fn genre_of(&mut self, cart: &Cart) -> String {
        let Some(root) = self.root.clone() else {
            return String::new();
        };
        self.blurbs
            .entry(cart.platform)
            .or_insert_with(|| crate::blurb::blurbs(&root, cart.platform))
            .get(&cart.stem)
            .map(|b| b.genre.clone())
            .unwrap_or_default()
    }

    #[cfg(not(feature = "snes"))]
    fn random_game(&mut self) -> Option<Game> {
        let games: Vec<Game> = self
            .home_carts()
            .into_iter()
            .filter(|c| !is_music(c.platform))
            .map(game_of)
            .collect();
        if games.is_empty() {
            return None;
        }
        if self.home_seed == 0 {
            self.home_seed = (self.wall_secs() as u64) ^ (self.clock.to_bits()) | 1;
        }
        self.home_seed ^= self.home_seed << 13;
        self.home_seed ^= self.home_seed >> 7;
        self.home_seed ^= self.home_seed << 17;
        Some(games[(self.home_seed % games.len() as u64) as usize].clone())
    }

    pub(super) fn home_shown(&self) -> bool {
        self.home.is_some()
            && matches!(self.phase, Phase::Shelf)
            && !self.shutting_down()
            && !self.home_gives_way()
    }

    /// Draws Home while it slides in or its lit edge moves. Returns false when nothing moves, or when the
    /// page before is no longer held, and the page is to be drawn still.
    fn draw_home_moving(&self, tex: TexId, view: &HomeView, out: &mut Vec<Draw>) -> bool {
        let now = self.now();
        let (w, h) = (view.size.0 as f32, view.size.1 as f32);
        if let Some(s) = self.motion.slide.filter(|s| !s.glide.done(now)) {
            if let Some(old) = self.motion.back(s.from) {
                let ground = motion::colour(crate::list_view::geometry(view.size.0).ground);
                motion::draw_slide(out, (tex, old), (w, h), home::FOOT as f32, &s, now, ground);
                if view.data.tabs.is_some() {
                    self.still_tabs(out, tex, (w, h));
                }
                return true;
            }
        }
        let Some(r) = self.motion.ring.filter(|r| !r.glide.done(now)) else {
            return false;
        };
        let (Some(old), Some(at)) = (self.motion.back(r.from), view.cursor) else {
            return false;
        };
        let Some((x, y, tw, th)) = home::tile_rect(&view.data, at, view.size.0, view.size.1) else {
            return false;
        };
        out.push(Draw::Tex {
            x: 0.0,
            y: 0.0,
            w,
            h,
            tex,
            alpha: 1.0,
        });
        // The tile now in hand as it was before it was lit, under the edge that is still on its way.
        let pad = (home::RING + 1) as f32;
        let around = (
            x as f32 - pad,
            y as f32 - pad,
            tw as f32 + 2.0 * pad,
            th as f32 + 2.0 * pad,
        );
        motion::part_in(out, old, (w, h), (0.0, 0.0), around, 1.0);
        let [rx, ry, rw, rh] = r.glide.at(now);
        let ink = motion::colour(home::RING_INK);
        motion::ring(out, (rx, ry, rw, rh), home::RING as f32, ink);
        true
    }

    pub(super) fn draw_home(&self, out: &mut Vec<Draw>) {
        if let (Some(tex), Some(view)) = (self.home_face, &self.home) {
            if !self.draw_home_moving(tex, view, out) {
                out.push(Draw::Tex {
                    x: 0.0,
                    y: 0.0,
                    w: view.size.0 as f32,
                    h: view.size.1 as f32,
                    tex,
                    alpha: 1.0,
                });
            }
        }
        // The page is its own ground; only the clock and the battery are laid over its foot.
        self.draw_status_footer(out);
        if self.wifi_up() {
            slot_ui::draw_wifi_icon(self.canvas(), self.gauge(), self.wifi_face(), out);
        }
        // Volume, brightness and toasts show over Home as they do over the shelf.
        self.hud.draw(self.canvas(), self.now(), out);
    }

    /// Counts play time and loads the save a Home tile asked for once its game is running.
    pub(super) fn home_tick(&mut self, dt: f32) {
        let now = self.now();
        self.motion.frame(now);
        self.menu_tick(now);
        match &self.phase {
            Phase::Playing { cart } => {
                if self.in_game_menu.is_none() && !self.game_menu_open() {
                    let (platform, cart) = (self.platform, cart.clone());
                    self.playtime.add(platform, &cart, dt);
                }
                if let Some(state) = self.home_load.take() {
                    self.load_file(&state);
                }
            }
            Phase::Inserting { .. } => {}
            _ => {
                self.home_load = None;
                if self.playtime.dirty() {
                    self.playtime.flush();
                }
            }
        }
        if self
            .home
            .as_ref()
            .is_some_and(|v| v.size != self.home_size())
        {
            self.redraw_home();
        }
    }
}

/// How many menus down a row's page is.
fn depth_of(row: QuickRow, in_game: bool) -> i32 {
    let (mut depth, mut row) = (0, row);
    while let Some(up) = if in_game {
        row.parent_in_game()
    } else {
        row.parent()
    } {
        depth += 1;
        row = up;
    }
    depth
}

impl App {
    /// Which page of the settings menus is on screen, and where the row in hand is on it.
    fn menu_view(&self) -> (MenuAt, Option<MenuSpot>) {
        let canvas = self.canvas();
        let quick = |row: QuickRow, hidden: &[QuickRow], in_game: bool| {
            let (start, _) = slot_ui::quick_window(canvas, row, hidden);
            let spot = MenuSpot {
                box_y: slot_ui::quick_row_top(canvas, row, hidden) + TYPE_DROP,
                start,
                pitch: QUICK_PITCH,
            };
            let at = MenuAt::Page {
                key: ((row.page()[0].index() as u64) << 1) | in_game as u64,
                depth: depth_of(row, in_game),
            };
            (at, Some(spot))
        };
        match &self.phase {
            Phase::QuickMenu { .. } | Phase::Shelf if self.keyboard.is_some() => {
                (MenuAt::Other, None)
            }
            Phase::QuickMenu { row } => quick(*row, &self.hidden_rows(), false),
            Phase::Playing { .. } => match self.in_game_menu_shown() {
                Some(row) if self.screen >= 1.0 => quick(row, &self.in_game_hidden(), true),
                _ => (MenuAt::Scene, None),
            },
            Phase::Networks { .. } | Phase::NetworkScan { .. } | Phase::NetworkPage { .. } => {
                let Some(screen) = self.network_screen() else {
                    return (MenuAt::Other, None);
                };
                let page = matches!(self.phase, Phase::NetworkPage { .. }) as i32;
                let count = screen.lines.len() + screen.message.is_some() as usize;
                let (start, _) = slot_ui::net_window(canvas, count, screen.selected);
                let spot = MenuSpot {
                    box_y: slot_ui::net_row_top(canvas, count, screen.selected, screen.selected)
                        + TYPE_DROP,
                    start,
                    pitch: QUICK_PITCH,
                };
                let at = MenuAt::Page {
                    key: (1 << 40) | page as u64,
                    depth: depth_of(QuickRow::Networks, false) + 1 + page,
                };
                (at, Some(spot))
            }
            Phase::Shelf | Phase::Inserting { .. } | Phase::Ejecting { .. } => {
                (MenuAt::Scene, None)
            }
            _ => (MenuAt::Other, None),
        }
    }

    /// Looks at where the settings menus are, once a frame, and starts what moves from where they were.
    fn menu_tick(&mut self, now: slot_ui::Millis) {
        if !Motion::on() {
            return;
        }
        let (at, spot) = self.menu_view();
        let w = self.canvas().w;
        let kept = &self.menu_rows;
        self.motion
            .menu_seen(now, at, spot, w, || kept.borrow().clone());
    }

    /// Draws a settings menu with whatever moves in it. `draw` puts the menu in `out` with the row in hand
    /// as it is told, and says where its rows begin. Once nothing moves the rows are drawn as they come.
    pub(super) fn draw_menu_moving(
        &self,
        out: &mut Vec<Draw>,
        draw: impl FnOnce(&mut Vec<Draw>, Hand) -> usize,
    ) {
        if !Motion::on() {
            draw(out, Hand::STILL);
            return;
        }
        let now = self.now();
        let hand = match self.motion.menu_rows.filter(|g| !g.done(now)) {
            Some(g) => {
                let at = g.at(now);
                Hand {
                    box_y: Some(at[0].round()),
                    off: at[1].round(),
                }
            }
            None => Hand::STILL,
        };
        let first = draw(out, hand).min(out.len());
        let rows = out.split_off(first);
        self.menu_rows.borrow_mut().clone_from(&rows);
        let canvas = self.canvas();
        let screen = (0.0, 0.0, canvas.w, canvas.h);
        if let Some(s) = self
            .motion
            .menu_slide
            .as_ref()
            .filter(|s| !s.glide.done(now))
        {
            let x = s.glide.at(now)[0].round();
            menu_hand::lay(out, &s.old, (x - s.dir * canvas.w, 0.0), 1.0, screen);
            menu_hand::lay(out, &rows, (x, 0.0), 1.0, screen);
        } else if let Some(f) = self
            .motion
            .menu_fade
            .as_ref()
            .filter(|f| !f.glide.done(now))
        {
            menu_hand::lay(out, &rows, (0.0, 0.0), f.glide.at(now)[0], screen);
        } else {
            out.extend(rows);
        }
    }

    /// Draws the rows of a menu that has just closed, fading out over what is behind it.
    pub(super) fn draw_menu_leaving(&self, out: &mut Vec<Draw>) {
        let now = self.now();
        let Some((old, glide)) = self
            .motion
            .menu_fade
            .as_ref()
            .and_then(|f| f.old.as_ref().map(|old| (old, f.glide)))
            .filter(|(_, g)| !g.done(now))
        else {
            return;
        };
        let canvas = self.canvas();
        let screen = (0.0, 0.0, canvas.w, canvas.h);
        menu_hand::lay(out, old, (0.0, 0.0), glide.at(now)[0], screen);
    }
}
