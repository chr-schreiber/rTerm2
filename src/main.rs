mod app;
mod clipboard;
mod config;
mod copymode;
mod crt;
mod cursor;
mod decor;
mod effects;
mod font;
mod gpu;
mod input;
mod keymap;
mod layout;
mod links;
mod markdown;
mod mouse;
mod nibbles;
mod overlay;
mod pane;
mod persist;
mod picker;
mod pointer;
mod poll;
mod procname;
mod quad;
mod renderer;
mod screensaver;
mod tab;
mod tabbar;
mod theme;

use winit::event_loop::EventLoop;

fn main() -> anyhow::Result<()> {
    env_logger::init();

    // Setzt TERM / COLORTERM für die Kindprozesse (xterm-256color bzw. alacritty, falls terminfo vorhanden).
    alacritty_terminal::tty::setup_env();
    ensure_utf8_locale();

    let config = config::Config::load()?;
    let mut themes = theme::ThemeLibrary::load();
    let default_idx = themes.index_of(theme::DEFAULT_THEME).unwrap_or(0);
    let theme_idx = match config.theme.as_deref() {
        Some(spec) => themes.resolve(spec).unwrap_or_else(|e| {
            eprintln!("{}: {e:#}", config::APP_NAME);
            default_idx
        }),
        None => default_idx,
    };

    let event_loop = EventLoop::<app::UserEvent>::with_user_event().build()?;
    let mut app = app::App::new(event_loop.create_proxy(), config, themes, theme_idx);
    event_loop.run_app(&mut app)?;
    Ok(())
}

/// macOS: Aus dem Finder gestartete Apps bekommen kein `LANG` – die Shell liefe dann ohne UTF-8
/// (kaputte Umlaute). Wie Terminal.app/iTerm2 aus der Systemsprache ableiten, z. B. `de_DE.UTF-8`.
#[cfg(target_os = "macos")]
fn ensure_utf8_locale() {
    if std::env::var_os("LANG").is_some() {
        return;
    }
    let locale = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        // "de_DE@rg=dezzzz" → "de_DE"
        .and_then(|l| l.split('@').next().map(str::to_string))
        .filter(|l| !l.is_empty() && l.contains('_'))
        .unwrap_or_else(|| "en_US".to_string());
    std::env::set_var("LANG", format!("{locale}.UTF-8"));
}

/// Linux: Locale kommt aus der Sitzung.
#[cfg(not(target_os = "macos"))]
fn ensure_utf8_locale() {}
