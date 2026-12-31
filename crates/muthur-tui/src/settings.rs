//! What was chosen in the interface, kept between runs in a file of its own
//! (`interface.toml`, beside the settings the user writes). The names and
//! choices are those of the desktop edition's settings tab.

use crate::graphics::{CursorShape, Typeface};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// How the screen is divided, in percent of its width and height, as the
/// desktop edition's layout settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shares {
    pub left: u16,
    pub right: u16,
    pub bottom: u16,
    /// Width of the file manager in the bottom panels.
    pub files: u16,
}

impl Default for Shares {
    fn default() -> Self {
        LAYOUTS[0].shares
    }
}

impl Shares {
    /// The limits of the desktop edition's sliders.
    pub fn clamped(self) -> Shares {
        Shares {
            left: self.left.clamp(14, 32),
            right: self.right.clamp(14, 32),
            bottom: self.bottom.clamp(24, 50),
            files: self.files.clamp(25, 65),
        }
    }
}

pub struct LayoutPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub shares: Shares,
}

const fn shares(left: u16, right: u16, bottom: u16, files: u16) -> Shares {
    Shares {
        left,
        right,
        bottom,
        files,
    }
}

/// The layout presets of the desktop edition.
pub const LAYOUTS: [LayoutPreset; 5] = [
    LayoutPreset {
        id: "command",
        label: "COMMAND",
        shares: shares(22, 22, 35, 43),
    },
    LayoutPreset {
        id: "focus",
        label: "FOCUS",
        shares: shares(16, 18, 28, 36),
    },
    LayoutPreset {
        id: "wide",
        label: "WIDE",
        shares: shares(19, 16, 32, 30),
    },
    LayoutPreset {
        id: "simulation",
        label: "SIM",
        shares: shares(20, 24, 42, 46),
    },
    LayoutPreset {
        id: "cinema",
        label: "CINEMA",
        shares: shares(14, 14, 24, 34),
    },
];

/// The start sequences of the desktop edition.
pub const BOOTS: [(&str, &str, &str); 4] = [
    ("core", "CORE WAKE", "the MUTHUR start sequence"),
    ("bios", "CMOS SETUP", "a blue setup utility"),
    ("crt", "GPU MONITOR", "a green recorder terminal"),
    ("silent", "SILENT", "a short handoff"),
];

/// A size of letters and a cursor for the shells.
pub struct Profile {
    pub id: &'static str,
    pub label: &'static str,
    /// Height of the letters in pixels on an ordinary screen.
    pub letter: u8,
    pub cursor: CursorShape,
    pub description: &'static str,
}

/// The terminal profiles of the desktop edition.
pub const PROFILES: [Profile; 6] = [
    Profile {
        id: "ops",
        label: "OPS",
        letter: 15,
        cursor: CursorShape::Block,
        description: "dense everyday shell",
    },
    Profile {
        id: "bios",
        label: "BIOS",
        letter: 16,
        cursor: CursorShape::Block,
        description: "fat old setup terminal",
    },
    Profile {
        id: "cmos",
        label: "CMOS FULL",
        letter: 17,
        cursor: CursorShape::Block,
        description: "full setup utility scale",
    },
    Profile {
        id: "matrix",
        label: "MATRIX",
        letter: 14,
        cursor: CursorShape::Underline,
        description: "fast green monitor",
    },
    Profile {
        id: "plain",
        label: "PLAIN",
        letter: 15,
        cursor: CursorShape::Bar,
        description: "calmer readable terminal",
    },
    Profile {
        id: "daily",
        label: "DAILY",
        letter: 16,
        cursor: CursorShape::Bar,
        description: "quiet readable daily-driver mode",
    },
];

/// A whole look at once: theme, typeface, layout, start sequence, profile,
/// and the two modes.
pub struct Loadout {
    pub label: &'static str,
    pub description: &'static str,
    pub theme: &'static str,
    pub typeface: &'static str,
    pub layout: &'static str,
    pub boot: &'static str,
    pub profile: &'static str,
    pub cinematic: bool,
    pub performance: bool,
}

const fn loadout(
    label: &'static str,
    description: &'static str,
    names: [&'static str; 5],
    cinematic: bool,
    performance: bool,
) -> Loadout {
    Loadout {
        label,
        description,
        theme: names[0],
        typeface: names[1],
        layout: names[2],
        boot: names[3],
        profile: names[4],
        cinematic,
        performance,
    }
}

/// The loadouts of the desktop edition.
pub const LOADOUTS: [Loadout; 8] = [
    loadout(
        "MUTHUR CORE",
        "classic green cockpit workstation",
        ["mother", "sharetech", "command", "core", "ops"],
        false,
        false,
    ),
    loadout(
        "CMOS BLUE",
        "old setup utility, chunky and readable",
        ["bios", "bios", "wide", "bios", "cmos"],
        false,
        false,
    ),
    loadout(
        "RECORDER CRT",
        "green monitor, heavy on scan lines",
        ["crt", "sharetech", "simulation", "crt", "matrix"],
        true,
        false,
    ),
    loadout(
        "SURVIVAL FIELD",
        "offline knowledge and a rugged look",
        ["field", "rajdhani", "command", "core", "daily"],
        false,
        false,
    ),
    loadout(
        "HAZMAT LOCK",
        "high-warning dystopia mode",
        ["hazmat", "orbitron", "focus", "crt", "ops"],
        true,
        false,
    ),
    loadout(
        "MEDBAY CALM",
        "quiet readable emergency station",
        ["medbay", "rajdhani", "wide", "silent", "daily"],
        false,
        true,
    ),
    loadout(
        "ANALOG BAY",
        "older hardware relay board",
        ["amber", "bios", "command", "bios", "bios"],
        false,
        false,
    ),
    loadout(
        "DEEP WATCH",
        "blue long-shift surveillance console",
        ["deepsea", "orbitron", "cinema", "core", "plain"],
        true,
        false,
    ),
];

/// The layouts of the on-screen keyboard, as the desktop edition names them.
pub const KEYBOARD_LAYOUTS: [&str; 14] = [
    "en-US",
    "en-GB",
    "en-DVORAK",
    "en-COLEMAK",
    "de-DE",
    "fr-FR",
    "es-ES",
    "it-IT",
    "pt-BR",
    "sv-SE",
    "da-DK",
    "nl-BE",
    "hu-HU",
    "tr-TR-Q",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub label: String,
    pub url: String,
}

/// Colours of the user's own, in place of a theme's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnColours {
    pub enabled: bool,
    pub accent: String,
    pub background: String,
    pub text: String,
    pub danger: String,
}

impl Default for OwnColours {
    fn default() -> Self {
        OwnColours {
            enabled: false,
            accent: "#00ff41".into(),
            background: "#05080d".into(),
            text: "#aacfd1".into(),
            danger: "#ff3b53".into(),
        }
    }
}

/// Everything the interface keeps. A file that lacks a setting, or has one
/// that is not known, gets the default for it: an old or damaged file never
/// stops the interface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub typeface: String,
    /// A preset of [`LAYOUTS`], or `custom` for `shares` as they are.
    pub layout: String,
    pub shares: Shares,
    pub boot: String,
    pub profile: String,
    pub keyboard_layout: String,
    /// `terminal`, or `gaming`: W A S D on the panel send the arrow keys.
    pub keyboard_preset: String,
    /// No glow, no lines, no motion.
    pub performance: bool,
    pub cinematic: bool,
    /// Open the tabs of the last run again at start.
    pub restore_tabs: bool,
    pub show_hidden: bool,
    /// The file manager as a list instead of a grid of icons.
    pub file_list: bool,
    pub own_colours: OwnColours,
    pub notes: Vec<Note>,
    pub bookmarks: Vec<Bookmark>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "mother".into(),
            typeface: Typeface::default().id().into(),
            layout: LAYOUTS[0].id.into(),
            shares: LAYOUTS[0].shares,
            boot: "core".into(),
            profile: "ops".into(),
            keyboard_layout: "en-US".into(),
            keyboard_preset: "terminal".into(),
            performance: false,
            cinematic: false,
            restore_tabs: true,
            show_hidden: false,
            file_list: false,
            own_colours: OwnColours::default(),
            notes: Vec::new(),
            bookmarks: vec![
                Bookmark {
                    label: "SEARCH".into(),
                    url: "https://lite.duckduckgo.com/lite/".into(),
                },
                Bookmark {
                    label: "WIKI".into(),
                    url: "https://en.wikipedia.org/wiki/Main_Page".into(),
                },
                Bookmark {
                    label: "LOCAL DOCS".into(),
                    url: "muthur://manual".into(),
                },
            ],
        }
    }
}

/// The most notes and bookmarks that are kept, as in the desktop edition.
pub const MOST_NOTES: usize = 20;
pub const MOST_BOOKMARKS: usize = 8;

impl Settings {
    /// What the file says, with the defaults for everything it does not say
    /// or says wrongly. No file, or one that cannot be read, is the defaults.
    pub fn load(path: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Settings::default();
        };
        Settings::parse(&text)
    }

    pub fn parse(text: &str) -> Settings {
        // Setting by setting, so that one wrong value costs only itself.
        let Ok(table) = text.parse::<toml::Table>() else {
            return Settings::default();
        };
        let mut kept = toml::Table::new();
        let defaults = toml::Table::try_from(Settings::default()).unwrap_or_default();
        for (name, value) in table {
            let mut one = defaults.clone();
            one.insert(name.clone(), value.clone());
            if one.try_into::<Settings>().is_ok() {
                kept.insert(name, value);
            }
        }
        let mut settings: Settings = kept.try_into().unwrap_or_default();
        settings.tidy();
        settings
    }

    /// Replaces what names nothing by its default, and keeps numbers and
    /// lists within their limits.
    fn tidy(&mut self) {
        let defaults = Settings::default();
        if crate::theme::theme_by_id(&self.theme).is_none() {
            self.theme = defaults.theme;
        }
        if Typeface::by_id(&self.typeface).is_none() {
            self.typeface = defaults.typeface;
        }
        if self.layout != "custom" && !LAYOUTS.iter().any(|preset| preset.id == self.layout) {
            self.layout = defaults.layout;
        }
        if let Some(preset) = LAYOUTS.iter().find(|preset| preset.id == self.layout) {
            self.shares = preset.shares;
        }
        self.shares = self.shares.clamped();
        if !BOOTS.iter().any(|(id, ..)| *id == self.boot) {
            self.boot = defaults.boot;
        }
        if !PROFILES.iter().any(|profile| profile.id == self.profile) {
            self.profile = defaults.profile;
        }
        if !KEYBOARD_LAYOUTS.contains(&self.keyboard_layout.as_str()) {
            self.keyboard_layout = defaults.keyboard_layout;
        }
        if !matches!(self.keyboard_preset.as_str(), "terminal" | "gaming") {
            self.keyboard_preset = defaults.keyboard_preset;
        }
        self.notes.truncate(MOST_NOTES);
        self.bookmarks.truncate(MOST_BOOKMARKS);
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        let text = toml::to_string(self).map_err(|error| error.to_string())?;
        let text = format!("# Written by MUTHUR's interface.\n{text}");
        std::fs::write(path, text).map_err(|error| error.to_string())
    }

    pub fn typeface(&self) -> Typeface {
        Typeface::by_id(&self.typeface).unwrap_or_default()
    }

    pub fn profile(&self) -> &'static Profile {
        PROFILES
            .iter()
            .find(|profile| profile.id == self.profile)
            .unwrap_or(&PROFILES[0])
    }
}

/// `#rrggbb` as a colour.
pub fn colour(text: &str) -> Option<crate::theme::Rgb> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let part = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(crate::theme::Rgb(part(0)?, part(2)?, part(4)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_being_saved_and_read_again() {
        let folder = std::env::temp_dir().join(format!("muthur-settings-{}", std::process::id()));
        let path = folder.join("deep").join("interface.toml");
        let mut settings = Settings {
            theme: "amber".into(),
            typeface: "orbitron".into(),
            layout: "custom".into(),
            shares: shares(18, 25, 40, 50),
            performance: true,
            restore_tabs: false,
            ..Settings::default()
        };
        settings.notes.push(Note {
            text: "check the \"pump\"".into(),
            done: true,
        });
        settings.save(&path).expect("the folder is made");
        assert_eq!(Settings::load(&path), settings);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_file_from_before_and_a_damaged_one_give_what_they_can() {
        // The first versions wrote only the theme.
        let old = Settings::parse("# Written by muthur shell.\ntheme = \"cryo\"\n");
        assert_eq!(old.theme, "cryo");
        assert_eq!(old.shares, LAYOUTS[0].shares);

        let damaged = Settings::parse(
            "theme = \"nope\"\ntypeface = 7\nprofile = \"matrix\"\nperformance = \"yes\"\n\
             keyboard_layout = \"xx\"\nboot = \"crt\"\n",
        );
        let defaults = Settings::default();
        assert_eq!(damaged.theme, defaults.theme);
        assert_eq!(damaged.typeface, defaults.typeface);
        assert_eq!(damaged.profile, "matrix");
        assert!(!damaged.performance);
        assert_eq!(damaged.keyboard_layout, "en-US");
        assert_eq!(damaged.boot, "crt");

        assert_eq!(Settings::parse("not = [toml"), defaults);
        assert_eq!(Settings::load(Path::new("/nonexistent/x.toml")), defaults);
    }

    #[test]
    fn a_preset_decides_the_shares_and_own_shares_stay_within_the_sliders() {
        let preset = Settings::parse("layout = \"cinema\"\n[shares]\nleft = 30\n");
        assert_eq!(preset.shares, shares(14, 14, 24, 34));
        let own = Settings::parse(
            "layout = \"custom\"\n[shares]\nleft = 3\nright = 90\nbottom = 30\nfiles = 70\n",
        );
        assert_eq!(own.shares, shares(14, 32, 30, 65));
    }

    #[test]
    fn colours_are_read_from_their_hex_names() {
        assert_eq!(colour("#00ff41"), Some(crate::theme::Rgb(0, 255, 65)));
        assert_eq!(colour("#05080D"), Some(crate::theme::Rgb(5, 8, 13)));
        for wrong in ["00ff41", "#00ff4", "#00ff4g", "#00ff411", "#ééé"] {
            assert_eq!(colour(wrong), None, "{wrong}");
        }
    }
}
