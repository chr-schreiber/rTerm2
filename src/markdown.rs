//! Markdown-Dateien gerendert öffnen: Ctrl+Klick auf eine `.md`-Datei startet in einer neuen
//! Pane `mdv DATEI | less -R` (mdv = Markdown-Viewer aus diesem Repo, eigenes Binary).

use std::path::{Path, PathBuf};

use crate::pane::Command;

/// Endungen, die als Markdown gelten (Groß-/Kleinschreibung egal).
const EXTENSIONS: [&str; 5] = ["md", "markdown", "mdown", "mkd", "mkdn"];

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        && path.is_file()
}

/// `mdv` neben dem eigenen Programm (`~/.local/bin`, `/usr/bin`, `rTerm2.app/Contents/MacOS`),
/// sonst im `PATH`.
pub fn find_mdv() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    let beside = exe.as_deref().and_then(Path::parent).map(|d| d.join("mdv"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside
        .into_iter()
        .chain(std::env::split_paths(&path).map(|d| d.join("mdv")))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `sh -c 'mdv -- DATEI | less -R'`. Pfade als Argumente (`$1`, `$2`) → kein Quoting-Problem.
/// `-+F`: kein „quit if one screen“, auch wenn `$LESS` es setzt – sonst ginge die Pane bei
/// kurzen Dateien sofort wieder zu. `q` beendet less und schließt damit die Pane.
pub fn viewer_command(mdv: &Path, file: &Path) -> Command {
    Command {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            r#""$1" -- "$2" | less -R -+F"#.into(),
            "mdv".into(),
            mdv.to_string_lossy().into_owned(),
            file.to_string_lossy().into_owned(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_files() {
        let dir = std::env::temp_dir().join(format!("rterm2-md-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("README.MD");
        std::fs::write(&f, "# x").unwrap();
        assert!(is_markdown(&f));
        assert!(!is_markdown(&dir.join("fehlt.md")));
        assert!(!is_markdown(&dir)); // Ordner
        let txt = dir.join("a.txt");
        std::fs::write(&txt, "x").unwrap();
        assert!(!is_markdown(&txt));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn command_passes_paths_as_arguments() {
        let c = viewer_command(Path::new("/usr/bin/mdv"), Path::new("/tmp/a b's.md"));
        assert_eq!(c.program, "/bin/sh");
        assert_eq!(c.args[3], "/usr/bin/mdv");
        assert_eq!(c.args[4], "/tmp/a b's.md");
        assert!(!c.args[1].contains("a b"));
    }

    #[test]
    fn parse_shell_line() {
        assert_eq!(
            Command::parse(" /usr/bin/fish  -l "),
            Some(Command {
                program: "/usr/bin/fish".into(),
                args: vec!["-l".into()]
            })
        );
        assert_eq!(Command::parse("  "), None);
    }
}
