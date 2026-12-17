//! The Music player: a core written here rather than loaded, so a disc plays through the same path a game
//! does. A disc is a folder of audio files; the picture is the now-playing screen.

use std::fs::File;
use std::path::{Path, PathBuf};

use slot_retro::{AvInfo, ButtonMask, CoreError, RetroCore};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey};
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use crate::music_level::Leveller;
use crate::music_lyrics::Lyrics;

/// Where measured loudness is kept between plays, set by the app once the card is known.
static LEVEL_CACHE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Tells the player where to keep what it learns of each file's loudness.
pub fn set_level_cache(dir: Option<PathBuf>) {
    if let Ok(mut held) = LEVEL_CACHE.lock() {
        *held = dir;
    }
}

fn level_cache() -> Option<PathBuf> {
    LEVEL_CACHE.lock().ok().and_then(|d| d.clone())
}

/// The panel the picture is drawn for, set by the app before a disc goes in.
static PANEL_W: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(720);
static PANEL_H: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(480);

/// Tells the player the panel's size, so its picture is the panel's shape and fills it.
pub fn set_panel(panel: (u32, u32)) {
    use std::sync::atomic::Ordering::Relaxed;
    PANEL_W.store(panel.0, Relaxed);
    PANEL_H.store(panel.1, Relaxed);
}

/// The picture's size: the panel's own pixels, halved while a side is over 800.
pub fn picture_size() -> (u32, u32) {
    use std::sync::atomic::Ordering::Relaxed;
    let (mut w, mut h) = (PANEL_W.load(Relaxed), PANEL_H.load(Relaxed));
    while w > 800 || h > 800 {
        w /= 2;
        h /= 2;
    }
    (w.max(320), h.max(240))
}
/// What the core hands the mixer, whatever rate the file is in.
pub const OUT_RATE: u32 = 48_000;
const FPS: u32 = 60;
const FRAMES_PER_RUN: usize = (OUT_RATE / FPS) as usize;
const SEEK_MS: u64 = 10_000;
/// Previous restarts the track once this much of it has played.
const RESTART_AFTER_MS: u64 = 3_000;
/// A cover bigger than this a side is not decoded.
const MAX_COVER_SIDE: u32 = 4096;
const MAX_COVER_BYTES: usize = 24 << 20;
/// How many tracks are opened looking for embedded art before giving up.
const ART_PROBES: usize = 5;
/// The visualiser's bars, spread evenly by pitch from the bass to the top of the treble.
pub const BANDS: usize = 12;
const BAND_LOW_HZ: f32 = 60.0;
const BAND_HIGH_HZ: f32 = 12_000.0;
/// How much of a bar is left a frame after its band falls silent.
const BAND_FALL: f32 = 0.86;
/// The quietest sound a bar still shows, in decibels below full scale.
const BAND_FLOOR_DB: f32 = 54.0;

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Repeat {
    #[default]
    Off,
    Disc,
    Track,
}

impl Repeat {
    fn next(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::Disc,
            Repeat::Disc => Repeat::Track,
            Repeat::Track => Repeat::Off,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::Disc => "disc",
            Repeat::Track => "track",
        }
    }

    fn parse(s: &str) -> Repeat {
        match s {
            "disc" => Repeat::Disc,
            "track" => Repeat::Track,
            _ => Repeat::Off,
        }
    }
}

struct Playing {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    rate: u32,
    time_base: Option<symphonia::core::units::TimeBase>,
    /// Source frames handed on so far, for the clock.
    played: u64,
    total_ms: Option<u64>,
    title: String,
    artist: String,
    /// Decoded stereo frames not yet resampled out.
    ahead: Vec<[f32; 2]>,
    at: usize,
    /// Where between `ahead[at]` and the next frame the next output frame falls.
    phase: f64,
    ended: bool,
    level: Leveller,
    lyrics: Option<Lyrics>,
}

/// The gain, in decibels, a file's own tags ask for.
fn gain_tag(rev: &MetadataRevision) -> Option<f32> {
    rev.tags().iter().find_map(|t| {
        let named = |name: &str| t.key.eq_ignore_ascii_case(name);
        match t.std_key {
            Some(StandardTagKey::ReplayGainTrackGain) => {
                crate::music_level::parse_gain_db(&t.value.to_string())
            }
            _ if named("R128_TRACK_GAIN") => crate::music_level::r128_gain_db(&t.value.to_string()),
            _ => None,
        }
    })
}

fn tag(rev: &MetadataRevision, key: StandardTagKey) -> Option<String> {
    rev.tags()
        .iter()
        .find(|t| t.std_key == Some(key))
        .map(|t| t.value.to_string())
        .filter(|s| !s.trim().is_empty())
}

/// A file's title and artist tags, without getting it ready to play.
pub fn read_tags(path: &Path) -> (Option<String>, Option<String>) {
    let Ok(file) = File::open(path) else {
        return (None, None);
    };
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let Ok(mut probed) = symphonia::default::get_probe().format(
        &hint,
        stream,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    ) else {
        return (None, None);
    };
    let (mut title, mut artist) = (None, None);
    let mut read = |rev: &MetadataRevision| {
        title = title
            .take()
            .or_else(|| tag(rev, StandardTagKey::TrackTitle));
        artist = artist.take().or_else(|| tag(rev, StandardTagKey::Artist));
    };
    if let Some(rev) = probed.format.metadata().current() {
        read(rev);
    }
    if let Some(meta) = probed.metadata.get() {
        if let Some(rev) = meta.current() {
            read(rev);
        }
    }
    (title, artist)
}

struct Opened {
    playing: Playing,
    art: Option<Vec<u8>>,
}

fn open(path: &Path, cache: Option<&Path>) -> Result<Opened, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map(|m| m.len()).unwrap_or(0) == 0 {
        return Err("empty file".into());
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no audio track")?;
    let rate = track
        .codec_params
        .sample_rate
        .filter(|r| *r > 0)
        .ok_or("no sample rate")?;
    let total_ms = track
        .codec_params
        .n_frames
        .map(|n| n.saturating_mul(1000) / rate as u64);
    let track_id = track.id;
    let time_base = track.codec_params.time_base;
    let decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;

    let (mut title, mut artist, mut art, mut gain) = (None, None, None, None);
    let mut read = |rev: &MetadataRevision| {
        title = title
            .take()
            .or_else(|| tag(rev, StandardTagKey::TrackTitle));
        artist = artist.take().or_else(|| tag(rev, StandardTagKey::Artist));
        gain = gain.or_else(|| gain_tag(rev));
        if art.is_none() {
            art = rev
                .visuals()
                .iter()
                .find(|v| !v.data.is_empty() && v.data.len() <= MAX_COVER_BYTES)
                .map(|v| v.data.to_vec());
        }
    };
    if let Some(rev) = format.metadata().current() {
        read(rev);
    }
    if let Some(meta) = probed.metadata.get() {
        if let Some(rev) = meta.current() {
            read(rev);
        }
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Opened {
        playing: Playing {
            format,
            decoder,
            track_id,
            rate,
            time_base,
            played: 0,
            total_ms,
            title: title.unwrap_or(stem),
            artist: artist.unwrap_or_default(),
            ahead: Vec::new(),
            at: 0,
            phase: 0.0,
            ended: false,
            level: Leveller::new(path, gain, cache),
            lyrics: Lyrics::beside(path),
        },
        art,
    })
}

impl Playing {
    /// Decodes until at least two frames lie ahead, or the track ends.
    fn top_up(&mut self) {
        // `at` may have stepped past what is buffered, as it does for a file far above the output rate.
        while !self.ended && self.ahead.len() < self.at + 2 {
            let spent = self.at.min(self.ahead.len());
            if spent > 0 {
                self.ahead.drain(..spent);
                self.at -= spent;
            }
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => {
                    self.ended = true;
                    break;
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(d) => d,
                Err(DecodeError::DecodeError(_)) | Err(DecodeError::IoError(_)) => continue,
                Err(_) => {
                    self.ended = true;
                    break;
                }
            };
            let spec = *decoded.spec();
            let channels = spec.channels.count().max(1);
            let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            samples.copy_interleaved_ref(decoded);
            for frame in samples.samples().chunks_exact(channels) {
                let l = frame[0];
                let r = if channels > 1 { frame[1] } else { l };
                self.ahead.push([l, r]);
            }
        }
    }

    /// The next output frame at `OUT_RATE`, or `None` once the track has run out.
    fn next_frame(&mut self) -> Option<[f32; 2]> {
        self.top_up();
        let a = *self.ahead.get(self.at)?;
        let b = self.ahead.get(self.at + 1).copied().unwrap_or(a);
        let t = self.phase as f32;
        let out = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        self.phase += self.rate as f64 / OUT_RATE as f64;
        let whole = self.phase.floor();
        self.phase -= whole;
        self.at += whole as usize;
        self.played += whole as u64;
        Some(out)
    }

    fn position_ms(&self) -> u64 {
        self.played.saturating_mul(1000) / self.rate as u64
    }

    fn seek_ms(&mut self, ms: u64) {
        let ms = match self.total_ms {
            Some(total) => ms.min(total.saturating_sub(500)),
            None => ms,
        };
        let to = SeekTo::Time {
            time: Time::from(ms as f64 / 1000.0),
            track_id: Some(self.track_id),
        };
        if let Ok(landed) = self.format.seek(SeekMode::Coarse, to) {
            self.decoder.reset();
            self.ahead.clear();
            self.at = 0;
            self.phase = 0.0;
            self.ended = false;
            self.played = match self.time_base {
                Some(base) => {
                    let at = base.calc_time(landed.actual_ts);
                    ((at.seconds as f64 + at.frac) * self.rate as f64) as u64
                }
                None => ms * self.rate as u64 / 1000,
            };
        }
    }
}

/// The picture bytes of a disc's cover: `cover.*` or `folder.*`, else the art in the first track that
/// carries any.
pub fn cover_bytes(disc: &Path) -> Option<Vec<u8>> {
    if let Some(file) = slot_store::music::cover_file(disc) {
        if let Ok(bytes) = std::fs::read(file) {
            return Some(bytes);
        }
    }
    slot_store::music::tracks(disc)
        .iter()
        .take(ART_PROBES)
        .find_map(|t| open(t, None).ok()?.art)
}

fn side_of(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut d = jpeg_decoder::Decoder::new(bytes);
        d.read_info().ok()?;
        let info = d.info()?;
        return Some((u32::from(info.width), u32::from(info.height)));
    }
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG") {
        let be = |at: usize| {
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        return Some((be(16), be(20)));
    }
    None
}

/// The cover cut square at `side` pixels, or `None` when it is not a picture slot will take.
pub fn cover_square(bytes: &[u8], side: u32) -> Option<Vec<u8>> {
    let (w, h) = side_of(bytes)?;
    if w == 0 || h == 0 || w > MAX_COVER_SIDE || h > MAX_COVER_SIDE {
        return None;
    }
    let (rgba, w, h) = match bytes.starts_with(&[0xFF, 0xD8]) {
        true => jpeg_rgba(bytes, side)?,
        false => slot_ui::decode_png_bytes(bytes)?,
    };
    slot_ui::cover_from_rgba(&rgba, w, h, side, side)
}

/// A JPEG decoded at the smallest size its coding offers that still covers `side`, which is many times
/// quicker than decoding a store-sized cover whole.
fn jpeg_rgba(bytes: &[u8], side: u32) -> Option<(Vec<u8>, u32, u32)> {
    let mut d = jpeg_decoder::Decoder::new(bytes);
    d.read_info().ok()?;
    let want = side.min(u32::from(u16::MAX)) as u16;
    let (w, h) = d.scale(want, want).ok()?;
    let pixels = d.decode().ok()?;
    let n = usize::from(w) * usize::from(h);
    let mut rgba = vec![255u8; n * 4];
    match d.info()?.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 if pixels.len() >= n * 3 => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].copy_from_slice(&pixels[i * 3..i * 3 + 3]);
            }
        }
        jpeg_decoder::PixelFormat::L8 if pixels.len() >= n => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].fill(pixels[i]);
            }
        }
        _ => return None,
    }
    Some((rgba, u32::from(w), u32::from(h)))
}

pub struct MusicCore {
    disc: PathBuf,
    name: String,
    tracks: Vec<PathBuf>,
    /// The order tracks play in: straight through, or shuffled.
    order: Vec<usize>,
    at: usize,
    playing: Option<Playing>,
    paused: bool,
    finished: bool,
    shuffle: bool,
    repeat: Repeat,
    list: Option<usize>,
    /// Tracks lined up to play next, before the disc's own order carries on.
    queue: std::collections::VecDeque<usize>,
    /// The place in the order the disc was at when the queue began, to go back to after it.
    after_queue: Option<usize>,
    held: u16,
    seed: u64,
    cover: Option<Vec<u8>>,
    audio: Vec<i16>,
    /// The picture's size in pixels, and how many pixels one unit of the layout is.
    w: u32,
    h: u32,
    s: f32,
    video: Vec<u8>,
    drawn: Option<Drawn>,
    /// How loud each band of the visualiser is, from 0 to 1.
    levels: [f32; BANDS],
    /// Whether this player levels the volume, besides the setting the menu has.
    levelling: bool,
    /// Where the loudness it measures is kept.
    level_cache: Option<PathBuf>,
}

#[derive(PartialEq, Clone)]
struct Drawn {
    track: usize,
    second: u64,
    paused: bool,
    finished: bool,
    shuffle: bool,
    repeat: Repeat,
    list: Option<usize>,
    queue: Vec<usize>,
    /// How many lines of the lyrics have begun, when the track has any.
    lyric: Option<usize>,
}

impl Default for MusicCore {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicCore {
    pub fn new() -> MusicCore {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        let (w, h) = picture_size();
        MusicCore {
            w,
            h,
            s: (w as f32 / 320.0).min(h as f32 / 240.0),
            disc: PathBuf::new(),
            name: String::new(),
            tracks: Vec::new(),
            order: Vec::new(),
            at: 0,
            playing: None,
            paused: false,
            finished: false,
            shuffle: false,
            repeat: Repeat::Off,
            list: None,
            queue: std::collections::VecDeque::new(),
            after_queue: None,
            held: 0,
            seed: seed | 1,
            cover: None,
            audio: Vec::new(),
            video: vec![0; (w * h * 4) as usize],
            drawn: None,
            levels: [0.0; BANDS],
            levelling: true,
            level_cache: level_cache(),
        }
    }

    /// Turns this player's volume levelling on or off, besides the menu's setting.
    pub fn set_levelling(&mut self, on: bool) {
        self.levelling = on;
    }

    /// Where this player keeps each file's measured loudness.
    pub fn set_level_cache(&mut self, dir: Option<PathBuf>) {
        self.level_cache = dir;
    }

    fn open_track(&self, path: &Path) -> Result<Opened, String> {
        open(path, self.level_cache.as_deref())
    }

    /// The line of lyrics being sung and the one after it, when the track has lyrics.
    pub fn lyric_lines(&self) -> Option<(Option<String>, Option<String>)> {
        let p = self.playing.as_ref()?;
        let (now, next) = p.lyrics.as_ref()?.at(p.position_ms());
        Some((now.map(str::to_string), next.map(str::to_string)))
    }

    pub fn track(&self) -> usize {
        self.order.get(self.at).copied().unwrap_or(0)
    }

    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    pub fn position_ms(&self) -> u64 {
        self.playing.as_ref().map_or(0, Playing::position_ms)
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    /// The tracks lined up to play next, soonest first.
    pub fn queued(&self) -> Vec<usize> {
        self.queue.iter().copied().collect()
    }

    pub fn list_open(&self) -> bool {
        self.list.is_some()
    }

    pub fn title(&self) -> &str {
        self.playing.as_ref().map_or("", |p| p.title.as_str())
    }

    pub fn has_cover(&self) -> bool {
        self.cover.is_some()
    }

    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed | 1;
    }

    /// Sound is coming out: a track is open and neither paused nor past the end of the disc.
    pub fn sounding(&self) -> bool {
        self.playing.is_some() && !self.paused && !self.finished
    }

    fn random(&mut self) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed
    }

    /// Opens the track at place `at` in the order, or the next one after it that will open.
    fn open_from(&mut self, at: usize, step: isize) -> bool {
        self.open_within(at, step, true)
    }

    /// Opens the track at place `at`, or failing that the next along; `wrap` lets the search run round the
    /// end of the disc.
    fn open_within(&mut self, at: usize, step: isize, wrap: bool) -> bool {
        let n = self.order.len();
        for k in 0..n {
            let raw = at as isize + step * k as isize;
            if !wrap && !(0..n as isize).contains(&raw) {
                break;
            }
            let place = raw.rem_euclid(n as isize) as usize;
            let path = &self.tracks[self.order[place]];
            match self.open_track(path) {
                Ok(opened) => {
                    self.at = place;
                    self.playing = Some(opened.playing);
                    return true;
                }
                Err(e) => eprintln!("slot: music: {}: {e}", path.display()),
            }
        }
        self.playing = None;
        false
    }

    fn play_track(&mut self, track: usize) {
        if let Some(place) = self.order.iter().position(|t| *t == track) {
            self.finished = false;
            self.paused = false;
            self.open_from(place, 1);
        }
    }

    fn next(&mut self, by_hand: bool) {
        // A track lined up to play next comes before whatever the disc's order holds.
        while let Some(track) = self.queue.pop_front() {
            let place = self.order.iter().position(|t| *t == track);
            let from = self.after_queue.unwrap_or(self.at);
            let opened = place.is_some_and(|place| match self.open_track(&self.tracks[track]) {
                Ok(opened) => {
                    self.after_queue = Some(from);
                    self.at = place;
                    self.playing = Some(opened.playing);
                    true
                }
                Err(e) => {
                    eprintln!("slot: music: {}: {e}", self.tracks[track].display());
                    false
                }
            });
            if opened {
                self.wake_from_the_end();
                return;
            }
        }
        // With the queue played out, the disc carries on from where it was when the queue began.
        if let Some(was) = self.after_queue.take() {
            self.at = was.min(self.order.len().saturating_sub(1));
        }
        if self.repeat == Repeat::Track && !by_hand {
            self.open_from(self.at, 1);
            return;
        }
        let last = self.at + 1 >= self.order.len();
        if self.repeat == Repeat::Off && !by_hand {
            // The disc ends at its last track that will play, not back at its first.
            if last || !self.open_within(self.at + 1, 1, false) {
                self.finished = true;
                self.paused = true;
            }
            return;
        }
        self.wake_from_the_end();
        let to = if last { 0 } else { self.at + 1 };
        self.open_from(to, 1);
    }

    /// A key that moves about the disc after it has ended starts it playing again.
    fn wake_from_the_end(&mut self) {
        if std::mem::take(&mut self.finished) {
            self.paused = false;
        }
    }

    fn previous(&mut self) {
        self.wake_from_the_end();
        if self.position_ms() > RESTART_AFTER_MS || self.at == 0 {
            self.open_from(self.at, 1);
        } else {
            self.open_from(self.at - 1, -1);
        }
    }

    fn set_shuffle(&mut self, on: bool) {
        let current = self.track();
        self.shuffle = on;
        let mut rest: Vec<usize> = (0..self.tracks.len()).filter(|t| *t != current).collect();
        if on {
            for i in (1..rest.len()).rev() {
                let j = (self.random() % (i as u64 + 1)) as usize;
                rest.swap(i, j);
            }
            self.order = std::iter::once(current).chain(rest).collect();
            self.at = 0;
        } else {
            self.order = (0..self.tracks.len()).collect();
            self.at = current;
        }
    }

    fn seek_by(&mut self, forward: bool) {
        if let Some(p) = self.playing.as_mut() {
            let now = p.position_ms();
            p.seek_ms(match forward {
                true => now + SEEK_MS,
                false => now.saturating_sub(SEEK_MS),
            });
            self.wake_from_the_end();
        }
    }

    fn press(&mut self, pressed: u16) {
        let on = |bit: u16| pressed & bit != 0;
        if on(ButtonMask::L) {
            self.previous();
        }
        if on(ButtonMask::R) {
            self.next(true);
        }
        if on(ButtonMask::X) {
            match self.list {
                // In the track list X lines a track up to play next, or takes it out of the line again.
                Some(cursor) => match self.queue.iter().position(|t| *t == cursor) {
                    Some(at) => {
                        self.queue.remove(at);
                    }
                    None => self.queue.push_back(cursor),
                },
                None => self.set_shuffle(!self.shuffle),
            }
        }
        if on(ButtonMask::Y) {
            self.repeat = self.repeat.next();
        }
        match self.list {
            Some(cursor) => {
                let n = self.tracks.len();
                if on(ButtonMask::UP) {
                    self.list = Some((cursor + n - 1) % n);
                }
                if on(ButtonMask::DOWN) {
                    self.list = Some((cursor + 1) % n);
                }
                if on(ButtonMask::A) {
                    self.play_track(cursor);
                    self.list = None;
                }
                if on(ButtonMask::B) {
                    self.list = None;
                }
            }
            None => {
                if on(ButtonMask::UP) || on(ButtonMask::DOWN) {
                    self.list = Some(self.track());
                }
                if on(ButtonMask::LEFT) {
                    self.seek_by(false);
                }
                if on(ButtonMask::RIGHT) {
                    self.seek_by(true);
                }
                if on(ButtonMask::A) || on(ButtonMask::START) {
                    if self.finished {
                        self.finished = false;
                        self.paused = false;
                        self.open_from(0, 1);
                    } else {
                        self.paused = !self.paused;
                    }
                }
            }
        }
    }

    fn fill_audio(&mut self) {
        self.audio.clear();
        let mut made = 0;
        // Tracks tried in a row that gave no sound: a disc of nothing but those must not spin for ever.
        let mut dry = 0;
        let level = self.levelling && crate::music_level::on();
        while made < FRAMES_PER_RUN && self.sounding() {
            let frame = self.playing.as_mut().and_then(|p| {
                let frame = p.next_frame()?;
                Some(if level { p.level.apply(frame) } else { frame })
            });
            match frame {
                Some([l, r]) => {
                    let to_i16 = |s: f32| (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                    self.audio.extend([to_i16(l), to_i16(r)]);
                    made += 1;
                    dry = 0;
                }
                None if dry > self.order.len() => {
                    self.finished = true;
                    self.paused = true;
                }
                None => {
                    dry += 1;
                    self.next(false);
                }
            }
        }
        self.audio.resize(FRAMES_PER_RUN * 2, 0);
        self.listen();
    }

    /// Measures each band of the frame just made (a Goertzel filter a band) and lets the bars fall slowly.
    fn listen(&mut self) {
        let n = FRAMES_PER_RUN;
        for (band, level) in self.levels.iter_mut().enumerate() {
            let t = band as f32 / (BANDS - 1) as f32;
            let hz = BAND_LOW_HZ * (BAND_HIGH_HZ / BAND_LOW_HZ).powf(t);
            let coeff = 2.0 * (std::f32::consts::TAU * hz / OUT_RATE as f32).cos();
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for frame in self.audio.chunks_exact(2) {
                let x = (frame[0] as f32 + frame[1] as f32) / 65536.0;
                let s0 = x + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
            let loud = power.sqrt() / (n as f32 / 2.0);
            let db = 20.0 * (loud + 1e-6).log10();
            let now = ((db + BAND_FLOOR_DB) / BAND_FLOOR_DB).clamp(0.0, 1.0);
            *level = now.max(*level * BAND_FALL);
            if *level < 0.01 {
                *level = 0.0;
            }
        }
    }

    /// The visualiser's bars, bass first, each from 0 to 1.
    pub fn levels(&self) -> &[f32; BANDS] {
        &self.levels
    }

    fn state_text(&self) -> String {
        let file = self
            .tracks
            .get(self.track())
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!(
            "track={file}\npos_ms={}\nshuffle={}\nrepeat={}\npaused={}\n",
            self.position_ms(),
            u8::from(self.shuffle),
            self.repeat.key(),
            u8::from(self.paused && !self.finished),
        )
    }
}

impl RetroCore for MusicCore {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        let tracks = slot_store::music::tracks(rom);
        if tracks.is_empty() {
            return Err(CoreError::Load(format!("no tracks in {}", rom.display())));
        }
        self.disc = rom.to_path_buf();
        let named = match slot_store::music::is_playlist(rom) {
            true => rom.file_stem(),
            false => rom.file_name(),
        };
        self.name = named
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.queue.clear();
        self.after_queue = None;
        self.order = (0..tracks.len()).collect();
        self.tracks = tracks;
        self.at = 0;
        self.paused = false;
        self.finished = false;
        self.list = None;
        self.drawn = None;
        if !self.open_from(0, 1) {
            return Err(CoreError::Load(format!(
                "no track in {} would play",
                rom.display()
            )));
        }
        let side = self.lay().cover_px;
        // The shelf's small cover, when it has been made, is far quicker to read than the disc's own.
        let cached = slot_store::music::cached_cover_of(rom)
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|png| slot_ui::cover_bytes(&png, side, side));
        self.cover = cached.or_else(|| cover_bytes(rom).and_then(|b| cover_square(&b, side)));
        Ok(())
    }

    fn run_frame(&mut self, input: ButtonMask) {
        let pressed = input.0 & !self.held;
        self.held = input.0;
        if pressed != 0 && !self.tracks.is_empty() {
            self.press(pressed);
        }
        self.fill_audio();
        self.draw();
    }

    fn reset(&mut self) {
        self.finished = false;
        self.paused = false;
        if !self.order.is_empty() {
            self.open_from(0, 1);
        }
    }

    fn video_size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    fn takes_xy(&self) -> bool {
        true
    }

    fn idle(&self) -> bool {
        !self.sounding()
    }

    fn quiet(&mut self) {
        self.paused = true;
    }

    fn status(&self) -> Option<String> {
        self.playing
            .as_ref()
            // A third field says the track list is open, when B is the player's own.
            .map(|p| match self.list {
                Some(_) => format!("{}\t{}\tlist", p.title, p.artist),
                None => format!("{}\t{}", p.title, p.artist),
            })
    }

    fn video_xrgb8888(&self) -> &[u8] {
        &self.video
    }

    fn take_audio(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.audio)
    }

    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        Ok(self.state_text().into_bytes())
    }

    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        let text = std::str::from_utf8(data).map_err(|e| CoreError::State(e.to_string()))?;
        let value = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        };
        let file = value("track").ok_or_else(|| CoreError::State("no track".into()))?;
        let Some(track) = self
            .tracks
            .iter()
            .position(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == file))
        else {
            return Ok(());
        };
        self.repeat = Repeat::parse(value("repeat").unwrap_or(""));
        self.order = (0..self.tracks.len()).collect();
        self.at = track;
        self.shuffle = false;
        self.finished = false;
        if !self.open_from(track, 1) {
            return Err(CoreError::State("the track would not open".into()));
        }
        if self.track() == track {
            let ms = value("pos_ms").and_then(|v| v.parse().ok()).unwrap_or(0);
            if let Some(p) = self.playing.as_mut() {
                p.seek_ms(ms);
            }
        }
        if value("shuffle") == Some("1") {
            self.set_shuffle(true);
        }
        self.paused = value("paused") == Some("1");
        Ok(())
    }

    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }

    fn load_save_ram(&mut self, _data: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }

    fn av_info(&self) -> AvInfo {
        AvInfo {
            fps: FPS as f64,
            sample_rate: OUT_RATE as f64,
        }
    }
}

mod ink {
    pub const GROUND: [u8; 3] = [0x0D, 0x0F, 0x16];
    pub const PANEL: [u8; 3] = [0x1D, 0x1E, 0x25];
    pub const BRIGHT: [u8; 3] = [0xF6, 0xF4, 0xEF];
    pub const DIM: [u8; 3] = [0xB2, 0xB2, 0xBC];
    pub const FAINT: [u8; 3] = [0x86, 0x87, 0x92];
    /// The row in hand, and the empty track of the bars and of the progress line.
    pub const BAR: [u8; 3] = [0x2A, 0x2B, 0x34];
    pub const LIT: [u8; 3] = [0xF6, 0xF4, 0xEF];
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A box in layout units: the page is 240 units high on a 4:3 or wider panel, and at least 320 wide.
type Box4 = (f32, f32, f32, f32);

/// A box of layout units as whole pixels, cut to a picture `w` by `h`.
fn pixels(s: f32, w: u32, h: u32, (x, y, bw, bh): Box4) -> (u32, u32, u32, u32) {
    let at = |v: f32, most: u32| ((v * s).round().max(0.0) as u32).min(most);
    let (x0, y0) = (at(x, w), at(y, h));
    let (x1, y1) = (at(x + bw, w), at(y + bh, h));
    (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

struct Page {
    w: u32,
    h: u32,
    s: f32,
    rgba: Vec<u8>,
}

impl Page {
    fn rect(&mut self, r: Box4, c: [u8; 3]) {
        let (x, y, w, h) = pixels(self.s, self.w, self.h, r);
        for yy in y..y + h {
            for xx in x..x + w {
                let i = ((yy * self.w + xx) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }

    /// A box with its corners cut round, `radius` pixels at most.
    fn rect_round(&mut self, r: Box4, radius: u32, c: [u8; 3]) {
        let (x, y, w, h) = pixels(self.s, self.w, self.h, r);
        let k = radius.min(w / 2).min(h / 2) as f32;
        for yy in 0..h {
            for xx in 0..w {
                let (dx, dy) = (
                    (k - xx as f32 - 0.5).max(xx as f32 + 0.5 - (w as f32 - k)),
                    (k - yy as f32 - 0.5).max(yy as f32 + 0.5 - (h as f32 - k)),
                );
                if dx > 0.0 && dy > 0.0 && dx * dx + dy * dy > k * k {
                    continue;
                }
                let i = (((y + yy) * self.w + x + xx) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }

    /// How wide a line of type is, in layout units, at a size in units.
    fn width(&self, text: &str, px: f32) -> f32 {
        let Some(font) = slot_ui::text::label_font() else {
            return 0.0;
        };
        let px = px * self.s;
        let layout = slot_ui::text::fit(font, text, f32::MAX, 1, px, px);
        let line = layout.lines.first().map_or("", String::as_str);
        slot_ui::text::line_width(font, line, layout.px, layout.tracking) / self.s
    }

    /// One line of type in a box, on a flat ground, set left, right or centred.
    fn line(&mut self, text: &str, r: Box4, px: f32, set: Set, c: [u8; 3], ground: [u8; 3]) {
        let Some(font) = slot_ui::text::label_font() else {
            return;
        };
        let (x, y, w, h) = pixels(self.s, self.w, self.h, r);
        if text.is_empty() || w == 0 || h == 0 {
            return;
        }
        let px = px * self.s;
        let layout = slot_ui::text::fit(font, text, w as f32, 1, px, (px * 0.6).max(8.0));
        let mut tile: Vec<u8> = [ground[0], ground[1], ground[2], 255].repeat((w * h) as usize);
        let width = layout.lines.first().map_or(0.0, |l| {
            slot_ui::text::line_width(font, l, layout.px, layout.tracking)
        });
        match set {
            Set::Left => slot_ui::text::draw_left(&mut tile, w, h, &layout, 0.0, c),
            Set::Right => {
                slot_ui::text::draw_left(&mut tile, w, h, &layout, (w as f32 - width).max(0.0), c)
            }
        }
        for yy in 0..h {
            let from = (yy * w * 4) as usize;
            let to = (((y + yy) * self.w + x) * 4) as usize;
            self.rgba[to..to + (w * 4) as usize]
                .copy_from_slice(&tile[from..from + (w * 4) as usize]);
        }
    }
}

impl Page {
    /// Type that wraps over up to `lines` lines inside a box, set left on a flat ground.
    fn block(&mut self, text: &str, r: Box4, px: f32, lines: usize, c: [u8; 3], ground: [u8; 3]) {
        let Some(font) = slot_ui::text::label_font() else {
            return;
        };
        let (x, y, w, h) = pixels(self.s, self.w, self.h, r);
        if text.is_empty() || w == 0 || h == 0 {
            return;
        }
        let px = px * self.s;
        let layout = slot_ui::text::fit_box(
            font,
            text,
            w as f32,
            h as f32,
            lines,
            px,
            (px * 0.7).max(8.0),
        );
        let mut tile: Vec<u8> = [ground[0], ground[1], ground[2], 255].repeat((w * h) as usize);
        slot_ui::text::draw_left(&mut tile, w, h, &layout, 0.0, c);
        for yy in 0..h {
            let from = (yy * w * 4) as usize;
            let to = (((y + yy) * self.w + x) * 4) as usize;
            self.rgba[to..to + (w * 4) as usize]
                .copy_from_slice(&tile[from..from + (w * 4) as usize]);
        }
    }
}

#[derive(Copy, Clone)]
enum Set {
    Left,
    Right,
}

/// Where things sit on the playing screen, in layout units, for this picture's shape.
struct Lay {
    uw: f32,
    cover: f32,
    cover_px: u32,
    cx: f32,
    cy: f32,
    /// The column of type beside the cover.
    tx: f32,
    tw: f32,
    /// The visualiser: its foot level with the cover's.
    bars: Box4,
    /// The top of the progress line.
    line_y: f32,
}

/// The margin round the playing screen.
const EDGE: f32 = 12.0;
/// The strip along the foot of the picture that the app's own bar and hints cover.
const RESERVED: f32 = 16.0;
/// The track list: where its rows start, how high each is, and its side margin.
const LIST_TOP: f32 = 36.0;
const ROW: f32 = 17.0;
const LIST_EDGE: f32 = 5.0;
/// How tall the bars stand, in units, and the roundest any corner is, in pixels.
const BARS_H: f32 = 40.0;
const CORNER: u32 = 4;

/// A file's name as the list prints it, with the number the file begins with taken off.
fn bare_name(stem: &str) -> &str {
    let rest = stem.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = stem.len() - rest.len();
    if !(1..=3).contains(&digits) {
        return stem;
    }
    let name = rest.trim_start_matches([' ', '-', '.', '_', ')']);
    if name.len() == rest.len() || name.is_empty() {
        return stem;
    }
    name
}

impl MusicCore {
    fn lay(&self) -> Lay {
        let (uw, uh) = (self.w as f32 / self.s, self.h as f32 / self.s);
        let cover = (uh - 96.0).min(uw * 0.42).floor();
        let (cx, cy) = (EDGE, EDGE + (uh - 240.0) / 3.0);
        let tx = cx + cover + EDGE;
        let tw = uw - tx - EDGE;
        Lay {
            uw,
            cover,
            cover_px: (cover * self.s).round() as u32,
            cx,
            cy,
            tx,
            tw,
            bars: (tx, cy + cover - BARS_H, tw, BARS_H),
            line_y: cy + cover + 17.0,
        }
    }

    /// How many lines of the lyrics have begun, when the playing track has lyrics.
    fn lyric_place(&self) -> Option<usize> {
        let p = self.playing.as_ref()?;
        Some(p.lyrics.as_ref()?.begun(p.position_ms()))
    }

    fn list_rows(&self) -> usize {
        (((self.h as f32 / self.s) - RESERVED - LIST_TOP) / ROW)
            .floor()
            .max(1.0) as usize
    }

    fn draw(&mut self) {
        let now = Drawn {
            track: self.track(),
            second: self.position_ms() / 1000,
            paused: self.paused,
            finished: self.finished,
            shuffle: self.shuffle,
            repeat: self.repeat,
            list: self.list,
            queue: self.queue.iter().copied().collect(),
            lyric: self.lyric_place(),
        };
        if self.drawn.as_ref() == Some(&now) {
            self.draw_bars();
            return;
        }
        let mut page = Page {
            w: self.w,
            h: self.h,
            s: self.s,
            rgba: [ink::GROUND[0], ink::GROUND[1], ink::GROUND[2], 255]
                .repeat((self.w * self.h) as usize),
        };
        match self.list {
            Some(cursor) => self.draw_list(&mut page, cursor),
            None => self.draw_playing(&mut page),
        }
        // The status bar and what the buttons do; the app lays the battery and the clock over its ends.
        let hints: &[(&str, &str)] = match self.list {
            Some(_) => &[("A", "Play"), ("X", "Play next"), ("B", "Back")],
            None if self.paused => &[
                ("A", "Play"),
                ("L R", "Track"),
                ("Up", "Tracks"),
                ("B", "Back"),
            ],
            None => &[
                ("A", "Pause"),
                ("L R", "Track"),
                ("Up", "Tracks"),
                ("B", "Back"),
            ],
        };
        crate::bar::paint(&mut page.rgba, self.w, self.h, hints);
        for (px, out) in page
            .rgba
            .chunks_exact(4)
            .zip(self.video.chunks_exact_mut(4))
        {
            out.copy_from_slice(&[px[2], px[1], px[0], 0]);
        }
        self.drawn = Some(now);
        self.draw_bars();
    }

    fn draw_playing(&self, page: &mut Page) {
        let l = self.lay();
        let side = l.cover_px;
        let (px, py, _, _) = pixels(self.s, self.w, self.h, (l.cx, l.cy, 0.0, 0.0));
        match self
            .cover
            .as_ref()
            .filter(|c| c.len() == (side * side * 4) as usize)
        {
            Some(cover) => {
                let cols = side.min(self.w.saturating_sub(px)) as usize * 4;
                for y in 0..side.min(self.h.saturating_sub(py)) {
                    let from = (y * side * 4) as usize;
                    let to = (((py + y) * self.w + px) * 4) as usize;
                    page.rgba[to..to + cols].copy_from_slice(&cover[from..from + cols]);
                }
            }
            None => {
                page.rect((l.cx, l.cy, l.cover, l.cover), ink::PANEL);
                // A bare disc: a ring with a hole, where the cover would be.
                let mid = side as f32 / 2.0;
                let (hole, rim) = (side as f32 * 0.085, side as f32 * 0.385);
                for y in 0..side.min(self.h.saturating_sub(py)) {
                    for x in 0..side.min(self.w.saturating_sub(px)) {
                        let d = ((x as f32 + 0.5 - mid).powi(2) + (y as f32 + 0.5 - mid).powi(2))
                            .sqrt();
                        if (hole..rim).contains(&d) {
                            let i = (((py + y) * self.w + px + x) * 4) as usize;
                            page.rgba[i..i + 3].copy_from_slice(&ink::BAR);
                        }
                    }
                }
            }
        }
        let (title, artist) = self
            .playing
            .as_ref()
            .map_or(("", ""), |p| (p.title.as_str(), p.artist.as_str()));
        let status = match (self.finished, self.paused) {
            (true, _) => Some("End of disc"),
            (false, true) => Some("Paused"),
            (false, false) => None,
        };
        let place = format!("{} of {}", self.track() + 1, self.tracks.len());
        page.line(
            status.unwrap_or(&place),
            (l.tx, l.cy + 5.0, l.tw, 10.0),
            7.0,
            Set::Left,
            if status.is_some() {
                ink::BRIGHT
            } else {
                ink::FAINT
            },
            ink::GROUND,
        );
        page.line(
            title,
            (l.tx, l.cy + 16.0, l.tw, 20.0),
            15.0,
            Set::Left,
            ink::BRIGHT,
            ink::GROUND,
        );
        page.line(
            artist,
            (l.tx, l.cy + 39.0, l.tw, 12.0),
            8.5,
            Set::Left,
            ink::DIM,
            ink::GROUND,
        );
        page.line(
            &self.name,
            (l.tx, l.cy + 52.0, l.tw, 11.0),
            7.5,
            Set::Left,
            ink::FAINT,
            ink::GROUND,
        );

        if let Some((now, next)) = self.lyric_lines() {
            // Beneath the album's name, in the place the bars would stand: the cover and the type above
            // it keep their places.
            let top = l.cy + 70.0;
            let room = (l.cy + l.cover - top).max(20.0);
            let (big, small) = (room * 0.55, room * 0.4);
            if let Some(now) = now {
                page.block(
                    &now,
                    (l.tx, top, l.tw, big),
                    11.0,
                    2,
                    ink::BRIGHT,
                    ink::GROUND,
                );
            }
            if let Some(next) = next {
                let at = top + big + room * 0.05;
                page.block(
                    &next,
                    (l.tx, at, l.tw, small),
                    8.5,
                    2,
                    ink::DIM,
                    ink::GROUND,
                );
            }
        }

        let (bx, by, bw) = (EDGE, l.line_y, l.uw - 2.0 * EDGE);
        let pos = self.position_ms();
        let total = self.playing.as_ref().and_then(|p| p.total_ms);
        page.rect((bx, by, bw, 2.0), ink::BAR);
        if let Some(total) = total.filter(|t| *t > 0) {
            let lit = bw * pos.min(total) as f32 / total as f32;
            page.rect((bx, by, lit, 2.0), ink::LIT);
        }
        page.line(
            &clock(pos),
            (bx, by + 8.0, 80.0, 11.0),
            7.5,
            Set::Left,
            ink::DIM,
            ink::GROUND,
        );
        if let Some(total) = total {
            page.line(
                &clock(total),
                (bx + bw - 80.0, by + 8.0, 80.0, 11.0),
                7.5,
                Set::Right,
                ink::DIM,
                ink::GROUND,
            );
        }

        let y = by + 29.0;
        let repeat = match self.repeat {
            Repeat::Off => "Off",
            Repeat::Disc => "Disc",
            Repeat::Track => "Track",
        };
        let shuffle = if self.shuffle { "On" } else { "Off" };
        for (x, name, value) in [(EDGE, "Shuffle", shuffle), (70.0, "Repeat", repeat)] {
            let name_box = (x, y, 60.0, 10.0);
            page.line(name, name_box, 7.0, Set::Left, ink::FAINT, ink::GROUND);
            let after = x + page.width(name, 7.0) + 4.0;
            let value_box = (after, y, 60.0, 10.0);
            page.line(value, value_box, 7.0, Set::Left, ink::BRIGHT, ink::GROUND);
        }
    }

    /// The visualiser, painted straight onto the picture each frame: nothing else is redrawn for it.
    fn draw_bars(&mut self) {
        // A track with lyrics gives the bars' place to them.
        if self.list.is_some() || self.lyric_place().is_some() {
            return;
        }
        let (x0, y0, w, h) = pixels(self.s, self.w, self.h, self.lay().bars);
        let gap = ((3.0 * self.s).round() as u32).max(1);
        let bands = BANDS as u32;
        if w < bands * (gap + 1) || h == 0 {
            return;
        }
        // The bars share the width out whole, so the last one ends where the column does.
        let at = |i: u32| x0 + i * (w + gap) / bands;
        let floor = (self.s.round() as u32).max(1);
        for (band, level) in self.levels.iter().enumerate() {
            let lit = (level * h as f32).round() as u32;
            let (x, end) = (at(band as u32), at(band as u32 + 1) - gap);
            for y in 0..h {
                let c = match h - y <= lit.max(floor) {
                    true if lit > 0 => ink::LIT,
                    true => ink::BAR,
                    false => ink::GROUND,
                };
                let row = (((y0 + y) * self.w + x) * 4) as usize;
                for px in self.video[row..row + ((end - x) * 4) as usize].chunks_exact_mut(4) {
                    px.copy_from_slice(&[c[2], c[1], c[0], 0]);
                }
            }
        }
    }

    fn draw_list(&self, page: &mut Page, cursor: usize) {
        let uw = self.w as f32 / self.s;
        let artist = self.playing.as_ref().map_or("", |p| p.artist.as_str());
        page.line(
            artist,
            (10.0, 6.0, uw - 20.0, 10.0),
            7.0,
            Set::Left,
            ink::FAINT,
            ink::GROUND,
        );
        page.line(
            &self.name,
            (10.0, 15.0, uw - 20.0, 15.0),
            11.0,
            Set::Left,
            ink::BRIGHT,
            ink::GROUND,
        );
        let n = self.tracks.len();
        let rows = self.list_rows();
        let first = cursor.saturating_sub(rows / 2).min(n.saturating_sub(rows));
        let playing = self.track();
        for (row, track) in (first..n).take(rows).enumerate() {
            let y = LIST_TOP + row as f32 * ROW;
            let held = track == cursor;
            let ground = if held { ink::BAR } else { ink::GROUND };
            if held {
                page.rect_round((LIST_EDGE, y, uw - 2.0 * LIST_EDGE, ROW), CORNER, ground);
            }
            let stem = self.tracks[track]
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = format!("{:02}  {}", track + 1, bare_name(&stem));
            let c = if held { ink::BRIGHT } else { ink::DIM };
            let queued = self.queue.iter().position(|t| *t == track);
            let label = match (track == playing, queued) {
                (true, _) => Some(("Playing".to_string(), ink::BRIGHT)),
                (false, Some(0)) => Some(("Next".to_string(), ink::FAINT)),
                (false, Some(place)) => Some((format!("+{}", place + 1), ink::FAINT)),
                (false, None) => None,
            };
            let room = if label.is_some() { 80.0 } else { 22.0 };
            page.line(
                &name,
                (11.0, y + 1.0, uw - room - 11.0, ROW - 2.0),
                8.5,
                Set::Left,
                c,
                ground,
            );
            if let Some((text, colour)) = label {
                page.line(
                    &text,
                    (uw - LIST_EDGE - 6.0 - 60.0, y + 1.0, 60.0, ROW - 2.0),
                    7.0,
                    Set::Right,
                    colour,
                    ground,
                );
            }
        }
    }
}
