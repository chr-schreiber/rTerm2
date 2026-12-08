//! Zwischenablage: CLIPBOARD überall, PRIMARY (Markieren + Mittelklick) nur unter Linux/BSD.
//!
//! macOS kennt keine PRIMARY-Auswahl: Markieren kopiert dort nichts automatisch, und der
//! Mittelklick fügt aus der normalen Zwischenablage ein.
//!
//! Dazu OSC 52: Programme im Terminal (tmux, vim, Programme über SSH) dürfen in die
//! Zwischenablage schreiben und – nur wenn erlaubt – sie lesen.

use std::fmt;
use std::sync::Arc;

use alacritty_terminal::term::{self, ClipboardType};
use arboard::Clipboard;
use serde::Deserialize;

/// `osc52 = …` in der config.toml: Was Programme per OSC 52 mit der Zwischenablage dürfen.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Osc52 {
    /// Gar nichts
    Off,
    /// Nur hineinschreiben (Standard): Kopieren aus tmux/vim/SSH landet in der Zwischenablage
    #[default]
    Copy,
    /// Nur lesen
    Paste,
    /// Schreiben und lesen. Achtung: Dann kann jedes Programm im Terminal die Zwischenablage auslesen.
    CopyPaste,
}

impl Osc52 {
    pub fn to_term(self) -> term::Osc52 {
        match self {
            Osc52::Off => term::Osc52::Disabled,
            Osc52::Copy => term::Osc52::OnlyCopy,
            Osc52::Paste => term::Osc52::OnlyPaste,
            Osc52::CopyPaste => term::Osc52::CopyPaste,
        }
    }
}

/// Baut aus dem Inhalt der Zwischenablage die Antwort für das Programm (OSC 52 lesen).
#[derive(Clone)]
pub struct ClipboardReply(pub Arc<dyn Fn(&str) -> String + Sync + Send + 'static>);

impl fmt::Debug for ClipboardReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ClipboardReply")
    }
}

/// OSC 52 unterscheidet `c` (Zwischenablage) und `s`/`p` (Auswahl). Die Auswahl ist unter
/// Linux die PRIMARY-Auswahl; macOS hat keine, dort geht beides in die Zwischenablage.
pub fn is_primary(ty: ClipboardType) -> bool {
    matches!(ty, ClipboardType::Selection) && cfg!(not(target_os = "macos"))
}

/// Text in die Zwischenablage (`primary`: in die PRIMARY-Auswahl).
pub fn clip_set(cb: &mut Option<Clipboard>, primary: bool, text: String) {
    let Some(cb) = cb.as_mut() else { return };
    let res = if primary {
        set_primary(cb, text)
    } else {
        cb.set_text(text)
    };
    if let Err(e) = res {
        log::warn!("Zwischenablage schreiben: {e}");
    }
}

/// Text aus der Zwischenablage (`primary`: aus der PRIMARY-Auswahl).
pub fn clip_get(cb: &mut Option<Clipboard>, primary: bool) -> Option<String> {
    let cb = cb.as_mut()?;
    let res = if primary {
        get_primary(cb)
    } else {
        cb.get_text()
    };
    res.map_err(|e| log::warn!("Zwischenablage lesen: {e}"))
        .ok()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn set_primary(cb: &mut Clipboard, text: String) -> Result<(), arboard::Error> {
    use arboard::{LinuxClipboardKind, SetExtLinux};
    cb.set().clipboard(LinuxClipboardKind::Primary).text(text)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn get_primary(cb: &mut Clipboard) -> Result<String, arboard::Error> {
    use arboard::{GetExtLinux, LinuxClipboardKind};
    cb.get().clipboard(LinuxClipboardKind::Primary).text()
}

/// Ohne PRIMARY: Markieren kopiert nicht automatisch.
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn set_primary(_cb: &mut Clipboard, _text: String) -> Result<(), arboard::Error> {
    Ok(())
}

/// Ohne PRIMARY: Mittelklick fügt die normale Zwischenablage ein.
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn get_primary(cb: &mut Clipboard) -> Result<String, arboard::Error> {
    cb.get_text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Cfg {
        osc52: Osc52,
    }

    #[test]
    fn osc52_from_config() {
        for (text, mode) in [
            ("off", Osc52::Off),
            ("copy", Osc52::Copy),
            ("paste", Osc52::Paste),
            ("copy-paste", Osc52::CopyPaste),
        ] {
            let cfg: Cfg = toml::from_str(&format!("osc52 = \"{text}\"")).unwrap();
            assert_eq!(cfg.osc52, mode);
        }
        assert!(toml::from_str::<Cfg>("osc52 = \"yes\"").is_err());
        assert_eq!(Osc52::default(), Osc52::Copy);
    }

    #[test]
    fn selection_target() {
        assert!(!is_primary(ClipboardType::Clipboard));
        assert_eq!(is_primary(ClipboardType::Selection), cfg!(not(target_os = "macos")));
    }
}
