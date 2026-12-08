//! Klickbare Links wie in iTerm2: URLs, Dateipfade und OSC-8-Hyperlinks (`ls --hyperlink`).
//!
//! Gesucht wird nur bei Bedarf – in der Zeile unter der Maus bzw. im sichtbaren Bereich für
//! Tab im Copy-Mode. Ob ein Wort eine Datei ist, entscheidet das Dateisystem (relativ zum
//! Arbeitsverzeichnis des Programms im Vordergrund).

mod text;

use std::path::{Path, PathBuf};
use std::process::Command;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::Term;

use text::Raw;

/// Höchstens so viele umgebrochene Zeilen gehören zu einer logischen Zeile.
const MAX_WRAPPED_ROWS: i32 = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Path(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Zellen des Links (für Unterstreichen und Treffer)
    pub range: Match,
    pub target: Target,
}

/// Link an einer Zelle.
pub fn link_at<T: EventListener>(term: &Term<T>, point: Point, cwd: Option<&Path>) -> Option<Link> {
    let (chars, points) = logical_line(term, point.line);
    links_in(term, &chars, &points, cwd)
        .into_iter()
        .find(|l| l.range.contains(&point))
}

/// Alle Links im sichtbaren Bereich, von oben nach unten.
pub fn visible_links<T: EventListener>(term: &Term<T>, cwd: Option<&Path>) -> Vec<Link> {
    let offset = term.grid().display_offset() as i32;
    let first = Line(-offset);
    let last = Line(term.screen_lines() as i32 - 1 - offset);
    let mut out = Vec::new();
    let mut line = first;
    while line <= last {
        let (chars, points) = logical_line(term, line);
        let next = points.last().map_or(line.0 + 1, |p| p.line.0 + 1);
        out.extend(links_in(term, &chars, &points, cwd));
        line = Line(next);
    }
    out
}

/// Die logische Zeile um `line` – über umgebrochene Zeilen hinweg – als Zeichen mit ihren Zellen.
fn logical_line<T: EventListener>(term: &Term<T>, line: Line) -> (Vec<char>, Vec<Point>) {
    let grid = term.grid();
    let cols = term.columns();
    let (top, bottom) = (term.topmost_line(), term.bottommost_line());
    let wraps = |l: i32| {
        grid[Line(l)][Column(cols - 1)]
            .flags
            .contains(Flags::WRAPLINE)
    };

    let mut start = line.0;
    while start > top.0 && line.0 - start < MAX_WRAPPED_ROWS && wraps(start - 1) {
        start -= 1;
    }
    let mut end = line.0;
    while end < bottom.0 && end - line.0 < MAX_WRAPPED_ROWS && wraps(end) {
        end += 1;
    }

    let mut chars = Vec::new();
    let mut points = Vec::new();
    for l in start..=end {
        let row = &grid[Line(l)];
        for c in 0..cols {
            let cell = &row[Column(c)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            chars.push(cell.c);
            points.push(Point::new(Line(l), Column(c)));
        }
    }
    (chars, points)
}

/// Links einer logischen Zeile: zuerst OSC-8-Hyperlinks, dann erkannte URLs und Dateien.
fn links_in<T: EventListener>(
    term: &Term<T>,
    chars: &[char],
    points: &[Point],
    cwd: Option<&Path>,
) -> Vec<Link> {
    let grid = term.grid();
    let mut links = Vec::new();

    // OSC 8: zusammenhängende Zellen mit derselben URI
    let mut i = 0;
    while i < points.len() {
        let Some(uri) = grid[points[i]].hyperlink().map(|h| h.uri().to_string()) else {
            i += 1;
            continue;
        };
        let start = i;
        while i + 1 < points.len()
            && grid[points[i + 1]]
                .hyperlink()
                .is_some_and(|h| h.uri() == uri)
        {
            i += 1;
        }
        if let Some(target) = url_target(&uri) {
            links.push(Link {
                range: points[start]..=points[i],
                target,
            });
        }
        i += 1;
    }

    let home = dirs::home_dir();
    for c in text::candidates(chars) {
        let range = points[c.start]..=points[c.end];
        if links
            .iter()
            .any(|l| l.range.contains(range.start()) || l.range.contains(range.end()))
        {
            continue;
        }
        let target = match c.raw {
            Raw::Url(url) => url_target(&url),
            Raw::Path(p) => resolve_path(&p, cwd, home.as_deref()).map(Target::Path),
        };
        if let Some(target) = target {
            links.push(Link { range, target });
        }
    }
    links.sort_by_key(|l| *l.range.start());
    links
}

/// `file://` wird zur Datei (öffnet den Dateibrowser), alles andere bleibt URL.
fn url_target(url: &str) -> Option<Target> {
    if url.starts_with("file://") {
        let path = PathBuf::from(text::file_url_path(url)?);
        return path.exists().then_some(Target::Path(path));
    }
    Some(Target::Url(url.to_string()))
}

/// Pfad auflösen (`~`, absolut, relativ zu `cwd`); nur wenn es ihn gibt.
fn resolve_path(raw: &str, cwd: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let path = if raw == "~" {
        home?.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home?.join(rest)
    } else if raw.starts_with('/') {
        PathBuf::from(raw)
    } else {
        cwd?.join(raw)
    };
    path.exists().then_some(path)
}

/// Link öffnen: URLs im Webbrowser, Dateien und Ordner im Dateibrowser.
/// Läuft im Hintergrund; schlägt ein Weg fehl, wird der nächste versucht.
pub fn open(target: &Target) {
    let attempts = commands(target);
    log::info!("Link öffnen: {target:?}");
    std::thread::spawn(move || {
        for mut cmd in attempts {
            match cmd.status() {
                Ok(s) if s.success() => return,
                Ok(s) => log::debug!("{cmd:?} → {s}"),
                Err(e) => log::debug!("{cmd:?} → {e}"),
            }
        }
        log::warn!("Link ließ sich nicht öffnen");
    });
}

fn cmd(program: &str, args: &[&str]) -> Command {
    let mut c = Command::new(program);
    c.args(args);
    c
}

#[cfg(target_os = "macos")]
fn commands(target: &Target) -> Vec<Command> {
    match target {
        Target::Url(url) => vec![cmd("open", &[url.as_str()])],
        Target::Path(p) if p.is_dir() => vec![cmd("open", &[&*p.to_string_lossy()])],
        // Im Finder zeigen und markieren
        Target::Path(p) => vec![cmd("open", &["-R", &*p.to_string_lossy()])],
    }
}

#[cfg(not(target_os = "macos"))]
fn commands(target: &Target) -> Vec<Command> {
    match target {
        Target::Url(url) => vec![cmd("xdg-open", &[url.as_str()])],
        Target::Path(p) if p.is_dir() => vec![cmd("xdg-open", &[&*p.to_string_lossy()])],
        Target::Path(p) => {
            // Datei im Dateimanager markieren (Nautilus, Dolphin, Nemo, Thunar …),
            // sonst wenigstens den Ordner öffnen.
            let uri = text::file_uri(&p.to_string_lossy());
            let parent = p.parent().unwrap_or(Path::new("/")).to_string_lossy();
            let items = format!("array:string:{uri}");
            vec![
                cmd(
                    "dbus-send",
                    &[
                        "--session",
                        "--print-reply",
                        "--dest=org.freedesktop.FileManager1",
                        "--type=method_call",
                        "/org/freedesktop/FileManager1",
                        "org.freedesktop.FileManager1.ShowItems",
                        items.as_str(),
                        "string:",
                    ],
                ),
                cmd("xdg-open", &[&*parent]),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve() {
        let dir = std::env::temp_dir();
        let home = Path::new("/");
        assert_eq!(resolve_path("/", None, None), Some(PathBuf::from("/")));
        assert_eq!(
            resolve_path("~", None, Some(home)),
            Some(PathBuf::from("/"))
        );
        assert_eq!(
            resolve_path("~/etc", None, Some(home)),
            Some(PathBuf::from("/etc"))
        );
        assert_eq!(resolve_path("gibt-es-nicht-4711", Some(&dir), None), None);
        assert_eq!(resolve_path("relativ", None, None), None);
    }

    #[test]
    fn file_urls() {
        assert_eq!(
            url_target("file:///"),
            Some(Target::Path(PathBuf::from("/")))
        );
        assert_eq!(url_target("file:///gibt-es-nicht-4711"), None);
        assert_eq!(
            url_target("https://x.de"),
            Some(Target::Url("https://x.de".into()))
        );
    }
}
