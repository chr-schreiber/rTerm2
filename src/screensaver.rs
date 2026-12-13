//! Bildschirmschoner: startet nach `[screensaver] timeout` Minuten ohne Tastatur- und
//! Mauseingabe (Ausgaben der Programme zählen nicht) oder sofort mit Ctrl+Shift+S. Er deckt das
//! ganze Fenster ab; jede Taste, jeder Klick, das Mausrad oder eine deutliche Mausbewegung
//! beendet ihn (die Taste geht nicht an das Programm im Terminal).
//!
//! - **Zerfall** (`melt`): der Text bröckelt Zeichen für Zeichen herab und bleibt unten als
//!   Haufen liegen. Liegt alles, bricht der Haufen aus: die Zeichen springen in hohem Bogen
//!   durcheinander und türmen sich zu einem neuen Haufen auf – immer wieder. Beim Aufwachen
//!   fliegt alles an seinen Platz zurück.
//! - **Matrix** (`matrix`): fallende Zeichenkolonnen im Grün des Schemas.
//! - **Sternenfeld** (`starfield`): Flug durch den Weltraum wie beim alten DOS-/Windows-
//!   Bildschirmschoner – feine Punkte ohne Leuchtspur.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::effects::Rng;
use crate::font::FontAtlas;
use crate::renderer::{Canvas, Rect};
use crate::theme::{Rgb, Theme};

/// `[screensaver]` in der config.toml.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct ScreensaverConfig {
    /// Minuten ohne Eingabe bis zum Start; 0 = nur per Tastenkürzel
    pub timeout: f32,
    pub style: Style,
}

impl Default for ScreensaverConfig {
    fn default() -> Self {
        Self {
            timeout: 10.0,
            style: Style::Random,
        }
    }
}

impl ScreensaverConfig {
    /// Wartezeit bis zum Start (`None`: nur per Tastenkürzel).
    pub fn timeout(&self) -> Option<Duration> {
        (self.timeout.is_finite() && self.timeout > 0.0)
            .then(|| Duration::from_secs_f32(self.timeout * 60.0))
    }
}

/// `style`: welcher Bildschirmschoner läuft.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Jedes Mal ein anderer, zufällig
    #[default]
    Random,
    Melt,
    Matrix,
    Starfield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Melt,
    Matrix,
    Starfield,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Melt, Kind::Matrix, Kind::Starfield];
}

/// Wartezeiten zur Auswahl in Ctrl+Shift+P (Minuten, 0 = nur per Tastenkürzel).
pub const TIMEOUT_STEPS: [f32; 13] = [
    0.0, 1.0, 2.0, 3.0, 5.0, 10.0, 15.0, 20.0, 30.0, 45.0, 60.0, 90.0, 120.0,
];

/// Nächste Wartezeit aus `TIMEOUT_STEPS` über (bzw. unter) `minutes`, am Ende bleibt sie stehen.
/// Werte aus der Config, die keine Stufe sind, landen auf der nächsten Stufe.
pub fn step_timeout(minutes: f32, up: bool) -> f32 {
    let next = if up {
        TIMEOUT_STEPS.iter().find(|&&s| s > minutes + 1e-3)
    } else {
        TIMEOUT_STEPS.iter().rev().find(|&&s| s < minutes - 1e-3)
    };
    next.copied().unwrap_or(minutes)
}

/// Wartezeit zum Anzeigen: „10 min“, „0.5 min“ bzw. „aus“.
pub fn timeout_label(minutes: f32) -> String {
    if !(minutes.is_finite() && minutes > 0.0) {
        "aus".into()
    } else {
        format!("{} min", toml_number(minutes))
    }
}

/// Zahl für die config.toml: ganze Minuten ohne Nachkommastellen.
pub fn toml_number(minutes: f32) -> String {
    let m = if minutes.is_finite() { minutes.max(0.0) } else { 0.0 };
    format!("{}", (m * 100.0).round() / 100.0)
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Random, Style::Melt, Style::Matrix, Style::Starfield];

    /// Wert in der config.toml
    pub fn key(self) -> &'static str {
        match self {
            Style::Random => "random",
            Style::Melt => "melt",
            Style::Matrix => "matrix",
            Style::Starfield => "starfield",
        }
    }

    /// Name und Beschreibung in Ctrl+Shift+P
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Style::Random => ("Zufällig", "jedes Mal ein anderer"),
            Style::Melt => ("Zerfall", "der Text bröckelt herab"),
            Style::Matrix => ("Matrix", "fallende Zeichen"),
            Style::Starfield => ("Sternenfeld", "Flug durch den Weltraum"),
        }
    }

    pub fn pick(self) -> Kind {
        match self {
            Style::Random => {
                let n = Kind::ALL.len();
                Kind::ALL[(Rng::new().next() * n as f32) as usize % n]
            }
            Style::Melt => Kind::Melt,
            Style::Matrix => Kind::Matrix,
            Style::Starfield => Kind::Starfield,
        }
    }
}

/// Eine Zelle des Bildschirms, die beim Zerfall herabfällt: Zeichen und/oder farbiger Hintergrund.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    /// Linke obere Ecke in Pixeln
    pub x: usize,
    pub y: usize,
    /// Breite in Pixeln (doppelt bei breiten Zeichen)
    pub w: usize,
    pub c: Option<char>,
    pub fg: Rgb,
    pub bg: Option<Rgb>,
}

/// Was ein Fenster beim Start zeigt.
pub struct Setup {
    /// Ganzes Fenster
    pub full: Rect,
    /// Bereich der Panes – darin liegt unten der Haufen
    pub area: Rect,
    pub cell: (usize, usize),
    /// Die Schrift hat Halbbreiten-Katakana (für die Matrix)
    pub katakana: bool,
    /// Zellen der sichtbaren Panes (nur für den Zerfall)
    pub pieces: Vec<Piece>,
    /// Trennlinien zwischen den Panes (blenden beim Zerfall aus)
    pub dividers: Vec<Rect>,
}

/// Abstand zwischen zwei Bildern bei flüssiger Bewegung bzw. bei der Matrix.
const FRAME: Duration = Duration::from_millis(16);
const FRAME_MATRIX: Duration = Duration::from_millis(33);
/// Größter Zeitschritt – nach einer Pause springt nichts.
const MAX_DT: f32 = 0.1;
/// Größen und Geschwindigkeiten sind für eine Zellhöhe von 16 px abgestimmt.
const UNIT_CELL_H: f32 = 16.0;
/// Ein- und Ausblenden (Matrix, Sternenfeld)
const FADE_IN: f32 = 0.6;
const FADE_OUT: f32 = 0.35;

/// Zerfall: über diese Zeit verteilt lösen sich die Zeichen, …
const MELT_SPREAD: f32 = 4.0;
/// … vorher zittern sie so lange
const MELT_SHAKE: f32 = 0.4;
const MELT_GRAVITY: f32 = 1800.0;
/// Rückprall beim Aufschlagen (Anteil der Geschwindigkeit), erst ab dieser Geschwindigkeit
const MELT_BOUNCE: f32 = 0.25;
const MELT_REST: f32 = 150.0;
/// Leisten und Trennlinien blenden so lange aus
const MELT_COVER: f32 = 0.8;
/// Aufwachen: Rückflug an den Platz, vorher eine zufällige Verzögerung bis zu …
const MELT_HOME: f32 = 0.5;
const MELT_HOME_DELAY: f32 = 0.25;
/// Liegt alles, bricht der Haufen nach dieser Pause aus und baut sich neu auf: …
const MELT_PAUSE: f32 = 1.2;
/// … die oberen Zeichen springen zuerst, über diese Zeit verteilt, …
const MELT_ERUPT: f32 = 0.5;
/// … fliegen so lange (Sekunden) …
const MELT_FLIGHT: (f32, f32) = (0.8, 1.5);
/// … und landen in einer Spalte mindestens so weit nacheinander, von unten nach oben.
const MELT_STACK: f32 = 0.04;

/// Matrix: Zeichen, wenn die Schrift Halbbreiten-Katakana hat, sonst ASCII
const MATRIX_EXTRA: &str = "0123456789Z:.=*+-<>|";
const MATRIX_ASCII: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789@#$%&*+=<>?:;";
/// Fallgeschwindigkeit in Zeilen pro Sekunde
const MATRIX_SPEED: (f32, f32) = (6.0, 22.0);
/// Anteil der Zeichen, die pro Sekunde wechseln
const MATRIX_GLITCH: f32 = 0.3;

/// Sternenfeld: Annäherung pro Sekunde (Tiefe 1 → 0), Bildausschnitt bei Tiefe 1
const STAR_SPEED: f32 = 0.3;
const STAR_ZOOM: f32 = 0.2;
/// Helligkeitsstufen wie bei den alten DOS-Sternen (fern → nah) …
const STAR_SHADES: [f32; 3] = [0.35, 0.65, 1.0];
/// … und ab dieser Tiefe ist ein Stern doppelt so groß
const STAR_NEAR: f32 = 0.2;
/// Ein Stern pro so vielen Quadratpixeln, in diesen Grenzen
const STAR_DENSITY: usize = 1800;
const STARS: (usize, usize) = (200, 1600);

const WHITE: Rgb = Rgb::hex(0xffffff);
const BLACK: Rgb = Rgb::hex(0x000000);

fn luma(c: Rgb) -> u32 {
    (c.r as u32 * 299 + c.g as u32 * 587 + c.b as u32 * 114) / 1000
}

/// Hintergrund für Matrix und Sternenfeld: der des Schemas, wenn er dunkel ist, sonst Schwarz.
fn night(theme: &Theme) -> Rgb {
    if luma(theme.background) < 0x40 {
        theme.background
    } else {
        BLACK
    }
}

/// `color`, falls sie sich gut von Schwarz abhebt, sonst Weiß.
fn bright(color: Rgb) -> Rgb {
    if luma(color) >= 0x60 {
        color
    } else {
        WHITE
    }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Rechteck um die Mitte (x, y), auf `clip` beschnitten.
fn square(clip: Rect, x: f32, y: f32, size: f32) -> Option<Rect> {
    let x0 = (x - size / 2.0).round().max(clip.x as f32) as usize;
    let y0 = (y - size / 2.0).round().max(clip.y as f32) as usize;
    let x1 = ((x + size / 2.0).round() as usize).min(clip.x + clip.w);
    let y1 = ((y + size / 2.0).round() as usize).min(clip.y + clip.h);
    (x1 > x0 && y1 > y0).then_some(Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// Sprung im Bogen auf einen neuen Platz im Haufen.
struct Flight {
    /// Absprung (Sekunden nach Start) und Flugdauer
    start: f32,
    time: f32,
    x0: f32,
    y0: f32,
    /// Landeplatz waagerecht (senkrecht: `Bit::target`)
    x1: f32,
    vx: f32,
    vy: f32,
}

/// Fallende Zelle beim Zerfall. Beim ersten Fall bewegt sich nur `y`, beim Ausbruch auch `x`.
struct Bit {
    piece: Piece,
    x: f32,
    y: f32,
    vy: f32,
    /// Platz im Haufen
    target: f32,
    /// Ab wann sie sich löst (Sekunden nach Start, dann zittert sie noch `MELT_SHAKE`)
    delay: f32,
    landed: bool,
    flight: Option<Flight>,
    /// Aufwachen: Startpunkt und Verzögerung des Rückflugs
    from: (f32, f32),
    home_delay: f32,
}

struct Melt {
    bits: Vec<Bit>,
    area: Rect,
    dividers: Vec<Rect>,
    cell: (usize, f32),
    /// Seit wann alles liegt
    quiet: Option<f32>,
}

/// Mischt `v` zufällig (Fisher-Yates).
fn shuffle<T>(v: &mut [T], rng: &mut Rng) {
    for i in (1..v.len()).rev() {
        let j = (rng.next() * (i + 1) as f32) as usize % (i + 1);
        v.swap(i, j);
    }
}

impl Melt {
    fn new(setup: &Setup, rng: &mut Rng) -> Self {
        let cw = setup.cell.0.max(1);
        let ch = setup.cell.1 as f32;
        let floor = (setup.area.y + setup.area.h) as f32;
        // Jede Spalte stapelt sich von unten: die unterste Zelle liegt zuunterst. Untere Zellen
        // lösen sich nie später als die darüber – so fällt nichts durch eine andere hindurch.
        let mut columns: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, p) in setup.pieces.iter().enumerate() {
            columns.entry(p.x / cw).or_default().push(i);
        }
        let mut slots = vec![(0.0, 0.0); setup.pieces.len()];
        for column in columns.values_mut() {
            column.sort_by_key(|&i| std::cmp::Reverse(setup.pieces[i].y));
            let mut delay: f32 = 0.0;
            for (k, &i) in column.iter().enumerate() {
                delay = delay.max(rng.range((0.0, MELT_SPREAD)));
                let target = (floor - (k + 1) as f32 * ch).max(setup.pieces[i].y as f32);
                slots[i] = (target, delay);
            }
        }
        let bits = setup
            .pieces
            .iter()
            .zip(slots)
            .map(|(&piece, (target, delay))| Bit {
                piece,
                x: piece.x as f32,
                y: piece.y as f32,
                vy: 0.0,
                target,
                delay,
                landed: false,
                flight: None,
                from: (piece.x as f32, piece.y as f32),
                home_delay: 0.0,
            })
            .collect();
        Melt {
            bits,
            area: setup.area,
            dividers: setup.dividers.clone(),
            cell: (cw, ch),
            quiet: None,
        }
    }

    fn settled(&self) -> bool {
        self.bits.iter().all(|b| b.landed && b.flight.is_none())
    }

    fn step(&mut self, age: f32, dt: f32, unit: f32, rng: &mut Rng) {
        self.fall(age, dt, unit);
        if !self.settled() {
            self.quiet = None;
            return;
        }
        let quiet = *self.quiet.get_or_insert(age);
        if age - quiet >= MELT_PAUSE {
            self.quiet = None;
            self.toss(age, unit, rng);
        }
    }

    /// Ausbruch: jedes Zeichen bekommt einen Platz in einem neuen Haufen – dem alten gespiegelt
    /// und/oder seitlich verschoben – und springt im Bogen dorthin.
    fn toss(&mut self, age: f32, unit: f32, rng: &mut Rng) {
        let (cw, ch) = self.cell;
        let area = self.area;
        let cols = (area.w / cw).max(1);
        let floor = (area.y + area.h) as f32;
        let ceiling = area.y as f32;
        let g = MELT_GRAVITY * unit;
        let span = |w: usize| (w / cw).clamp(1, cols);
        let column = |x: f32, s: usize| {
            (((x - area.x as f32) / cw as f32).round().max(0.0) as usize).min(cols - s)
        };

        let mirror = rng.next() < 0.5;
        let shift = if !mirror || rng.next() < 0.5 {
            (rng.next() * cols as f32) as usize % cols
        } else {
            0
        };
        let mut slots: Vec<usize> = self
            .bits
            .iter()
            .map(|b| {
                let c = column(b.x, span(b.piece.w));
                let c = if mirror { cols - 1 - c } else { c };
                (c + shift) % cols
            })
            .collect();
        shuffle(&mut slots, rng);

        let top = self.bits.iter().map(|b| b.y).fold(floor, f32::min);
        let height = (floor - top).max(1.0);
        let mut heights = vec![floor; cols];
        let mut last = vec![f32::MIN; cols];
        for (b, col) in self.bits.iter_mut().zip(slots) {
            let s = span(b.piece.w);
            let c = col.min(cols - s);
            let pile = heights[c..c + s].iter().fold(floor, |a, &h| a.min(h));
            let target = (pile - ch).max(ceiling);
            heights[c..c + s].fill(target);
            let x1 = (area.x + c * cw) as f32;

            // Der höchste Punkt der Bahn bleibt im Bild. Kürzer als `least` geht nicht: dann
            // liegt er schon genau auf dem Landeplatz.
            let least = (2.0 * (b.y - target).max(0.0) / g).sqrt().max(0.3);
            let mut time = rng.range(MELT_FLIGHT).max(least);
            loop {
                let vy = (target - b.y) / time - g * time / 2.0;
                let apex = b.y - vy.min(0.0).powi(2) / (2.0 * g);
                if apex >= ceiling || time * 0.9 < least {
                    break;
                }
                time *= 0.9;
            }
            // Oben liegende springen zuerst; in einer Spalte landet die untere zuerst
            let rise = (b.y - top) / height;
            let land = last[c..c + s]
                .iter()
                .fold(age + MELT_SHAKE + rise * MELT_ERUPT + time, |a, &l| {
                    a.max(l + MELT_STACK)
                })
                + rng.range((0.0, 0.15));
            last[c..c + s].fill(land);
            let start = land - time;
            b.flight = Some(Flight {
                start,
                time,
                x0: b.x,
                y0: b.y,
                x1,
                vx: (x1 - b.x) / time,
                vy: (target - b.y) / time - g * time / 2.0,
            });
            b.target = target;
            b.delay = start - MELT_SHAKE;
            b.landed = false;
        }
    }

    fn fall(&mut self, age: f32, dt: f32, unit: f32) {
        let g = MELT_GRAVITY * unit;
        for b in &mut self.bits {
            if let Some(f) = &b.flight {
                let t = age - f.start;
                if t < 0.0 {
                    continue;
                }
                if t < f.time {
                    b.x = f.x0 + f.vx * t;
                    b.y = f.y0 + f.vy * t + g * t * t / 2.0;
                    continue;
                }
                b.x = f.x1;
                b.y = b.target;
                b.vy = f.vy + g * f.time;
                b.flight = None;
            } else {
                if b.landed || age < b.delay + MELT_SHAKE {
                    continue;
                }
                b.vy += g * dt;
                b.y += b.vy * dt;
            }
            if b.y >= b.target {
                b.y = b.target;
                if b.vy > MELT_REST * unit {
                    b.vy = -b.vy * MELT_BOUNCE;
                } else {
                    b.vy = 0.0;
                    b.landed = true;
                }
            }
        }
    }

    fn wake(&mut self, rng: &mut Rng) {
        for b in &mut self.bits {
            b.from = (b.x, b.y);
            b.home_delay = rng.range((0.0, MELT_HOME_DELAY));
        }
    }

    fn fly_home(&mut self, wake_age: f32) {
        for b in &mut self.bits {
            let t = ease_out(((wake_age - b.home_delay) / MELT_HOME).clamp(0.0, 1.0));
            let (hx, hy) = (b.piece.x as f32, b.piece.y as f32);
            b.x = hx + (b.from.0 - hx) * (1.0 - t);
            b.y = hy + (b.from.1 - hy) * (1.0 - t);
        }
    }
}

/// Zittern vor dem Lösen: −1, 0 oder 1, wechselt etwa 40-mal pro Sekunde.
fn jitter(i: usize, age: f32) -> isize {
    let f = (age * 40.0) as usize;
    let h = i.wrapping_mul(2_654_435_761) ^ f.wrapping_mul(40_503);
    ((h >> 4) % 3) as isize - 1
}

struct Drop {
    /// Zeile des untersten (hellsten) Zeichens, darf über dem Fenster beginnen
    head: f32,
    speed: f32,
    len: usize,
}

struct Matrix {
    cols: usize,
    rows: usize,
    charset: Vec<char>,
    grid: Vec<char>,
    drops: Vec<Drop>,
    /// Angesammelte Zeichenwechsel (Bruchteile pro Bild)
    glitch: f32,
}

impl Matrix {
    fn new(setup: &Setup, rng: &mut Rng) -> Self {
        let (cw, ch) = (setup.cell.0.max(1), setup.cell.1.max(1));
        let cols = setup.full.w / cw + 1;
        let rows = setup.full.h / ch + 1;
        let charset: Vec<char> = if setup.katakana {
            ('\u{ff66}'..='\u{ff9d}')
                .chain(MATRIX_EXTRA.chars())
                .collect()
        } else {
            MATRIX_ASCII.chars().collect()
        };
        let mut m = Matrix {
            cols,
            rows,
            grid: Vec::new(),
            charset,
            drops: Vec::new(),
            glitch: 0.0,
        };
        m.grid = (0..cols * rows).map(|_| m.random_char(rng)).collect();
        m.drops = (0..cols)
            .map(|_| {
                let mut d = m.new_drop(rng);
                // Am Anfang ist der Schirm leer, die Kolonnen kommen nach und nach herein
                d.head = -rng.range((0.0, rows as f32 * 1.5));
                d
            })
            .collect();
        m
    }

    fn random_char(&self, rng: &mut Rng) -> char {
        let n = self.charset.len();
        self.charset[(rng.next() * n as f32) as usize % n]
    }

    fn new_drop(&self, rng: &mut Rng) -> Drop {
        let max_len = (self.rows as f32 * 0.9).max(8.0);
        Drop {
            head: -rng.range((0.0, self.rows as f32 * 0.5)),
            speed: rng.range(MATRIX_SPEED),
            len: rng.range((6.0, max_len)) as usize,
        }
    }

    fn step(&mut self, dt: f32, rng: &mut Rng) {
        for col in 0..self.cols {
            let d = &self.drops[col];
            let (old, new) = (d.head.floor(), (d.head + d.speed * dt).floor());
            // Jede neu erreichte Zeile bekommt ein frisches Zeichen
            let mut r = old as isize + 1;
            while r <= new as isize {
                if (0..self.rows as isize).contains(&r) {
                    self.grid[r as usize * self.cols + col] = self.random_char(rng);
                }
                r += 1;
            }
            let d = &mut self.drops[col];
            d.head += d.speed * dt;
            if d.head - d.len as f32 > self.rows as f32 {
                self.drops[col] = self.new_drop(rng);
            }
        }
        self.glitch += (self.cols * self.rows) as f32 * MATRIX_GLITCH * dt;
        while self.glitch >= 1.0 {
            self.glitch -= 1.0;
            let i = (rng.next() * self.grid.len() as f32) as usize % self.grid.len();
            self.grid[i] = self.random_char(rng);
        }
    }
}

struct Star {
    x: f32,
    y: f32,
    z: f32,
}

struct Stars {
    stars: Vec<Star>,
}

impl Stars {
    fn new(full: Rect, rng: &mut Rng) -> Self {
        let n = (full.w * full.h / STAR_DENSITY).clamp(STARS.0, STARS.1);
        let stars = (0..n)
            .map(|_| Star {
                x: rng.range((-1.0, 1.0)),
                y: rng.range((-1.0, 1.0)),
                z: rng.range((0.05, 1.0)),
            })
            .collect();
        Stars { stars }
    }

    /// Bildschirmposition eines Sterns in Tiefe `z`.
    fn project(full: Rect, s: &Star, z: f32) -> (f32, f32) {
        let (hw, hh) = (full.w as f32 / 2.0, full.h as f32 / 2.0);
        let k = STAR_ZOOM / z.max(0.001);
        (
            full.x as f32 + hw + s.x * k * hw,
            full.y as f32 + hh + s.y * k * hh,
        )
    }

    fn step(&mut self, full: Rect, dt: f32, rng: &mut Rng) {
        for s in &mut self.stars {
            s.z -= STAR_SPEED * dt;
            let (x, y) = Self::project(full, s, s.z);
            let outside = x < full.x as f32
                || y < full.y as f32
                || x >= (full.x + full.w) as f32
                || y >= (full.y + full.h) as f32;
            if s.z <= 0.01 || outside {
                *s = Star {
                    x: rng.range((-1.0, 1.0)),
                    y: rng.range((-1.0, 1.0)),
                    z: rng.range((0.9, 1.0)),
                };
            }
        }
    }
}

enum Show {
    Melt(Melt),
    Matrix(Matrix),
    Stars(Stars),
}

/// Laufender Bildschirmschoner eines Fensters.
pub struct Screensaver {
    full: Rect,
    cell: (usize, usize),
    unit: f32,
    show: Show,
    /// Sekunden seit dem Start
    age: f32,
    /// Sekunden seit dem Aufwachen
    wake: Option<f32>,
    /// Abdeckung (0..1) im Moment des Aufwachens
    cover_at_wake: f32,
    rng: Rng,
    last: Instant,
}

impl Screensaver {
    pub fn new(kind: Kind, setup: Setup) -> Self {
        let mut rng = Rng::new();
        let show = match kind {
            Kind::Melt => Show::Melt(Melt::new(&setup, &mut rng)),
            Kind::Matrix => Show::Matrix(Matrix::new(&setup, &mut rng)),
            Kind::Starfield => Show::Stars(Stars::new(setup.full, &mut rng)),
        };
        Screensaver {
            full: setup.full,
            cell: setup.cell,
            unit: setup.cell.1 as f32 / UNIT_CELL_H,
            show,
            age: 0.0,
            wake: None,
            cover_at_wake: 0.0,
            rng,
            last: Instant::now(),
        }
    }

    pub fn kind(&self) -> Kind {
        match self.show {
            Show::Melt(_) => Kind::Melt,
            Show::Matrix(_) => Kind::Matrix,
            Show::Stars(_) => Kind::Starfield,
        }
    }

    /// Wacht gerade auf (Eingaben gehen dann wieder an das Terminal).
    pub fn waking(&self) -> bool {
        self.wake.is_some()
    }

    /// Aufwachen: Zerfall fliegt zurück, Matrix und Sternenfeld blenden aus.
    pub fn wake(&mut self) {
        if self.wake.is_some() {
            return;
        }
        self.cover_at_wake = self.cover();
        self.wake = Some(0.0);
        self.last = Instant::now();
        if let Show::Melt(m) = &mut self.show {
            m.wake(&mut self.rng);
        }
    }

    fn wake_time(&self) -> f32 {
        match self.show {
            Show::Melt(_) => MELT_HOME_DELAY + MELT_HOME,
            _ => FADE_OUT,
        }
    }

    /// Aufwachen ist vorbei – der Bildschirmschoner kann weg.
    pub fn finished(&self) -> bool {
        self.wake.is_some_and(|w| w >= self.wake_time())
    }

    /// Wie stark das Bild darunter abgedeckt ist (0..1).
    fn cover(&self) -> f32 {
        if let Some(w) = self.wake {
            return self.cover_at_wake * (1.0 - w / self.wake_time()).clamp(0.0, 1.0);
        }
        let fade = match self.show {
            Show::Melt(_) => MELT_COVER,
            _ => FADE_IN,
        };
        (self.age / fade).min(1.0)
    }

    /// Abstand bis zum nächsten Bild; `None`: das Bild steht (Zerfall ohne Zeichen).
    pub fn frame(&self) -> Option<Duration> {
        if self.wake.is_some() {
            return Some(FRAME);
        }
        match &self.show {
            Show::Melt(m) => (!m.bits.is_empty() || self.age < MELT_COVER).then_some(FRAME),
            Show::Matrix(_) => Some(FRAME_MATRIX),
            Show::Stars(_) => Some(FRAME),
        }
    }

    pub fn tick(&mut self, now: Instant) {
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f32()
            .min(MAX_DT);
        self.last = now;
        self.age += dt;
        if let Some(w) = &mut self.wake {
            *w += dt;
        }
        let (full, unit, wake) = (self.full, self.unit, self.wake);
        match &mut self.show {
            Show::Melt(m) => match wake {
                Some(w) => m.fly_home(w),
                None => m.step(self.age, dt, unit, &mut self.rng),
            },
            Show::Matrix(m) => m.step(dt, &mut self.rng),
            Show::Stars(s) => s.step(full, dt, &mut self.rng),
        }
    }

    /// Über alles andere zeichnen (noch unter dem CRT-Filter).
    pub fn draw(&self, canvas: &mut dyn Canvas, font: &mut FontAtlas, theme: &Theme) {
        let cover = self.cover();
        let alpha = (cover * 255.0).round() as u8;
        let full = self.full;
        let (cw, ch) = self.cell;
        match &self.show {
            Show::Melt(m) => {
                let bg = theme.background;
                canvas.tint(full, bg, alpha);
                canvas.fill(full, m.area.x, m.area.y, m.area.w, m.area.h, bg);
                // Gleiche Farbe wie in `app::paint_panes`, blendet mit den Leisten aus
                let divider = bg.blend(theme.foreground, 90).blend(bg, alpha);
                for d in &m.dividers {
                    canvas.fill(full, d.x, d.y, d.w, d.h, divider);
                }
                let shake = self.unit.round().max(1.0) as isize;
                for (i, b) in m.bits.iter().enumerate() {
                    let shaking =
                        self.wake.is_none() && (b.delay..b.delay + MELT_SHAKE).contains(&self.age);
                    let dx = if shaking {
                        jitter(i, self.age) * shake
                    } else {
                        0
                    };
                    let x = (b.x.max(0.0).round() as usize).saturating_add_signed(dx);
                    let y = b.y.max(0.0).round() as usize;
                    if let Some(c) = b.piece.bg {
                        canvas.fill(full, x, y, b.piece.w, ch, c);
                    }
                    if let Some(c) = b.piece.c {
                        canvas.glyph(full, font, c, x, y, b.piece.fg);
                    }
                }
            }
            Show::Matrix(m) => {
                let night = night(theme);
                let green = bright(theme.ansi[10]);
                let head = green.blend(WHITE, 190);
                canvas.tint(full, night, alpha);
                for (col, d) in m.drops.iter().enumerate() {
                    let top = d.head.floor() as isize;
                    for i in 0..d.len {
                        let r = top - i as isize;
                        if r < 0 || r >= m.rows as isize {
                            continue;
                        }
                        let color = if i == 0 {
                            head
                        } else {
                            let t = 1.0 - i as f32 / d.len as f32;
                            night.blend(green, (255.0 * t.powf(1.5)) as u8)
                        };
                        let c = m.grid[r as usize * m.cols + col];
                        let (x, y) = (full.x + col * cw, full.y + r as usize * ch);
                        canvas.glyph(full, font, c, x, y, night.blend(color, alpha));
                    }
                }
            }
            Show::Stars(s) => {
                let night = night(theme);
                let color = bright(theme.foreground);
                canvas.tint(full, night, alpha);
                // Ein Bildpunkt pro 16 px Zellhöhe, ganz nah zwei
                let dot = self.unit.round().max(1.0);
                for star in &s.stars {
                    let near = (1.0 - star.z).clamp(0.0, 1.0);
                    let shade = STAR_SHADES[((near * 3.0) as usize).min(2)];
                    let size = if star.z < STAR_NEAR { dot * 2.0 } else { dot };
                    let (x, y) = Stars::project(full, star, star.z);
                    let (x, y) = (x.floor() + size / 2.0, y.floor() + size / 2.0);
                    if let Some(r) = square(full, x, y, size) {
                        canvas.tint(r, color, (255.0 * shade * cover) as u8);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Rect = Rect {
        x: 0,
        y: 0,
        w: 800,
        h: 600,
    };

    fn piece(col: usize, row: usize) -> Piece {
        Piece {
            x: col * 8,
            y: row * 16,
            w: 8,
            c: Some('x'),
            fg: WHITE,
            bg: None,
        }
    }

    fn setup(pieces: Vec<Piece>) -> Setup {
        Setup {
            full: FULL,
            area: FULL,
            cell: (8, 16),
            katakana: false,
            pieces,
            dividers: Vec::new(),
        }
    }

    fn run(s: &mut Screensaver, secs: f32) {
        let mut now = s.last;
        for _ in 0..(secs / 0.016) as usize {
            now += FRAME;
            s.tick(now);
        }
    }

    #[test]
    fn timeout_zero_means_hotkey_only() {
        let mut cfg = ScreensaverConfig::default();
        assert_eq!(cfg.timeout(), Some(Duration::from_secs(600)));
        cfg.timeout = 0.0;
        assert_eq!(cfg.timeout(), None);
        cfg.timeout = f32::NAN;
        assert_eq!(cfg.timeout(), None);
    }

    #[test]
    fn timeout_steps_and_labels() {
        assert_eq!(step_timeout(10.0, true), 15.0);
        assert_eq!(step_timeout(10.0, false), 5.0);
        assert_eq!(step_timeout(0.0, false), 0.0);
        assert_eq!(step_timeout(120.0, true), 120.0);
        // Werte zwischen den Stufen
        assert_eq!(step_timeout(7.0, true), 10.0);
        assert_eq!(step_timeout(7.0, false), 5.0);
        assert_eq!(step_timeout(0.5, false), 0.0);
        assert_eq!(timeout_label(10.0), "10 min");
        assert_eq!(timeout_label(0.5), "0.5 min");
        assert_eq!(timeout_label(0.0), "aus");
        assert_eq!(toml_number(10.0), "10");
        assert_eq!(toml_number(0.5), "0.5");
    }

    #[test]
    fn config_accepts_whole_and_fractional_minutes() {
        #[derive(Deserialize)]
        struct T {
            screensaver: ScreensaverConfig,
        }
        let t: T = toml::from_str("[screensaver]\ntimeout = 10\nstyle = \"matrix\"\n").unwrap();
        assert_eq!(t.screensaver.timeout, 10.0);
        assert_eq!(t.screensaver.style, Style::Matrix);
        let t: T = toml::from_str("[screensaver]\ntimeout = 0.5\n").unwrap();
        assert_eq!(t.screensaver.timeout, 0.5);
        assert_eq!(t.screensaver.style, Style::Random);
        for s in Style::ALL {
            let text = format!("[screensaver]\nstyle = \"{}\"\n", s.key());
            assert_eq!(toml::from_str::<T>(&text).unwrap().screensaver.style, s);
        }
    }

    #[test]
    fn melt_piles_up_bottom_first_and_comes_back() {
        // Eine Spalte mit drei Zeichen oben, eines in einer anderen Spalte
        let pieces = vec![piece(0, 0), piece(0, 1), piece(0, 2), piece(5, 3)];
        let mut s = Screensaver::new(Kind::Melt, setup(pieces));
        let Show::Melt(m) = &s.show else { panic!() };
        // Die unterste Zelle einer Spalte liegt zuunterst und löst sich zuerst
        assert_eq!(m.bits[2].target, 600.0 - 16.0);
        assert_eq!(m.bits[1].target, 600.0 - 32.0);
        assert_eq!(m.bits[0].target, 600.0 - 48.0);
        assert!(m.bits[2].delay <= m.bits[1].delay && m.bits[1].delay <= m.bits[0].delay);
        assert_eq!(m.bits[3].target, 600.0 - 16.0);

        let settled = |s: &Screensaver| matches!(&s.show, Show::Melt(m) if m.settled());
        while !settled(&s) {
            run(&mut s, 0.016);
            assert!(s.age < MELT_SPREAD + MELT_SHAKE + 3.0);
        }
        let Show::Melt(m) = &s.show else { panic!() };
        assert!(m.bits.iter().all(|b| b.y == b.target));
        assert!(s.frame().is_some(), "liegt alles, geht es trotzdem weiter");

        // Danach bricht der Haufen aus
        run(&mut s, MELT_PAUSE + MELT_SHAKE + 0.2);
        let Show::Melt(m) = &s.show else { panic!() };
        assert!(!m.settled());

        s.wake();
        assert!(s.waking() && !s.finished());
        run(&mut s, 1.0);
        assert!(s.finished());
        let Show::Melt(m) = &s.show else { panic!() };
        assert!(m.bits.iter().all(|b| b.y == b.piece.y as f32 && b.x == b.piece.x as f32));
    }

    #[test]
    fn melt_eruption_builds_a_new_pile() {
        let pieces: Vec<Piece> = (0..40).map(|i| piece(i % 7, i / 7)).collect();
        let n = pieces.len();
        let mut rng = Rng::new();
        let mut m = Melt::new(&setup(pieces), &mut rng);
        let mut age = 0.0;
        while !m.settled() {
            age += 0.016;
            m.fall(age, 0.016, 1.0);
            assert!(age < 20.0);
        }
        m.toss(age, 1.0, &mut rng);
        assert!(!m.settled());
        while !m.settled() {
            age += 0.016;
            m.fall(age, 0.016, 1.0);
            for b in &m.bits {
                assert!(b.y >= 0.0 && b.y <= 600.0 - 16.0, "bleibt im Bild: {}", b.y);
            }
            assert!(age < 40.0);
        }
        // Jeder Platz im neuen Haufen ist genau einmal belegt, von unten lückenlos
        let mut cells: Vec<(usize, usize)> = m
            .bits
            .iter()
            .map(|b| {
                assert_eq!(b.x % 8.0, 0.0);
                (b.x as usize / 8, (600 - b.y as usize) / 16)
            })
            .collect();
        cells.sort();
        cells.dedup();
        assert_eq!(cells.len(), n);
        for &(c, k) in &cells {
            assert!(k == 1 || cells.contains(&(c, k - 1)));
        }
    }

    #[test]
    fn matrix_and_stars_keep_running_until_woken() {
        for kind in [Kind::Matrix, Kind::Starfield] {
            let mut s = Screensaver::new(kind, setup(Vec::new()));
            assert_eq!(s.kind(), kind);
            run(&mut s, 3.0);
            assert!(s.frame().is_some());
            assert_eq!(s.cover(), 1.0);
            s.wake();
            run(&mut s, FADE_OUT + 0.1);
            assert!(s.finished());
            assert_eq!(s.cover(), 0.0);
        }
    }

    #[test]
    fn stars_stay_on_screen() {
        let mut rng = Rng::new();
        let mut stars = Stars::new(FULL, &mut rng);
        for _ in 0..500 {
            stars.step(FULL, 0.016, &mut rng);
        }
        for s in &stars.stars {
            let (x, y) = Stars::project(FULL, s, s.z);
            assert!(FULL.contains(x as f64, y as f64));
        }
    }

    #[test]
    fn square_is_clipped() {
        assert_eq!(square(FULL, -10.0, 5.0, 4.0), None);
        assert_eq!(
            square(FULL, 1.0, 1.0, 4.0),
            Some(Rect {
                x: 0,
                y: 0,
                w: 3,
                h: 3
            })
        );
    }
}
