//! Blinken des Textcursors: Deckkraft abhängig von der Zeit seit dem letzten Tastendruck.
//! Nach einem Tastendruck ist der Cursor sofort voll sichtbar (wie in iTerm2).
//! Retro-Stile blinken im Tempo ihres Originals (`CursorStyle::native_blink`).
//! Ohne Abhängigkeiten, damit unit-testbar.

use std::f32::consts::TAU;
use std::time::Duration;

use crate::config::{CursorBlink, CursorStyle};

/// Halbe Periode beim harten Blinken (an bzw. aus) – wie xterm und iTerm2
pub const BLINK_HALF: Duration = Duration::from_millis(530);
/// Periode des weichen Pulsierens
pub const FADE_PERIOD: Duration = Duration::from_millis(1200);
/// Bildabstand beim Pulsieren (~30 fps)
pub const FADE_FRAME: Duration = Duration::from_millis(33);

/// Wie der Cursor tatsächlich blinkt – `Auto` aufgelöst (nie `Auto`).
pub fn effective(style: CursorStyle, blink: CursorBlink) -> CursorBlink {
    match blink {
        CursorBlink::Auto if style.native_blink().is_some() => CursorBlink::Blink,
        CursorBlink::Auto => CursorBlink::Off,
        other => other,
    }
}

/// Halbe Periode beim harten Blinken: die des Originals, sonst wie iTerm2.
fn half_period(style: CursorStyle) -> Duration {
    style.native_blink().unwrap_or(BLINK_HALF)
}

/// Deckkraft des Cursors (255 = voll, 0 = unsichtbar) nach `elapsed` seit dem Zurücksetzen.
pub fn alpha(style: CursorStyle, blink: CursorBlink, elapsed: Duration) -> u8 {
    match effective(style, blink) {
        CursorBlink::Blink => {
            if (elapsed.as_millis() / half_period(style).as_millis()) % 2 == 0 {
                255
            } else {
                0
            }
        }
        CursorBlink::Fade => {
            let t = elapsed.as_secs_f32() / FADE_PERIOD.as_secs_f32();
            // Beginnt voll sichtbar, sinkt weich auf 0 und steigt wieder
            let v = 0.5 + 0.5 * (t * TAU).cos();
            (v * 255.0).round() as u8
        }
        _ => 255,
    }
}

/// Wann sich die Deckkraft das nächste Mal ändert (relativ zum Zurücksetzen); `None` = nie.
pub fn next_change(style: CursorStyle, blink: CursorBlink, elapsed: Duration) -> Option<Duration> {
    match effective(style, blink) {
        CursorBlink::Blink => {
            let half = half_period(style).as_millis();
            let n = elapsed.as_millis() / half + 1;
            Some(Duration::from_millis((n * half) as u64))
        }
        CursorBlink::Fade => Some(elapsed + FADE_FRAME),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    const BLOCK: CursorStyle = CursorStyle::Block;

    #[test]
    fn off_is_steady() {
        assert_eq!(alpha(BLOCK, CursorBlink::Off, ms(9999)), 255);
        assert_eq!(next_change(BLOCK, CursorBlink::Off, ms(0)), None);
        // Retro-Stil, aber Blinken ausdrücklich aus
        assert_eq!(alpha(CursorStyle::C64, CursorBlink::Off, ms(400)), 255);
    }

    #[test]
    fn blink_toggles() {
        assert_eq!(alpha(BLOCK, CursorBlink::Blink, ms(0)), 255);
        assert_eq!(alpha(BLOCK, CursorBlink::Blink, ms(529)), 255);
        assert_eq!(alpha(BLOCK, CursorBlink::Blink, ms(530)), 0);
        assert_eq!(alpha(BLOCK, CursorBlink::Blink, ms(1060)), 255);
        assert_eq!(next_change(BLOCK, CursorBlink::Blink, ms(0)), Some(ms(530)));
        assert_eq!(next_change(BLOCK, CursorBlink::Blink, ms(600)), Some(ms(1060)));
    }

    #[test]
    fn auto_follows_the_original() {
        // Grundformen und AmigaShell: ruhig
        assert_eq!(effective(BLOCK, CursorBlink::Auto), CursorBlink::Off);
        assert_eq!(effective(CursorStyle::Amiga, CursorBlink::Auto), CursorBlink::Off);
        // C64: blinkt im eigenen Takt (333 ms)
        let c64 = CursorStyle::C64;
        assert_eq!(effective(c64, CursorBlink::Auto), CursorBlink::Blink);
        assert_eq!(alpha(c64, CursorBlink::Auto, ms(332)), 255);
        assert_eq!(alpha(c64, CursorBlink::Auto, ms(333)), 0);
        assert_eq!(next_change(c64, CursorBlink::Auto, ms(0)), Some(ms(333)));
        // "blink" bei einem Retro-Stil: ebenfalls im Takt des Originals
        assert_eq!(next_change(CursorStyle::Dos, CursorBlink::Blink, ms(0)), Some(ms(229)));
    }

    #[test]
    fn fade_pulses() {
        assert_eq!(alpha(BLOCK, CursorBlink::Fade, ms(0)), 255);
        assert_eq!(alpha(BLOCK, CursorBlink::Fade, ms(600)), 0);
        assert_eq!(alpha(BLOCK, CursorBlink::Fade, ms(1200)), 255);
        let mid = alpha(BLOCK, CursorBlink::Fade, ms(300));
        assert!(mid > 100 && mid < 155, "{mid}");
        assert_eq!(next_change(BLOCK, CursorBlink::Fade, ms(100)), Some(ms(133)));
    }
}
