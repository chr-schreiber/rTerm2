//! mdv – Markdown im Terminal anzeigen (Teil von rTerm2, läuft aber in jedem Terminal).
//!
//! `mdv DATEI | less -R`; rTerm2 öffnet `.md`-Dateien per Ctrl+Klick genau so in einer neuen Pane.

mod render;
mod style;
mod table;
mod wrap;

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use render::Options;

const USAGE: &str = "\
mdv – render Markdown in the terminal

Usage: mdv [OPTIONS] [FILE]...
       mdv README.md | less -R

Without FILE (or with -) mdv reads standard input.

Options:
  -w, --width N        terminal width (default: detected, then $COLUMNS, then 80)
      --max-width N    wrap running text at most at N columns (default 100, 0 = no limit)
      --color WHEN     always (default, also into pipes), never, auto (only on a terminal)
      --no-links       no OSC 8 hyperlinks; show the URL after the link text instead
  -h, --help           this help
  -V, --version        version

NO_COLOR in the environment switches colors off.";

#[derive(Debug, PartialEq)]
enum Color {
    Always,
    Never,
    Auto,
}

#[derive(Debug)]
struct Args {
    files: Vec<String>,
    width: Option<usize>,
    max_width: usize,
    color: Color,
    links: bool,
}

/// `Ok(None)`: Hilfe/Version wurde ausgegeben.
fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Option<Args>, String> {
    let mut a = Args {
        files: Vec::new(),
        width: None,
        max_width: 100,
        color: Color::Always,
        links: true,
    };
    let mut it = args.into_iter();
    let mut only_files = false;
    while let Some(arg) = it.next() {
        if only_files || arg == "-" || !arg.starts_with('-') {
            a.files.push(arg);
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = |what: &str| -> Result<String, String> {
            inline
                .clone()
                .or_else(|| it.next())
                .ok_or_else(|| format!("{what} needs a value"))
        };
        let number = |s: String, what: &str| -> Result<usize, String> {
            s.parse::<usize>()
                .map_err(|_| format!("{what}: '{s}' is not a number"))
        };
        match name.as_str() {
            "--" => only_files = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("mdv {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-w" | "--width" => {
                let w = number(value("--width")?, "--width")?;
                a.width = Some(w.max(1));
            }
            "--max-width" => a.max_width = number(value("--max-width")?, "--max-width")?,
            "--color" | "--colour" => {
                a.color = match value("--color")?.as_str() {
                    "always" => Color::Always,
                    "never" => Color::Never,
                    "auto" => Color::Auto,
                    v => return Err(format!("--color: '{v}' (always, never, auto)")),
                }
            }
            "--no-links" => a.links = false,
            _ => {
                // -w80
                if let Some(w) = name.strip_prefix("-w").filter(|w| !w.is_empty()) {
                    a.width = Some(number(w.to_string(), "-w")?.max(1));
                } else {
                    return Err(format!("unknown option '{arg}'"));
                }
            }
        }
    }
    if a.files.is_empty() {
        a.files.push("-".into());
    }
    Ok(Some(a))
}

/// Breite des Terminals: stdout, stderr, stdin, /dev/tty (bei `mdv f | less` ist stdout eine Pipe).
fn terminal_width() -> Option<usize> {
    use std::os::fd::AsRawFd;
    fn cols(fd: i32) -> Option<usize> {
        // SAFETY: winsize ist ein reines C-Struct; ioctl schreibt nur hinein.
        unsafe {
            let mut ws: libc::winsize = std::mem::zeroed();
            (libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 0)
                .then_some(ws.ws_col as usize)
        }
    }
    [1, 2, 0].into_iter().find_map(cols).or_else(|| {
        let tty = std::fs::File::open("/dev/tty").ok()?;
        cols(tty.as_raw_fd())
    })
}

fn read_input(file: &str) -> std::io::Result<(String, Option<PathBuf>)> {
    let mut bytes = Vec::new();
    let base = if file == "-" {
        std::io::stdin().read_to_end(&mut bytes)?;
        None
    } else {
        let path = Path::new(file);
        bytes = std::fs::read(path)?;
        let dir = path.parent().filter(|p| !p.as_os_str().is_empty());
        Some(std::fs::canonicalize(dir.unwrap_or(Path::new("."))).unwrap_or_default())
    };
    Ok((String::from_utf8_lossy(&bytes).into_owned(), base))
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mdv: {e}\nTry 'mdv --help'.");
            return ExitCode::from(2);
        }
    };
    let color = std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && match args.color {
            Color::Always => true,
            Color::Never => false,
            Color::Auto => std::io::stdout().is_terminal(),
        };
    let width = args
        .width
        .or_else(terminal_width)
        .or_else(|| std::env::var("COLUMNS").ok()?.parse().ok())
        .unwrap_or(80);

    let mut out = std::io::stdout().lock();
    let mut status = ExitCode::SUCCESS;
    for (i, file) in args.files.iter().enumerate() {
        let (src, base) = match read_input(file) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("mdv: {file}: {e}");
                status = ExitCode::FAILURE;
                continue;
            }
        };
        let opts = Options {
            width,
            max_width: args.max_width,
            color,
            // OSC 8 ist eine Escape-Sequenz – ohne Farben auch ohne Links
            links: args.links && color,
            base,
        };
        let mut text = render::render(&src, &opts);
        if i > 0 {
            text.insert(0, '\n');
        }
        if let Err(e) = out.write_all(text.as_bytes()).and_then(|_| out.flush()) {
            // `| less` mit q beendet: kein Fehler
            if e.kind() == std::io::ErrorKind::BrokenPipe {
                return status;
            }
            eprintln!("mdv: {e}");
            return ExitCode::FAILURE;
        }
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Args {
        parse_args(args.iter().map(|s| s.to_string()))
            .unwrap()
            .unwrap()
    }

    #[test]
    fn args() {
        let a = parse(&[]);
        assert_eq!(a.files, ["-"]);
        assert_eq!(a.color, Color::Always);
        let a = parse(&[
            "-w",
            "60",
            "--color=never",
            "a.md",
            "--no-links",
            "--",
            "-b.md",
        ]);
        assert_eq!(a.width, Some(60));
        assert_eq!(a.color, Color::Never);
        assert!(!a.links);
        assert_eq!(a.files, ["a.md", "-b.md"]);
        assert_eq!(parse(&["-w72"]).width, Some(72));
        assert_eq!(parse(&["--max-width", "0"]).max_width, 0);
        assert!(parse_args(["--bogus".to_string()]).is_err());
        assert!(parse_args(["-w".to_string()]).is_err());
        assert!(parse_args(["-w".to_string(), "x".to_string()]).is_err());
    }
}
