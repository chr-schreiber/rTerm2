//! CRT-Filter: das Fenster sieht aus wie ein alter Röhrenmonitor (gewölbtes Glas, Scanlines,
//! Leuchten, Farbsäume, dunklere Ecken). Der eigentliche Effekt ist ein Shader (`crt.wgsl`),
//! der das fertige Bild nachbearbeitet; hier stehen Parameter und die Wölbung für die Maus.
//! Beim Umschalten (Ctrl+Shift+R) geht die Röhre an bzw. aus wie ein alter Fernseher (`tube`).

use std::time::Duration;

use serde::Deserialize;

/// `[crt]` in der config.toml.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct CrtConfig {
    /// Beim Start eingeschaltet (umschalten mit Ctrl+Shift+R)
    pub enabled: bool,
    /// Wölbung des Glases, 0 = flach, 0.15 = stark
    pub curvature: f32,
    /// Stärke der Scanlines, 0 … 1
    pub scanlines: f32,
    /// Nachleuchten um helle Zeichen, 0 … 1
    pub glow: f32,
}

impl Default for CrtConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            curvature: 0.06,
            scanlines: 0.35,
            glow: 0.3,
        }
    }
}

/// Werte für den Shader (Reihenfolge = `struct Crt` in `crt.wgsl`, ohne Bildgröße).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrtParams {
    pub curvature: f32,
    pub scanlines: f32,
    pub glow: f32,
    /// Abstand der Scanlines in Pixeln
    pub period: f32,
    /// Röhre an/aus (ruhend `Tube::IDLE`)
    pub tube: Tube,
}

/// Röhre an/aus
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TubeKind {
    /// Punkt → helle Linie → das Bild klappt auf, das Weiß verglimmt
    On,
    /// Das Bild wird heller und klappt zur Linie zusammen, die Linie zum Punkt, der verglimmt;
    /// danach blendet das Bild ohne Filter aus dem Schwarz auf (kein harter Wechsel)
    Off,
}

/// Zustand der Röhre in einem Bild – Werte für den Shader (`tube`, `amount` in `crt.wgsl`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tube {
    /// Breite und Höhe des Bildes (Anteil; klein = Linie bzw. Punkt)
    pub width: f32,
    pub height: f32,
    /// Weißes Aufleuchten, 0 … 1
    pub bright: f32,
    /// Helligkeit insgesamt, 0 = schwarz
    pub level: f32,
    /// Anteil des CRT-Filters: 1 = voll, 0 = Bild ohne Filter
    pub amount: f32,
}

impl Tube {
    /// Bild in voller Größe, kein Aufleuchten, volle Helligkeit, voller Filter
    pub const IDLE: Tube = Tube {
        width: 1.0,
        height: 1.0,
        bright: 0.0,
        level: 1.0,
        amount: 1.0,
    };
}

/// Dicke der Linie bzw. Größe des Punkts (Anteil am Bild)
const LINE: f32 = 0.004;
pub const TUBE_ON: Duration = Duration::from_millis(700);
pub const TUBE_OFF: Duration = Duration::from_millis(1050);

/// Röhre `elapsed` nach dem Umschalten; `None`, wenn sie fertig ist.
pub fn tube(kind: TubeKind, elapsed: Duration) -> Option<Tube> {
    let t = elapsed.as_secs_f32();
    // Abschnitt [a, b) auf 0 … 1
    let phase = |a: f32, b: f32| ((t - a) / (b - a)).clamp(0.0, 1.0);
    let lerp = |from: f32, to: f32, u: f32| from + (to - from) * u;
    let ease_in = |u: f32| u * u * u;
    let ease_out = |u: f32| 1.0 - (1.0 - u).powi(3);
    let ease_in_out = |u: f32| u * u * (3.0 - 2.0 * u);
    // Leicht über das Ziel hinaus und zurück – das Bild „ploppt“ auf
    let ease_out_back = |u: f32| {
        let c = 1.2;
        1.0 + (c + 1.0) * (u - 1.0).powi(3) + c * (u - 1.0).powi(2)
    };
    let frame = |width, height, bright, level| Tube {
        width,
        height,
        bright,
        level,
        amount: 1.0,
    };
    match kind {
        TubeKind::On if elapsed < TUBE_ON => Some(if t < 0.12 {
            // Punkt zieht sich zur Linie
            frame(lerp(LINE, 1.0, ease_out(phase(0.0, 0.12))), LINE, 1.0, 1.0)
        } else if t < 0.4 {
            // Linie klappt zum Bild auf
            let u = phase(0.12, 0.4);
            frame(1.0, lerp(LINE, 1.0, ease_out_back(u)), lerp(1.0, 0.35, u), 1.0)
        } else {
            // Das Weiß verglimmt
            frame(1.0, 1.0, lerp(0.35, 0.0, ease_out(phase(0.4, 0.7))), 1.0)
        }),
        TubeKind::Off if elapsed < TUBE_OFF => Some(if t < 0.2 {
            // Bild wird heller und klappt zur Linie zusammen
            let u = ease_in(phase(0.0, 0.2));
            frame(1.0, lerp(1.0, LINE, u), lerp(0.0, 0.8, u), 1.0)
        } else if t < 0.35 {
            // Linie schrumpft zum Punkt
            let u = ease_in(phase(0.2, 0.35));
            frame(lerp(1.0, LINE, u), LINE, lerp(0.8, 1.0, u), 1.0)
        } else if t < 0.65 {
            // Punkt verglimmt
            frame(LINE, LINE, 1.0, 1.0 - ease_out(phase(0.35, 0.65)))
        } else {
            // Das Bild ohne Filter blendet aus dem Schwarz auf – am Ende genau wie ohne Filter
            Tube {
                level: ease_in_out(phase(0.65, 1.05)),
                amount: 0.0,
                ..Tube::IDLE
            }
        }),
        _ => None,
    }
}

impl CrtConfig {
    /// Shader-Werte für einen Monitor mit Skalierungsfaktor `scale` (HiDPI: breitere Scanlines).
    pub fn params(&self, scale: f64) -> CrtParams {
        CrtParams {
            curvature: self.curvature.clamp(0.0, 0.5),
            scanlines: self.scanlines.clamp(0.0, 1.0),
            glow: self.glow.clamp(0.0, 1.0),
            period: (2.0 * scale as f32).round().max(2.0),
            tube: Tube::IDLE,
        }
    }
}

/// Wölbung: Wo im ungewölbten Bild liegt der Bildschirmpunkt (x, y)? Gleiche Formel wie
/// `distort` im Shader – damit trifft ein Mausklick die Zelle, die man unter dem Zeiger sieht.
pub fn source_pos(x: f64, y: f64, width: f64, height: f64, curvature: f32) -> (f64, f64) {
    if width <= 0.0 || height <= 0.0 || curvature <= 0.0 {
        return (x, y);
    }
    let k = curvature as f64;
    let cx = x / width * 2.0 - 1.0;
    let cy = y / height * 2.0 - 1.0;
    let sx = cx * (1.0 + k * cy * cy);
    let sy = cy * (1.0 + k * cx * cx);
    (
        ((sx + 1.0) / 2.0 * width).clamp(0.0, width - 1.0),
        ((sy + 1.0) / 2.0 * height).clamp(0.0, height - 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_and_axes_stay() {
        assert_eq!(source_pos(400.0, 300.0, 800.0, 600.0, 0.1), (400.0, 300.0));
        // Auf der Mittelachse verschiebt sich nur die andere Koordinate nicht
        let (x, y) = source_pos(400.0, 0.0, 800.0, 600.0, 0.1);
        assert_eq!(x, 400.0);
        assert_eq!(y, 0.0);
    }

    #[test]
    fn corners_bulge_outward() {
        // Nahe der Ecke zeigt der Bildschirm Inhalt, der weiter außen liegt
        let (x, y) = source_pos(700.0, 500.0, 800.0, 600.0, 0.1);
        assert!(x > 700.0 && y > 500.0);
        // Ohne Wölbung bleibt alles, wie es ist
        assert_eq!(source_pos(700.0, 500.0, 800.0, 600.0, 0.0), (700.0, 500.0));
    }

    fn at(kind: TubeKind, ms: u64) -> Option<Tube> {
        tube(kind, Duration::from_millis(ms))
    }

    #[test]
    fn tube_switches_on() {
        // Erst ein Punkt bzw. eine helle Linie …
        let start = at(TubeKind::On, 0).unwrap();
        assert!(start.width < 0.01 && start.height < 0.01 && start.bright == 1.0);
        let line = at(TubeKind::On, 119).unwrap();
        assert!(line.width > 0.99 && line.height < 0.01);
        // … die zum Bild aufklappt (kurz etwas darüber hinaus) …
        assert!(at(TubeKind::On, 330).unwrap().height > 0.9);
        // … und das Weiß verglimmt
        let glow = at(TubeKind::On, 650).unwrap();
        assert!(glow.bright < 0.05 && (glow.width, glow.height) == (1.0, 1.0));
        assert_eq!(glow.amount, 1.0);
        assert_eq!(at(TubeKind::On, 700), None);
    }

    #[test]
    fn tube_switches_off() {
        assert_eq!(at(TubeKind::Off, 0).unwrap(), Tube::IDLE);
        // Linie: volle Breite, kaum Höhe, hell
        let line = at(TubeKind::Off, 210).unwrap();
        assert!(line.width > 0.99 && line.height < 0.01 && line.bright > 0.7);
        // Punkt, der verglimmt
        let dot = at(TubeKind::Off, 500).unwrap();
        assert!(dot.width < 0.01 && dot.height < 0.01 && dot.level > 0.0 && dot.level < 1.0);
        assert!(at(TubeKind::Off, 649).unwrap().level < 0.05);
    }

    #[test]
    fn tube_off_fades_into_the_plain_picture() {
        // Nach dem Punkt: Bild ohne Filter, erst schwarz, dann hell …
        let dark = at(TubeKind::Off, 660).unwrap();
        assert!(dark.amount == 0.0 && dark.level < 0.05 && dark.bright == 0.0);
        let half = at(TubeKind::Off, 850).unwrap();
        assert!(half.level > 0.3 && half.level < 0.7);
        // … zum Schluss genau wie ohne Filter – das nächste Bild ohne ihn springt nicht
        let last = at(TubeKind::Off, 1049).unwrap();
        assert!(last.level > 0.99 && last.amount == 0.0);
        assert_eq!((last.width, last.height), (1.0, 1.0));
        assert_eq!(at(TubeKind::Off, 1050), None);
    }

    #[test]
    fn params_are_clamped() {
        let cfg = CrtConfig {
            enabled: true,
            curvature: 3.0,
            scanlines: -1.0,
            glow: 2.0,
        };
        let p = cfg.params(1.0);
        assert_eq!(
            (p.curvature, p.scanlines, p.glow, p.period),
            (0.5, 0.0, 1.0, 2.0)
        );
        assert_eq!(cfg.params(2.0).period, 4.0);
    }
}
