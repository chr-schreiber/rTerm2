use std::borrow::Cow;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::Arc;

use alacritty_terminal::event::{Event as TermEvent, EventListener, Notify, OnResize, WindowSize};
use alacritty_terminal::event_loop::{EventLoop as PtyEventLoop, Msg, Notifier};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{self, Term};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi;
use winit::event_loop::EventLoopProxy;

use crate::app::UserEvent;
use crate::clipboard::{ClipboardReply, Osc52};
use crate::config::{CursorBlink, CursorStyle};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PaneId(pub u64);

/// Leitet Ereignisse des Terminal-Kerns (aus dem PTY-Thread) an die winit-Eventloop weiter.
#[derive(Clone)]
pub struct EventProxy {
    proxy: EventLoopProxy<UserEvent>,
    pane: PaneId,
}

impl EventListener for EventProxy {
    fn send_event(&self, event: TermEvent) {
        let ev = match event {
            TermEvent::Wakeup => UserEvent::Wakeup(self.pane),
            TermEvent::PtyWrite(text) => UserEvent::PtyWrite(self.pane, text),
            TermEvent::Title(title) => UserEvent::Title(self.pane, title),
            TermEvent::ResetTitle => UserEvent::Title(self.pane, crate::config::APP_NAME.into()),
            TermEvent::Exit | TermEvent::ChildExit(_) => UserEvent::Exit(self.pane),
            TermEvent::Bell => UserEvent::Bell(self.pane),
            TermEvent::ClipboardStore(ty, text) => UserEvent::ClipboardStore(self.pane, ty, text),
            TermEvent::ClipboardLoad(ty, reply) => {
                UserEvent::ClipboardLoad(self.pane, ty, ClipboardReply(reply))
            }
            _ => return,
        };
        let _ = self.proxy.send_event(ev);
    }
}

/// Einstellungen des Terminal-Kerns aus der Config: OSC 52 und der Standard-Cursor, solange ein
/// Programm per DECSCUSR keinen eigenen setzt. Blinken ist nur vorgemerkt – ob und wie der Cursor
/// blinkt, entscheidet beim Zeichnen `cursor_blink` (siehe `cursor.rs`).
pub fn term_config(osc52: Osc52, style: CursorStyle, blink: CursorBlink) -> term::Config {
    let mut config = term::Config::default();
    config.osc52 = osc52.to_term();
    config.default_cursor_style = ansi::CursorStyle {
        shape: crate::renderer::term_shape(style.base_shape()),
        blinking: crate::cursor::effective(style, blink) != CursorBlink::Off,
    };
    config
}

/// Grid-Größe in Zellen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSize {
    pub cols: usize,
    pub lines: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// Programm, das in einer neuen Pane läuft (statt der Login-Shell).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
}

impl Command {
    /// `shell = "/usr/bin/fish -l"` aus der Config: an Leerzeichen getrennt.
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split_whitespace().map(String::from);
        Some(Self {
            program: parts.next()?,
            args: parts.collect(),
        })
    }
}

/// Ein Terminal = ein PTY + Terminalzustand. Später Blatt im Split-Baum.
pub struct Pane {
    pub id: PaneId,
    pub term: Arc<FairMutex<Term<EventProxy>>>,
    notifier: Notifier,
    size: WindowSize,
    /// Zuletzt per OSC gesetzter Fenstertitel
    pub title: String,
    /// Kopie des PTY-Masters: `tcgetpgrp()` darauf liefert das Vordergrund-Programm
    master: File,
    /// PID der Shell (Rückfall, wenn `tcgetpgrp()` nichts liefert)
    shell_pid: u32,
    /// Name des Programms im Vordergrund (zsh, nvim, htop …), leer = unbekannt
    pub process: String,
}

impl Pane {
    pub fn spawn(
        id: PaneId,
        proxy: EventLoopProxy<UserEvent>,
        size: WindowSize,
        command: Option<Command>,
        config: term::Config,
    ) -> anyhow::Result<Self> {
        let listener = EventProxy { proxy, pane: id };
        let grid = GridSize {
            cols: size.num_cols as usize,
            lines: size.num_lines as usize,
        };
        let term = Term::new(config, &grid, listener.clone());
        let term = Arc::new(FairMutex::new(term));

        let mut options = tty::Options::default();
        // Aus dem Finder (macOS) oder manchen Launchern gestartet: Arbeitsverzeichnis „/“ → lieber $HOME
        if std::env::current_dir().is_ok_and(|d| d == Path::new("/")) {
            options.working_directory = dirs::home_dir();
        }
        if let Some(c) = command {
            options.shell = Some(tty::Shell::new(c.program, c.args));
        }

        let pty = tty::new(&options, size, id.0)?;
        let shell_pid = pty.child().id();
        let master = pty.file().try_clone()?;
        let event_loop = PtyEventLoop::new(Arc::clone(&term), listener, pty, false, false)?;
        let notifier = Notifier(event_loop.channel());
        event_loop.spawn();

        Ok(Self {
            id,
            term,
            notifier,
            size,
            title: crate::config::APP_NAME.into(),
            process: crate::procname::foreground_name(master.as_raw_fd(), shell_pid)
                .unwrap_or_default(),
            master,
            shell_pid,
        })
    }

    /// Vordergrund-Programm neu bestimmen. `true`, wenn es sich geändert hat.
    pub fn refresh_process(&mut self) -> bool {
        match crate::procname::foreground_name(self.master.as_raw_fd(), self.shell_pid) {
            Some(name) if name != self.process => {
                self.process = name;
                true
            }
            _ => false,
        }
    }

    /// Arbeitsverzeichnis des Programms im Vordergrund (für relative Pfade in Links).
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        crate::procname::foreground_cwd(self.master.as_raw_fd(), self.shell_pid)
    }

    /// Beschriftung im Tab: das laufende Programm (wie iTerm2), sonst der OSC-Titel.
    pub fn tab_label(&self) -> &str {
        if self.process.is_empty() {
            &self.title
        } else {
            &self.process
        }
    }

    /// Fenstertitel: ein vom Programm per OSC gesetzter Titel, sonst das laufende Programm.
    pub fn window_title(&self) -> &str {
        if self.title != crate::config::APP_NAME {
            &self.title
        } else {
            self.tab_label()
        }
    }

    /// Einstellungen des Terminal-Kerns zur Laufzeit ändern (z. B. Cursorform aus dem Menü).
    pub fn set_config(&self, config: term::Config) {
        self.term.lock().set_options(config);
    }

    pub fn size(&self) -> WindowSize {
        self.size
    }

    pub fn write<B: Into<Cow<'static, [u8]>>>(&self, bytes: B) {
        self.notifier.notify(bytes);
    }

    pub fn resize(&mut self, size: WindowSize) {
        if size.num_cols == self.size.num_cols
            && size.num_lines == self.size.num_lines
            && size.cell_width == self.size.cell_width
            && size.cell_height == self.size.cell_height
        {
            return;
        }
        self.size = size;
        self.notifier.on_resize(size);
        self.term.lock().resize(GridSize {
            cols: size.num_cols as usize,
            lines: size.num_lines as usize,
        });
    }
}

impl Drop for Pane {
    /// Beendet die PTY-Eventloop; beim Drop des PTY bekommt die Shell SIGHUP.
    fn drop(&mut self) {
        let _ = self.notifier.0.send(Msg::Shutdown);
    }
}
