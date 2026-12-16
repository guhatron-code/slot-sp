use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Platform {
    #[default]
    Gba,
    Gb,
    Gbc,
    Gbav,
    #[cfg(feature = "nds")]
    Nds,
    #[cfg(feature = "snes")]
    Snes,
    #[cfg(feature = "music")]
    Music,
}

impl Platform {
    #[cfg(not(any(feature = "nds", feature = "snes", feature = "music")))]
    pub const ALL: [Platform; 4] = [Platform::Gba, Platform::Gbav, Platform::Gbc, Platform::Gb];
    #[cfg(feature = "nds")]
    pub const ALL: [Platform; 5] = [
        Platform::Nds,
        Platform::Gba,
        Platform::Gbav,
        Platform::Gbc,
        Platform::Gb,
    ];
    #[cfg(all(feature = "snes", not(feature = "music")))]
    pub const ALL: [Platform; 5] = [
        Platform::Gba,
        Platform::Gbav,
        Platform::Gbc,
        Platform::Gb,
        Platform::Snes,
    ];
    #[cfg(all(feature = "music", not(feature = "snes")))]
    pub const ALL: [Platform; 5] = [
        Platform::Gba,
        Platform::Gbav,
        Platform::Gbc,
        Platform::Gb,
        Platform::Music,
    ];
    #[cfg(all(feature = "music", feature = "snes"))]
    pub const ALL: [Platform; 6] = [
        Platform::Gba,
        Platform::Gbav,
        Platform::Gbc,
        Platform::Gb,
        Platform::Snes,
        Platform::Music,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Platform::Gba => "Game Boy Advance",
            Platform::Gb => "Game Boy",
            Platform::Gbc => "Game Boy Color",
            Platform::Gbav => "Game Boy Advance Video",
            #[cfg(feature = "nds")]
            Platform::Nds => "Nintendo DS",
            #[cfg(feature = "snes")]
            Platform::Snes => "Super Nintendo",
            #[cfg(feature = "music")]
            Platform::Music => "Music",
        }
    }

    pub fn dir_name(self) -> &'static str {
        match self {
            Platform::Gba => "GBA",
            Platform::Gb => "GB",
            Platform::Gbc => "GBC",
            Platform::Gbav => "GBAV",
            #[cfg(feature = "nds")]
            Platform::Nds => "NDS",
            #[cfg(feature = "snes")]
            Platform::Snes => "SNES",
            #[cfg(feature = "music")]
            Platform::Music => "Music",
        }
    }

    pub fn hardware(self) -> Platform {
        match self {
            Platform::Gbav => Platform::Gba,
            p => p,
        }
    }

    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Platform::Gba | Platform::Gbav => &["gba"],
            Platform::Gb | Platform::Gbc => &["gb", "gbc"],
            #[cfg(feature = "nds")]
            Platform::Nds => &["nds"],
            #[cfg(feature = "snes")]
            Platform::Snes => &["sfc", "smc"],
            #[cfg(feature = "music")]
            Platform::Music => &crate::music::EXTENSIONS,
        }
    }

    pub fn picture(self) -> (u32, u32) {
        match self {
            Platform::Gba | Platform::Gbav => (240, 160),
            Platform::Gb | Platform::Gbc => (160, 144),
            #[cfg(feature = "nds")]
            Platform::Nds => (256, 192),
            #[cfg(feature = "snes")]
            Platform::Snes => (256, 224),
            #[cfg(feature = "music")]
            Platform::Music => (320, 240),
        }
    }

    pub fn accepts(self, path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                self.extensions()
                    .iter()
                    .any(|k| ext.eq_ignore_ascii_case(k))
            })
    }
}
