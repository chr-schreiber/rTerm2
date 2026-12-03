//! Zwischenablage: CLIPBOARD überall, PRIMARY (Markieren + Mittelklick) nur unter Linux/BSD.
//!
//! macOS kennt keine PRIMARY-Auswahl: Markieren kopiert dort nichts automatisch, und der
//! Mittelklick fügt aus der normalen Zwischenablage ein.

use arboard::Clipboard;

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
