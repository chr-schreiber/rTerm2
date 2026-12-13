//! Nibbles aus Fasttracker II – versteckt: in Ctrl+Shift+P den Konami-Code tippen
//! (↑ ↑ ↓ ↓ ← → ← → B A). Läuft in einem Streifen oben im Fenster wie eine eigene Pane; ein
//! Block des Spielfelds ist quadratisch und so breit wie eine Terminalzelle, das Spielfeld steht
//! mittig, das Logo „FT Nibbles“ daneben. Farben aus dem Schema.
//!
//! Regeln, Level, Punkte und Highscores wie im Original bzw. in ft2-clone (`ft2_nibbles.c`,
//! https://github.com/8bitbubsy/ft2-clone) – fest mit einem Spieler, Wrap und Grid, ohne Surround.
//! Tempo: `[nibbles] speed` in der config.toml.
//!
//! - Pfeiltasten steuern, `p` startet bzw. pausiert, `r` nach einem Tod startet die Runde
//!   (nach Game Over das Spiel) neu, `h` zeigt die Highscores, Esc schließt.
//! - Cheats (Shift+Ctrl+Alt gehalten): `skip` im Spiel überspringt das Level,
//!   `triton` ohne laufendes Spiel schaltet unendliche Leben um.
//!
//! Highscores stehen in `~/.config/rterm2/nibbles.toml`.

mod stages;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::effects::Rng;
use crate::font::FontAtlas;
use crate::renderer::{self, Canvas, Rect};
use crate::theme::Theme;

use stages::{LOGO, STAGES};

/// Spielfeld in Blöcken (= Terminalzellen)
pub const W: usize = 51;
pub const H: usize = 23;
/// FT2 zählt in Bildern zu 70 Hz; so viele Bilder je Schritt (Novice, Average, Pro, Triton)
const SPEED_TICKS: [u32; 4] = [12, 8, 6, 4];
const VBLANK: Duration = Duration::from_nanos(1_000_000_000 / 70);
const LEVELS: usize = 30;
const MAX_LEN: usize = 255;
const LIVES: u16 = 5;
const MAX_LIVES: u16 = 99;
const MAX_NAME: usize = 21;
/// Eingepufferte Richtungswechsel
const QUEUE: usize = 8;
/// Größe der Ziffer auf dem Spielfeld relativ zur Schrift
const DIGIT_SCALE: f32 = 0.7;

/// Inhalt eines Blocks: 0 frei, 1..=15 tödlich (Mauer in FT2-Palettenfarbe oder Wurm), ab 16 Zahl.
const EMPTY: u8 = 0;
const WORM: u8 = 14;
const NUMBER: u8 = 16;

const CHEAT_SKIP: &str = "skip";
const CHEAT_LIVES: &str = "triton";

// ---------------------------------------------------------------------------------------------
// Konfiguration und Highscores

/// `speed` in `[nibbles]`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    #[default]
    Novice,
    Average,
    Pro,
    Triton,
}

impl Speed {
    fn ticks(self) -> u32 {
        SPEED_TICKS[self as usize]
    }
}

/// `[nibbles]` in der config.toml.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NibblesConfig {
    pub speed: Speed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HighScore {
    pub name: String,
    pub score: i32,
    /// Level (ab 0), in dem das Spiel endete
    pub level: u8,
}

/// Die Tabelle, mit der FT2 ausgeliefert wurde.
fn default_highscores() -> Vec<HighScore> {
    [
        ("Vogue", 0x2000000, 22),
        ("Mr. H", 0x2000000, 23),
        ("Loot", 0x200000, 7),
        ("Lizardking", 0x100000, 6),
        ("Alt", 0x80000, 5),
        ("Ube", 0x40000, 4),
        ("Niklas", 0x20000, 3),
        ("Jensa", 0x10000, 2),
        ("Tobbe", 0x8000, 1),
        ("Karolina", 0x4000, 0),
    ]
    .into_iter()
    .map(|(name, score, level)| HighScore {
        name: name.to_string(),
        score,
        level,
    })
    .collect()
}

/// `nibbles.toml`: die zehn besten.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Scores {
    #[serde(rename = "highscore")]
    table: Vec<HighScore>,
}

impl Default for Scores {
    fn default() -> Self {
        Scores {
            table: default_highscores(),
        }
    }
}

impl Scores {
    fn path() -> Option<PathBuf> {
        crate::config::app_dir().map(|d| d.join("nibbles.toml"))
    }

    fn load() -> Self {
        let Some(text) = Self::path().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return Self::default();
        };
        match toml::from_str::<Scores>(&text) {
            Ok(s) => s.sanitized(),
            Err(e) => {
                log::warn!("nibbles.toml: {e}");
                Self::default()
            }
        }
    }

    /// Immer genau zehn Einträge, absteigend, in gültigen Grenzen.
    fn sanitized(mut self) -> Self {
        for h in &mut self.table {
            h.name = h.name.chars().take(MAX_NAME).collect();
            h.score = h.score.max(0);
            h.level = h.level.min(LEVELS as u8 - 1);
        }
        if self.table.len() != 10 {
            self.table = default_highscores();
        }
        self.table.sort_by_key(|h| std::cmp::Reverse(h.score));
        self
    }

    fn save(&self) {
        if cfg!(test) {
            return;
        }
        let Some(path) = Self::path() else { return };
        let text = match toml::to_string(self) {
            Ok(t) => format!("# Fasttracker II Nibbles\n{t}"),
            Err(e) => return log::error!("nibbles.toml: {e}"),
        };
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, text));
        if let Err(e) = written {
            log::error!("{} schreiben: {e}", path.display());
        }
    }

    /// Platz, den `score` in der Tabelle bekäme (`None`: kommt nicht hinein).
    fn rank(&self, score: i32) -> Option<usize> {
        if score <= self.table[9].score {
            return None;
        }
        self.table.iter().position(|h| score > h.score)
    }

    fn insert(&mut self, rank: usize, entry: HighScore) {
        self.table.insert(rank, entry);
        self.table.truncate(10);
    }
}

// ---------------------------------------------------------------------------------------------
// Spiel

/// Richtungen wie in FT2: 0 rechts, 1 hoch, 2 links, 3 runter.
fn opposite(d: u8) -> u8 {
    (d + 2) % 4
}

#[derive(Clone)]
struct Worm {
    /// Kopf zuerst; FT2 schiebt immer alle 256 Felder weiter
    body: [(u8, u8); MAX_LEN + 1],
    len: usize,
    dir: u8,
    /// Noch so viele Schritte wachsen (Ende bleibt liegen)
    grow: usize,
    queue: VecDeque<u8>,
    score: i32,
    lives: u16,
}

impl Worm {
    fn new() -> Self {
        Worm {
            body: [(0, 0); MAX_LEN + 1],
            len: 5,
            dir: 0,
            grow: 0,
            queue: VecDeque::new(),
            score: 0,
            lives: LIVES,
        }
    }

    fn head(&self) -> (usize, usize) {
        (self.body[0].0 as usize, self.body[0].1 as usize)
    }

    fn steer(&mut self, d: u8) {
        if self.queue.len() < QUEUE {
            self.queue.push_back(d);
        }
    }
}

/// Was ein Schritt bewirkt hat.
#[derive(Debug, PartialEq)]
enum Step {
    Moved,
    Died,
    /// Die 9 gefressen
    LevelDone,
}

struct Game {
    /// `screen[x][y]`
    screen: [[u8; H]; W],
    level: usize,
    /// Zuletzt erschienene Zahl (1..=9)
    number: u8,
    number_at: (usize, usize),
    worm: Worm,
    speed: Speed,
}

impl Game {
    fn new(speed: Speed) -> Self {
        let mut g = Game {
            screen: [[EMPTY; H]; W],
            level: 0,
            number: 0,
            number_at: (0, 0),
            worm: Worm::new(),
            speed,
        };
        g.load_level();
        g
    }

    /// Level laden, Wurm an den Start (`nibblesCreateLevel`).
    fn load_level(&mut self) {
        let stage = &STAGES[self.level.min(LEVELS - 1)];
        let mut start = (0u8, 0u8);
        for (y, row) in stage.map.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                self.screen[x][y] = match c {
                    '1' => {
                        start = (x as u8, y as u8);
                        EMPTY
                    }
                    '2' => EMPTY,
                    c => c.to_digit(16).map_or(EMPTY, |v| v as u8),
                };
            }
        }
        let w = &mut self.worm;
        w.body = [start; MAX_LEN + 1];
        w.dir = stage.p1_dir;
        w.len = 5;
        w.grow = 0;
        w.queue.clear();
        self.number = 0;
    }

    /// Neue Runde im aktuellen Level (Spielstart und nach einem Tod).
    fn new_round(&mut self, rng: &mut Rng) {
        self.load_level();
        let (x, y) = self.worm.head();
        self.screen[x][y] = WORM;
        self.new_number(rng);
    }

    /// Nächstes Level (`nibblesNewLevel`) – samt des Punktefehlers von FT2 (int16-Überlauf).
    fn next_level(&mut self, rng: &mut Rng) {
        let bonus = ((12 - self.speed.ticks() as i32) * 0x2000) as i16 as i32;
        self.worm.score += 0x10000 + bonus;
        self.level += 1;
        self.worm.lives = (self.worm.lives + 1).min(MAX_LIVES);
        self.load_level();
        self.new_number(rng);
    }

    /// Nächste Zahl auf einen freien Block, unter dem auch frei ist.
    fn new_number(&mut self, rng: &mut Rng) {
        loop {
            let x = (rng.next() * W as f32) as usize % W;
            let y = (rng.next() * H as f32) as usize % H;
            let free = self.screen[x][y] == EMPTY && (y == H - 1 || self.screen[x][y + 1] == EMPTY);
            if free {
                self.number += 1;
                self.screen[x][y] = NUMBER + self.number;
                self.number_at = (x, y);
                return;
            }
        }
    }

    /// Ein Schritt (`moveNibblesPlayers`); über die Ränder geht es immer auf der anderen Seite weiter.
    fn step(&mut self, rng: &mut Rng) -> Step {
        let w = &mut self.worm;
        if let Some(d) = w.queue.pop_front() {
            if w.dir != opposite(d) {
                w.dir = d;
            }
        }
        w.body.copy_within(0..MAX_LEN, 1);
        let (x, y) = (w.body[0].0 as i32, w.body[0].1 as i32);
        let (x, y) = match w.dir {
            0 => (x + 1, y),
            1 => (x, y - 1),
            2 => (x - 1, y),
            _ => (x, y + 1),
        };
        w.body[0] = (x.rem_euclid(W as i32) as u8, y.rem_euclid(H as i32) as u8);

        let (x, y) = w.head();
        let v = self.screen[x][y];
        if (1..NUMBER).contains(&v) {
            return Step::Died;
        }
        let ate = v >= NUMBER;
        if ate {
            w.score += (v & 15) as i32 * 999 * (self.level as i32 + 1);
            w.grow = w.len >> 1;
            let (nx, ny) = self.number_at;
            self.screen[nx][ny] = EMPTY;
        }
        w.score = (w.score - 17).max(0);
        if w.grow > 0 && w.len < MAX_LEN {
            w.grow -= 1;
            w.len += 1;
        } else {
            let (tx, ty) = w.body[w.len];
            self.screen[tx as usize][ty as usize] = EMPTY;
        }
        self.screen[x][y] = WORM;

        if ate {
            if self.number == 9 {
                return Step::LevelDone;
            }
            self.new_number(rng);
        }
        Step::Moved
    }
}

// ---------------------------------------------------------------------------------------------
// Eingabe

/// Taste, unabhängig von winit (siehe `app::nibbles_press`).
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Backspace,
    Space,
    /// Zeichen ohne Modifikatoren, klein (`a`, `1`)
    Char(char),
    Other,
}

pub struct Press {
    pub key: Key,
    /// Getipptes Zeichen (mit Shift usw.) für die Namenseingabe
    pub text: Option<char>,
    /// Shift+Ctrl+Alt gehalten
    pub cheat: bool,
    pub repeat: bool,
}

/// ↑ ↑ ↓ ↓ ← → ← → B A
pub struct Konami {
    recent: VecDeque<Key>,
}

const KONAMI: [Key; 10] = [
    Key::Up,
    Key::Up,
    Key::Down,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Left,
    Key::Right,
    Key::Char('b'),
    Key::Char('a'),
];

impl Konami {
    pub fn new() -> Self {
        Konami {
            recent: VecDeque::new(),
        }
    }

    /// Taste merken; `true`, wenn damit der Code komplett ist.
    pub fn push(&mut self, key: &Key) -> bool {
        let key = match key {
            Key::Char(c) => Key::Char(c.to_ascii_lowercase()),
            k => k.clone(),
        };
        self.recent.push_back(key);
        if self.recent.len() > KONAMI.len() {
            self.recent.pop_front();
        }
        if self.recent.iter().eq(KONAMI.iter()) {
            self.recent.clear();
            return true;
        }
        false
    }
}

/// Soll Nibbles offen bleiben?
#[derive(Debug, PartialEq)]
pub enum Flow {
    Stay,
    Exit,
}

// ---------------------------------------------------------------------------------------------
// Ablauf

/// Wie es nach einer Meldung weitergeht.
#[derive(Clone, Copy, Debug, PartialEq)]
enum After {
    NewRound,
    NextLevel,
    GameOver,
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    /// Kein Spiel (vor dem ersten bzw. nach dem letzten)
    Idle,
    Running,
    Paused,
    /// Meldung in der Statuszeile, `p` geht weiter
    Wait(After),
    /// Name für die Highscore-Tabelle; `fresh`: der Vorschlag wird beim ersten Zeichen ersetzt
    Name {
        text: String,
        fresh: bool,
    },
}

pub struct Nibbles {
    speed: Speed,
    padding: usize,
    scores: Scores,
    game: Game,
    phase: Phase,
    /// Highscore-Tabelle statt Spielfeld
    highs: bool,
    /// Meldung in der Statuszeile („Player 1 died!“ …)
    message: Option<&'static str>,
    eternal: bool,
    /// Bisher passende Buchstaben eines Cheats
    cheat: usize,
    /// Nächster Schritt des Wurms
    next_step: Instant,
    focused: bool,
    rng: Rng,
}

impl Nibbles {
    pub fn new(config: &NibblesConfig, padding: usize) -> Self {
        Self::with(config.speed, padding, Scores::load())
    }

    fn with(speed: Speed, padding: usize, scores: Scores) -> Self {
        Nibbles {
            speed,
            padding,
            scores,
            game: Game::new(speed),
            phase: Phase::Idle,
            highs: false,
            message: None,
            eternal: false,
            cheat: 0,
            next_step: Instant::now(),
            focused: true,
            rng: Rng::new(),
        }
    }

    /// Höhe des Streifens bei Breite `width`: Rand, Statuszeile, halbe Zeile Abstand, Spielfeld
    /// aus quadratischen Blöcken mit Gitterlinie – passt das Spielfeld nicht in die Breite, nur die Zeile mit dem Hinweis.
    pub fn height(&self, (cell_w, cell_h): (usize, usize), width: usize) -> usize {
        if width < 2 * self.padding + W * cell_w + 1 {
            return 2 * self.padding + cell_h;
        }
        2 * self.padding + cell_h + cell_h / 2 + H * cell_w + 1
    }

    fn interval(&self) -> Duration {
        VBLANK * self.game.speed.ticks()
    }

    /// Bewegt sich gerade etwas? (Solange startet kein Bildschirmschoner.)
    pub fn busy(&self) -> bool {
        self.phase == Phase::Running && self.focused
    }

    /// Laufendes Spiel anhalten (Prefpane, Copy-Mode).
    pub fn pause(&mut self) {
        if self.phase == Phase::Running {
            self.phase = Phase::Paused;
        }
    }

    /// Fokus verloren (andere Pane, anderes Fenster): ein laufendes Spiel hält an.
    pub fn set_focused(&mut self, focused: bool) {
        if !focused && self.phase == Phase::Running {
            self.phase = Phase::Paused;
        }
        self.focused = focused;
    }

    /// Wann der nächste Schritt fällig ist (`None`: das Bild steht).
    pub fn frame(&self, now: Instant) -> Option<Duration> {
        self.busy()
            .then(|| self.next_step.saturating_duration_since(now))
    }

    /// Wurm bewegen, wenn es Zeit ist. `true`: neu zeichnen.
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.busy() || now < self.next_step {
            return false;
        }
        let interval = self.interval();
        // Nach einer Pause des Rechners nicht im Eiltempo nachholen
        self.next_step = if now.saturating_duration_since(self.next_step) > interval * 2 {
            now + interval
        } else {
            self.next_step + interval
        };
        match self.game.step(&mut self.rng) {
            Step::Moved => {}
            Step::Died => self.died(),
            Step::LevelDone => self.level_done(),
        }
        true
    }

    fn start(&mut self, now: Instant) {
        self.game = Game::new(self.speed);
        self.game.new_round(&mut self.rng);
        self.phase = Phase::Running;
        self.highs = false;
        self.message = None;
        // Der erste Schritt kommt immer im Pro-Tempo
        self.next_step = now + VBLANK * Speed::Pro.ticks();
    }

    fn resume(&mut self, now: Instant) {
        self.phase = Phase::Running;
        self.highs = false;
        self.message = None;
        self.next_step = now + self.interval();
    }

    /// `nibblesDecLives`
    fn died(&mut self) {
        let w = &mut self.game.worm;
        if !self.eternal {
            w.lives -= 1;
        }
        if w.lives > 0 {
            self.message = Some("Player 1 died!");
            self.phase = Phase::Wait(After::NewRound);
            return;
        }
        self.message = Some("GAME OVER");
        self.game.level = self.game.level.min(LEVELS - 1);
        self.phase = if self.scores.rank(w.score).is_some() {
            Phase::Name {
                text: "Unknown".to_string(),
                fresh: true,
            }
        } else {
            Phase::Wait(After::GameOver)
        };
    }

    /// Die Meldung „Level n finished!“ baut `status` aus der Levelnummer.
    fn level_done(&mut self) {
        self.message = None;
        self.phase = Phase::Wait(After::NextLevel);
    }

    fn proceed(&mut self, after: After, now: Instant) {
        match after {
            After::NewRound => {
                self.game.new_round(&mut self.rng);
                self.resume(now);
            }
            After::NextLevel => {
                self.game.next_level(&mut self.rng);
                self.resume(now);
            }
            After::GameOver => {
                self.phase = Phase::Idle;
                self.highs = true;
            }
        }
    }

    fn enter_name(&mut self, name: String) {
        let score = self.game.worm.score;
        self.phase = Phase::Idle;
        self.highs = true;
        self.message = None;
        if let Some(rank) = self.scores.rank(score) {
            self.scores.insert(
                rank,
                HighScore {
                    name,
                    score,
                    level: self.game.level as u8,
                },
            );
            if rank == 0 {
                self.message = Some("You've probably cheated!");
            }
            self.scores.save();
        }
    }

    /// Cheats wie in ft2-clone: Buchstaben mit gehaltenem Shift+Ctrl+Alt.
    fn cheat_key(&mut self, key: &Key) {
        let playing = matches!(self.phase, Phase::Running | Phase::Paused);
        let code = if playing { CHEAT_SKIP } else { CHEAT_LIVES };
        let expected = code.chars().nth(self.cheat);
        if !matches!(key, Key::Char(c) if Some(c.to_ascii_lowercase()) == expected) {
            self.cheat = 0;
            return;
        }
        self.cheat += 1;
        if self.cheat < code.len() {
            return;
        }
        self.cheat = 0;
        if playing {
            self.level_done();
        } else {
            self.eternal ^= true;
            self.message = Some(if self.eternal {
                "Triton productions declares: Eternal lives activated!"
            } else {
                "Triton productions declares: Eternal lives deactivated!"
            });
        }
    }

    /// Tastendruck. Gehaltene Tasten zählen nur beim Steuern und Löschen.
    pub fn key(&mut self, p: &Press, now: Instant) -> Flow {
        if let Phase::Name { text, fresh } = &mut self.phase {
            match (&p.key, p.text) {
                (Key::Backspace, _) => {
                    *fresh = false;
                    text.pop();
                }
                (Key::Enter, _) if !p.repeat => {
                    let name = std::mem::take(text);
                    self.enter_name(name);
                }
                (Key::Escape, _) if !p.repeat => self.enter_name("Unknown".to_string()),
                (_, Some(c)) if !p.repeat && !c.is_control() => {
                    if *fresh {
                        text.clear();
                        *fresh = false;
                    }
                    if text.chars().count() < MAX_NAME {
                        text.push(c);
                    }
                }
                _ => {}
            }
            return Flow::Stay;
        }

        if p.cheat {
            if !p.repeat {
                self.cheat_key(&p.key);
            }
            return Flow::Stay;
        }

        if self.phase == Phase::Running {
            let d = match p.key {
                Key::Right => Some(0),
                Key::Up => Some(1),
                Key::Left => Some(2),
                Key::Down => Some(3),
                _ => None,
            };
            if let Some(d) = d {
                self.game.worm.steer(d);
                return Flow::Stay;
            }
        }
        if p.repeat {
            return Flow::Stay;
        }
        match (&p.key, &self.phase) {
            (Key::Escape, _) => return Flow::Exit,
            (Key::Char('p' | 'r'), Phase::Idle) => self.start(now),
            (Key::Char('p'), Phase::Running) => self.phase = Phase::Paused,
            (Key::Char('p'), Phase::Paused) => self.resume(now),
            // Nach einem Tod: `r` startet die Runde neu, nach Game Over ein neues Spiel
            (Key::Char('r'), Phase::Wait(After::NewRound)) => self.proceed(After::NewRound, now),
            (Key::Char('r'), Phase::Wait(After::GameOver)) => self.start(now),
            (Key::Char('p') | Key::Enter | Key::Space, Phase::Wait(after)) => {
                let after = *after;
                self.proceed(after, now);
            }
            (Key::Char('h'), phase) => {
                if *phase == Phase::Running {
                    self.phase = Phase::Paused;
                }
                self.highs ^= true;
            }
            _ => {}
        }
        Flow::Stay
    }
}

// ---------------------------------------------------------------------------------------------
// Zeichnen

/// Mauern in Abstufungen der Vordergrundfarbe (FT2-Palettenwerte → Deckkraft); der Wurm hat
/// die volle Vordergrundfarbe.
fn wall_alpha(v: u8) -> u8 {
    match v {
        8 | 10 => 95,
        4 | 6 => 140,
        9 | 11 => 175,
        _ => 200,
    }
}

impl Nibbles {
    /// Text rechts in der Statuszeile.
    fn status(&self) -> String {
        let keys = "p play · h highscores · esc exit";
        match &self.phase {
            Phase::Idle => match self.message {
                Some(m) => format!("{m} · {keys}"),
                None => keys.to_string(),
            },
            Phase::Running => "p pause · h highscores · esc exit".to_string(),
            Phase::Paused => "PAUSED · p continue · esc exit".to_string(),
            Phase::Wait(After::NextLevel) => {
                format!("Level {} finished! · p continue", self.game.level + 1)
            }
            Phase::Wait(After::NewRound) => {
                format!("{} · r restart", self.message.unwrap_or(""))
            }
            Phase::Wait(_) => {
                format!("{} · r new game · p continue", self.message.unwrap_or(""))
            }
            Phase::Name { text, .. } => format!("GAME OVER · new highscore! Name: {text}_ Enter"),
        }
    }

    /// Spielfeld (mittig) und Logo rechts daneben im Streifen `area`; `None`: zu klein.
    /// Ein Block ist so breit wie eine Zelle der Schrift und quadratisch.
    fn layout(&self, area: Rect, (cw, ch): (usize, usize)) -> Option<(Rect, Option<Logo>)> {
        let inner = area.inset(self.padding);
        let board = Rect {
            x: area.x + area.w.saturating_sub(W * cw + 1) / 2,
            y: inner.y + ch + ch / 2,
            w: W * cw + 1,
            h: H * cw + 1,
        };
        if board.w > inner.w || board.y + board.h > area.y + area.h {
            return None;
        }
        // Logo halb so hoch wie das Spielfeld (mindestens 1:1), sonst kleiner oder gar nicht
        let x = board.x + board.w + 2 * cw;
        let logo = (1..=(board.h / 182).max(1))
            .rev()
            .find(|k| x + LOGO_W * k <= inner.x + inner.w && LOGO_H * k <= board.h)
            .map(|k| Logo { x, y: board.y, k });
        Some((board, logo))
    }

    /// Zeichnet den Streifen `area`.
    pub fn draw(&self, c: &mut dyn Canvas, font: &mut FontAtlas, theme: &Theme, area: Rect) {
        let (cw, ch) = (font.cell_w, font.cell_h);
        let (bg, fg) = (theme.background, theme.foreground);
        let dim = bg.blend(fg, 150);
        c.fill(area, area.x, area.y, area.w, area.h, bg);
        let inner = area.inset(self.padding);
        let cols = inner.w / cw.max(1);

        let Some((board, logo)) = self.layout(area, (cw, ch)) else {
            let text: String = "Nibbles: window too small · esc exit"
                .chars()
                .take(cols)
                .collect();
            renderer::draw_text(c, area, font, &text, inner.x, inner.y, fg);
            return;
        };

        // Statuszeile mittig: Stand, dann Tasten bzw. Meldung
        let w = &self.game.worm;
        let left = format!(
            "NIBBLES  Level {:02}  Score {:08X}  Lives {:02}",
            self.game.level + 1,
            w.score as u32,
            w.lives
        );
        let right = format!("   {}", self.status());
        let (nl, nr) = (left.chars().count(), right.chars().count());
        let x = (area.x + area.w.saturating_sub((nl + nr) * cw) / 2).max(inner.x);
        renderer::draw_text(c, inner, font, &left, x, inner.y, fg);
        let quiet = matches!(self.phase, Phase::Running | Phase::Idle) && self.message.is_none();
        let color = if quiet { dim } else { fg };
        renderer::draw_text(c, inner, font, &right, x + nl * cw, inner.y, color);

        if self.highs {
            self.draw_highs(c, font, theme, board);
        } else {
            self.draw_board(c, font, theme, board);
        }
        if let Some(logo) = logo {
            logo.draw(c, area, theme);
        }
    }

    fn draw_board(&self, c: &mut dyn Canvas, font: &mut FontAtlas, theme: &Theme, b: Rect) {
        let cw = font.cell_w;
        let (bg, fg) = (theme.background, theme.foreground);
        let grid = bg.blend(fg, 28);
        for x in 0..=W {
            c.fill(b, b.x + x * cw, b.y, 1, b.h, grid);
        }
        for y in 0..=H {
            c.fill(b, b.x, b.y + y * cw, b.w, 1, grid);
        }
        let screen = &self.game.screen;
        for (x, column) in screen.iter().enumerate() {
            for (y, &v) in column.iter().enumerate() {
                if v == EMPTY || v >= NUMBER {
                    continue;
                }
                let color = if v == WORM {
                    fg
                } else {
                    bg.blend(fg, wall_alpha(v))
                };
                c.fill(b, b.x + x * cw + 1, b.y + y * cw + 1, cw - 1, cw - 1, color);
            }
        }
        // Ziffer auf 70 % verkleinert, ihre Tinte mittig über dem Block
        let (nx, ny) = self.game.number_at;
        if screen[nx][ny] >= NUMBER {
            let digit = char::from(b'0' + self.game.number);
            let g = font.rasterize_scaled(digit, DIGIT_SCALE);
            let (gw, gh) = (g.metrics.width, g.metrics.height);
            let centre = |start: usize, size: usize| {
                (start as isize + (cw as isize + 1 - size as isize) / 2).max(0) as usize
            };
            let (x0, y0) = (centre(b.x + nx * cw, gw), centre(b.y + ny * cw, gh));
            for row in 0..gh {
                for col in 0..gw {
                    let a = g.coverage[row * gw + col];
                    let (x, y) = (x0 + col, y0 + row);
                    if a > 0 && b.contains(x as f64, y as f64) {
                        c.tint(Rect { x, y, w: 1, h: 1 }, fg, a);
                    }
                }
            }
        }
    }

    fn draw_highs(&self, c: &mut dyn Canvas, font: &mut FontAtlas, theme: &Theme, b: Rect) {
        let (cw, ch) = (font.cell_w, font.cell_h);
        let (bg, fg) = (theme.background, theme.foreground);
        let dim = bg.blend(fg, 150);
        // Überschrift, halbe Zeile Abstand, zehn Einträge – zur Not etwas enger als die Schrift
        let line_h = ch.min(b.h.saturating_sub(cw) * 2 / 23).max(1);
        let x = b.x + b.w.saturating_sub(45 * cw) / 2;
        let top = b.y + cw / 2;
        renderer::draw_text(c, b, font, "Fasttracker Nibbles Highscore", x, top, fg);
        for (i, h) in self.scores.table.iter().enumerate() {
            let name: String = h.name.chars().take(MAX_NAME).collect();
            let line = format!(
                "{:>2}. {name:<21}  {:08X}  Level {:02}",
                i + 1,
                h.score as u32,
                h.level + 1
            );
            let color = if i % 2 == 0 { fg } else { dim };
            let y = top + line_h + line_h / 2 + i * line_h;
            renderer::draw_text(c, b, font, &line, x, y, color);
        }
    }
}

const LOGO_W: usize = 59;
const LOGO_H: usize = 91;

/// Logo „FT Nibbles“ neben dem Spielfeld, `k`-fach vergrößert.
struct Logo {
    x: usize,
    y: usize,
    k: usize,
}

impl Logo {
    /// Schrift in der Vordergrundfarbe, Schatten abgeschwächt, Hintergrund bleibt frei.
    fn draw(&self, c: &mut dyn Canvas, clip: Rect, theme: &Theme) {
        let fg = theme.foreground;
        let shadow = theme.background.blend(fg, 70);
        let k = self.k;
        for (y, row) in LOGO.iter().enumerate() {
            let bytes = row.as_bytes();
            let mut x = 0;
            while x < bytes.len() {
                let ch = bytes[x];
                let start = x;
                while x < bytes.len() && bytes[x] == ch {
                    x += 1;
                }
                let color = match ch {
                    b'#' => fg,
                    b':' => shadow,
                    _ => continue,
                };
                c.fill(
                    clip,
                    self.x + start * k,
                    self.y + y * k,
                    (x - start) * k,
                    k,
                    color,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key) -> Press {
        Press {
            key,
            text: None,
            cheat: false,
            repeat: false,
        }
    }

    fn typed(c: char) -> Press {
        Press {
            key: Key::Char(c.to_ascii_lowercase()),
            text: Some(c),
            cheat: false,
            repeat: false,
        }
    }

    fn cheat(c: char) -> Press {
        Press {
            cheat: true,
            ..typed(c)
        }
    }

    fn nibbles() -> Nibbles {
        Nibbles::with(Speed::Novice, 6, Scores::default())
    }

    /// Leeres Feld, Wurm bei (x, y) mit Richtung `dir`, ohne Zahl.
    fn open_game(x: u8, y: u8, dir: u8) -> Game {
        let mut g = Game::new(Speed::Pro);
        g.screen = [[EMPTY; H]; W];
        g.worm.body = [(x, y); MAX_LEN + 1];
        g.worm.dir = dir;
        g.screen[x as usize][y as usize] = WORM;
        g
    }

    fn worm_cells(g: &Game) -> usize {
        g.screen.iter().flatten().filter(|&&v| v == WORM).count()
    }

    #[test]
    fn all_stages_are_complete() {
        for (i, s) in STAGES.iter().enumerate() {
            assert!(s.map.iter().all(|r| r.len() == W), "Level {i}");
            let all: String = s.map.concat();
            assert_eq!(all.matches('1').count(), 1, "Level {i}");
            assert!(s.p1_dir < 4);
        }
    }

    #[test]
    fn level_one_starts_like_ft2() {
        let mut g = Game::new(Speed::Pro);
        g.new_round(&mut Rng::new());
        assert_eq!(g.worm.head(), (46, 18));
        assert_eq!(g.worm.dir, 2);
        assert_eq!(g.number, 1);
        let (x, y) = g.number_at;
        assert_eq!(g.screen[x][y], NUMBER + 1);
    }

    #[test]
    fn worm_keeps_its_length() {
        let mut g = open_game(10, 10, 0);
        let mut rng = Rng::new();
        for _ in 0..20 {
            assert_eq!(g.step(&mut rng), Step::Moved);
        }
        assert_eq!(g.worm.head(), (30, 10));
        assert_eq!(worm_cells(&g), 5);
    }

    #[test]
    fn wrap_goes_through_every_edge() {
        let mut rng = Rng::new();
        for (x, y, d, to) in [
            (W - 1, 5, 0, (0, 5)),
            (0, 5, 2, (W - 1, 5)),
            (5, 0, 1, (5, H - 1)),
            (5, H - 1, 3, (5, 0)),
        ] {
            let mut g = open_game(x as u8, y as u8, d);
            assert_eq!(g.step(&mut rng), Step::Moved);
            assert_eq!(g.worm.head(), to);
        }
    }

    #[test]
    fn walls_and_own_tail_kill() {
        let mut g = open_game(10, 10, 0);
        g.screen[11][10] = 4;
        assert_eq!(g.step(&mut Rng::new()), Step::Died);

        let mut g = open_game(10, 10, 0);
        let mut rng = Rng::new();
        g.worm.len = 10;
        for d in [0, 0, 0, 0, 3, 2, 1] {
            g.worm.steer(d);
            let step = g.step(&mut rng);
            if d == 1 {
                assert_eq!(step, Step::Died);
            }
        }
    }

    #[test]
    fn no_turning_back_and_queue_is_limited() {
        let mut g = open_game(10, 10, 0);
        g.worm.steer(2);
        g.step(&mut Rng::new());
        assert_eq!(g.worm.dir, 0);
        for _ in 0..20 {
            g.worm.steer(1);
        }
        assert_eq!(g.worm.queue.len(), QUEUE);
    }

    #[test]
    fn eating_scores_and_grows() {
        let mut g = open_game(10, 10, 0);
        let mut rng = Rng::new();
        g.level = 2;
        g.number = 3;
        g.number_at = (11, 10);
        g.screen[11][10] = NUMBER + 3;
        assert_eq!(g.step(&mut rng), Step::Moved);
        assert_eq!(g.worm.score, 3 * 999 * 3 - 17);
        // Halbe Länge dazu, der erste Block wächst gleich im selben Schritt
        assert_eq!((g.worm.grow, g.worm.len), (1, 6));
        assert_eq!(g.number, 4);
        let (x, y) = g.number_at;
        g.screen[x][y] = EMPTY;
        for _ in 0..10 {
            assert_eq!(g.step(&mut rng), Step::Moved);
        }
        assert_eq!(g.worm.len, 7);
        assert_eq!(worm_cells(&g), 7);
    }

    #[test]
    fn nine_finishes_the_level() {
        let mut g = open_game(10, 10, 0);
        g.number = 9;
        g.number_at = (11, 10);
        g.screen[11][10] = NUMBER + 9;
        assert_eq!(g.step(&mut Rng::new()), Step::LevelDone);
    }

    #[test]
    fn level_bonus_has_the_ft2_overflow() {
        for (speed, bonus) in [
            (Speed::Novice, 0x10000),
            (Speed::Average, 0x10000 - 0x8000),
            (Speed::Pro, 0x10000 - 0x4000),
            (Speed::Triton, 0x10000),
        ] {
            let mut g = Game::new(speed);
            g.next_level(&mut Rng::new());
            assert_eq!(g.worm.score, bonus, "{speed:?}");
            assert_eq!(g.level, 1);
            assert_eq!(g.worm.lives, LIVES + 1);
        }
    }

    #[test]
    fn highscore_rank_and_insert() {
        let mut s = Scores::default();
        assert_eq!(s.rank(0x4000), None);
        assert_eq!(s.rank(0x4001), Some(9));
        assert_eq!(s.rank(0x3000000), Some(0));
        s.insert(
            2,
            HighScore {
                name: "x".into(),
                score: 0x300000,
                level: 3,
            },
        );
        assert_eq!(s.table.len(), 10);
        assert_eq!(s.table[2].name, "x");
        assert_eq!(s.table[9].name, "Tobbe");
    }

    #[test]
    fn scores_file_roundtrip() {
        let s = Scores::default();
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("[[highscore]]"));
        assert_eq!(toml::from_str::<Scores>(&text).unwrap().sanitized(), s);
        // Datei der ersten Version mit Einstellungen: die werden ignoriert
        let old: Scores = toml::from_str("players = 2\nspeed = \"pro\"\ngrid = true").unwrap();
        assert_eq!(old.table.len(), 10);
    }

    #[test]
    fn speed_from_config() {
        #[derive(Deserialize)]
        struct C {
            #[serde(default)]
            nibbles: NibblesConfig,
        }
        let c: C = toml::from_str("").unwrap();
        assert_eq!(c.nibbles.speed, Speed::Novice);
        let c: C = toml::from_str("[nibbles]\nspeed = \"triton\"").unwrap();
        assert_eq!(c.nibbles.speed, Speed::Triton);
    }

    #[test]
    fn konami_code() {
        let mut k = Konami::new();
        let mut seq: Vec<Key> = vec![Key::Up];
        seq.extend(KONAMI.iter().take(9).cloned());
        for key in &seq {
            assert!(!k.push(key));
        }
        assert!(k.push(&Key::Char('A')));
        assert!(!k.push(&Key::Char('a')));
    }

    #[test]
    fn play_pause_highscores_exit() {
        let now = Instant::now();
        let mut n = nibbles();
        assert_eq!(n.phase, Phase::Idle);
        n.key(&typed('p'), now);
        assert_eq!(n.phase, Phase::Running);
        n.key(&typed('p'), now);
        assert_eq!(n.phase, Phase::Paused);
        n.key(&typed('p'), now);
        assert_eq!(n.phase, Phase::Running);
        n.key(&typed('h'), now);
        assert_eq!(n.phase, Phase::Paused);
        assert!(n.highs);
        n.key(&typed('p'), now);
        assert!(!n.highs);
        n.set_focused(false);
        assert_eq!(n.phase, Phase::Paused);
        assert_eq!(n.key(&press(Key::Escape), now), Flow::Exit);
    }

    #[test]
    fn cheats() {
        let now = Instant::now();
        let mut n = nibbles();
        for c in "triton".chars() {
            n.key(&cheat(c), now);
        }
        assert!(n.eternal);
        n.key(&typed('p'), now);
        for c in "skip".chars() {
            n.key(&cheat(c), now);
        }
        assert_eq!(n.phase, Phase::Wait(After::NextLevel));
        n.key(&typed('p'), now);
        assert_eq!(n.game.level, 1);
        assert_eq!(n.phase, Phase::Running);
        n.died();
        assert_eq!(n.game.worm.lives, LIVES + 1);
    }

    #[test]
    fn game_over_asks_for_name() {
        let now = Instant::now();
        let mut n = nibbles();
        n.key(&typed('p'), now);
        n.game.worm.lives = 2;
        n.died();
        assert_eq!(n.phase, Phase::Wait(After::NewRound));
        n.key(&typed('p'), now);
        n.game.worm.lives = 1;
        n.game.worm.score = 0x50000;
        n.died();
        assert!(matches!(n.phase, Phase::Name { .. }));
        // `p` und `h` sind hier Buchstaben des Namens
        for c in "Hap".chars() {
            n.key(&typed(c), now);
        }
        n.key(&press(Key::Enter), now);
        assert_eq!(n.phase, Phase::Idle);
        assert!(n.highs);
        assert_eq!(n.scores.table[5].name, "Hap");
        assert_eq!(n.scores.table[5].score, 0x50000);
    }

    #[test]
    fn board_is_square_centered_with_logo() {
        let n = nibbles();
        let cell = (9, 18);
        let area = Rect {
            x: 0,
            y: 0,
            w: 1000,
            h: n.height(cell, 1000),
        };
        let (board, logo) = n.layout(area, cell).unwrap();
        assert_eq!((board.w, board.h), (W * 9 + 1, H * 9 + 1));
        assert_eq!(board.x + board.w / 2, area.w / 2);
        assert_eq!(board.y + board.h, area.y + area.h - 6);
        let logo = logo.unwrap();
        assert_eq!(logo.k, 1);
        assert!(logo.x > board.x + board.w && logo.x + LOGO_W <= area.w - 6);
        // Kein Platz neben dem Spielfeld: ohne Logo
        let narrow = Rect { w: 500, ..area };
        assert!(n.layout(narrow, cell).unwrap().1.is_none());
        assert_eq!(n.height(cell, 400), 2 * 6 + 18);
        assert!(n.layout(Rect { w: 400, ..area }, cell).is_none());
    }

    #[test]
    fn r_restarts_after_dying() {
        let now = Instant::now();
        let mut n = nibbles();
        n.key(&typed('p'), now);
        n.game.worm.lives = 2;
        n.died();
        n.key(&typed('r'), now);
        assert_eq!(n.phase, Phase::Running);
        assert_eq!(n.game.worm.lives, 1);
        n.died();
        assert_eq!(n.phase, Phase::Wait(After::GameOver));
        n.key(&typed('r'), now);
        assert_eq!(n.phase, Phase::Running);
        assert_eq!((n.game.level, n.game.worm.lives), (0, LIVES));
        // Im laufenden Spiel tut `r` nichts
        n.key(&typed('r'), now);
        assert_eq!(n.phase, Phase::Running);
    }

    #[test]
    fn game_over_without_highscore() {
        let now = Instant::now();
        let mut n = nibbles();
        n.key(&typed('p'), now);
        n.game.worm.lives = 1;
        n.died();
        assert_eq!(n.phase, Phase::Wait(After::GameOver));
        n.key(&press(Key::Enter), now);
        assert_eq!(n.phase, Phase::Idle);
        assert!(n.highs);
    }
}
