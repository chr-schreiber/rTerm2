//! Text mit Stil: Spans, SGR-Farben (nur die 16 ANSI-Farben → das Farbschema des Terminals gilt),
//! OSC-8-Hyperlinks und das Bereinigen von Eingabetext.

use std::rc::Rc;

use unicode_width::UnicodeWidthStr;

/// ANSI-Farben (Index in die 16er-Palette des Terminals)
pub const RED: u8 = 1;
pub const GREEN: u8 = 2;
pub const YELLOW: u8 = 3;
pub const BLUE: u8 = 4;
pub const MAGENTA: u8 = 5;
pub const CYAN: u8 = 6;
/// „Hell-Schwarz“ – Rahmen, Zitatstrich, Nebensächliches
pub const GRAY: u8 = 8;

/// Ziel eines Hyperlinks; `id` hält umgebrochene Teile eines Links zusammen (OSC 8 `id=`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub url: Rc<str>,
    pub id: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub fg: Option<u8>,
    pub link: Option<Link>,
}

impl Style {
    pub fn fg(color: u8) -> Self {
        Self {
            fg: Some(color),
            ..Self::default()
        }
    }

    /// SGR-Parameter ohne Link, z. B. `"0;1;34"`.
    fn sgr(&self) -> String {
        let mut s = String::from("0");
        for (on, code) in [
            (self.bold, "1"),
            (self.dim, "2"),
            (self.italic, "3"),
            (self.underline, "4"),
            (self.strike, "9"),
        ] {
            if on {
                s.push(';');
                s.push_str(code);
            }
        }
        if let Some(c) = self.fg {
            let code = if c < 8 {
                30 + c as u32
            } else {
                90 + (c as u32 - 8)
            };
            s.push_str(&format!(";{code}"));
        }
        s
    }

    fn same_look(&self, other: &Style) -> bool {
        self.bold == other.bold
            && self.dim == other.dim
            && self.italic == other.italic
            && self.underline == other.underline
            && self.strike == other.strike
            && self.fg == other.fg
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

impl Span {
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Self {
            text: text.into(),
            style,
        }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Self::new(text, Style::default())
    }

    pub fn width(&self) -> usize {
        self.text.width()
    }
}

pub fn width(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

/// Hängt Text an; gleicher Stil wie der letzte Span → zusammenfassen.
pub fn push(line: &mut Vec<Span>, text: &str, style: &Style) {
    if text.is_empty() {
        return;
    }
    match line.last_mut() {
        Some(last) if last.style == *style => last.text.push_str(text),
        _ => line.push(Span::new(text, style.clone())),
    }
}

/// Eine Zeile mit Escape-Sequenzen. `color`: SGR, `links`: OSC 8.
pub fn paint(line: &[Span], color: bool, links: bool) -> String {
    let mut out = String::new();
    let plain = Style::default();
    let mut look = &plain;
    let mut link: Option<&Link> = None;
    for span in line {
        if span.text.is_empty() {
            continue;
        }
        if links && span.style.link.as_ref() != link {
            if link.is_some() {
                out.push_str("\x1b]8;;\x1b\\");
            }
            if let Some(l) = &span.style.link {
                out.push_str(&format!("\x1b]8;id=mdv{};{}\x1b\\", l.id, l.url));
            }
            link = span.style.link.as_ref();
        }
        if color && !span.style.same_look(look) {
            out.push_str(&format!("\x1b[{}m", span.style.sgr()));
            look = &span.style;
        }
        out.push_str(&span.text);
    }
    if link.is_some() {
        out.push_str("\x1b]8;;\x1b\\");
    }
    if !look.same_look(&plain) {
        out.push_str("\x1b[0m");
    }
    out
}

/// Steuerzeichen entfernen (C0 außer Tab/Zeilenumbruch, DEL, C1 – also auch ESC):
/// Eine Markdown-Datei darf keine eigenen Escape-Sequenzen ans Terminal schicken.
pub fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

/// Leerzeichen/Text auf Breite `w` auffüllen bzw. ausrichten.
pub fn pad(line: &mut Vec<Span>, w: usize, align: Align) {
    let have = width(line);
    if have >= w {
        return;
    }
    let gap = w - have;
    let (left, right) = match align {
        Align::Left => (0, gap),
        Align::Right => (gap, 0),
        Align::Center => (gap / 2, gap - gap / 2),
    };
    if left > 0 {
        line.insert(0, Span::plain(" ".repeat(left)));
    }
    if right > 0 {
        line.push(Span::plain(" ".repeat(right)));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sgr_and_reset() {
        let bold_blue = Style {
            bold: true,
            fg: Some(BLUE),
            ..Style::default()
        };
        let line = vec![Span::new("a", bold_blue), Span::plain("b")];
        assert_eq!(paint(&line, true, true), "\x1b[0;1;34ma\x1b[0mb");
        assert_eq!(paint(&line, false, true), "ab");
        let gray = vec![Span::new("x", Style::fg(GRAY))];
        assert_eq!(paint(&gray, true, false), "\x1b[0;90mx\x1b[0m");
    }

    #[test]
    fn osc8_links() {
        let link = Link {
            url: "https://x.de".into(),
            id: 7,
        };
        let style = Style {
            link: Some(link),
            ..Style::default()
        };
        let line = vec![Span::plain("a "), Span::new("x", style), Span::plain(" b")];
        assert_eq!(
            paint(&line, false, true),
            "a \x1b]8;id=mdv7;https://x.de\x1b\\x\x1b]8;;\x1b\\ b"
        );
        assert_eq!(paint(&line, false, false), "a x b");
    }

    #[test]
    fn strips_control_chars() {
        assert_eq!(sanitize("a\x1b[31mb\x07\u{9b}c\td\n"), "a[31mbc\td\n");
    }

    #[test]
    fn padding() {
        let mut l = vec![Span::plain("ab")];
        pad(&mut l, 5, Align::Center);
        assert_eq!(paint(&l, false, false), " ab  ");
        let mut l = vec![Span::plain("ab")];
        pad(&mut l, 4, Align::Right);
        assert_eq!(paint(&l, false, false), "  ab");
    }
}
