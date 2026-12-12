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

#[cfg(test)]
mod tests {
    use super::*;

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
