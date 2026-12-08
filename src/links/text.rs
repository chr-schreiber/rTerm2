//! Links in einer Textzeile finden – reine Textarbeit, ohne Terminal und ohne Dateisystem.

/// Was ein Wort sein könnte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raw {
    /// Mit Schema, z. B. `https://…`, `mailto:…`, `file:///…`
    Url(String),
    /// Mögliche Datei, ohne `:Zeile:Spalte` – ob es sie gibt, prüft erst `links::resolve_path`
    Path(String),
}

/// Ein Fund: Zeichenindizes (Ende inklusive) und was es ist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub start: usize,
    pub end: usize,
    pub raw: Raw,
}

const SCHEMES: &[&str] = &["https://", "http://", "ftp://", "file://", "mailto:"];

/// Trennt Wörter. Klammern gehören zum Wort (URLs wie `…/Foo_(Bar)`), sie werden später abgeschnitten.
fn is_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\0' | '"' | '\'' | '`' | '<' | '>' | '|' | '│')
}

/// Alle Kandidaten einer Zeile, von links nach rechts.
pub fn candidates(chars: &[char]) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if is_separator(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !is_separator(chars[i]) {
            i += 1;
        }
        if let Some(mut c) = classify(&chars[start..i]) {
            c.start += start;
            c.end += start;
            out.push(c);
        }
    }
    out
}

/// Ein Wort einordnen; Indizes relativ zum Wort.
fn classify(word: &[char]) -> Option<Candidate> {
    // URL: Schema irgendwo im Wort, z. B. „(https://…)“ oder „href=https://…“
    for scheme in SCHEMES {
        let scheme: Vec<char> = scheme.chars().collect();
        if let Some(start) = word
            .windows(scheme.len())
            .position(|w| w == scheme.as_slice())
        {
            let len = trim_end(&word[start..]);
            if len <= scheme.len() {
                return None;
            }
            return Some(Candidate {
                start,
                end: start + len - 1,
                raw: Raw::Url(word[start..start + len].iter().collect()),
            });
        }
    }

    // Datei: öffnende Klammern vorne weg, Satzzeichen und überzählige Klammern hinten weg
    let lead = word
        .iter()
        .take_while(|c| matches!(c, '(' | '[' | '{'))
        .count();
    let body = &word[lead..];
    let len = trim_end(body);
    if len == 0 {
        return None;
    }
    let text: String = body[..len].iter().collect();
    let path = strip_line_suffix(&text);
    if !looks_like_path(path) {
        return None;
    }
    Some(Candidate {
        start: lead,
        end: lead + len - 1,
        raw: Raw::Path(path.to_string()),
    })
}

/// Länge ohne Satzzeichen am Ende und ohne schließende Klammern, die keine öffnende haben.
fn trim_end(s: &[char]) -> usize {
    let mut end = s.len();
    while end > 0 {
        let c = s[end - 1];
        let open = match c {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            '.' | ',' | ';' | ':' | '!' | '?' => {
                end -= 1;
                continue;
            }
            _ => break,
        };
        let opens = s[..end].iter().filter(|&&x| x == open).count();
        let closes = s[..end].iter().filter(|&&x| x == c).count();
        if closes > opens {
            end -= 1;
        } else {
            break;
        }
    }
    end
}

/// `src/app.rs:12:5` → `src/app.rs` (Compiler-, grep- und Stacktrace-Ausgaben).
fn strip_line_suffix(s: &str) -> &str {
    let mut s = s;
    for _ in 0..2 {
        match s.rsplit_once(':') {
            Some((head, num))
                if !head.is_empty()
                    && !num.is_empty()
                    && num.bytes().all(|b| b.is_ascii_digit()) =>
            {
                s = head
            }
            _ => break,
        }
    }
    s
}

/// Grobe Vorauswahl, damit nicht jedes Wort im Dateisystem gesucht wird.
fn looks_like_path(s: &str) -> bool {
    !s.starts_with('-') && s.chars().any(|c| c.is_alphanumeric()) && !s.contains("://")
}

/// Prozent-Kodierung für `file://`-URIs.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `file:///tmp/a%20b` → `/tmp/a b` (nur lokale Pfade).
pub fn file_url_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(b) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(line: &str) -> Vec<(String, Raw)> {
        let chars: Vec<char> = line.chars().collect();
        candidates(&chars)
            .into_iter()
            .map(|c| (chars[c.start..=c.end].iter().collect(), c.raw))
            .collect()
    }

    fn url(s: &str) -> Raw {
        Raw::Url(s.into())
    }

    fn path(s: &str) -> Raw {
        Raw::Path(s.into())
    }

    #[test]
    fn urls() {
        assert_eq!(
            find("siehe https://example.com/a?b=1."),
            vec![
                ("siehe".into(), path("siehe")),
                (
                    "https://example.com/a?b=1".into(),
                    url("https://example.com/a?b=1")
                )
            ]
        );
        let found = find("(https://de.wikipedia.org/wiki/Rust_(Programmiersprache))");
        assert_eq!(
            found[0].1,
            url("https://de.wikipedia.org/wiki/Rust_(Programmiersprache)")
        );
        assert_eq!(find("<http://x.de>")[0].1, url("http://x.de"));
        assert_eq!(find("href=\"https://a.b/c\"")[1].1, url("https://a.b/c"));
        assert_eq!(find("mailto:a@b.de,")[0].1, url("mailto:a@b.de"));
        // Nur das Schema ist kein Link
        assert_eq!(find("https://"), vec![]);
    }

    #[test]
    fn paths() {
        assert_eq!(
            find("  --> src/app.rs:1313:17"),
            vec![("src/app.rs:1313:17".into(), path("src/app.rs"))]
        );
        assert_eq!(
            find("~/Downloads,")[0],
            ("~/Downloads".into(), path("~/Downloads"))
        );
        assert_eq!(
            find("(/etc/hosts)")[0],
            ("/etc/hosts".into(), path("/etc/hosts"))
        );
        assert_eq!(find("Cargo.toml  README.md").len(), 2);
        assert_eq!(find("-rw-r--r--  ---  ..."), vec![]);
        assert_eq!(find("│ x │")[0].1, path("x"));
    }

    #[test]
    fn indices_are_chars() {
        let chars: Vec<char> = "äöü https://ü.de".chars().collect();
        let c = &candidates(&chars)[1];
        assert_eq!((c.start, c.end), (4, 15));
    }

    #[test]
    fn line_suffix() {
        assert_eq!(strip_line_suffix("a.rs:12:5"), "a.rs");
        assert_eq!(strip_line_suffix("a.rs:12"), "a.rs");
        assert_eq!(strip_line_suffix("a:b"), "a:b");
        assert_eq!(strip_line_suffix("12"), "12");
    }

    #[test]
    fn uris() {
        assert_eq!(file_uri("/tmp/a b/ä"), "file:///tmp/a%20b/%C3%A4");
        assert_eq!(
            file_url_path("file:///tmp/a%20b/%C3%A4").as_deref(),
            Some("/tmp/a b/ä")
        );
        assert_eq!(
            file_url_path("file://localhost/etc").as_deref(),
            Some("/etc")
        );
        assert_eq!(file_url_path("file://host/etc"), None);
        assert_eq!(file_url_path("file:///x%2").as_deref(), Some("/x%2"));
        assert_eq!(file_url_path("file:///%äx").as_deref(), Some("/%äx"));
    }
}
