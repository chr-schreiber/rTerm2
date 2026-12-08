//! CRT-Filter: das Fenster sieht aus wie ein alter Röhrenmonitor (gewölbtes Glas, Scanlines,
//! Leuchten, Farbsäume, dunklere Ecken). Der eigentliche Effekt ist ein Shader (`crt.wgsl`),
//! der das fertige Bild nachbearbeitet; hier stehen Parameter und die Wölbung für die Maus.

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
}

impl CrtConfig {
    /// Shader-Werte für einen Monitor mit Skalierungsfaktor `scale` (HiDPI: breitere Scanlines).
    pub fn params(&self, scale: f64) -> CrtParams {
        CrtParams {
            curvature: self.curvature.clamp(0.0, 0.5),
            scanlines: self.scanlines.clamp(0.0, 1.0),
            glow: self.glow.clamp(0.0, 1.0),
            period: (2.0 * scale as f32).round().max(2.0),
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
