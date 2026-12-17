//! The row of tabs in the app: which pages it lists, which one is on screen, and the shoulder buttons that
//! step from one to the next. It is shown when the shelves are lists; the cart shelf keeps its carousel.

use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::Platform;
use slot_ui::QuickRow;

use super::{App, Phase, Rack};
use crate::tabs::{self, Tab, TabRow};

fn is_music(platform: Platform) -> bool {
    #[cfg(feature = "music")]
    if platform == Platform::Music {
        return true;
    }
    let _ = platform;
    false
}

/// The Settings page drawn as a tab: a page of plain ground with the row across its top, laid over the
/// settings menu, which draws itself.
pub(super) struct SettingsTab {
    page: Vec<u8>,
    size: (u32, u32),
    version: u64,
}

impl App {
    /// Whether the shoulder buttons step along the tabs.
    pub(super) fn tabs_on(&self) -> bool {
        self.list_on && !self.kid_locked()
    }

    /// Every tab, with the shelf each console's and Music's tab leads to.
    fn tab_list(&self) -> Vec<(Tab, Option<usize>)> {
        let mut consoles = Vec::new();
        let mut music = None;
        for at in 0..self.shelves.len() {
            let Rack::Of(platform) = self.shelves[at].0 else {
                continue;
            };
            let Some(to) = self.row_target(at) else {
                continue;
            };
            match is_music(platform) {
                true => music = Some(to),
                false => consoles.push((platform, to)),
            }
        }
        let names: Vec<Platform> = consoles.iter().map(|(p, _)| *p).collect();
        let mut shelves = consoles.into_iter().map(|(_, at)| Some(at));
        tabs::tabs(&names, music.is_some())
            .into_iter()
            .map(|tab| match tab {
                Tab::Console(_) => (tab, shelves.next().flatten()),
                Tab::Music => (tab, music),
                _ => (tab, None),
            })
            .collect()
    }

    fn on_settings_tab(&self) -> bool {
        self.settings_tab.is_some()
            && matches!(self.phase, Phase::QuickMenu { row } if row.page() == QuickRow::MAIN.as_slice())
    }

    /// Which tab the page on screen is, if it is one: a shelf that is not a console's has none.
    fn tab_here(&self, tabs: &[(Tab, Option<usize>)]) -> Option<usize> {
        let want = |t: &(Tab, Option<usize>)| match t.0 {
            Tab::Settings => self.on_settings_tab(),
            Tab::Home => !self.on_settings_tab() && self.home.is_some(),
            _ => !self.on_settings_tab() && self.home.is_none() && t.1 == Some(self.shelf_at),
        };
        tabs.iter().position(want)
    }

    /// The row of tabs as the page on screen shows it: its names and which is lit. `None` when the shelves
    /// are carts, which have no row.
    pub fn tabs_shown(&self) -> Option<TabRow> {
        self.tab_row()
    }

    /// The row as the page on screen draws it, or `None` when the shelves are carts.
    pub(super) fn tab_row(&self) -> Option<TabRow> {
        if !self.list_on {
            return None;
        }
        // A locked kid mode keeps to one shelf: its row names that shelf and leads nowhere else.
        if self.kid_locked() {
            let platform = self.shelves[self.shelf_at].0.platform()?;
            return Some(TabRow::new(&[Tab::Console(platform)], Some(0)));
        }
        let tabs = self.tab_list();
        let lit = self.tab_here(&tabs);
        let only: Vec<Tab> = tabs.iter().map(|(t, _)| *t).collect();
        Some(TabRow::new(&only, lit))
    }

    /// Takes a shoulder press on a page with tabs: one tab left or right, stopping at either end. Returns
    /// whether it was the tabs' to take.
    pub(super) fn tabs_input(&mut self, action: Action) -> bool {
        let by = match action {
            Action::PreviousShelf => -1,
            Action::NextShelf => 1,
            Action::GbaDown(Btn::L1) if self.on_settings_tab() => -1,
            Action::GbaDown(Btn::R1) if self.on_settings_tab() => 1,
            _ => return false,
        };
        let menu = matches!(self.phase, Phase::QuickMenu { .. });
        let busy = self.home_gives_way() || self.edit.is_some() || self.core_picker.is_some();
        if !self.tabs_on() || busy || (menu && !self.on_settings_tab()) {
            return false;
        }
        let tabs = self.tab_list();
        let to = match self.tab_here(&tabs) {
            Some(at) => tabs::step(tabs.len(), at, by),
            // A shelf with no tab of its own steps to the nearest tab that way.
            None if by > 0 => tabs
                .iter()
                .position(|(t, s)| *t == Tab::Settings || s.is_some_and(|s| s > self.shelf_at)),
            None => tabs
                .iter()
                .rposition(|(t, s)| *t == Tab::Home || s.is_some_and(|s| s < self.shelf_at)),
        };
        if let Some(to) = to {
            self.go_to_tab(tabs[to], by);
        }
        true
    }

    fn go_to_tab(&mut self, (tab, shelf): (Tab, Option<usize>), by: i32) {
        if tab == Tab::Settings {
            self.open_settings_tab();
            return;
        }
        if matches!(self.phase, Phase::QuickMenu { .. }) {
            self.settings_tab = None;
            self.phase = Phase::Shelf;
        }
        match (tab, shelf) {
            (Tab::Home, _) => {
                if self.home.is_none() {
                    self.open_home();
                }
            }
            (_, Some(to)) => {
                match self.home.is_some() {
                    true => self.leave_home(),
                    false => self.motion.cue = Some(by as f32),
                }
                if to != self.shelf_at {
                    self.land_on(to);
                    self.note_shelf();
                }
            }
            _ => {}
        }
    }

    /// Opens the settings menu's first page as the last tab, with the row drawn over its top.
    fn open_settings_tab(&mut self) {
        let (w, h) = (self.canvas().w as u32, self.canvas().h as u32);
        self.phase = Phase::QuickMenu {
            row: QuickRow::MAIN[0],
        };
        let ground = [0x0D, 0x0F, 0x16, 0xFF];
        let mut page = ground.repeat((w * tabs::TABS_H) as usize);
        // Settings is the last tab, and the one lit here.
        if let Some(row) = self.tab_row() {
            let lit = Some(row.names.len().saturating_sub(1));
            tabs::paint(&mut page, w, &TabRow { lit, ..row });
        }
        page.resize((w * h * 4) as usize, 0);
        // The page is not one a move goes from or to, so it leaves `motion.latest` as it is.
        self.home_version += 1;
        self.settings_tab = Some(SettingsTab {
            page,
            size: (w, h),
            version: self.home_version,
        });
    }

    /// Lets go of the Settings tab once its menu is closed, so that Menu opens settings as it always has.
    pub(super) fn settings_tab_tick(&mut self) {
        if !matches!(self.phase, Phase::QuickMenu { .. }) {
            self.settings_tab = None;
        }
    }

    pub(super) fn settings_tab_picture(&self) -> Option<(u64, &[u8], u32, u32)> {
        let t = self
            .settings_tab
            .as_ref()
            .filter(|_| self.on_settings_tab())?;
        Some((t.version, t.page.as_slice(), t.size.0, t.size.1))
    }

    /// Lays the row over the top of the settings menu when it was opened as a tab.
    pub(super) fn draw_settings_tab(&self, out: &mut Vec<Draw>) {
        let (Some(t), Some(tex)) = (self.settings_tab.as_ref(), self.home_face) else {
            return;
        };
        if !self.on_settings_tab() {
            return;
        }
        let (w, h) = (t.size.0 as f32, t.size.1 as f32);
        let band = (0.0, 0.0, w, tabs::TABS_H as f32);
        crate::motion::part_in(out, tex, (w, h), (0.0, 0.0), band, 1.0);
    }
}
