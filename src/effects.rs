//! Tipp-Effekte wie im Editor TEXTREME (github.com/cis-ash/TEXTREME): Wackeln, Farbblitz,
//! Funken am Cursor, Laser bei Enter und weggeschleuderte Zeichen bei Backspace.
//! Beim Ein- und Ausschalten (Ctrl+Shift+X) läuft eine „La-Ola-Welle“ durch die Zeichen.
//! Rein optisch – an das Programm im Terminal geht nichts anderes als sonst.
//! Animiert wird nur, solange etwas zu sehen ist (danach keine Dauer-Neuzeichnung).

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use crate::font::FontAtlas;
use crate::pane::PaneId;
use crate::renderer::{Canvas, Rect};
use crate::theme::Rgb;

/// `[effects]` in der config.toml. Alle Stärken: 0 = aus, 1 = normal, bis 3.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct EffectsConfig {
    /// Beim Start eingeschaltet (umschalten mit Ctrl+Shift+X)
    pub enabled: bool,
    /// Wackeln des Inhalts
    pub shake: f32,
    /// Farbblitz im Hintergrund der Pane
    pub flash: f32,
    /// Funken, Explosionen und Laser (Menge)
    pub particles: f32,
    /// Gelöschte Zeichen fliegen weg
    pub letters: bool,
}

impl Default for EffectsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            shake: 1.0,
            flash: 0.5,
            particles: 1.0,
            letters: true,
        }
    }
}

const MAX_INTENSITY: f32 = 3.0;

impl EffectsConfig {
    fn level(v: f32) -> f32 {
        v.clamp(0.0, MAX_INTENSITY)
    }
}

/// Was getippt wurde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Char(char),
    Space,
    Enter,
    /// Backspace mit dem Zeichen links vom Cursor (fliegt weg)
    Delete(Option<char>),
    Paste,
}

/// Abstand zwischen zwei Bildern, solange ein Effekt läuft (~60 Hz).
pub const FRAME: Duration = Duration::from_millis(16);
/// Größter Zeitschritt – nach einer Pause springt nichts.
const MAX_DT: f32 = 0.05;
/// Alle Größen und Geschwindigkeiten sind für eine Zellhöhe von 16 px abgestimmt.
const UNIT_CELL_H: f32 = 16.0;
/// Deckkraft des Blitzes bei Stärke 1.
const FLASH_ALPHA: f32 = 110.0;
/// Weggeschleuderte Zeichen (Werte aus TEXTREME, `Letter.gd`)
const LETTER_SPEED_X: (f32, f32) = (-300.0, -100.0);
const LETTER_SPEED_Y: (f32, f32) = (-220.0, -108.0);
const LETTER_GRAVITY: (f32, f32) = (300.0, 400.0);
const LETTER_LIFE: f32 = 1.5;
/// Obergrenze, damit Dauerfeuer (Taste gedrückt halten) nicht ausufert
const MAX_PARTICLES: usize = 2000;
const MAX_LETTERS: usize = 200;

/// Zufallsfarben für Blitz und Funken (wie TEXTREME).
const PALETTE: [Rgb; 10] = [
    Rgb::hex(0x00ffff), // cyan
    Rgb::hex(0xff00ff), // magenta
    Rgb::hex(0xda70d6), // orchid
    Rgb::hex(0xffc0cb), // pink
    Rgb::hex(0xff4500), // orangered
    Rgb::hex(0x1e90ff), // dodgerblue
    Rgb::hex(0xffa500), // orange
    Rgb::hex(0x40e0d0), // turquoise
    Rgb::hex(0xee82ee), // violet
    Rgb::hex(0x008080), // teal
];
const ORANGE: Rgb = Rgb::hex(0xff8000);
const MAGENTA: Rgb = Rgb::hex(0xff00ff);
const FIRE: Rgb = Rgb::hex(0xffb030);

/// Partikelwolke, die an der Cursorposition entsteht.
struct Burst {
    count: f32,
    /// Mittlere Richtung (Bogenmaß, 0 = rechts, -π/2 = oben) und Streuung ±
    angle: f32,
    spread: f32,
    /// Auch in Gegenrichtung (Strich nach links und rechts)
    mirror: bool,
    /// Gleichmäßig im Kreis statt zufällig (Ring)
    even: bool,
    speed: (f32, f32),
    gravity: f32,
    life: (f32, f32),
    size: f32,
    /// `None` = jede Farbe zufällig
    color: Option<Rgb>,
}

const SPARKS: Burst = Burst {
    count: 5.0,
    angle: -FRAC_PI_2,
    spread: FRAC_PI_2,
    mirror: false,
    even: false,
    speed: (40.0, 140.0),
    gravity: 300.0,
    life: (0.25, 0.5),
    size: 2.0,
    color: None,
};
const EXPLOSION: Burst = Burst {
    count: 18.0,
    angle: 0.0,
    spread: PI,
    mirror: false,
    even: false,
    speed: (80.0, 260.0),
    gravity: 0.0,
    life: (0.3, 0.6),
    size: 3.0,
    color: Some(FIRE),
};
const DASH: Burst = Burst {
    count: 10.0,
    angle: 0.0,
    spread: 0.12,
    mirror: true,
    even: false,
    speed: (150.0, 350.0),
    gravity: 0.0,
    life: (0.2, 0.4),
    size: 2.0,
    color: Some(PALETTE[0]),
};
const FOUNTAIN: Burst = Burst {
    count: 14.0,
    angle: -FRAC_PI_2,
    spread: 0.4,
    mirror: false,
    even: false,
    speed: (150.0, 300.0),
    gravity: 600.0,
    life: (0.5, 0.9),
    size: 3.0,
    color: None,
};
const RING: Burst = Burst {
    count: 12.0,
    angle: 0.0,
    spread: PI,
    mirror: false,
    even: true,
    speed: (120.0, 120.0),
    gravity: 0.0,
    life: (0.5, 0.5),
    size: 2.0,
    color: Some(PALETTE[8]),
};
const CONFETTI: Burst = Burst {
    count: 30.0,
    angle: 0.0,
    spread: PI,
    mirror: false,
    even: false,
    speed: (100.0, 350.0),
    gravity: 400.0,
    life: (0.5, 1.0),
    size: 3.0,
    color: None,
};

/// Ein Effekt (Werte angelehnt an TEXTREME, `MainScene.tscn`).
struct Style {
    /// Ausschlag beim Wackeln (px bei 16-px-Zellen) und Dauer in s
    shake: f32,
    shake_time: f32,
    /// Blitzfarbe (`None` = zufällig) und Dauer in s
    flash: Option<Rgb>,
    flash_time: f32,
    burst: Option<&'static Burst>,
}

fn style(input: Input) -> Style {
    let (shake, shake_time, flash, flash_time, burst) = match input {
        Input::Char('.') => (5.0, 0.1, None, 1.0, Some(&EXPLOSION)),
        Input::Char('-') => (4.0, 0.2, None, 0.2, Some(&DASH)),
        Input::Char('!') => (6.0, 0.25, None, 0.3, Some(&FOUNTAIN)),
        Input::Char('?') => (4.0, 0.2, None, 0.3, Some(&RING)),
        Input::Char(_) => (2.0, 0.1, None, 0.1, Some(&SPARKS)),
        Input::Space => (4.0, 0.2, None, 0.2, None),
        Input::Enter => (8.0, 0.4, Some(ORANGE), 0.4, None),
        Input::Delete(_) => (4.0, 0.2, Some(MAGENTA), 0.2, None),
        Input::Paste => (4.0, 0.1, None, 0.1, Some(&CONFETTI)),
    };
    Style {
        shake,
        shake_time,
        flash,
        flash_time,
        burst,
    }
}

/// Kleiner Zufallsgenerator (xorshift) – für Effekte reicht das.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        Rng(seed | 1)
    }

    /// Gleichverteilt in 0..1
    pub(crate) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub(crate) fn range(&mut self, (min, max): (f32, f32)) -> f32 {
        min + (max - min) * self.next()
    }

    fn color(&mut self) -> Rgb {
        PALETTE[(self.next() * PALETTE.len() as f32) as usize % PALETTE.len()]
    }
}

/// Lebensdauer in Sekunden.
#[derive(Clone, Copy)]
struct Timer {
    age: f32,
    life: f32,
}

impl Timer {
    fn new(life: f32) -> Self {
        Timer { age: 0.0, life }
    }

    /// Verbleibender Anteil, 1 → 0
    fn left(&self) -> f32 {
        if self.life <= 0.0 {
            return 0.0;
        }
        (1.0 - self.age / self.life).clamp(0.0, 1.0)
    }

    fn alive(&self) -> bool {
        self.age < self.life
    }
}

/// Punkt bzw. Bewegung in Pixeln (Fensterkoordinaten).
#[derive(Clone, Copy)]
struct Body {
    pos: (f32, f32),
    vel: (f32, f32),
    gravity: f32,
}

impl Body {
    fn step(&mut self, dt: f32) {
        self.vel.1 += self.gravity * dt;
        self.pos.0 += self.vel.0 * dt;
        self.pos.1 += self.vel.1 * dt;
    }
}

struct Particle {
    body: Body,
    t: Timer,
    size: f32,
    color: Rgb,
}

struct Letter {
    body: Body,
    t: Timer,
    c: char,
    color: Rgb,
}

/// Leuchtende Zeile bei Enter, wird schmaler und blasser.
struct Laser {
    rect: Rect,
    t: Timer,
}

struct Shake {
    dir: (f32, f32),
    amp: f32,
    t: Timer,
}

struct Flash {
    pane: PaneId,
    color: Rgb,
    alpha: f32,
    t: Timer,
}

/// Welle beim Umschalten der Effekte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveKind {
    /// Eingeschaltet: die Zeichen springen nacheinander hoch, Funken an der Wellenfront
    Wake,
    /// Ausgeschaltet: die Zeichen sacken ab, federn einmal zurück und kommen zur Ruhe
    Sleep,
}

/// „La-Ola-Welle“ über die Zeichen der Panes: nur die Schrift bewegt sich (siehe `Wavy`),
/// Zellhintergründe bleiben stehen.
struct Wave {
    kind: WaveKind,
    /// Inhaltsbereich des Fensters (alle Panes)
    area: Rect,
    /// Zellhöhe – Sprunghöhe und Funken skalieren damit
    cell_h: f32,
    /// Funkenmenge (`particles` aus der Config)
    amount: f32,
    t: Timer,
}

/// Wake: so lange läuft die Front von links nach rechts, …
const WAKE_SPREAD_X: f32 = 0.6;
/// … so viel später ist die unterste Zeile dran (die Welle läuft schräg)
const WAKE_SPREAD_Y: f32 = 0.15;
/// Dauer eines Sprungs
const WAKE_HOP: f32 = 0.45;
/// Sprunghöhe in Zellhöhen
const WAKE_HEIGHT: f32 = 0.55;
/// Funken an der Wellenfront pro Sekunde (bei `particles = 1`)
const WAKE_SPARKS: f32 = 260.0;

/// Sleep: Verzögerung von rechts nach links
const SLEEP_SPREAD_X: f32 = 0.3;
/// Dauer des Absackens und Nachfederns
const SLEEP_TIME: f32 = 1.2;
/// Tiefe des Absackens in Zellhöhen
const SLEEP_DEPTH: f32 = 0.45;
/// Abklingen und Frequenz der Feder (eine Schwingung ≈ 0,7 s)
const SLEEP_DAMPING: f32 = 3.0;
const SLEEP_OMEGA: f32 = TAU / 0.7;
/// Grauer Staub, der beim Absacken herunterrieselt (bei `particles = 1`)
const SLEEP_DUST: f32 = 90.0;
const DUST: Rgb = Rgb::hex(0x9a9a9a);

/// Wo getippt wurde.
pub struct Spot {
    pub pane: PaneId,
    /// Innenfläche der Pane (ohne Rand)
    pub area: Rect,
    /// Linke obere Ecke der Cursorzelle
    pub at: (usize, usize),
    pub cell: (usize, usize),
    /// Textfarbe (für weggeschleuderte Zeichen)
    pub fg: Rgb,
}

/// Laufende Effekte eines Fensters.
pub struct Effects {
    particles: Vec<Particle>,
    letters: Vec<Letter>,
    lasers: Vec<Laser>,
    shake: Option<Shake>,
    flash: Option<Flash>,
    wave: Option<Wave>,
    rng: Rng,
    last: Instant,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            particles: Vec::new(),
            letters: Vec::new(),
            lasers: Vec::new(),
            shake: None,
            flash: None,
            wave: None,
            rng: Rng::new(),
            last: Instant::now(),
        }
    }
}

impl Effects {
    /// Läuft gerade etwas (dann wird weiter animiert)?
    pub fn active(&self) -> bool {
        !self.particles.is_empty()
            || !self.letters.is_empty()
            || !self.lasers.is_empty()
            || self.shake.is_some()
            || self.flash.is_some()
            || self.wave.is_some()
    }

    /// Alles sofort beenden (Effekte abgeschaltet).
    pub fn clear(&mut self) {
        *self = Self {
            rng: Rng(self.rng.0),
            ..Self::default()
        };
    }

    /// Effekt für eine Eingabe starten.
    pub fn trigger(&mut self, cfg: &EffectsConfig, input: Input, spot: &Spot) {
        if !self.active() {
            self.last = Instant::now();
        }
        let s = style(input);
        let unit = spot.cell.1 as f32 / UNIT_CELL_H;
        let (cw, ch) = (spot.cell.0 as f32, spot.cell.1 as f32);
        let center = (spot.at.0 as f32 + cw / 2.0, spot.at.1 as f32 + ch / 2.0);

        let shake = EffectsConfig::level(cfg.shake) * s.shake * unit;
        if shake > 0.0 {
            let dir = if input == Input::Enter {
                (0.0, 1.0)
            } else {
                let a = self.rng.range((-PI, PI));
                (a.cos(), a.sin())
            };
            self.shake = Some(Shake {
                dir,
                amp: shake,
                t: Timer::new(s.shake_time),
            });
        }

        let flash = EffectsConfig::level(cfg.flash) * FLASH_ALPHA;
        if flash > 0.0 {
            self.flash = Some(Flash {
                pane: spot.pane,
                color: s.flash.unwrap_or_else(|| self.rng.color()),
                alpha: flash.min(255.0),
                t: Timer::new(s.flash_time),
            });
        }

        let amount = EffectsConfig::level(cfg.particles);
        if amount > 0.0 {
            if let Some(b) = s.burst {
                self.burst(b, amount, center, unit);
            }
            if input == Input::Enter {
                self.lasers.push(Laser {
                    rect: Rect {
                        y: spot.at.1,
                        h: spot.cell.1,
                        ..spot.area
                    },
                    t: Timer::new(s.flash_time),
                });
            }
        }

        if let Input::Delete(Some(c)) = input {
            if cfg.letters && self.letters.len() < MAX_LETTERS {
                let at = (spot.at.0 as f32 - cw, spot.at.1 as f32);
                self.letters.push(Letter {
                    body: Body {
                        pos: at,
                        vel: (
                            self.rng.range(LETTER_SPEED_X) * unit,
                            self.rng.range(LETTER_SPEED_Y) * unit,
                        ),
                        gravity: self.rng.range(LETTER_GRAVITY) * unit,
                    },
                    t: Timer::new(LETTER_LIFE),
                    c,
                    color: spot.fg,
                });
            }
        }
    }

    /// Welle beim Umschalten starten (auch beim Ausschalten – sie läuft dann noch einmal ab).
    /// `area`: Inhaltsbereich des Fensters, `cell_h`: Zellhöhe in Pixeln.
    pub fn wave(&mut self, cfg: &EffectsConfig, kind: WaveKind, area: Rect, cell_h: usize) {
        if !self.active() {
            self.last = Instant::now();
        }
        let life = match kind {
            WaveKind::Wake => WAKE_SPREAD_X + WAKE_SPREAD_Y + WAKE_HOP,
            WaveKind::Sleep => SLEEP_SPREAD_X + SLEEP_TIME,
        };
        self.wave = Some(Wave {
            kind,
            area,
            cell_h: cell_h as f32,
            amount: EffectsConfig::level(cfg.particles),
            t: Timer::new(life),
        });
    }

    /// Senkrechte Verschiebung (Pixel, negativ = nach oben) eines Zeichens, dessen Zelle bei
    /// (`x`, `y`) beginnt.
    pub fn lift(&self, x: usize, y: usize) -> isize {
        let Some(w) = &self.wave else { return 0 };
        let fx = (x.saturating_sub(w.area.x) as f32 / w.area.w.max(1) as f32).clamp(0.0, 1.0);
        let fy = (y.saturating_sub(w.area.y) as f32 / w.area.h.max(1) as f32).clamp(0.0, 1.0);
        let offset = match w.kind {
            WaveKind::Wake => {
                let local = w.t.age - fx * WAKE_SPREAD_X - fy * WAKE_SPREAD_Y;
                if !(0.0..WAKE_HOP).contains(&local) {
                    return 0;
                }
                -(PI * local / WAKE_HOP).sin() * WAKE_HEIGHT * w.cell_h
            }
            WaveKind::Sleep => {
                let local = w.t.age - (1.0 - fx) * SLEEP_SPREAD_X;
                if !(0.0..SLEEP_TIME).contains(&local) {
                    return 0;
                }
                // Gedämpfte Feder: erst nach unten, dann kleiner nach oben, dann Ruhe;
                // zum Ende hin sanft auf 0, damit nichts springt
                let fade = 1.0 - (local / SLEEP_TIME).powi(4);
                (-SLEEP_DAMPING * local).exp()
                    * (SLEEP_OMEGA * local).sin()
                    * SLEEP_DEPTH
                    * w.cell_h
                    * fade
            }
        };
        offset.round() as isize
    }

    /// Läuft gerade eine Welle (dann zeichnet `Wavy` die Schrift verschoben)?
    pub fn waving(&self) -> bool {
        self.wave.is_some()
    }

    /// Zuschnitt für springende Zeichen: senkrecht der ganze Inhaltsbereich, damit die oberste
    /// und unterste Zeile nicht am Panerand abgeschnitten werden.
    fn wave_clip(&self, clip: Rect) -> Rect {
        match &self.wave {
            Some(w) => Rect {
                y: w.area.y,
                h: w.area.h,
                ..clip
            },
            None => clip,
        }
    }

    /// Funken an der Wellenfront bzw. Staub beim Absacken – je Bild passend zur Zeit `dt`.
    fn wave_particles(&mut self, dt: f32) {
        let Some(w) = &self.wave else { return };
        let (kind, area, unit, amount, age) = (
            w.kind,
            w.area,
            w.cell_h / UNIT_CELL_H,
            w.amount,
            w.t.age,
        );
        let (rate, front) = match kind {
            WaveKind::Wake if age < WAKE_SPREAD_X => (WAKE_SPARKS, age / WAKE_SPREAD_X),
            WaveKind::Sleep if age < SLEEP_SPREAD_X => (SLEEP_DUST, 1.0 - age / SLEEP_SPREAD_X),
            _ => return,
        };
        let n = (rate * amount * dt).round() as usize;
        let n = n.min(MAX_PARTICLES.saturating_sub(self.particles.len()));
        for _ in 0..n {
            let x = area.x as f32 + front * area.w as f32;
            let y = area.y as f32 + self.rng.next() * area.h as f32;
            let (vel, gravity, color, life) = match kind {
                WaveKind::Wake => (
                    (
                        self.rng.range((-60.0, 60.0)) * unit,
                        self.rng.range((-320.0, -140.0)) * unit,
                    ),
                    500.0 * unit,
                    self.rng.color(),
                    self.rng.range((0.35, 0.7)),
                ),
                WaveKind::Sleep => (
                    (
                        self.rng.range((-15.0, 15.0)) * unit,
                        self.rng.range((10.0, 60.0)) * unit,
                    ),
                    180.0 * unit,
                    DUST,
                    self.rng.range((0.6, 1.1)),
                ),
            };
            self.particles.push(Particle {
                body: Body {
                    pos: (x, y),
                    vel,
                    gravity,
                },
                t: Timer::new(life),
                size: (2.0 * unit).max(1.0),
                color,
            });
        }
    }

    fn burst(&mut self, b: &Burst, amount: f32, center: (f32, f32), unit: f32) {
        let n = (b.count * amount).round() as usize;
        let n = n.min(MAX_PARTICLES.saturating_sub(self.particles.len()));
        for i in 0..n {
            let mut angle = if b.even {
                b.angle + TAU * i as f32 / n as f32
            } else {
                b.angle + self.rng.range((-b.spread, b.spread))
            };
            if b.mirror && self.rng.next() < 0.5 {
                angle += PI;
            }
            let speed = self.rng.range(b.speed) * unit;
            self.particles.push(Particle {
                body: Body {
                    pos: center,
                    vel: (angle.cos() * speed, angle.sin() * speed),
                    gravity: b.gravity * unit,
                },
                t: Timer::new(self.rng.range(b.life)),
                size: (b.size * unit).max(1.0),
                color: b.color.unwrap_or_else(|| self.rng.color()),
            });
        }
    }

    /// Zeit fortschreiben, Abgelaufenes entfernen.
    pub fn tick(&mut self, now: Instant) {
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f32()
            .min(MAX_DT);
        self.last = now;
        for p in &mut self.particles {
            p.body.step(dt);
            p.t.age += dt;
        }
        for l in &mut self.letters {
            l.body.step(dt);
            l.t.age += dt;
        }
        for l in &mut self.lasers {
            l.t.age += dt;
        }
        self.particles.retain(|p| p.t.alive());
        self.letters.retain(|l| l.t.alive());
        self.lasers.retain(|l| l.t.alive());
        if let Some(s) = &mut self.shake {
            s.t.age += dt;
            if !s.t.alive() {
                self.shake = None;
            }
        }
        if let Some(f) = &mut self.flash {
            f.t.age += dt;
            if !f.t.alive() {
                self.flash = None;
            }
        }
        self.wave_particles(dt);
        if let Some(w) = &mut self.wave {
            w.t.age += dt;
            if !w.t.alive() {
                self.wave = None;
            }
        }
    }

    /// Aktuelle Verschiebung des Inhalts in Pixeln.
    pub fn offset(&self) -> (isize, isize) {
        match &self.shake {
            Some(s) => {
                let a = s.amp * s.t.left();
                (
                    (s.dir.0 * a).round() as isize,
                    (s.dir.1 * a).round() as isize,
                )
            }
            None => (0, 0),
        }
    }

    /// Hintergrundfarbe der Pane während eines Blitzes.
    pub fn flash(&self, pane: PaneId, background: Rgb) -> Option<Rgb> {
        let f = self.flash.as_ref().filter(|f| f.pane == pane)?;
        Some(background.blend(f.color, (f.alpha * f.t.left()) as u8))
    }

    /// Partikel, Laser und Zeichen zeichnen, auf `clip` beschnitten.
    pub fn draw(&self, canvas: &mut dyn Canvas, clip: Rect, font: &mut FontAtlas, bg: Rgb) {
        for l in &self.lasers {
            let left = l.t.left();
            let h = ((l.rect.h as f32 * left).round() as usize).max(1);
            let r = Rect {
                y: l.rect.y + (l.rect.h - h.min(l.rect.h)) / 2,
                h,
                ..l.rect
            };
            if let Some(r) = intersect(r, clip) {
                canvas.tint(r, ORANGE, (255.0 * left) as u8);
            }
        }
        for p in &self.particles {
            let half = p.size / 2.0;
            let (x, y) = (p.body.pos.0 - half, p.body.pos.1 - half);
            if x < 0.0 || y < 0.0 {
                continue;
            }
            let r = Rect {
                x: x as usize,
                y: y as usize,
                w: p.size as usize,
                h: p.size as usize,
            };
            if let Some(r) = intersect(r, clip) {
                canvas.tint(r, p.color, (255.0 * p.t.left()) as u8);
            }
        }
        for l in &self.letters {
            let (x, y) = l.body.pos;
            if x < 0.0 || y < 0.0 {
                continue;
            }
            let color = bg.blend(l.color, (255.0 * l.t.left()) as u8);
            canvas.glyph(clip, font, l.c, x as usize, y as usize, color);
        }
    }
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    (x1 > x0 && y1 > y0).then_some(Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// Zeichenfläche, deren Inhalt um (dx, dy) verschoben ist – fürs Wackeln.
pub struct Shifted<'a> {
    pub inner: &'a mut dyn Canvas,
    pub dx: isize,
    pub dy: isize,
}

impl Shifted<'_> {
    fn pos(&self, x: usize, y: usize) -> (usize, usize) {
        (
            x.saturating_add_signed(self.dx),
            y.saturating_add_signed(self.dy),
        )
    }

    fn rect(&self, r: Rect) -> Rect {
        let (x, y) = self.pos(r.x, r.y);
        Rect { x, y, ..r }
    }
}

impl Canvas for Shifted<'_> {
    fn clear(&mut self, color: Rgb) {
        self.inner.clear(color);
    }

    fn fill(&mut self, clip: Rect, x: usize, y: usize, w: usize, h: usize, color: Rgb) {
        let (x, y) = self.pos(x, y);
        let clip = self.rect(clip);
        self.inner.fill(clip, x, y, w, h, color);
    }

    fn tint(&mut self, r: Rect, color: Rgb, alpha: u8) {
        let r = self.rect(r);
        self.inner.tint(r, color, alpha);
    }

    fn glyph(&mut self, clip: Rect, font: &mut FontAtlas, c: char, x: usize, y: usize, color: Rgb) {
        let (x, y) = self.pos(x, y);
        let clip = self.rect(clip);
        self.inner.glyph(clip, font, c, x, y, color);
    }
}

/// Zeichenfläche, auf der die Schrift der Welle folgt (`Effects::lift`); Flächen bleiben stehen.
pub struct Wavy<'a> {
    pub inner: &'a mut dyn Canvas,
    pub fx: &'a Effects,
}

impl Canvas for Wavy<'_> {
    fn clear(&mut self, color: Rgb) {
        self.inner.clear(color);
    }

    fn fill(&mut self, clip: Rect, x: usize, y: usize, w: usize, h: usize, color: Rgb) {
        self.inner.fill(clip, x, y, w, h, color);
    }

    fn tint(&mut self, r: Rect, color: Rgb, alpha: u8) {
        self.inner.tint(r, color, alpha);
    }

    fn glyph(&mut self, clip: Rect, font: &mut FontAtlas, c: char, x: usize, y: usize, color: Rgb) {
        let y = y.saturating_add_signed(self.fx.lift(x, y));
        let clip = self.fx.wave_clip(clip);
        self.inner.glyph(clip, font, c, x, y, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot() -> Spot {
        Spot {
            pane: PaneId(1),
            area: Rect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
            at: (100, 100),
            cell: (8, 16),
            fg: Rgb::hex(0xffffff),
        }
    }

    fn all_on() -> EffectsConfig {
        EffectsConfig {
            enabled: true,
            ..EffectsConfig::default()
        }
    }

    #[test]
    fn effects_run_out() {
        let mut fx = Effects::default();
        assert!(!fx.active());
        for input in [
            Input::Char('a'),
            Input::Char('.'),
            Input::Enter,
            Input::Delete(Some('x')),
            Input::Paste,
        ] {
            fx.trigger(&all_on(), input, &spot());
        }
        assert!(fx.active());
        assert!(!fx.particles.is_empty() && !fx.letters.is_empty() && !fx.lasers.is_empty());
        let mut now = fx.last;
        for _ in 0..200 {
            now += FRAME;
            fx.tick(now);
        }
        assert!(!fx.active());
        assert_eq!(fx.offset(), (0, 0));
    }

    #[test]
    fn zero_intensity_disables() {
        let cfg = EffectsConfig {
            shake: 0.0,
            flash: 0.0,
            particles: 0.0,
            letters: false,
            ..all_on()
        };
        let mut fx = Effects::default();
        fx.trigger(&cfg, Input::Paste, &spot());
        fx.trigger(&cfg, Input::Delete(Some('x')), &spot());
        assert!(!fx.active());
    }

    #[test]
    fn enter_shakes_down_and_flashes_pane() {
        let mut fx = Effects::default();
        fx.trigger(&all_on(), Input::Enter, &spot());
        let (dx, dy) = fx.offset();
        assert_eq!(dx, 0);
        assert!(dy > 0);
        let bg = Rgb::hex(0);
        assert!(fx.flash(PaneId(1), bg).is_some_and(|c| c != bg));
        assert!(fx.flash(PaneId(2), bg).is_none());
    }

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        w: 800,
        h: 600,
    };

    fn age(fx: &mut Effects, secs: f32) {
        fx.wave.as_mut().unwrap().t.age = secs;
    }

    #[test]
    fn wake_wave_hops_left_to_right() {
        let mut fx = Effects::default();
        fx.wave(&all_on(), WaveKind::Wake, AREA, 16);
        assert!(fx.active() && fx.waving());
        // Am Anfang springt die linke obere Ecke hoch, der rechte Rand noch nicht
        age(&mut fx, WAKE_HOP / 2.0);
        assert_eq!(fx.lift(0, 0), -(WAKE_HEIGHT * 16.0).round() as isize);
        assert_eq!(fx.lift(790, 0), 0);
        // Später ist die Welle rechts angekommen, links ist wieder Ruhe
        age(&mut fx, WAKE_SPREAD_X + WAKE_HOP / 2.0);
        assert!(fx.lift(800, 0) < 0);
        assert_eq!(fx.lift(0, 0), 0);
    }

    #[test]
    fn sleep_wave_sags_then_settles() {
        let mut fx = Effects::default();
        fx.wave(&all_on(), WaveKind::Sleep, AREA, 16);
        // Rechts zuerst: sackt nach unten (positiv)
        age(&mut fx, 0.15);
        assert!(fx.lift(800, 300) > 0);
        assert_eq!(fx.lift(0, 300), 0);
        // Federt zurück über die Ruhelage nach oben
        age(&mut fx, 0.5);
        assert!(fx.lift(800, 300) < 0);
    }

    #[test]
    fn waves_run_out_with_sparks() {
        for kind in [WaveKind::Wake, WaveKind::Sleep] {
            let mut fx = Effects::default();
            fx.wave(&all_on(), kind, AREA, 16);
            let mut now = fx.last;
            let mut sparked = false;
            for _ in 0..300 {
                now += FRAME;
                fx.tick(now);
                sparked |= !fx.particles.is_empty();
            }
            assert!(sparked, "{kind:?}: keine Funken");
            assert!(!fx.active(), "{kind:?}: läuft noch");
            assert_eq!(fx.lift(400, 300), 0);
        }
    }

    #[test]
    fn shifted_canvas_saturates() {
        let s = Shifted {
            inner: &mut NullCanvas,
            dx: -5,
            dy: 3,
        };
        assert_eq!(s.pos(2, 2), (0, 5));
        assert_eq!(s.pos(10, 0), (5, 3));
    }

    struct NullCanvas;
    impl Canvas for NullCanvas {
        fn clear(&mut self, _: Rgb) {}
        fn fill(&mut self, _: Rect, _: usize, _: usize, _: usize, _: usize, _: Rgb) {}
        fn tint(&mut self, _: Rect, _: Rgb, _: u8) {}
        fn glyph(&mut self, _: Rect, _: &mut FontAtlas, _: char, _: usize, _: usize, _: Rgb) {}
    }
}
