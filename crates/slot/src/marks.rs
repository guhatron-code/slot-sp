//! Which games are being played, finished or put aside, kept in a small file on the card for the list view
//! and for the pick Home makes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::Platform;

pub const FILE: &str = "Config/marks.txt";

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Mark {
    Playing,
    Finished,
    Shelved,
}

impl Mark {
    pub fn name(self) -> &'static str {
        match self {
            Mark::Playing => "Playing",
            Mark::Finished => "Finished",
            Mark::Shelved => "Shelved",
        }
    }

    fn parse(text: &str) -> Option<Mark> {
        [Mark::Playing, Mark::Finished, Mark::Shelved]
            .into_iter()
            .find(|m| m.name() == text)
    }

    /// The mark after this one when a button is pressed: none, Playing, Finished, Shelved, and round again.
    pub fn cycle(now: Option<Mark>) -> Option<Mark> {
        match now {
            None => Some(Mark::Playing),
            Some(Mark::Playing) => Some(Mark::Finished),
            Some(Mark::Finished) => Some(Mark::Shelved),
            Some(Mark::Shelved) => None,
        }
    }

    /// A finished or shelved game is not one to be picked for the owner.
    pub fn leaves_out(this: Option<Mark>) -> bool {
        matches!(this, Some(Mark::Finished | Mark::Shelved))
    }
}

#[derive(Default)]
pub struct Marks {
    path: Option<PathBuf>,
    marks: HashMap<String, Mark>,
}

fn key(platform: Platform, stem: &str) -> String {
    format!("{}/{stem}", platform.dir_name())
}

impl Marks {
    /// Reads the card's marks; a missing or broken file is an empty one, and a line that does not read is
    /// passed over.
    pub fn load(root: &Path) -> Marks {
        let path = root.join(FILE);
        let text = std::fs::read(&path).unwrap_or_default();
        let marks = String::from_utf8_lossy(&text)
            .lines()
            .filter_map(|line| {
                let (key, name) = line.rsplit_once('\t')?;
                (!key.is_empty()).then_some(())?;
                Some((key.to_string(), Mark::parse(name.trim())?))
            })
            .collect();
        Marks {
            path: Some(path),
            marks,
        }
    }

    pub fn get(&self, platform: Platform, stem: &str) -> Option<Mark> {
        self.marks.get(&key(platform, stem)).copied()
    }

    /// Sets or clears a game's mark and writes the file at once.
    pub fn set(&mut self, platform: Platform, stem: &str, mark: Option<Mark>) {
        match mark {
            Some(m) => self.marks.insert(key(platform, stem), m),
            None => self.marks.remove(&key(platform, stem)),
        };
        self.write();
    }

    /// Moves a game's mark on to the next and returns it.
    pub fn cycle(&mut self, platform: Platform, stem: &str) -> Option<Mark> {
        let next = Mark::cycle(self.get(platform, stem));
        self.set(platform, stem, next);
        next
    }

    /// A game that has just been saved for the first time and has no mark is being played.
    pub fn saved(&mut self, platform: Platform, stem: &str) {
        if self.get(platform, stem).is_none() {
            self.set(platform, stem, Some(Mark::Playing));
        }
    }

    fn write(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let mut lines: Vec<String> = self
            .marks
            .iter()
            .map(|(k, m)| format!("{k}\t{}\n", m.name()))
            .collect();
        lines.sort();
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| slot_store::atomic_write(path, lines.concat().as_bytes()));
        if let Err(e) = written {
            eprintln!("slot: marks: {e}");
        }
    }
}
