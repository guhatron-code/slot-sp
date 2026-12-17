use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use slot_input::{Action, Btn, Chord, Contexts, Entry, Gestures, Millis, Mod, RawEvent};
use slot_retro::Rumble;
use slot_store::Platform;
use slot_ui::FfState;

pub const RUMBLE_MIN_MS: Millis = 100;
pub const RUMBLE_MAX_MS: Millis = 150;

use crate::app::{App, Phase};
use crate::audio::{opened_sink, AudioSink, Ring, Sfx};
use crate::core::{open_core, Opened};
use crate::emu::{CoreState, EmuHandle, Speed};
use crate::frames::FrameRef;
use crate::input::Pad;
use crate::persist;
use crate::prefetch::Prefetch;
use crate::print_scene::Cue;

pub struct Session {
    root: PathBuf,
    app: App,
    emu: Option<EmuHandle>,
    launches: u64,
    opening: Option<Opening>,
    sink: Box<dyn AudioSink>,
    gestures: Gestures,
    entries: Vec<Entry>,
    captured: Vec<Btn>,
    pad: Pad,
    sent: u16,
    rewinding: bool,
    fast: bool,
    motor: u16,
    pulse: Option<(Millis, u16)>,
    prefetch: Prefetch,
    reloading: bool,
    driven: bool,
    fixed_present: bool,
    sunlight_sent: Option<u8>,
    #[cfg(feature = "snes")]
    stick: Option<(f32, f32)>,
    buzz_ends: Option<Instant>,
    /// The cart the running core holds.
    #[cfg(feature = "music")]
    emu_cart: Option<(String, Platform)>,
    /// A disc that was taken out while it played, and plays on behind the shelf.
    #[cfg(feature = "music")]
    background: Option<Background>,
    /// The shoulder buttons held with the lid shut.
    #[cfg(all(feature = "snes", feature = "music"))]
    lid: LidKeys,
}

/// How long a shoulder button is held, lid shut, before it acts.
#[cfg(all(feature = "snes", feature = "music"))]
const LID_HOLD_MS: Millis = 500;
/// How long the player is shown a key held, so its core sees the press.
#[cfg(all(feature = "snes", feature = "music"))]
const LID_PULSE_MS: Millis = 100;
/// How long the motor runs to say a hold took.
#[cfg(all(feature = "snes", feature = "music"))]
const LID_TICK_MS: Millis = 80;
#[cfg(all(feature = "snes", feature = "music"))]
const LID_TICK_STRENGTH: u16 = 30_000;
/// How long a disc paused with the lid shut keeps the device awake to hear the hold that plays it again.
#[cfg(all(feature = "snes", feature = "music"))]
const LID_AWAKE_MS: Millis = 300_000;

/// How hard the motor runs for the wake-me alarm.
#[cfg(feature = "snes")]
const WAKE_STRENGTH: u16 = 50_000;

/// What the shoulder buttons are doing while the lid is shut over a disc.
#[derive(Default)]
#[cfg(all(feature = "snes", feature = "music"))]
struct LidKeys {
    shut: bool,
    l: Option<Millis>,
    r: Option<Millis>,
    /// The hold being made has acted, so it must not act again until every button is let go.
    fired: bool,
    /// A key shown to the player, when it stops, and whether the disc is in the slot.
    pulse: Option<(u16, Millis, bool)>,
    tick_until: Option<Millis>,
}

/// A disc playing on behind the shelf.
#[cfg(feature = "music")]
struct Background {
    stem: String,
    emu: EmuHandle,
    /// The player's keys held through a Menu chord.
    keys: u16,
    /// Updates since its place on the disc was last written to the card.
    unsaved: u32,
    /// When a hold with the lid shut last paused or played it, so a paused disc is not stopped for a while.
    #[cfg(all(feature = "snes", feature = "music"))]
    lid_paused: Option<Millis>,
}

/// How many updates pass between writes of a background disc's place: about ten seconds.
#[cfg(feature = "music")]
const BACKGROUND_SAVE_EVERY: u32 = 600;

impl Session {
    pub fn boot(root: PathBuf) -> Self {
        Self::boot_with(root, opened_sink())
    }

    pub fn boot_with(root: PathBuf, sink: Box<dyn AudioSink>) -> Self {
        let mut session = Session {
            app: App::boot(&root),
            root,
            emu: None,
            #[cfg(feature = "music")]
            emu_cart: None,
            #[cfg(feature = "music")]
            background: None,
            launches: 0,
            opening: None,
            sink,
            gestures: Gestures::new(),
            entries: Vec::new(),
            captured: Vec::new(),
            pad: Pad::default(),
            sent: 0,
            rewinding: false,
            fast: false,
            motor: 0,
            pulse: None,
            prefetch: Prefetch::default(),
            reloading: false,
            driven: false,
            fixed_present: false,
            sunlight_sent: None,
            #[cfg(feature = "snes")]
            stick: None,
            buzz_ends: None,
            #[cfg(all(feature = "snes", feature = "music"))]
            lid: LidKeys::default(),
        };
        // A game left running comes straight back. Its core loads on its own thread, so start it
        // now and let the card read overlap the rest of the boot. Waiting for the first update
        // left a cold boot (after a power off) idle on the slot for the whole load.
        if session.inserting() {
            session.sync_core();
        }
        session
    }

    pub fn play_sfx(&mut self, sfx: Sfx) {
        let ring = self.sink.ring();
        let rate = ring.sample_rate();
        if rate == 0 {
            return;
        }
        let mut samples = sfx.render(rate);
        crate::audio::volume::apply(&mut samples, self.app.output_volume());
        ring.mix(&samples);
    }

    fn play_print_cue(&mut self, cue: Cue) {
        match cue {
            Cue::Buzz => {
                self.play_sfx(Sfx::PrintBuzz);
                let left = Duration::from_secs_f32(Sfx::PrintBuzz.tail());
                self.buzz_ends = Some(Instant::now() + left);
            }
            Cue::Tear => self.play_sfx(Sfx::Tear),
            Cue::BuzzOff => {
                if self
                    .buzz_ends
                    .take()
                    .is_some_and(|end| Instant::now() < end)
                {
                    self.sink.ring().hush();
                }
            }
        }
    }

    pub fn audio_queued(&self) -> usize {
        self.sink.ring().queued_frames()
    }

    pub fn audio_ring(&self) -> std::sync::Arc<Ring> {
        self.sink.ring()
    }

    pub fn close_audio(&mut self) {
        self.sink.close();
    }

    pub fn rumble(&mut self, strength: u16) {
        if strength == self.motor {
            return;
        }
        self.motor = strength;
        self.app.set_rumble(strength);
    }

    pub fn prefetching(&self) -> Option<&std::path::Path> {
        self.prefetch.reading()
    }

    pub fn core_sensors(&self) -> Option<&slot_retro::Sensors> {
        self.emu.as_ref().map(EmuHandle::sensors)
    }

    /// Where the stick sits, each way from -1 to 1 with down as positive, or none on a device without
    /// one. A game with a tilt sensor reads it as the tilt of the handheld.
    #[cfg(feature = "snes")]
    pub fn set_stick(&mut self, at: Option<(f32, f32)>) {
        self.stick = at;
    }

    /// The stick is tilting the game, so it must not also press the D-pad.
    #[cfg(feature = "snes")]
    pub fn stick_tilts(&self) -> bool {
        self.app.left_stick_dpad()
            && self.playing()
            && self.core_sensors().is_some_and(slot_retro::Sensors::wanted)
    }

    #[cfg(feature = "snes")]
    fn sync_tilt(&mut self) {
        let Some(sensors) = self.core_sensors() else {
            return;
        };
        let (x, y) = match (self.stick_tilts(), self.stick) {
            (true, Some((x, y))) => crate::core::tilt_from_stick(x, y),
            _ => (0.0, 0.0),
        };
        sensors.set_tilt(x, y);
    }

    pub fn core_rumble(&self) -> Option<&Rumble> {
        self.emu.as_ref().map(EmuHandle::rumble)
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn ring(&self) -> std::sync::Arc<crate::audio::Ring> {
        self.sink.ring()
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn emu(&self) -> Option<&EmuHandle> {
        self.emu.as_ref()
    }

    pub fn set_fixed_present(&mut self, fixed: bool) {
        self.fixed_present = fixed;
        if let Some(emu) = &self.emu {
            emu.set_fixed_present(fixed);
        }
    }

    pub fn set_driven(&mut self, driven: bool) {
        self.driven = driven;
        if let Some(emu) = &self.emu {
            emu.set_driven(driven);
        }
    }

    pub fn step_emulator(&self, present: Duration, timeout: Duration) -> bool {
        let ahead = crate::ds_view::playing(self);
        self.emu.as_ref().is_some_and(|emu| match ahead {
            true => emu.step_ahead(present, timeout),
            false => {
                emu.tick(present);
                !emu.wait_frame(timeout) && emu.locked()
            }
        })
    }

    pub fn video_size(&self) -> Option<(u32, u32)> {
        self.emu.as_ref().map(EmuHandle::video_size)
    }

    pub fn frame(&self) -> Option<FrameRef> {
        self.emu.as_ref().and_then(|e| e.latest_frame())
    }

    pub fn core_settling(&self) -> bool {
        self.opening.is_some()
            || self
                .emu
                .as_ref()
                .is_some_and(|e| e.state() == CoreState::Loading)
    }

    pub fn has_core(&self) -> bool {
        self.emu.is_some() || self.opening.is_some()
    }

    pub fn frame_ready(&self) -> bool {
        self.emu.as_ref().is_some_and(EmuHandle::frame_ready)
    }

    pub fn launches(&self) -> u64 {
        self.launches
    }

    pub fn frames_published(&self) -> u64 {
        self.emu.as_ref().map_or(0, EmuHandle::published_count)
    }

    pub fn observed_speed(&self) -> Option<Speed> {
        self.emu.as_ref().map(EmuHandle::observed_speed)
    }

    pub fn frames_taken(&self) -> u64 {
        self.emu.as_ref().map_or(0, EmuHandle::frames_taken)
    }

    pub fn game_visible(&self) -> bool {
        self.app.game_visible()
    }

    pub fn feed(&mut self, events: impl IntoIterator<Item = RawEvent>, now: Millis) {
        let mut actions = Vec::new();
        let latched = self.gestures.ff_latched();
        self.gestures.set_context(self.app.input_context());
        let mut entries = self.app.binding_table().entries();
        if self.app.restart_chord() {
            entries.insert(
                0,
                Entry {
                    chord: Chord {
                        modifier: Some(Mod::Select),
                        button: Btn::Start,
                    },
                    action: Action::Restart,
                    contexts: Contexts::ALL,
                },
            );
        }
        if self.app.repair_offered() {
            let chord = Chord {
                modifier: Some(Mod::Select),
                button: Btn::Start,
            };
            entries.insert(
                0,
                Entry {
                    chord,
                    action: Action::RepairCard,
                    contexts: Contexts::ALL,
                },
            );
        }
        if self.entries != entries {
            self.gestures.set_entries(entries.clone());
            self.entries = entries;
        }
        for ev in events {
            if self.app.capturing() {
                match ev {
                    RawEvent::Down(b) => self.captured.push(b),
                    RawEvent::Up(b) => self.captured.retain(|x| *x != b),
                }
                self.gestures.observe(ev);
                self.app.capture_input(ev);
                continue;
            }
            if let RawEvent::Up(b) = ev {
                if let Some(at) = self.captured.iter().position(|x| *x == b) {
                    self.captured.remove(at);
                    self.gestures.observe(ev);
                    continue;
                }
            }
            actions.extend(self.gestures.feed(ev, now));
        }
        actions.extend(self.gestures.tick(now));
        if !latched && self.app.in_game_menu().is_some() {
            actions.extend(self.gestures.drop_ff_latch());
        }
        for action in actions {
            self.act(action);
        }
        self.sync_pad();
    }

    fn sync_pad(&mut self) {
        for btn in self.app.taken_buttons() {
            self.pad.apply(Action::GbaUp(btn));
        }
        if let Some(emu) = &self.emu {
            #[allow(unused_mut)]
            let mut mask = self.app.pad_mask(&self.pad);
            #[cfg(all(feature = "snes", feature = "music"))]
            if let Some((bits, _, true)) = self.lid.pulse {
                mask.0 |= bits;
            }
            if trace() && mask.0 != self.sent {
                eprintln!("slot: pad {:#06x}", mask.0);
            }
            self.sent = mask.0;
            emu.set_input(mask);
        }
    }

    fn bridge_link(&mut self, f: impl FnOnce(&mut App)) {
        let had_link = self.app.link_active();
        f(&mut self.app);
        if had_link && !self.app.link_active() {
            if let Some(emu) = &self.emu {
                emu.end_link();
            }
        }
    }

    /// Whether a disc is playing on behind the shelf.
    #[cfg(feature = "music")]
    pub fn background_disc(&self) -> Option<&str> {
        self.background.as_ref().map(|b| b.stem.as_str())
    }

    /// The disc in the slot is sounding, so taking it out or putting it back must not break the music.
    #[cfg(feature = "music")]
    fn disc_sounding(&self) -> bool {
        matches!(self.emu_cart, Some((_, Platform::Music)))
            && self.emu.as_ref().is_some_and(|e| !e.idle())
    }

    /// Writes a background disc's place to the card, so it comes back there when it is next put in.
    #[cfg(feature = "music")]
    fn save_background(&mut self) {
        let Some(bg) = &mut self.background else {
            return;
        };
        bg.unsaved = 0;
        let state = persist::Snapshot::state(&bg.emu.snapshot());
        let written = persist::flush(
            &self.root,
            Platform::Music,
            slot_store::Core::Music,
            &bg.stem,
            state.as_deref(),
            None,
        );
        if let Err(e) = written {
            eprintln!("slot: music: resume of {}: {e}", bg.stem);
        }
    }

    #[cfg(feature = "music")]
    fn stop_background(&mut self) {
        self.save_background();
        self.background = None;
    }

    /// Keeps a playing disc going when it leaves the slot. Returns whether the core was kept.
    #[cfg(feature = "music")]
    fn park_disc(&mut self) -> bool {
        if !self.disc_sounding() {
            return false;
        }
        let (Some(emu), Some((stem, _))) = (self.emu.take(), self.emu_cart.take()) else {
            return false;
        };
        self.stop_background();
        emu.set_input(slot_retro::ButtonMask(0));
        emu.set_speed(Speed::Normal);
        // Behind the shelf nothing ticks the core, so it keeps its own time.
        emu.set_driven(false);
        self.background = Some(Background {
            stem,
            emu,
            keys: 0,
            unsaved: 0,
            #[cfg(all(feature = "snes", feature = "music"))]
            lid_paused: None,
        });
        true
    }

    /// Menu with A stops the disc behind the shelf; Menu with a shoulder skips a track.
    #[cfg(feature = "music")]
    fn background_keys(&mut self, action: Action) {
        let on_shelf = matches!(self.app.phase(), Phase::Shelf);
        let Some(bg) = &mut self.background else {
            return;
        };
        if !on_shelf {
            // A chord let go off the shelf must not leave its key held.
            if bg.keys != 0 {
                bg.keys = 0;
                bg.emu.set_input(slot_retro::ButtonMask(0));
            }
            return;
        }
        let (btn, down) = match action {
            Action::MenuChordDown(b) => (b, true),
            Action::MenuChordUp(b) => (b, false),
            _ => return,
        };
        let bit = match btn {
            Btn::A => slot_retro::ButtonMask::A,
            Btn::L1 => slot_retro::ButtonMask::L,
            Btn::R1 => slot_retro::ButtonMask::R,
            _ => return,
        };
        bg.keys = if down { bg.keys | bit } else { bg.keys & !bit };
        bg.emu.set_input(slot_retro::ButtonMask(bg.keys));
    }

    /// The disc the shoulder buttons steer with the lid shut: the one in the slot, else the one behind the shelf.
    /// Returns whether it is in the slot.
    #[cfg(all(feature = "snes", feature = "music"))]
    fn lid_target(&self) -> Option<bool> {
        match &self.emu_cart {
            Some((_, Platform::Music)) if self.emu.is_some() => Some(true),
            None if self.background.is_some() => Some(false),
            _ => None,
        }
    }

    /// Takes L1 and R1 for the holds that steer a disc with the lid shut. Returns whether the press was used up.
    #[cfg(all(feature = "snes", feature = "music"))]
    fn lid_keys(&mut self, action: Action) -> bool {
        match action {
            Action::LidClose => {
                self.lid.shut = true;
                return false;
            }
            Action::LidOpen => {
                self.lid = LidKeys::default();
                if let Some(bg) = &mut self.background {
                    bg.lid_paused = None;
                }
                return false;
            }
            _ => {}
        }
        let (btn, down) = match action {
            Action::GbaDown(b @ (Btn::L1 | Btn::R1)) => (b, true),
            Action::GbaUp(b @ (Btn::L1 | Btn::R1)) => (b, false),
            _ => return false,
        };
        if down {
            if !self.lid.shut || self.lid_target().is_none() {
                return false;
            }
            let at = Some(self.app.now());
            if btn == Btn::L1 {
                self.lid.l = at;
            } else {
                self.lid.r = at;
            }
            return true;
        }
        let held = if btn == Btn::L1 {
            &mut self.lid.l
        } else {
            &mut self.lid.r
        };
        let used = held.take().is_some();
        if self.lid.l.is_none() && self.lid.r.is_none() {
            self.lid.fired = false;
        }
        used
    }

    /// Acts on a hold of the shoulder buttons, and lets go of the key it showed the player.
    #[cfg(all(feature = "snes", feature = "music"))]
    fn tend_lid_keys(&mut self) {
        let now = self.app.now();
        if self.lid.tick_until.is_some_and(|at| now >= at) {
            self.lid.tick_until = None;
        }
        if let Some((_, until, in_slot)) = self.lid.pulse {
            if now >= until {
                self.lid.pulse = None;
                if !in_slot {
                    self.lid_show_background(0);
                }
            }
        }
        if !self.lid.shut || self.lid.fired {
            return;
        }
        let long = |at: Millis| now.saturating_sub(at) >= LID_HOLD_MS;
        let key = match (self.lid.l, self.lid.r) {
            (Some(l), Some(r)) if long(l.max(r)) => slot_retro::ButtonMask::START,
            (Some(l), None) if long(l) => slot_retro::ButtonMask::L,
            (None, Some(r)) if long(r) => slot_retro::ButtonMask::R,
            _ => return,
        };
        let Some(in_slot) = self.lid_target() else {
            return;
        };
        self.lid.fired = true;
        if self.app.rumble_enabled() {
            self.lid.tick_until = Some(now + LID_TICK_MS);
        }
        self.lid.pulse = Some((key, now + LID_PULSE_MS, in_slot));
        if key == slot_retro::ButtonMask::START {
            self.app.keep_awake_dark(now + LID_AWAKE_MS);
            if let Some(bg) = &mut self.background {
                bg.lid_paused = Some(now);
            }
        }
        if !in_slot {
            self.lid_show_background(key);
        }
    }

    #[cfg(all(feature = "snes", feature = "music"))]
    fn lid_show_background(&mut self, bits: u16) {
        if let Some(bg) = &mut self.background {
            bg.emu.set_input(slot_retro::ButtonMask(bg.keys | bits));
        }
    }

    /// Looks after the disc behind the shelf: its volume, its sleep, its place on the card, and its end.
    #[cfg(feature = "music")]
    fn tend_background(&mut self) {
        if self.app.take_music_hush() {
            // The sleep timer ran out: the disc stops where it is, in the slot or behind the shelf.
            self.stop_background();
            if matches!(self.emu_cart, Some((_, Platform::Music))) {
                if let Some(emu) = &self.emu {
                    emu.quiet();
                }
            }
        }
        let dozing = self.dozing();
        let volume = self.app.output_volume();
        let Some(bg) = &mut self.background else {
            self.app.set_music_strip(None);
            return self.app.set_music_background(false);
        };
        bg.emu.set_volume(volume);
        bg.emu
            .set_speed(if dozing { Speed::Paused } else { Speed::Normal });
        bg.unsaved += 1;
        let (idle, due) = (bg.emu.idle(), bg.unsaved >= BACKGROUND_SAVE_EVERY);
        #[cfg(all(feature = "snes", feature = "music"))]
        let idle = idle
            && bg
                .lid_paused
                .is_none_or(|at| self.app.now().saturating_sub(at) >= LID_AWAKE_MS);
        if idle {
            self.stop_background();
        } else if due {
            self.save_background();
        }
        self.app.set_music_background(self.background.is_some());
        let said = self.background.as_ref().and_then(|b| b.emu.status());
        self.app.set_music_strip(said.as_deref());
    }

    fn act(&mut self, action: Action) {
        // A press that stops the wake-me alarm does nothing else.
        #[cfg(feature = "snes")]
        if self.app.wake_takes(action) {
            self.sync_rumble();
            return;
        }
        #[cfg(all(feature = "snes", feature = "music"))]
        if self.lid_keys(action) {
            return;
        }
        #[cfg(feature = "music")]
        self.background_keys(action);
        if trace() {
            eprintln!("slot: {action:?} in {:?}", self.app.phase());
        }
        let menu_open = self.app.in_game_menu().is_some();
        match action {
            Action::RewindStart if !menu_open => self.rewinding = true,
            Action::RewindStop => self.rewinding = false,
            Action::FfStart if !menu_open => self.fast = true,
            Action::FfStop => self.fast = false,
            _ => {}
        }
        let menu = self.overlaid();
        self.bridge_link(|app| app.apply(action));
        if matches!(
            action,
            Action::VolumeUp | Action::VolumeDown | Action::MuteToggle
        ) {
            if let Some(emu) = &self.emu {
                emu.set_volume(self.app.output_volume());
            }
        }
        if menu || self.overlaid() {
            self.pad.clear();
        } else if self.app.takes_from_the_game(action) {
            if let Action::GbaDown(btn) | Action::GbaUp(btn) = action {
                self.pad.apply(Action::GbaUp(btn));
            }
        } else {
            self.pad.apply(action);
        }
        self.sync_rumble();
    }

    pub fn update(&mut self, dt: f32) {
        #[cfg(feature = "music")]
        self.tend_background();
        #[cfg(all(feature = "snes", feature = "music"))]
        self.tend_lid_keys();
        #[cfg(all(feature = "music", feature = "home"))]
        {
            let now = self.background.as_ref().map(|b| b.stem.clone());
            self.app.set_music_now(now.as_deref());
            let list_open = matches!(self.emu_cart, Some((_, Platform::Music)))
                && self
                    .emu
                    .as_ref()
                    .and_then(|e| e.status())
                    .is_some_and(|s| s.ends_with("\tlist"));
            self.app.set_music_list_open(list_open);
        }
        self.bridge_link(|app| app.update(dt));
        self.sink.hold_open(self.app.headphones());
        if let Some(emu) = &self.emu {
            emu.set_volume(self.app.output_volume());
        }
        if let Some((client_id, transport)) = self.app.take_link_transport() {
            match &self.emu {
                Some(emu) => match self.app.link_player() {
                    Some(player) => emu.begin_cable(player, transport),
                    None => emu.begin_link(client_id, transport),
                },
                None => eprintln!("slot: link: a transport arrived with no core to run it"),
            }
        }
        let mut recoloured = false;
        if let Some(p) = self.app.take_gb_colors() {
            if let Some(emu) = &self.emu {
                for (key, value) in crate::core::palette_options(self.app.core(), p) {
                    emu.set_option(key, value);
                }
                recoloured = true;
            }
        }
        if let Some(on) = self.app.take_colour_correction() {
            if let Some((key, value)) =
                crate::core::colour_option(self.app.core(), self.app.playing_platform(), on)
            {
                if let Some(emu) = &self.emu {
                    emu.set_option(key, value);
                    recoloured = true;
                }
            }
        }
        if let (Some(level), Some(emu)) = (self.app.sunlight(), &self.emu) {
            if self.sunlight_sent != Some(level) {
                emu.set_option(crate::core::SUNLIGHT_OPTION, &level.to_string());
                self.sunlight_sent = Some(level);
            }
        }
        if recoloured && self.held() && !self.app.link_active() {
            if let Some(emu) = &self.emu {
                emu.refresh();
            }
        }
        if let Some((stem, serial)) = self.app.take_link_reload() {
            self.reload_for_link(&stem, serial);
        }
        if self.app.link_active() {
            if self.emu.as_ref().is_some_and(EmuHandle::bios_mismatch) {
                self.bridge_link(|app| app.bios_mismatch());
            } else if self.emu.as_ref().is_some_and(EmuHandle::peer_ended) {
                self.bridge_link(|app| app.peer_ended());
            } else if self.emu.as_ref().is_some_and(EmuHandle::link_lost) {
                self.app.peer_lost();
            }
        }
        self.sink.ring().set_awake(self.app.expects_sound());
        if let Some(sfx) = self.app.take_sfx() {
            self.play_sfx(sfx);
        }
        for cue in self.app.take_print_cues() {
            self.play_print_cue(cue);
        }
        self.sync_core();
        self.sync_reload();
        if !self.has_core() {
            for action in self.gestures.drop_ff_latch() {
                self.act(action);
            }
        }
        let ready = self.emu.as_ref().is_some_and(EmuHandle::has_published);
        if ready && !self.app.game_ready() {
            launch("first frame shown");
        }
        self.app.set_game_ready(ready);
        #[cfg(feature = "music")]
        // A held core makes no sound whatever it last said, so it must not hold the device awake.
        self.app
            .set_music_idle(self.held() || self.emu.as_ref().is_none_or(EmuHandle::idle));
        self.sync_speed();
        self.sync_rewind_hud();
        self.sync_ff_hud();
        self.sync_rumble();
        #[cfg(feature = "snes")]
        self.sync_tilt();
        self.sync_pad();
        let now = self.app.now();
        self.prefetch.browse(self.app.browsed_rom(), now);
    }

    fn sync_rumble(&mut self) {
        // The wake-me alarm is the point of the buzz, so it runs whether or not rumble is turned on.
        #[cfg(feature = "snes")]
        if self.app.wake_motor() {
            return self.rumble(WAKE_STRENGTH);
        }
        #[cfg(all(feature = "snes", feature = "music"))]
        if self.app.rumble_enabled() && self.lid.tick_until.is_some_and(|at| self.app.now() < at) {
            return self.rumble(LID_TICK_STRENGTH);
        }
        let asked = match &self.emu {
            Some(emu) if self.playing() && self.app.rumble_enabled() => emu.rumble().strength(),
            _ => {
                self.pulse = None;
                return self.rumble(0);
            }
        };
        let now = self.app.now();
        let want = match (asked, self.pulse) {
            (0, Some((at, strength))) if now.saturating_sub(at) < RUMBLE_MIN_MS => strength,
            (0, _) => {
                self.pulse = None;
                0
            }
            (asked, Some((at, _))) => {
                self.pulse = Some((at, asked));
                if now.saturating_sub(at) < RUMBLE_MAX_MS {
                    asked
                } else {
                    0
                }
            }
            (asked, None) => {
                self.pulse = Some((now, asked));
                asked
            }
        };
        self.rumble(want);
    }

    fn sync_ff_hud(&mut self) {
        let ff = match (self.actually_fast_forwarding(), self.gestures.ff_latched()) {
            (false, _) => FfState::Off,
            (true, false) => FfState::Held,
            (true, true) => FfState::Latched,
        };
        self.app.set_ff(ff);
    }

    fn sync_rewind_hud(&mut self) {
        let fill = self
            .actually_rewinding()
            .then(|| self.emu.as_ref().map(EmuHandle::rewind_fill))
            .flatten();
        match fill {
            Some(fill) => self.app.show_rewind(fill),
            None => self.app.hide_rewind(),
        }
    }

    fn actually_rewinding(&self) -> bool {
        self.rewinding && self.playing() && self.app.may_rewind()
    }

    fn actually_fast_forwarding(&self) -> bool {
        self.fast && self.playing() && self.app.may_fast_forward()
    }

    fn inserting(&self) -> bool {
        matches!(self.app.phase(), Phase::Inserting { .. })
    }

    fn showing_polaroids(&self) -> bool {
        matches!(self.app.phase(), Phase::Polaroids { .. })
    }

    fn overlaid(&self) -> bool {
        self.showing_polaroids() || self.held()
    }

    fn playing(&self) -> bool {
        matches!(self.app.phase(), Phase::Playing { .. }) && !self.held()
    }

    fn held(&self) -> bool {
        self.app.game_menu_open()
            || self.app.in_game_menu().is_some()
            || self.app.repair_prompt()
            || self.app.shutting_down()
            || self.app.invite_card().is_some()
    }

    fn dozing(&self) -> bool {
        matches!(self.app.phase(), Phase::Doze { .. })
    }

    fn ejecting(&self) -> bool {
        matches!(self.app.phase(), Phase::Ejecting { .. })
    }

    /// A sounding disc plays on through its own going in and coming out.
    fn plays_through(&self) -> bool {
        #[cfg(feature = "music")]
        return self.disc_sounding();
        #[cfg(not(feature = "music"))]
        false
    }

    fn sync_speed(&self) {
        if let Some(emu) = &self.emu {
            emu.set_fast_quarters(u32::from(self.app.ff_speed()));
            emu.set_ff_sound(self.app.ff_sound());
            emu.set_speed(
                if (self.inserting() || self.ejecting()) && self.plays_through() {
                    Speed::Normal
                } else if self.inserting()
                    || self.ejecting()
                    || self.showing_polaroids()
                    || self.dozing()
                    || (self.held() && !self.app.link_active())
                {
                    Speed::Paused
                } else if self.actually_fast_forwarding() {
                    Speed::Fast
                } else {
                    Speed::Normal
                },
            );
            emu.set_rewinding(self.actually_rewinding());
            emu.set_rewind_recording(self.app.records_rewind());
        }
    }

    fn no_core() -> bool {
        std::env::var_os("SLOT_NO_CORE").is_some_and(|v| v != "0")
    }

    fn sync_core(&mut self) {
        if Self::no_core() {
            return;
        }
        let stem = match self.app.phase() {
            Phase::Shelf => {
                self.opening = None;
                #[cfg(feature = "music")]
                if self.park_disc() {
                    return;
                }
                self.emu = None;
                return;
            }
            Phase::Inserting { cart, .. } => cart.clone(),
            _ => return,
        };
        #[cfg(all(feature = "music", feature = "home"))]
        if self.emu.is_none() && self.opening.is_none() {
            self.start_at_chosen_track(&stem);
        }
        #[cfg(feature = "music")]
        if self.emu.is_none() && self.opening.is_none() {
            self.adopt_or_stop_background(&stem);
        }
        if self.emu.is_none() && self.opening.is_none() {
            let (_, serial) = self.app.link_mode(&stem);
            self.spawn_core(&stem, serial);
        }
        if !self.finish_opening() {
            return;
        }
        match self.emu.as_ref().map(EmuHandle::state) {
            Some(CoreState::Loading) => {}
            Some(CoreState::Ready) => {
                if let (true, Some(emu)) = (self.app.palette_live(), &self.emu) {
                    for (key, value) in
                        crate::core::palette_options(self.app.core(), self.app.gb_colors())
                    {
                        emu.set_option(key, value);
                    }
                }
                self.app.on_core_ready()
            }
            Some(CoreState::Failed) | None => {
                self.emu = None;
                self.app.on_core_failed();
            }
        }
    }

    /// The Music menu chose a track: the disc going in is to start there, not where it was left. Its place
    /// on the card is rewritten to say so, which is what a disc going in reads; a disc behind the shelf is
    /// stopped first, so that it does not come back as it was.
    #[cfg(all(feature = "music", feature = "home"))]
    fn start_at_chosen_track(&mut self, stem: &str) {
        let Some(file) = self.app.take_music_start(stem) else {
            return;
        };
        self.stop_background();
        let ring =
            slot_store::StateRing::new(&self.root, Platform::Music, slot_store::Core::Music, stem);
        // Shuffle and repeat stay as the disc had them.
        let old = ring
            .read_resume()
            .ok()
            .flatten()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let kept = |key: &str, or: &str| {
            old.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                .unwrap_or(or)
                .to_string()
        };
        let state = format!(
            "track={file}\npos_ms=0\nshuffle={}\nrepeat={}\npaused=0\n",
            kept("shuffle", "0"),
            kept("repeat", "off"),
        );
        let written = persist::flush(
            &self.root,
            Platform::Music,
            slot_store::Core::Music,
            stem,
            Some(state.as_bytes()),
            None,
        );
        if let Err(e) = written {
            eprintln!("slot: music: start of {stem}: {e}");
        }
    }

    /// A cart is going in. The disc behind the shelf comes back to the slot without a break if it is the one;
    /// otherwise it stops.
    #[cfg(feature = "music")]
    fn adopt_or_stop_background(&mut self, stem: &str) {
        let same = self.background.as_ref().is_some_and(|b| b.stem == stem)
            && self
                .app
                .seated_cart()
                .is_some_and(|c| c.stem == stem && c.platform == Platform::Music);
        if !same {
            return self.stop_background();
        }
        let Some(bg) = self.background.take() else {
            return;
        };
        bg.emu.set_input(slot_retro::ButtonMask(0));
        bg.emu.set_driven(self.driven);
        bg.emu.set_fixed_present(self.fixed_present);
        self.app.set_core(slot_store::Core::Music);
        self.app.set_platform(Platform::Music);
        self.app
            .set_video_mode(crate::video_mode::video_mode_for(&self.root, stem));
        self.app.set_palette_live(false);
        self.app.set_named_core(true);
        self.app.set_resume_unread(false);
        self.app.set_snapshot(Box::new(bg.emu.snapshot()));
        self.emu = Some(bg.emu);
        self.emu_cart = Some((stem.to_owned(), Platform::Music));
        self.launches += 1;
    }

    fn spawn_core(&mut self, stem: &str, serial: &'static str) {
        #[cfg(feature = "music")]
        {
            self.emu_cart = self
                .app
                .seated_cart()
                .filter(|c| c.stem == stem)
                .map(|c| (c.stem.clone(), c.platform));
        }
        let Some((rom, platform)) = self
            .app
            .seated_cart()
            .filter(|c| c.stem == stem)
            .map(|c| (c.rom.clone(), c.platform))
        else {
            return;
        };
        let own = slot_store::core_for_platform(&self.root, stem, platform, self.app.gb_core());
        let core = self
            .app
            .link_core()
            .filter(|c| c.runs(platform))
            .unwrap_or(own);
        let switched = core != own;
        launch(&format!("opening {stem} on {}", core.as_str()));
        self.app.set_core(core);
        self.app.set_platform(platform);
        self.app
            .set_video_mode(crate::video_mode::video_mode_for(&self.root, stem));
        self.app.set_link_loaded(serial);
        let root = self.root.clone();
        let stem = stem.to_owned();
        let clean = self.app.starting_clean() || switched;
        // A disc always comes back where it was left, whatever games are set to do.
        #[cfg(feature = "music")]
        let clean = clean && platform != Platform::Music;
        let player = self.app.link_player();
        let chosen = self.app.gb_colors();
        let colour = self.app.colour_correction_for(platform);
        let join = std::thread::Builder::new()
            .name("slot-open".into())
            .spawn(move || {
                let resume = match clean {
                    true => Ok(None),
                    false => persist::read_resume(&root, platform, core, &stem),
                };
                launch("resume state read");
                let palette = crate::core::palette_for(chosen, platform, &rom, player);
                let mut opened = open_core(&root, core, platform, serial, colour, palette, player);
                crate::core::apply_game_boy_player(&mut *opened.core, core, platform, &rom);
                #[cfg(feature = "snes")]
                crate::core::offer_tilt_sensors(&mut *opened.core, core, platform, &rom);
                launch("core opened");
                let sav = persist::read_sav(&root, platform, &stem);
                launch("save read");
                Loaded {
                    opened,
                    rom,
                    platform,
                    player,
                    palette_live: palette.is_some(),
                    sav,
                    resume,
                    switched,
                }
            })
            .ok();
        self.opening = join.map(|join| Opening { join: Some(join) });
    }

    fn finish_opening(&mut self) -> bool {
        let Some(opening) = &mut self.opening else {
            return true;
        };
        if !opening.join.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        let loaded = opening.join.take().and_then(|j| j.join().ok());
        self.opening = None;
        let Some(loaded) = loaded else {
            return true;
        };
        self.app.set_palette_live(loaded.palette_live);
        self.app.set_named_core(loaded.opened.named);
        let ring = self.sink.ring();
        let sav = self.app.card_read("save", loaded.sav);
        let resume = self.app.card_read("resume", loaded.resume);
        let (sav_unread, resume_unread) = (sav.is_none(), resume.is_none());
        let (core, rom, sav, resume) = (
            loaded.opened.core,
            loaded.rom,
            sav.flatten(),
            resume.flatten(),
        );
        let emu = match loaded.player.filter(|_| loaded.platform == Platform::Gba) {
            Some(p) => EmuHandle::spawn_linked(core, rom, ring, sav, resume, p),
            None => EmuHandle::spawn(core, rom, ring, sav, resume),
        };
        if sav_unread {
            emu.refuse_save_ram();
        }
        if resume_unread || loaded.switched {
            emu.refuse_resume();
        }
        self.app.set_resume_unread(resume_unread || loaded.switched);
        emu.set_volume(self.app.output_volume());
        emu.set_driven(self.driven);
        emu.set_fixed_present(self.fixed_present);
        self.app.set_snapshot(Box::new(emu.snapshot()));
        self.emu = Some(emu);
        self.launches += 1;
        self.sunlight_sent = None;
        true
    }

    fn reload_for_link(&mut self, stem: &str, serial: &'static str) {
        eprintln!("slot: link: loading {stem} again with gpsp_serial={serial}");
        if self.emu.is_some() {
            self.app.flush_resume();
        }
        self.opening = None;
        self.emu = None;
        self.spawn_core(stem, serial);
        self.reloading = true;
    }

    fn sync_reload(&mut self) {
        if !self.reloading || !self.finish_opening() {
            return;
        }
        match self.emu.as_ref().map(EmuHandle::state) {
            Some(CoreState::Loading) => {}
            Some(CoreState::Ready) => {
                self.reloading = false;
                self.app.link_reload_done();
            }
            Some(CoreState::Failed) | None => {
                self.reloading = false;
                self.emu = None;
                self.app.link_reload_failed();
                if let Some((stem, serial)) = self.app.take_link_reload() {
                    self.reload_for_link(&stem, serial);
                }
            }
        }
    }
}

struct Loaded {
    opened: Opened,
    rom: PathBuf,
    platform: Platform,
    player: Option<u8>,
    palette_live: bool,
    sav: std::io::Result<Option<Vec<u8>>>,
    resume: std::io::Result<Option<Vec<u8>>>,
    switched: bool,
}

struct Opening {
    join: Option<JoinHandle<Loaded>>,
}

impl Drop for Opening {
    fn drop(&mut self) {
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub(crate) fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SLOT_TRACE").is_some())
}

fn launch(step: &str) {
    eprintln!("slot: launch: {step} at {:.1} ms", crate::boot_time::ms());
}
