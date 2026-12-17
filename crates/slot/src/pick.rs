//! How Home chooses a game for the time the owner has: the lengths on offer and the choice itself, which
//! knows nothing of the card, only of what each game in the running is.

use crate::marks::Mark;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Length {
    Ten,
    Thirty,
    Hour,
}

impl Length {
    pub fn next(self) -> Length {
        match self {
            Length::Ten => Length::Thirty,
            Length::Thirty => Length::Hour,
            Length::Hour => Length::Ten,
        }
    }

    /// What the Home tile asks.
    pub fn question(self) -> &'static str {
        match self {
            Length::Ten => "Got 10 minutes?",
            Length::Thirty => "Got 30 minutes?",
            Length::Hour => "Got an hour?",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Length::Ten => "10",
            Length::Thirty => "30",
            Length::Hour => "60",
        }
    }

    pub fn from_word(word: &str) -> Option<Length> {
        [Length::Ten, Length::Thirty, Length::Hour]
            .into_iter()
            .find(|l| l.word() == word.trim())
    }
}

/// What the choice needs to know of one game.
#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub mark: Option<Mark>,
    /// The genre from the synopsis file; empty when none is known.
    pub genre: String,
    /// It has a save or some play time.
    pub started: bool,
    /// Its newest save is recent.
    pub recent_save: bool,
}

/// A small random source that a test can seed.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed | 1)
    }

    pub fn roll(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

const QUICK: [&str; 7] = [
    "puzzle", "arcade", "racing", "sport", "pinball", "shoot", "platform",
];
const LONG: [&str; 4] = ["role", "rpg", "strategy", "adventure"];

fn of_kind(genre: &str, kinds: &[&str]) -> bool {
    let genre = genre.to_lowercase();
    genre.trim().is_empty() || kinds.iter().any(|k| genre.contains(k))
}

/// The games a pick may not choose from at all.
pub fn in_the_running(c: &Candidate) -> bool {
    !Mark::leaves_out(c.mark)
}

/// The index of the game chosen for `length`, at random within the preferred group and from any game in the
/// running when that group is empty. `None` when nothing is in the running.
pub fn pick(length: Length, all: &[Candidate], dice: &mut Dice) -> Option<usize> {
    let running: Vec<usize> = (0..all.len())
        .filter(|&i| in_the_running(&all[i]))
        .collect();
    let from = |tier: &dyn Fn(&Candidate) -> bool| -> Vec<usize> {
        running.iter().copied().filter(|&i| tier(&all[i])).collect()
    };
    let playing = |c: &Candidate| c.mark == Some(Mark::Playing);
    let group = match length {
        Length::Ten => from(&|c| of_kind(&c.genre, &QUICK) || (playing(c) && c.recent_save)),
        Length::Hour => {
            let started = from(&|c| c.started && of_kind(&c.genre, &LONG));
            match started.is_empty() {
                true => from(&|c| of_kind(&c.genre, &LONG)),
                false => started,
            }
        }
        // Games being played come up three times as often as the rest.
        Length::Thirty => running
            .iter()
            .flat_map(|&i| std::iter::repeat_n(i, if playing(&all[i]) { 3 } else { 1 }))
            .collect(),
    };
    let group = if group.is_empty() { running } else { group };
    match group.len() {
        0 => None,
        n => Some(group[(dice.roll() % n as u64) as usize]),
    }
}
