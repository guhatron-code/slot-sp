use slot_input::{Action, Btn};
use slot_retro::ButtonMask;
use slot_store::{Controls, GameButton, Modifier};

use super::bind::device_btn;

#[derive(Default)]
pub struct Pad {
    held: Vec<Btn>,
    chorded: Vec<Btn>,
}

impl Pad {
    pub fn apply(&mut self, action: Action) {
        let (list, b, down) = match action {
            Action::GbaDown(b) => (&mut self.held, b, true),
            Action::GbaUp(b) => (&mut self.held, b, false),
            Action::MenuChordDown(b) => (&mut self.chorded, b, true),
            Action::MenuChordUp(b) => (&mut self.chorded, b, false),
            _ => return,
        };
        list.retain(|x| *x != b);
        if down {
            list.push(b);
        }
    }

    pub fn mask(&self, controls: &Controls) -> ButtonMask {
        let bits = GameButton::ALL
            .into_iter()
            .filter(|g| {
                controls.game(*g).is_some_and(|binding| {
                    let b = device_btn(binding.button);
                    match binding.modifier {
                        None => self.held.contains(&b),
                        Some(Modifier::Menu) => self.chorded.contains(&b),
                        Some(Modifier::Select | Modifier::Button(_)) => false,
                    }
                })
            })
            .fold(0, |bits, g| bits | bit(g));
        ButtonMask(bits)
    }

    /// The mask for a SNES game, whose core takes X and Y as buttons of their own. They come from the Turbo A
    /// and Turbo B bindings, and while those are unbound, from the physical X and Y buttons, unless another game button has taken that key.
    #[cfg(feature = "snes")]
    pub fn snes_mask(&self, controls: &Controls) -> ButtonMask {
        let mut mask = self.mask(controls);
        for (turbo, physical, bit) in [
            (GameButton::TurboA, Btn::X, ButtonMask::X),
            (GameButton::TurboB, Btn::Y, ButtonMask::Y),
        ] {
            let taken = GameButton::ALL.into_iter().any(|g| {
                controls
                    .game(g)
                    .is_some_and(|b| b.modifier.is_none() && device_btn(b.button) == physical)
            });
            if controls.game(turbo).is_none() && !taken && self.held.contains(&physical) {
                mask.0 |= bit;
            }
        }
        mask
    }

    /// The held buttons as they are, whatever the game bindings say: the Music player's keys are its own.
    #[cfg(feature = "music")]
    pub fn raw_mask(&self) -> ButtonMask {
        let bits = [
            (Btn::Up, ButtonMask::UP),
            (Btn::Down, ButtonMask::DOWN),
            (Btn::Left, ButtonMask::LEFT),
            (Btn::Right, ButtonMask::RIGHT),
            (Btn::A, ButtonMask::A),
            (Btn::B, ButtonMask::B),
            (Btn::X, ButtonMask::X),
            (Btn::Y, ButtonMask::Y),
            (Btn::L1, ButtonMask::L),
            (Btn::R1, ButtonMask::R),
            (Btn::Start, ButtonMask::START),
            (Btn::Select, ButtonMask::SELECT),
        ]
        .into_iter()
        .filter(|(b, _)| self.held.contains(b))
        .fold(0, |bits, (_, bit)| bits | bit);
        ButtonMask(bits)
    }

    pub fn clear(&mut self) {
        self.held.clear();
        self.chorded.clear();
    }
}

fn bit(g: GameButton) -> u16 {
    match g {
        GameButton::Up => ButtonMask::UP,
        GameButton::Down => ButtonMask::DOWN,
        GameButton::Left => ButtonMask::LEFT,
        GameButton::Right => ButtonMask::RIGHT,
        GameButton::A => ButtonMask::A,
        GameButton::B => ButtonMask::B,
        GameButton::Select => ButtonMask::SELECT,
        GameButton::Start => ButtonMask::START,
        GameButton::L => ButtonMask::L,
        GameButton::R => ButtonMask::R,
        GameButton::TurboA => ButtonMask::X,
        GameButton::TurboB => ButtonMask::Y,
    }
}
