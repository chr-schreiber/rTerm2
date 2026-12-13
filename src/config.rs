use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use crate::clipboard::Osc52;
use crate::crt::CrtConfig;
use crate::effects::EffectsConfig;
use crate::nibbles::NibblesConfig;
use crate::screensaver::ScreensaverConfig;

/// Konfiguration aus `~/.config/rterm2/config.toml`. Alle Felder sind optional.
///
/// ```toml
/// theme = "Dracula"            # eingebautes Schema, Datei in ~/.config/rterm2/themes/ oder Pfad
/// shell = "/usr/bin/fish"
///
/// [font]
/// path = "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf"
/// size = 14.0
///
/// [keybindings]                # ersetzt die Standard-Kürzel der genannten Aktionen
/// split_right = "super+d"
/// focus_left = ["ctrl+shift+h", "alt+left"]
/// close_pane = "none"          # abschalten
/// ```
#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct Config {
    pub font: FontConfig,
    /// Name eines Schemas oder Pfad zu einer .itermcolors-Datei
    pub theme: Option<String>,
    pub shell: Option<String>,
    pub padding: u32,
    /// "auto" (GPU, sonst CPU), "gpu" oder "cpu"
    pub renderer: String,
    /// Aktion → ein Kürzel oder eine Liste von Kürzeln
    pub keybindings: HashMap<String, OneOrMany>,
    /// CRT-Filter (Röhrenmonitor-Optik)
    pub crt: CrtConfig,
    /// Tipp-Effekte wie TEXTREME (Wackeln, Blitz, Funken, fliegende Zeichen)
    pub effects: EffectsConfig,
    /// Bildschirmschoner (Zerfall, Matrix, Sternenfeld)
    pub screensaver: ScreensaverConfig,
    /// Tempo des versteckten Spiels
    pub nibbles: NibblesConfig,
    /// OSC 52: Zwischenablage für Programme im Terminal – "off", "copy", "paste", "copy-paste"
    pub osc52: Osc52,
    pub links: LinksConfig,
    /// Fensterrahmen und Titelleiste: "full" (Standard), "minimal" oder "none"
    pub decorations: Decorations,
    /// Mauszeiger: "c64" (Standard), "dos", "amiga", "amiga3", "atari", "mac", "os2" oder "system"
    pub pointer: PointerStyle,
    /// Textcursor: "block" (Standard), "beam" (|), "underline" (_) oder ein Retro-Stil
    /// ("c64", "dos", "amiga", "atari", "mac", "apple2", "spectrum")
    pub cursor_style: CursorStyle,
    /// Blinken des Textcursors: "auto" (Standard, wie im Original des Stils), "off",
    /// "blink" (an/aus) oder "fade" (weiches Pulsieren)
    pub cursor_blink: CursorBlink,
}

/// `cursor_style`: die Grundformen "block" | "beam" | "underline" oder ein Textcursor im Stil
/// klassischer Systeme (siehe `renderer::draw_cursor`). Programme (vim, zsh im vi-Modus …) können
/// die Form per DECSCUSR trotzdem ändern – dann wird die gewünschte Grundform gezeichnet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    #[default]
    Block,
    Beam,
    Underline,
    /// Inverser Block in Textfarbe
    C64,
    /// Dicker Unterstrich in Textfarbe, schnelles VGA-Blinken
    Dos,
    /// Oranger Block der AmigaShell 1.3, ruhig
    Amiga,
    /// Inverser Block (TOS/VT52)
    Atari,
    /// Dünner Caret von 1 Pixel
    Mac,
    /// Schachbrett-Block des Apple IIe
    Apple2,
    /// Blinkendes inverses „L“ (auf leerer Zelle), sonst das Zeichen selbst invers
    Spectrum,
}

impl CursorStyle {
    pub const ALL: [CursorStyle; 10] = [
        Self::Block,
        Self::Beam,
        Self::Underline,
        Self::C64,
        Self::Dos,
        Self::Amiga,
        Self::Atari,
        Self::Mac,
        Self::Apple2,
        Self::Spectrum,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Beam => "beam",
            Self::Underline => "underline",
            Self::C64 => "c64",
            Self::Dos => "dos",
            Self::Amiga => "amiga",
            Self::Atari => "atari",
            Self::Mac => "mac",
            Self::Apple2 => "apple2",
            Self::Spectrum => "spectrum",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Block => "Block",
            Self::Beam => "Balken |",
            Self::Underline => "Unterstrich _",
            Self::C64 => "Commodore 64",
            Self::Dos => "MS-DOS",
            Self::Amiga => "AmigaShell 1.3",
            Self::Atari => "Atari ST (TOS)",
            Self::Mac => "Classic Mac OS",
            Self::Apple2 => "Apple IIe",
            Self::Spectrum => "ZX Spectrum",
        }
    }

    /// Grundform für den Terminal-Kern: entspricht die aktuelle Form ihr, wird der Retro-Cursor
    /// gezeichnet; hat ein Programm eine andere gesetzt, die Grundform des Programms.
    pub fn base_shape(self) -> BaseShape {
        match self {
            Self::Beam | Self::Mac => BaseShape::Beam,
            Self::Underline | Self::Dos => BaseShape::Underline,
            _ => BaseShape::Block,
        }
    }

    /// Blinken im Original (halbe Periode); `None` = ruhig. Gilt bei `cursor_blink = "auto"`,
    /// bei "blink" bestimmt es das Tempo.
    pub fn native_blink(self) -> Option<Duration> {
        let ms = Duration::from_millis;
        match self {
            Self::Block | Self::Beam | Self::Underline | Self::Amiga => None,
            // KERNAL: alle 20 Interrupts (60 Hz)
            Self::C64 => Some(ms(333)),
            // VGA-Textmodus: 16 Bilder an, 16 aus (70 Hz)
            Self::Dos => Some(ms(229)),
            Self::Atari => Some(ms(400)),
            // Caret-Zeit 32 Ticks (60 Hz)
            Self::Mac => Some(ms(533)),
            Self::Apple2 => Some(ms(266)),
            // FLASH: 16 Bilder (50 Hz)
            Self::Spectrum => Some(ms(320)),
        }
    }
}

/// Grundform eines Textcursors (wie DECSCUSR)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseShape {
    Block,
    Beam,
    Underline,
}

/// `cursor_blink = "auto" | "off" | "blink" | "fade"` (siehe `cursor.rs`)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorBlink {
    /// Wie im Original des Stils (Grundformen: ruhig)
    #[default]
    Auto,
    Off,
    Blink,
    Fade,
}

impl CursorBlink {
    /// `Auto` steht vorn – darauf verlässt sich `picker::BLINK_AUTO`
    pub const ALL: [CursorBlink; 4] = [Self::Auto, Self::Off, Self::Blink, Self::Fade];

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Off => "off",
            Self::Blink => "blink",
            Self::Fade => "fade",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "wie im Original",
            Self::Off => "ruhig",
            Self::Blink => "blinkt",
            Self::Fade => "pulsiert",
        }
    }
}

/// `pointer = "c64" | "dos" | "amiga" | "amiga3" | "atari" | "mac" | "os2" | "system"`
/// (siehe `pointer.rs`)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PointerStyle {
    #[default]
    C64,
    Dos,
    Amiga,
    Amiga3,
    Atari,
    Mac,
    Os2,
    System,
}

impl PointerStyle {
    /// Reihenfolge in der Auswahl (Ctrl+Shift+P, Reiter „Mauszeiger“)
    pub const ALL: [PointerStyle; 8] = [
        Self::C64,
        Self::Dos,
        Self::Amiga,
        Self::Amiga3,
        Self::Atari,
        Self::Mac,
        Self::Os2,
        Self::System,
    ];

    /// Wert in der config.toml
    pub fn key(self) -> &'static str {
        match self {
            Self::C64 => "c64",
            Self::Dos => "dos",
            Self::Amiga => "amiga",
            Self::Amiga3 => "amiga3",
            Self::Atari => "atari",
            Self::Mac => "mac",
            Self::Os2 => "os2",
            Self::System => "system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::C64 => "Commodore 64",
            Self::Dos => "MS-DOS",
            Self::Amiga => "Amiga Workbench 1.3",
            Self::Amiga3 => "Amiga Workbench 3.1",
            Self::Atari => "Atari ST (GEM)",
            Self::Mac => "Classic Mac OS",
            Self::Os2 => "OS/2 Warp",
            Self::System => "System",
        }
    }
}

/// `decorations = "full" | "minimal" | "none"`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decorations {
    /// Titelleiste und Rahmen vom Fenstermanager (bzw. unter Wayland von winit gezeichnet)
    #[default]
    Full,
    /// Eigener schmaler Rahmen und Titelleiste in den Farben des Schemas (siehe `decor.rs`)
    Minimal,
    /// Ohne Titelleiste und Rahmen (X11: Motif-Hinweise, macOS: randloses Fenster)
    None,
}

/// `[links]`
#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct LinksConfig {
    /// Ctrl+Klick auf eine `.md`-Datei zeigt sie gerendert (mdv) in einer neuen Pane rechts,
    /// statt sie im Dateimanager zu markieren.
    pub markdown_viewer: bool,
}

impl Default for LinksConfig {
    fn default() -> Self {
        Self {
            markdown_viewer: true,
        }
    }
}

/// `"ctrl+d"` oder `["ctrl+d", "super+d"]`
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl Config {
    /// `[keybindings]` als Aktion → Liste von Kürzeln.
    pub fn keybindings(&self) -> HashMap<String, Vec<String>> {
        self.keybindings
            .iter()
            .map(|(k, v)| {
                let specs = match v {
                    OneOrMany::One(s) => vec![s.clone()],
                    OneOrMany::Many(v) => v.clone(),
                };
                (k.clone(), specs)
            })
            .collect()
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct FontConfig {
    /// Pfad zu einer TTF/OTF-Datei. Ohne Angabe wird `fc-match monospace` gefragt.
    pub path: Option<PathBuf>,
    /// Größe in Punkt (wird mit dem Skalierungsfaktor des Monitors multipliziert).
    pub size: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font: FontConfig::default(),
            theme: None,
            shell: None,
            padding: 6,
            renderer: "auto".into(),
            keybindings: HashMap::new(),
            crt: CrtConfig::default(),
            effects: EffectsConfig::default(),
            screensaver: ScreensaverConfig::default(),
            nibbles: NibblesConfig::default(),
            osc52: Osc52::default(),
            links: LinksConfig::default(),
            decorations: Decorations::default(),
            pointer: PointerStyle::default(),
            cursor_style: CursorStyle::default(),
            cursor_blink: CursorBlink::default(),
        }
    }
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            path: None,
            size: 14.0,
        }
    }
}

/// Programmname: Fenstertitel, Wayland-App-ID / X11-Klasse, Config-Ordner.
pub const APP_NAME: &str = "rterm2";

/// `~/.config/rterm2` (bzw. `$XDG_CONFIG_HOME/rterm2`) – auch auf macOS, wie bei alacritty,
/// statt `~/Library/Application Support`.
pub fn app_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))?;
    Some(base.join(APP_NAME))
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        app_dir().map(|d| d.join("config.toml"))
    }

    pub fn load() -> anyhow::Result<Self> {
        let Some(path) = Self::path() else {
            return Ok(Self::default());
        };
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path)?;
        let mut cfg: Config = toml::from_str(&text)
            .map_err(|e| anyhow::anyhow!("Fehler in {}: {e}", path.display()))?;
        cfg.font.path = cfg.font.path.map(expand_tilde);
        Ok(cfg)
    }
}

fn expand_tilde(p: PathBuf) -> PathBuf {
    match p.strip_prefix("~") {
        Ok(rest) => dirs::home_dir().map(|h| h.join(rest)).unwrap_or(p),
        Err(_) => p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses() {
        let cfg: Config = toml::from_str(include_str!("../config.example.toml")).unwrap();
        assert!(cfg.links.markdown_viewer);
        let cfg: Config = toml::from_str("[links]\nmarkdown_viewer = false").unwrap();
        assert!(!cfg.links.markdown_viewer);
    }

    #[test]
    fn decorations() {
        assert_eq!(Config::default().decorations, Decorations::Full);
        let cfg: Config = toml::from_str("decorations = \"none\"").unwrap();
        assert_eq!(cfg.decorations, Decorations::None);
        let cfg: Config = toml::from_str("decorations = \"minimal\"").unwrap();
        assert_eq!(cfg.decorations, Decorations::Minimal);
        assert!(toml::from_str::<Config>("decorations = \"halb\"").is_err());
    }
}
