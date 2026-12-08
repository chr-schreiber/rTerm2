//! Zeilenumbruch nach Anzeigebreite. Stile bleiben über den Umbruch hinweg erhalten;
//! ein Wort darf aus mehreren Spans bestehen (`**fett**,` bricht nicht vor dem Komma).

use unicode_width::UnicodeWidthChar;

use crate::style::{self, Span, Style};

/// Erzwungener Zeilenumbruch innerhalb der Spans (Markdown: zwei Leerzeichen / `\` am Zeilenende).
pub const HARD_BREAK: &str = "\n";

enum Token {
    /// Teile eines Wortes und seine Breite
    Word(Vec<Span>, usize),
    /// Leerraum (wird zu einem Leerzeichen); Stil wegen unterstrichener Links
    Space(Style),
    Break,
}

fn is_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn tokens(spans: &[Span]) -> Vec<Token> {
    let mut out = Vec::new();
    let mut word: Vec<Span> = Vec::new();
    let mut word_w = 0;
    let end_word = |out: &mut Vec<Token>, word: &mut Vec<Span>, word_w: &mut usize| {
        if !word.is_empty() {
            out.push(Token::Word(std::mem::take(word), *word_w));
            *word_w = 0;
        }
    };
    for span in spans {
        for c in span.text.chars() {
            if c == '\n' {
                end_word(&mut out, &mut word, &mut word_w);
                out.push(Token::Break);
            } else if is_space(c) {
                end_word(&mut out, &mut word, &mut word_w);
                if !matches!(out.last(), Some(Token::Space(_))) {
                    out.push(Token::Space(span.style.clone()));
                }
            } else {
                let mut buf = [0; 4];
                style::push(&mut word, c.encode_utf8(&mut buf), &span.style);
                word_w += c.width().unwrap_or(0);
            }
        }
    }
    end_word(&mut out, &mut word, &mut word_w);
    out
}

/// Bricht `spans` in Zeilen von höchstens `width` Spalten um. Leerraum am Zeilenanfang und
/// -ende fällt weg; zu lange Wörter werden hart getrennt. Ergebnis hat mindestens eine Zeile.
pub fn wrap(spans: &[Span], width: usize) -> Vec<Vec<Span>> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line: Vec<Span> = Vec::new();
    let mut line_w = 0;
    let mut space: Option<Style> = None;

    for tok in tokens(spans) {
        match tok {
            Token::Break => {
                lines.push(std::mem::take(&mut line));
                line_w = 0;
                space = None;
            }
            Token::Space(s) => {
                if line_w > 0 {
                    space = Some(s);
                }
            }
            Token::Word(parts, w) => {
                let gap = usize::from(space.is_some());
                if line_w > 0 && line_w + gap + w > width {
                    // passt nicht mehr: neue Zeile – außer das Wort ist ohnehin zu lang,
                    // dann wird der Rest der Zeile noch aufgefüllt
                    if w <= width || line_w + gap >= width {
                        lines.push(std::mem::take(&mut line));
                        line_w = 0;
                        space = None;
                    }
                }
                if let Some(s) = space.take() {
                    style::push(&mut line, " ", &s);
                    line_w += 1;
                }
                for part in &parts {
                    for c in part.text.chars() {
                        let cw = c.width().unwrap_or(0);
                        if line_w + cw > width && line_w > 0 {
                            lines.push(std::mem::take(&mut line));
                            line_w = 0;
                        }
                        let mut buf = [0; 4];
                        style::push(&mut line, c.encode_utf8(&mut buf), &part.style);
                        line_w += cw;
                    }
                }
            }
        }
    }
    lines.push(line);
    lines
}

/// Zerlegt eine Zeile ohne Rücksicht auf Wörter in Stücke von höchstens `width` Spalten
/// (für Code, dessen Leerzeichen erhalten bleiben müssen).
pub fn chunks(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = vec![String::new()];
    let mut w = 0;
    for c in text.chars() {
        let cw = c.width().unwrap_or(0);
        if w + cw > width && w > 0 {
            out.push(String::new());
            w = 0;
        }
        out.last_mut().unwrap().push(c);
        w += cw;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::paint;

    fn plain(lines: Vec<Vec<Span>>) -> Vec<String> {
        lines.iter().map(|l| paint(l, false, false)).collect()
    }

    #[test]
    fn greedy() {
        let s = [Span::plain("eins zwei  drei vier")];
        assert_eq!(plain(wrap(&s, 9)), ["eins zwei", "drei vier"]);
        assert_eq!(plain(wrap(&s, 100)), ["eins zwei drei vier"]);
        assert_eq!(plain(wrap(&[Span::plain("  a  ")], 10)), ["a"]);
    }

    #[test]
    fn words_across_spans_stay_together() {
        let bold = Style {
            bold: true,
            ..Style::default()
        };
        let s = [
            Span::plain("ab "),
            Span::new("fett", bold.clone()),
            Span::plain(", c"),
        ];
        let lines = wrap(&s, 6);
        assert_eq!(plain(lines.clone()), ["ab", "fett,", "c"]);
        assert_eq!(lines[1][0], Span::new("fett", bold));
    }

    #[test]
    fn long_words_and_breaks() {
        let s = [Span::plain("a abcdefghij b\nc")];
        assert_eq!(plain(wrap(&s, 4)), ["a ab", "cdef", "ghij", "b", "c"]);
        assert_eq!(plain(wrap(&[Span::plain("")], 4)), [""]);
    }

    #[test]
    fn wide_chars() {
        let s = [Span::plain("日本語 テキスト")];
        assert_eq!(plain(wrap(&s, 8)), ["日本語", "テキスト"]);
        assert_eq!(chunks("日本語", 4), ["日本", "語"]);
        assert_eq!(chunks("", 4), [""]);
    }
}
