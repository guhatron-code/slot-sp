//! The list view's place in the app: a shelf shown as a list of names, with the game in hand's box art and
//! synopsis beside it. It is the same shelf underneath, so everything else about it works as before.

use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{ini, Cart, Platform};

use super::{App, Phase, INSERT_S};
use crate::list_view::{self, Detail, ListData};

const LOOK_FILE: &str = "Config/look.txt";
const LOOK_KEY: &str = "shelf";

pub(super) struct ListPage {
    page: Vec<u8>,
    size: (u32, u32),
    version: u64,
    key: (usize, usize, usize),
    /// The names too long for their places, and when the page they are on was drawn.
    strips: [Option<list_view::Strip>; 2],
    since: slot_ui::Millis,
}

/// A long name's picture and its height, when the name is too long for its place.
pub type StripPicture<'a> = Option<(&'a [u8], u32)>;

fn is_music(platform: Platform) -> bool {
    #[cfg(feature = "music")]
    if platform == Platform::Music {
        return true;
    }
    let _ = platform;
    false
}

impl App {
    /// Whether shelves are shown as lists, as Settings has it.
    pub fn list_on(&self) -> bool {
        self.list_on
    }

    pub(super) fn load_list_setting(&mut self) {
        self.list_on = self
            .root
            .as_ref()
            .and_then(|root| ini::value(root, LOOK_FILE, LOOK_KEY))
            .is_some_and(|v| v.trim() == "list");
    }

    pub(super) fn set_list_on(&mut self, on: bool) {
        self.list_on = on;
        self.list_page = None;
        if let Some(root) = &self.root {
            let _ = ini::write(root, LOOK_FILE, LOOK_KEY, if on { "list" } else { "carts" });
        }
    }

    /// The list is what the shelf looks like now: nothing is open over it that the cart shelf must show.
    pub(super) fn list_shown(&self) -> bool {
        self.list_on
            && self.home.is_none()
            && self.edit.is_none()
            && self.core_picker.is_none()
            && self.studio.is_none()
            && self.fetch_art.is_none()
            && self.update.is_none()
            && !self.shutting_down()
            && match &self.phase {
                Phase::Shelf | Phase::Inserting { .. } | Phase::Ejecting { .. } => true,
                Phase::Playing { .. } => self.screen < 1.0,
                _ => false,
            }
    }

    /// The list's picture, for the frontend to upload when it changes.
    pub(super) fn list_picture(&self) -> Option<(u64, &[u8], u32, u32)> {
        self.list_page
            .as_ref()
            .filter(|_| self.list_shown())
            .map(|p| (p.version, p.page.as_slice(), p.size.0, p.size.1))
    }

    /// The pictures of the names too long for their places, and the count that changes with them, for the
    /// frontend to upload: each is `list_view::STRIP_W` wide and as tall as it says.
    pub fn list_strips(&self) -> Option<(u64, [StripPicture<'_>; 2])> {
        let page = self.list_page.as_ref().filter(|_| self.list_shown())?;
        fn of(s: &Option<list_view::Strip>) -> StripPicture<'_> {
            s.as_ref().map(|s| (s.rgba.as_slice(), s.h))
        }
        Some((page.version, [of(&page.strips[0]), of(&page.strips[1])]))
    }

    pub fn set_list_strip_faces(&mut self, faces: [Option<slot_gfx::TexId>; 2]) {
        self.list_strip_faces = faces;
    }

    fn list_detail(&mut self, cart: &Cart) -> Detail {
        let title = slot_ui::label_text(cart);
        if is_music(cart.platform) {
            #[cfg(feature = "music")]
            {
                let tracks: Vec<String> = slot_store::music::tracks(&cart.rom)
                    .iter()
                    .filter_map(|t| t.file_stem().map(|s| s.to_string_lossy().into_owned()))
                    .collect();
                let meta = match tracks.len() {
                    1 => "1 track".to_string(),
                    n => format!("{n} tracks"),
                };
                return Detail {
                    title,
                    meta,
                    art: cart.label.clone(),
                    tracks,
                    ..Detail::default()
                };
            }
        }
        let root = self.root.clone();
        let blurb = root.as_ref().and_then(|root| {
            self.blurbs
                .entry(cart.platform)
                .or_insert_with(|| crate::blurb::blurbs(root, cart.platform))
                .get(&cart.stem)
                .cloned()
        });
        let facts: Vec<&str> = blurb
            .iter()
            .flat_map(|b| [b.year.as_str(), b.genre.as_str(), b.developer.as_str()])
            .filter(|f| !f.is_empty())
            .collect();
        let meta = match facts.is_empty() {
            true => cart.platform.name().to_string(),
            false => facts.join(" · "),
        };
        let secs = self.playtime.of(cart.platform, &cart.stem);
        let mut foot = vec![(
            "Played".to_string(),
            match secs {
                0..=59 => "Not yet".to_string(),
                s => crate::playtime::spoken(s),
            },
        )];
        let saved = self
            .ring_of(cart)
            .and_then(|ring| ring.list().ok())
            .and_then(|all| all.into_iter().next())
            .and_then(|newest| slot_store::parse_stamp(&newest.stamp));
        if let Some(at) = saved {
            foot.push(("Saved".to_string(), crate::home::age(self.wall_secs(), at)));
        }
        Detail {
            title,
            meta,
            synopsis: blurb.map(|b| b.text).unwrap_or_default(),
            art: root
                .as_ref()
                .and_then(|root| crate::blurb::box_art(root, cart.platform, &cart.stem)),
            tracks: Vec::new(),
            foot,
        }
    }

    fn list_data(&mut self, h: u32) -> ListData {
        let rack = self.shelves[self.shelf_at].0;
        let console = self.rack_name(rack).to_string();
        let (total, index) = (self.shelf().carts.len(), self.shelf().index);
        let music = self
            .shelf()
            .carts
            .first()
            .is_some_and(|c| is_music(c.platform));
        let thing = if music { "album" } else { "game" };
        let count = match total {
            1 => format!("1 {thing}"),
            n => format!("{n} {thing}s"),
        };
        let (start, len) = list_view::window(total, index, list_view::visible_rows(h));
        let rows: Vec<String> = self.shelf().carts[start..start + len]
            .iter()
            .map(slot_ui::label_text)
            .collect();
        let cart = self.shelf().carts.get(index).cloned();
        let detail = cart.map(|cart| self.list_detail(&cart));
        let empty = (total == 0).then(|| {
            (
                format!("Nothing in {console}"),
                "Put games in the Games folder on the card, or send them over Wi-Fi from Settings, Tools."
                    .to_string(),
            )
        });
        ListData {
            console,
            count,
            rows,
            selected: index.saturating_sub(start),
            detail,
            empty,
        }
    }

    /// Redraws the list when the shelf, the game in hand or the panel has changed.
    pub(super) fn list_tick(&mut self) {
        if !self.list_shown() {
            return;
        }
        let size = (self.canvas().w as u32, self.canvas().h as u32);
        let key = (self.shelf_at, self.shelf().index, self.shelf().carts.len());
        if self
            .list_page
            .as_ref()
            .is_some_and(|p| p.key == key && p.size == size)
        {
            return;
        }
        let data = self.list_data(size.1);
        let mut page = list_view::render(&data, size.0, size.1);
        let strips = list_view::strips(&data, size.0, size.1);
        let hints: &[(&str, &str)] = match data.rows.is_empty() {
            true => &[("L R", "Console")],
            false => &[("A", "Play"), ("L R", "Console")],
        };
        crate::bar::paint(&mut page, size.0, size.1, hints);
        self.home_version += 1;
        self.list_page = Some(ListPage {
            page,
            size,
            version: self.home_version,
            key,
            strips,
            since: self.now(),
        });
    }

    /// Takes a press while the list is up. Returns whether it was the list's to take.
    pub(super) fn list_input(&mut self, action: Action) -> bool {
        if !self.list_shown() || !matches!(self.phase, Phase::Shelf) || self.home_gives_way() {
            return false;
        }
        let now = self.now();
        let page = list_view::visible_rows(self.canvas().h as u32).max(1);
        let jump = |app: &mut App, by: isize| {
            let n = app.shelf().carts.len();
            if n > 0 {
                let to = (app.shelf().index as isize + by).clamp(0, n as isize - 1);
                app.shelf_mut().select(to as usize);
            }
        };
        match action {
            Action::GbaDown(Btn::Up) => self.shelf_mut().hold_left(now),
            Action::GbaDown(Btn::Down) => self.shelf_mut().hold_right(now),
            Action::GbaUp(Btn::Up) | Action::GbaUp(Btn::Down) => self.shelf_mut().release_hold(),
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => jump(self, -(page as isize)),
            Action::GbaDown(Btn::Right) | Action::ShelfRight => jump(self, page as isize),
            Action::GbaUp(Btn::Left) | Action::GbaUp(Btn::Right) => {}
            Action::GbaDown(Btn::A) => {
                if self.selected_cart().is_some() && !self.unwrap_seated() {
                    self.insert(false);
                    self.skip_insert_animation();
                }
            }
            Action::GbaUp(Btn::A) => {}
            // These open tools drawn on the cart shelf; the list has no place for them.
            Action::SelectHold | Action::SelectTap | Action::FavoriteHold => {}
            _ => return false,
        }
        true
    }

    /// The list has no cart to slide in: the game opens as it does when slot wakes with one seated.
    pub(super) fn skip_insert_animation(&mut self) {
        if !self.list_on {
            return;
        }
        if let Phase::Inserting { resumed, t, .. } = &mut self.phase {
            *resumed = true;
            *t = INSERT_S;
        }
    }

    pub(super) fn draw_list(&self, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        match (self.home_face, &self.list_page) {
            (Some(tex), Some(page)) => out.push(Draw::Tex {
                x: 0.0,
                y: 0.0,
                w: page.size.0 as f32,
                h: page.size.1 as f32,
                tex,
                alpha: 1.0,
            }),
            _ => out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: canvas.w,
                h: canvas.h,
                colour: [0.05, 0.06, 0.09, 1.0],
            }),
        }
        if let (Some(_), Some(page)) = (self.home_face, &self.list_page) {
            let elapsed = self.now().saturating_sub(page.since);
            for (strip, face) in page.strips.iter().zip(self.list_strip_faces) {
                let (Some(strip), Some(tex)) = (strip, face) else {
                    continue;
                };
                let from = strip.offset(elapsed);
                let wide = list_view::STRIP_W as f32;
                out.push(Draw::Part {
                    x: strip.x as f32,
                    y: strip.y as f32,
                    w: strip.view_w as f32,
                    h: strip.h as f32,
                    tex,
                    alpha: 1.0,
                    uv: [from / wide, 0.0, strip.view_w as f32 / wide, 1.0],
                });
            }
        }
        self.draw_status_footer(out);
        if self.wifi_up() {
            slot_ui::draw_wifi_icon(canvas, self.gauge(), self.wifi_face(), out);
        }
        let gaming = !matches!(self.phase, Phase::Shelf);
        if gaming && self.screen > 0.0 && self.panel_lit() {
            out.push(Draw::Game);
        }
        self.hud.draw(canvas, self.now(), out);
    }
}
