//! Schreibt Einstellungen zurück in die config.toml, ohne Kommentare oder Formatierung des Nutzers zu verlieren.

use std::path::Path;

/// Ersetzt bzw. ergänzt die Zeile `key = "value"` auf oberster Ebene (vor der ersten `[Sektion]`).
pub fn set_top_level_line(text: &str, key: &str, value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    let new_line = format!("{key} = \"{escaped}\"");

    let mut out: Vec<String> = Vec::new();
    let mut replaced = false;
    let mut in_top_level = true;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            in_top_level = false;
        }
        let is_key = trimmed
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='));
        if in_top_level && is_key && !replaced {
            out.push(new_line.clone());
            replaced = true;
        } else {
            out.push(line.to_string());
        }
    }
    if !replaced {
        out.insert(0, new_line);
    }
    let mut result = out.join("\n");
    result.push('\n');
    result
}

/// Speichert den Schemanamen in der Config-Datei (legt sie bei Bedarf an).
pub fn save_theme(config_path: &Path, name: &str) -> std::io::Result<()> {
    save_top_level(config_path, "theme", name)
}

/// Speichert `key = "value"` auf oberster Ebene der Config-Datei (legt sie bei Bedarf an).
pub fn save_top_level(config_path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    let text = std::fs::read_to_string(config_path).unwrap_or_default();
    if let Some(dir) = config_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(config_path, set_top_level_line(&text, key, value))
}

/// Ersetzt bzw. ergänzt `key = value` in der Sektion `[section]`; `value` ist schon TOML
/// (`"melt"`, `10`). Ein Kommentar hinter dem alten Wert bleibt stehen. Fehlt die Sektion, kommt
/// sie ans Ende; fehlt der Schlüssel, steht er gleich unter der Sektionszeile.
pub fn set_section_line(text: &str, section: &str, key: &str, value: &str) -> String {
    let header = format!("[{section}]");
    let mut out: Vec<String> = Vec::new();
    let mut in_section = false;
    let mut header_at = None;
    let mut replaced = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            in_section = strip_comment(trimmed).trim_end() == header;
            if in_section && header_at.is_none() {
                header_at = Some(out.len());
            }
        }
        let is_key = trimmed
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='));
        if in_section && is_key && !replaced {
            let old = strip_comment(line);
            let new_line = format!("{key} = {value}");
            out.push(match line.get(old.len()..).filter(|c| !c.is_empty()) {
                // Kommentar an derselben Spalte wie vorher, mindestens ein Leerzeichen Abstand
                Some(comment) => {
                    let hash = comment.trim_start();
                    let old_col = old.chars().count() + comment.chars().count()
                        - hash.chars().count();
                    let col = old_col.max(new_line.chars().count() + 1);
                    format!("{new_line:<col$}{hash}")
                }
                None => new_line,
            });
            replaced = true;
        } else {
            out.push(line.to_string());
        }
    }
    if !replaced {
        let new_line = format!("{key} = {value}");
        match header_at {
            Some(i) => out.insert(i + 1, new_line),
            None => {
                if out.last().is_some_and(|l| !l.trim().is_empty()) {
                    out.push(String::new());
                }
                out.push(header);
                out.push(new_line);
            }
        }
    }
    let mut result = out.join("\n");
    result.push('\n');
    result
}

/// Teil der Zeile vor einem `#`-Kommentar (Leerzeichen davor gehören zum Kommentar);
/// `#` in Anführungszeichen zählt nicht.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return line[..i].trim_end(),
            _ => {}
        }
    }
    line
}

/// Speichert `key = value` (schon TOML) in der Sektion `[section]` der Config-Datei.
pub fn save_in_section(
    config_path: &Path,
    section: &str,
    key: &str,
    value: &str,
) -> std::io::Result<()> {
    let text = std::fs::read_to_string(config_path).unwrap_or_default();
    if let Some(dir) = config_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(config_path, set_section_line(&text, section, key, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_replaces_and_keeps_comment() {
        let cfg = "theme = \"Nord\"\n[screensaver]\ntimeout = 10        # Minuten\nstyle = \"random\"\n\n[links]\nstyle = \"x\"\n";
        let cfg = set_section_line(cfg, "screensaver", "timeout", "5");
        let cfg = set_section_line(&cfg, "screensaver", "style", "\"matrix\"");
        assert_eq!(
            cfg,
            "theme = \"Nord\"\n[screensaver]\ntimeout = 5         # Minuten\nstyle = \"matrix\"\n\n[links]\nstyle = \"x\"\n"
        );
        // Neuer Wert länger als der alte: Kommentar rückt nach
        assert_eq!(
            set_section_line("[s]\nk = 1 # c\n", "s", "k", "120"),
            "[s]\nk = 120 # c\n"
        );
        // `#` im String ist kein Kommentar
        assert_eq!(
            set_section_line("[s]\nk = \"a#b\"\n", "s", "k", "\"c\""),
            "[s]\nk = \"c\"\n"
        );
    }

    #[test]
    fn section_or_key_missing() {
        assert_eq!(
            set_section_line("theme = \"Nord\"\n", "screensaver", "timeout", "0"),
            "theme = \"Nord\"\n\n[screensaver]\ntimeout = 0\n"
        );
        assert_eq!(set_section_line("", "s", "k", "1"), "[s]\nk = 1\n");
        assert_eq!(
            set_section_line("[s] # x\nother = 2\n[t]\nk = 9\n", "s", "k", "1"),
            "[s] # x\nk = 1\nother = 2\n[t]\nk = 9\n"
        );
        // Auskommentierte Zeile bleibt, der Schlüssel kommt dazu
        assert_eq!(
            set_section_line("[s]\n# k = 3\n", "s", "k", "1"),
            "[s]\nk = 1\n# k = 3\n"
        );
    }

    #[test]
    fn replaces_existing_line() {
        let cfg = "# meine Config\ntheme = \"Nord\"  \npadding = 4\n\n[font]\nsize = 13.0\n";
        assert_eq!(
            set_top_level_line(cfg, "theme", "Dracula"),
            "# meine Config\ntheme = \"Dracula\"\npadding = 4\n\n[font]\nsize = 13.0\n"
        );
    }

    #[test]
    fn inserts_on_top_and_ignores_sections() {
        let cfg = "[font]\ntheme = \"nicht hier\"\n";
        assert_eq!(
            set_top_level_line(cfg, "theme", "Nord"),
            "theme = \"Nord\"\n[font]\ntheme = \"nicht hier\"\n"
        );
        assert_eq!(set_top_level_line("", "theme", "Nord"), "theme = \"Nord\"\n");
        assert!(set_top_level_line("themes_dir = 1\n", "theme", "X")
            .starts_with("theme = \"X\"\nthemes_dir"));
    }

    #[test]
    fn other_keys() {
        let cfg = "theme = \"Nord\"\npointer = \"c64\"\n[font]\n";
        assert_eq!(
            set_top_level_line(cfg, "pointer", "amiga"),
            "theme = \"Nord\"\npointer = \"amiga\"\n[font]\n"
        );
        // `pointer_x` ist ein anderer Schlüssel
        assert!(set_top_level_line("pointer_x = 1\n", "pointer", "dos")
            .starts_with("pointer = \"dos\"\npointer_x"));
    }

    #[test]
    fn escapes_quotes_and_writes_file() {
        assert_eq!(set_top_level_line("", "theme", "A \"B\""), "theme = \"A \\\"B\\\"\"\n");
        let dir = std::env::temp_dir().join(format!("rterm2-test-{}", std::process::id()));
        let path = dir.join("sub").join("config.toml");
        save_theme(&path, "Nord").unwrap();
        save_theme(&path, "Dracula").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "theme = \"Dracula\"\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
