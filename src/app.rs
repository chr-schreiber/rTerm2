use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::Point;
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::{ClipboardType, TermMode};
use arboard::Clipboard;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

use crate::clipboard::{clip_get, clip_set, is_primary, ClipboardReply};
use crate::config::{Config, CursorBlink, CursorStyle, Decorations, PointerStyle, APP_NAME};
use crate::copymode::{CopyState, Outcome};
use crate::crt;
use crate::cursor;
use crate::decor;
use crate::effects::{self, Effects, Shifted, Spot, WaveKind, Wavy};
use crate::font::FontAtlas;
use crate::gpu::{GpuContext, GpuRenderer};
use crate::input;
use crate::keymap::{Action, Keymap};
use crate::layout::{Direction, Divider, SplitDir, DIVIDER};
use crate::links::{self, Link};
use crate::markdown;
use crate::mouse;
use crate::nibbles::{self, Konami, Nibbles};
use crate::overlay;
use crate::pane::{self, Pane, PaneId};
use crate::persist;
use crate::picker::{PickerTab, SaverChoice, ThemePicker};
use crate::pointer::Pointers;
use crate::poll::{self, PollSchedule};
use crate::renderer::{self, Canvas, Frame, Highlights, Rect};
use crate::screensaver::{self, Screensaver};
use crate::tab::Tab;
use crate::tabbar;
use crate::theme::{Theme, ThemeLibrary};

/// Ereignisse aus den PTY-Threads an die UI.
#[derive(Debug)]
pub enum UserEvent {
    Wakeup(PaneId),
    PtyWrite(PaneId, String),
    Title(PaneId, String),
    Bell(PaneId),
    Exit(PaneId),
    /// OSC 52: Programm schreibt in die Zwischenablage
    ClipboardStore(PaneId, ClipboardType, String),
    /// OSC 52: Programm will die Zwischenablage lesen
    ClipboardLoad(PaneId, ClipboardType, ClipboardReply),
}

/// Deckkraft, mit der inaktive Panes Richtung Hintergrund abgedunkelt werden (0 = aus).
const INACTIVE_DIM: u8 = 70;
/// So weit (logische Pixel) muss die Maus bewegt werden, um den Bildschirmschoner zu beenden.
const SAVER_WAKE_DISTANCE: f64 = 12.0;

type Surface = softbuffer::Surface<Arc<Window>, Arc<Window>>;

/// Womit ein Fenster zeichnet.
enum Backend {
    Gpu(Box<GpuRenderer>),
    Cpu {
        _context: softbuffer::Context<Arc<Window>>,
        surface: Surface,
    },
}

/// Alles, was für ein Bild gezeichnet wird – unabhängig vom Backend.
struct Scene<'a> {
    full: Rect,
    area: Rect,
    bar: Option<Rect>,
    titles: &'a [String],
    active: usize,
    panes: &'a [(PaneId, Rect)],
    dividers: &'a [Rect],
    tab: &'a Tab,
    theme: &'a Theme,
    padding: usize,
    picker: Option<(&'a ThemePicker, &'a ThemeLibrary)>,
    copy: Option<CopyView<'a>>,
    /// Link unter der Maus
    hover: Option<(PaneId, &'a Match)>,
    /// Invertierte Zelle unter der Maus (`pointer = "dos"`): Pane, Spalte, Zeile
    mouse_cell: Option<(PaneId, usize, usize)>,
    /// Eigene Titelleiste (`decorations = "minimal"`)
    titlebar: Option<decor::TitleBar<'a>>,
    /// Breite des eigenen Fensterrahmens (0 = keiner)
    border: usize,
    /// Tipp-Effekte (Wackeln, Blitz, Partikel)
    fx: &'a Effects,
    /// Form des Textcursors aus der Config
    cursor_style: CursorStyle,
    /// Deckkraft des blinkenden Textcursors (255 = voll)
    cursor_alpha: u8,
    /// Laufender Bildschirmschoner – liegt über allem
    saver: Option<&'a Screensaver>,
    /// Verstecktes Nibbles (Konami-Code in Ctrl+Shift+P): Streifen oben, hat es den Fokus?
    nibbles: Option<(&'a Nibbles, Rect, bool)>,
}

/// Was der Copy-Mode zum Zeichnen braucht.
struct CopyView<'a> {
    pane: PaneId,
    marks: &'a [Match],
    current: Option<&'a Match>,
    /// Offene Suche: (nach oben?, Eingabe)
    prompt: Option<(bool, &'a str)>,
    no_match: bool,
    /// Bildschirmzeile des Copy-Mode-Cursors (None: außerhalb des sichtbaren Bereichs)
    cursor_row: Option<usize>,
    link: Option<&'a Match>,
}

/// Statuszeile in der Pane: Hilfe im Copy-Mode bzw. die Sucheingabe.
/// Steht unten – außer der Cursor ist dort, dann oben, damit sie ihn nie verdeckt.
fn draw_copy_bar(
    canvas: &mut dyn Canvas,
    rect: Rect,
    padding: usize,
    font: &mut FontAtlas,
    theme: &Theme,
    c: &CopyView,
) {
    let h = font.cell_h + 8;
    if rect.h < h * 2 {
        return;
    }
    let bottom = rect.y + rect.h - h;
    let cursor_under_bar = c.cursor_row.is_some_and(|row| {
        let cursor_bottom = rect.inset(padding).y + (row + 1) * font.cell_h;
        cursor_bottom > bottom
    });
    let bar = Rect {
        x: rect.x,
        y: if cursor_under_bar { rect.y } else { bottom },
        w: rect.w,
        h,
    };
    canvas.fill(
        bar,
        bar.x,
        bar.y,
        bar.w,
        bar.h,
        theme.background.blend(theme.foreground, 40),
    );
    canvas.fill(
        bar,
        bar.x,
        bar.y,
        bar.w,
        1,
        theme.background.blend(theme.foreground, 110),
    );
    let text = match c.prompt {
        Some((backward, query)) => format!(
            "{} {query}_{}",
            if backward { "Suche ↑" } else { "Suche ↓" },
            if c.no_match { "    kein Treffer" } else { "" }
        ),
        None => "KOPIERMODUS   hjkl/wbe bewegen · v V markieren · y kopieren · / ? suchen · n N weiter · Tab Link · o öffnen · Esc Ende"
            .to_string(),
    };
    let max = bar.w.saturating_sub(16) / font.cell_w.max(1);
    let text: String = text.chars().take(max).collect();
    renderer::draw_text(
        canvas,
        bar,
        font,
        &text,
        bar.x + 8,
        bar.y + 4,
        theme.foreground,
    );
}

/// Zeichnet ein Bild auf eine beliebige Zeichenfläche (CPU oder GPU).
fn paint(canvas: &mut dyn Canvas, font: &mut FontAtlas, s: &Scene) {
    canvas.clear(s.theme.background);
    if let Some(t) = &s.titlebar {
        decor::draw_titlebar(canvas, font, s.theme, t);
    }
    if let Some(bar) = s.bar {
        tabbar::draw(canvas, bar, s.titles, s.active, font, s.theme);
    }

    // Panes, Trennlinien und Partikel wackeln mit; Leisten und Overlays bleiben stehen
    let (dx, dy) = s.fx.offset();
    let shaken = &mut Shifted {
        inner: &mut *canvas,
        dx,
        dy,
    };
    if s.fx.waving() {
        // Welle beim Umschalten der Effekte: die Schrift springt, Hintergründe bleiben stehen
        let wavy = &mut Wavy {
            inner: &mut *shaken,
            fx: s.fx,
        };
        paint_panes(wavy, font, s);
    } else {
        paint_panes(shaken, font, s);
    }
    s.fx.draw(shaken, s.area, font, s.theme.background);

    // Nibbles wie eine Pane über allen anderen, mit Trennlinie darunter
    if let Some((n, rect, focused)) = s.nibbles {
        n.draw(canvas, font, s.theme, rect);
        if !focused && INACTIVE_DIM > 0 {
            canvas.tint(rect, s.theme.background, INACTIVE_DIM);
        }
        let divider = s.theme.background.blend(s.theme.foreground, 90);
        canvas.fill(s.full, rect.x, rect.y + rect.h, rect.w, DIVIDER, divider);
    }

    if let Some(c) = &s.copy {
        if let Some((_, rect)) = s.panes.iter().find(|(id, _)| *id == c.pane) {
            draw_copy_bar(canvas, *rect, s.padding, font, s.theme, c);
        }
    }

    decor::draw_frame(canvas, s.full, s.border, s.theme);

    if let Some((picker, lib)) = s.picker {
        overlay::draw_theme_picker(canvas, s.full, font, s.theme, lib, picker);
    }

    if let Some(saver) = s.saver {
        saver.draw(canvas, font, s.theme);
    }
}

/// Bildschirmschoner für ein Fenster; der Zerfall bekommt dazu alle sichtbaren Zellen.
fn saver_for(
    st: &WindowState,
    kind: screensaver::Kind,
    theme: &Theme,
    padding: usize,
) -> Screensaver {
    let area = st.content_area();
    let (panes, dividers) = st.tab().layout(area);
    let pieces = if kind == screensaver::Kind::Melt {
        melt_pieces(st.tab(), &panes, &st.font, theme, padding)
    } else {
        Vec::new()
    };
    Screensaver::new(
        kind,
        screensaver::Setup {
            full: st.full_area(),
            area,
            cell: (st.font.cell_w, st.font.cell_h),
            katakana: st.font.has_glyph('\u{ff71}'),
            pieces,
            dividers,
        },
    )
}

/// Sichtbare Zellen mit Zeichen oder eigenem Hintergrund – genau dort und in den Farben, wie
/// `renderer::draw_terminal` und `paint_panes` sie zeichnen (inaktive Panes abgedunkelt).
fn melt_pieces(
    tab: &Tab,
    panes: &[(PaneId, Rect)],
    font: &FontAtlas,
    theme: &Theme,
    padding: usize,
) -> Vec<screensaver::Piece> {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let multiple = panes.len() > 1;
    let mut pieces = Vec::new();
    for (id, rect) in panes {
        let Some(pane) = tab.panes.get(id) else {
            continue;
        };
        let dim = if multiple && *id != tab.focused {
            INACTIVE_DIM
        } else {
            0
        };
        let inner = rect.inset(padding);
        let term = pane.term.lock();
        let lines = term.screen_lines() as i32;
        let content = term.renderable_content();
        let offset = content.display_offset as i32;
        for indexed in content.display_iter {
            let row = indexed.point.line.0 + offset;
            let cell = indexed.cell;
            if row < 0
                || row >= lines
                || cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            let (mut fg, mut bg) = (theme.resolve(cell.fg), theme.resolve(cell.bg));
            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let c = (cell.c != ' ' && cell.c != '\0' && !cell.flags.contains(Flags::HIDDEN))
                .then_some(cell.c);
            let bg = (bg != theme.background).then_some(bg);
            if c.is_none() && bg.is_none() {
                continue;
            }
            let w = if cell.flags.contains(Flags::WIDE_CHAR) {
                2 * cw
            } else {
                cw
            };
            pieces.push(screensaver::Piece {
                x: inner.x + indexed.point.column.0 * cw,
                y: inner.y + row as usize * ch,
                w,
                c,
                fg: fg.blend(theme.background, dim),
                bg: bg.map(|b| b.blend(theme.background, dim)),
            });
        }
    }
    pieces
}

fn paint_panes(canvas: &mut dyn Canvas, font: &mut FontAtlas, s: &Scene) {
    // Mit Nibbles gibt es immer mehr als eine Pane; hat es den Fokus, ist keine Pane aktiv
    let multiple = s.panes.len() > 1 || s.nibbles.is_some();
    let nibbles_focused = s.nibbles.is_some_and(|(_, _, f)| f);
    for (id, rect) in s.panes {
        let Some(pane) = s.tab.panes.get(id) else {
            continue;
        };
        if let Some(bg) = s.fx.flash(*id, s.theme.background) {
            canvas.fill(*rect, rect.x, rect.y, rect.w, rect.h, bg);
        }
        let focused = *id == s.tab.focused && !nibbles_focused;
        let mouse = s
            .mouse_cell
            .filter(|(p, _, _)| p == id)
            .map(|(_, col, row)| (col, row));
        let highlights = match &s.copy {
            Some(c) if c.pane == *id => Highlights {
                marks: c.marks,
                current: c.current,
                link: c.link,
                mouse,
            },
            _ => Highlights {
                link: s.hover.filter(|(p, _)| p == id).map(|(_, l)| l),
                mouse,
                ..Highlights::default()
            },
        };
        {
            let term = pane.term.lock();
            renderer::draw_terminal(
                canvas,
                rect.inset(s.padding),
                &term,
                font,
                s.theme,
                focused,
                &highlights,
                s.cursor_style,
                s.cursor_alpha,
            );
        }
        if multiple && !focused && INACTIVE_DIM > 0 {
            canvas.tint(*rect, s.theme.background, INACTIVE_DIM);
        }
    }

    let divider_color = s.theme.background.blend(s.theme.foreground, 90);
    for d in s.dividers {
        canvas.fill(s.area, d.x, d.y, d.w, d.h, divider_color);
    }
}

/// Link-Tasten im Copy-Mode (außerhalb der Sucheingabe).
enum LinkKey {
    /// Tab / Shift+Tab: zum nächsten bzw. vorigen Link springen
    Next(bool),
    /// o, oder Enter ohne Markierung: Link unter dem Cursor öffnen
    Open,
}

fn link_key(copy: &CopyState, event: &KeyEvent, shift: bool) -> Option<LinkKey> {
    if copy.prompt.is_some() {
        return None;
    }
    match &event.logical_key {
        Key::Named(NamedKey::Tab) => Some(LinkKey::Next(shift)),
        Key::Named(NamedKey::Enter) if copy.link.is_some() => Some(LinkKey::Open),
        Key::Character(c) if c.as_str() == "o" => Some(LinkKey::Open),
        _ => None,
    }
}

/// Copy-Cursor auf den nächsten (bzw. vorigen) sichtbaren Link setzen, ringsum.
fn jump_to_link<T: alacritty_terminal::event::EventListener>(
    term: &mut alacritty_terminal::term::Term<T>,
    cwd: Option<&std::path::Path>,
    backward: bool,
) {
    let all = links::visible_links(&*term, cwd);
    let here = term.vi_mode_cursor.point;
    let target = if backward {
        all.iter()
            .rev()
            .find(|l| *l.range.start() < here && !l.range.contains(&here))
            .or(all.last())
    } else {
        all.iter().find(|l| *l.range.start() > here).or(all.first())
    };
    if let Some(l) = target {
        term.vi_mode_cursor.point = *l.range.start();
        term.scroll_to_point(*l.range.start());
    }
}

struct WindowState {
    window: Arc<Window>,
    backend: Backend,
    font: FontAtlas,
    tabs: Vec<Tab>,
    active: usize,
    modifiers: ModifiersState,
    /// AltGr gedrückt (steht nicht in `ModifiersState`)
    altgr: bool,
    /// Fenster hat den Tastaturfokus (steuert das Abfrage-Intervall)
    focused: bool,
    cursor_pos: (f64, f64),
    /// Mausposition ohne CRT-Entzerrung (für die Greifkanten am Fensterrand)
    raw_pos: (f64, f64),
    /// Aktuelle Schriftgröße (pt), per Ctrl +/- änderbar
    font_size: f32,
    mouse: MouseState,
    /// Copy-Mode in einer Pane dieses Fensters
    copy: Option<CopyState>,
    /// `decorations = "minimal"`: eigener Rahmen und eigene Titelleiste
    minimal: bool,
    /// Maximiert (dann ohne Rahmen und Greifkanten)
    maximized: bool,
    /// Laufende Tipp-Effekte
    fx: Effects,
    /// Eigene Mauszeiger (`pointer = "c64"/"dos"/"amiga"` …), sonst die des Systems
    pointers: Option<Pointers>,
    /// Seit wann der Textcursor blinkt (zurückgesetzt bei Tastendruck und Fokus)
    blink_since: Instant,
    /// Zuletzt gezeichnete Deckkraft des Textcursors
    blink_alpha: u8,
    /// Röhre geht an bzw. aus (Ctrl+Shift+R), seit wann – nur mit GPU
    tube: Option<(crt::TubeKind, Instant)>,
    /// Laufender Bildschirmschoner (Ctrl+Shift+S oder nach `[screensaver] timeout`)
    saver: Option<Screensaver>,
    /// Mausposition beim ersten Ereignis nach dessen Start – erst eine deutliche Bewegung weckt
    saver_anchor: Option<(f64, f64)>,
    /// Nibbles läuft in diesem Fenster (Streifen oben, über allen Tabs)
    nibbles: Option<Nibbles>,
    /// Tastatur geht an Nibbles statt an die fokussierte Pane
    nibbles_focused: bool,
}

/// Was die Maus gerade tut.
#[derive(Default)]
struct MouseState {
    /// Trennlinie wird gezogen
    divider: Option<Divider>,
    /// Text wird in dieser Pane markiert
    selecting: Option<PaneId>,
    dragged: bool,
    last_click: Option<(Instant, PaneId, Point)>,
    clicks: u8,
    /// Gedrückte Taste, die an das Programm gemeldet wurde (Pane, Xterm-Code)
    reported: Option<(PaneId, u8)>,
    last_cell: Option<(usize, usize)>,
    icon: CursorIcon,
    /// Zelle unter der Maus (Pane, Spalte, Zeile im sichtbaren Bereich), nur `pointer = "dos"`
    cell: Option<(PaneId, usize, usize)>,
    /// Maus steht im Fenster
    inside: bool,
    /// Zelle unter der Maus und der Link dort (wird unterstrichen)
    hover: Option<(PaneId, Point, Option<Link>)>,
    /// Titelleisten-Knopf unter der Maus bzw. gedrückt (`minimal`)
    button_hover: Option<decor::Button>,
    button_pressed: Option<decor::Button>,
    /// Linke Taste in der Titelleiste gedrückt: Fenster wird verschoben, sobald die Maus
    /// sich bewegt (so bleiben Tab-Klick und Doppelklick möglich)
    bar_press: Option<(f64, f64)>,
    last_bar_click: Option<(Instant, (f64, f64))>,
}

impl WindowState {
    /// Eigene Mauszeiger neu erzeugen (Skalierung oder Zellgröße geändert –
    /// der Block von `dos` ist eine Zelle groß).
    fn load_pointers(&mut self, event_loop: &ActiveEventLoop, style: PointerStyle) {
        let cell = (self.font.cell_w, self.font.cell_h);
        self.pointers = Pointers::new(event_loop, style, self.window.scale_factor(), cell);
        self.apply_cursor();
    }

    fn apply_cursor(&self) {
        let saver = self.saver.as_ref().is_some_and(|s| !s.waking());
        self.window
            .set_cursor_visible(!self.cell_pointer() && !saver);
        match &self.pointers {
            Some(p) => self.window.set_cursor(p.cursor(self.mouse.icon)),
            None => self.window.set_cursor(self.mouse.icon),
        }
    }

    /// `pointer = "dos"` über Text: statt des Zeigers wird die Zelle darunter invertiert.
    fn cell_pointer(&self) -> bool {
        self.pointers.as_ref().is_some_and(|p| p.cell)
            && matches!(self.mouse.icon, CursorIcon::Text | CursorIcon::Pointer)
    }

    /// Zelle unter der Maus für `pointer = "dos"` merken; neu zeichnen, wenn sie wechselt.
    fn update_mouse_cell(&mut self, padding: usize, x: f64, y: f64) {
        if !self.pointers.as_ref().is_some_and(|p| p.cell) {
            return;
        }
        let area = self.content_area();
        let cell = self.tab().pane_at(area, x, y).and_then(|(id, rect)| {
            let term = self.tab().panes.get(&id)?.term.lock();
            let (col, row, _) = mouse::cell_at(
                rect.inset(padding),
                self.font.cell_w,
                self.font.cell_h,
                term.columns(),
                term.screen_lines(),
                x,
                y,
            );
            Some((id, col, row))
        });
        if cell != self.mouse.cell {
            self.mouse.cell = cell;
            self.window.request_redraw();
        }
    }

    fn full_area(&self) -> Rect {
        let s = self.window.inner_size();
        Rect {
            x: 0,
            y: 0,
            w: s.width as usize,
            h: s.height as usize,
        }
    }

    /// Breite des eigenen Rahmens (nur `minimal` und nicht maximiert).
    fn border(&self) -> usize {
        if self.minimal && !self.maximized {
            (self.window.scale_factor().round() as usize).max(1)
        } else {
            0
        }
    }

    /// Fläche innerhalb des Rahmens.
    fn inner_area(&self) -> Rect {
        self.full_area().inset(self.border())
    }

    /// Eigene Titelleiste (`minimal`): immer sichtbar, ab zwei Tabs zugleich die Tab-Leiste.
    fn titlebar_rect(&self) -> Option<Rect> {
        if !self.minimal {
            return None;
        }
        let a = self.inner_area();
        let h = if self.tabs.len() > 1 {
            tabbar::height(&self.font)
        } else {
            decor::title_height(&self.font)
        };
        Some(Rect { h: h.min(a.h), ..a })
    }

    /// Tab-Leiste nur ab zwei Tabs (iTerm2-Standard). Mit eigener Titelleiste links neben den Knöpfen.
    fn tabbar_rect(&self) -> Option<Rect> {
        if self.tabs.len() < 2 {
            return None;
        }
        if let Some(bar) = self.titlebar_rect() {
            return Some(Rect {
                w: bar.w - decor::buttons_width(bar),
                ..bar
            });
        }
        let a = self.full_area();
        Some(Rect {
            x: 0,
            y: 0,
            w: a.w,
            h: tabbar::height(&self.font).min(a.h),
        })
    }

    /// Bereich unter Titel- bzw. Tab-Leiste, in dem die Panes liegen – ohne Nibbles.
    fn content_area(&self) -> Rect {
        let body = self.body_area();
        match self.nibbles_rect() {
            Some(n) => {
                let top = n.h + DIVIDER;
                Rect {
                    y: body.y + top,
                    h: body.h.saturating_sub(top),
                    ..body
                }
            }
            None => body,
        }
    }

    /// Nibbles-Streifen oben über den Panes: so hoch wie das Spiel, aber den Panes bleiben
    /// mindestens vier Zeilen.
    fn nibbles_rect(&self) -> Option<Rect> {
        let n = self.nibbles.as_ref()?;
        let body = self.body_area();
        let keep = DIVIDER + 4 * self.font.cell_h;
        let cell = (self.font.cell_w, self.font.cell_h);
        Some(Rect {
            h: n.height(cell, body.w).min(body.h.saturating_sub(keep)),
            ..body
        })
    }

    /// Nibbles bzw. die Panes bekommen die Tastatur; ein laufendes Spiel hält ohne Fokus an.
    fn focus_nibbles(&mut self, on: bool) {
        self.nibbles_focused = on && self.nibbles.is_some();
        let focused = self.focused && self.nibbles_focused;
        if let Some(n) = self.nibbles.as_mut() {
            n.set_focused(focused);
        }
        self.window.request_redraw();
    }

    /// Bereich unter Titel- bzw. Tab-Leiste.
    fn body_area(&self) -> Rect {
        let a = self.inner_area();
        match self.titlebar_rect().or_else(|| self.tabbar_rect()) {
            Some(bar) => Rect {
                y: bar.y + bar.h,
                h: (a.y + a.h).saturating_sub(bar.y + bar.h),
                ..a
            },
            None => a,
        }
    }

    /// Fensterkante unter der Maus, an der man die Größe ändern kann (`minimal`, nicht maximiert).
    fn resize_dir(&self) -> Option<ResizeDirection> {
        if !self.minimal || self.maximized {
            return None;
        }
        let zone = (4.0 * self.window.scale_factor()).round() as usize;
        decor::resize_dir(self.full_area(), zone, self.raw_pos.0, self.raw_pos.1)
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// Passt die Panes aller Tabs an ihr Rechteck an.
    fn relayout(&mut self, padding: u32) {
        let area = self.content_area();
        for tab in &mut self.tabs {
            tab.min_pane_height = min_pane_height(&self.font, padding);
            let (panes, _) = tab.layout(area);
            for (id, rect) in panes {
                let ws = grid_size(rect, &self.font, padding);
                if let Some(p) = tab.panes.get_mut(&id) {
                    p.resize(ws);
                }
            }
        }
        self.window.request_redraw();
    }

    fn update_title(&self) {
        self.window
            .set_title(self.tab().focused_pane().window_title());
    }

    /// Link unter der Maus bestimmen (nur wenn sich die Zelle ändert). `true`: Maus steht auf einem Link.
    fn update_hover(&mut self, area: Rect, padding: usize, x: f64, y: f64) -> bool {
        let Some((id, rect)) = self.tab().pane_at(area, x, y) else {
            return self.clear_hover();
        };
        let Some(pane) = self.tab().panes.get(&id) else {
            return self.clear_hover();
        };
        let term = pane.term.lock();
        let (col, row, _) = mouse::cell_at(
            rect.inset(padding),
            self.font.cell_w,
            self.font.cell_h,
            term.columns(),
            term.screen_lines(),
            x,
            y,
        );
        let point = mouse::grid_point(col, row, term.grid().display_offset());
        if let Some((hid, hpoint, link)) = &self.mouse.hover {
            if *hid == id && *hpoint == point {
                return link.is_some();
            }
        }
        let link = links::link_at(&*term, point, pane.cwd().as_deref());
        drop(term);
        let old = self.mouse.hover.take().and_then(|(_, _, l)| l);
        let on_link = link.is_some();
        if old.as_ref().map(|l| &l.range) != link.as_ref().map(|l| &l.range) {
            self.window.request_redraw();
        }
        self.mouse.hover = Some((id, point, link));
        on_link
    }

    /// Unterstreichung weg (Maus woanders, Tastendruck, Scrollen). Gibt immer `false` zurück.
    fn clear_hover(&mut self) -> bool {
        if let Some((_, _, link)) = self.mouse.hover.take() {
            if link.is_some() {
                self.window.request_redraw();
            }
        }
        false
    }

    /// Copy-Mode beenden (z. B. bei Mausklick).
    fn leave_copy(&mut self) {
        let Some(copy) = self.copy.take() else { return };
        if let Some(p) = self.tabs.iter().find_map(|t| t.panes.get(&copy.pane)) {
            CopyState::leave(&mut *p.term.lock());
        }
        self.window.request_redraw();
    }

    fn select_tab(&mut self, i: usize) {
        if i < self.tabs.len() && i != self.active {
            self.active = i;
            self.update_title();
            self.window.request_redraw();
        }
    }
}

pub struct App {
    proxy: EventLoopProxy<UserEvent>,
    config: Config,
    keymap: Keymap,
    theme: Theme,
    next_pane_id: u64,
    windows: HashMap<WindowId, WindowState>,
    clipboard: Option<Clipboard>,
    themes: ThemeLibrary,
    theme_idx: usize,
    /// Offene Schema-Auswahl und das Fenster, in dem sie angezeigt wird
    picker: Option<(WindowId, ThemePicker)>,
    /// Geteilter GPU-Kontext (nach dem ersten Fenster mit GPU)
    gpu: Option<Arc<GpuContext>>,
    /// GPU-Start ist einmal fehlgeschlagen → weitere Fenster gleich mit der CPU
    gpu_failed: bool,
    /// Wann die Vordergrund-Programme (Tab-Beschriftung) abgefragt werden – nur nach Anlässen
    poll: PollSchedule,
    /// CRT-Filter an (Ctrl+Shift+R); wirkt nur mit GPU
    crt_on: bool,
    /// Tipp-Effekte an (Ctrl+Shift+X)
    fx_on: bool,
    /// Letzte Tastatur- oder Mauseingabe (für den Bildschirmschoner)
    last_input: Instant,
    /// Letzte Tasten in Ctrl+Shift+P – der Konami-Code startet Nibbles
    konami: Konami,
}

impl App {
    pub fn new(
        proxy: EventLoopProxy<UserEvent>,
        config: Config,
        themes: ThemeLibrary,
        theme_idx: usize,
    ) -> Self {
        let theme = themes.entries[theme_idx].theme.clone();
        let overrides = config.keybindings();
        let (keymap, warnings) = Keymap::new(&overrides);
        for w in warnings {
            eprintln!("{APP_NAME}: {w}");
        }
        let mut names: Vec<_> = overrides.iter().collect();
        names.sort();
        for (action, specs) in names {
            log::info!(
                "Kürzel aus der Config: {action} = {} (ersetzt die Standardbelegung)",
                specs.join(", ")
            );
        }
        let crt_on = config.crt.enabled;
        let fx_on = config.effects.enabled;
        Self {
            keymap,
            proxy,
            config,
            theme,
            next_pane_id: 0,
            windows: HashMap::new(),
            clipboard: Clipboard::new()
                .map_err(|e| log::warn!("Keine Zwischenablage: {e}"))
                .ok(),
            themes,
            theme_idx,
            picker: None,
            gpu: None,
            gpu_failed: false,
            poll: PollSchedule::default(),
            crt_on,
            fx_on,
            last_input: Instant::now(),
            konami: Konami::new(),
        }
    }

    /// Tipp-Effekt an der Cursorposition der fokussierten Pane starten.
    /// Vor dem Schreiben an die Pane aufrufen – danach kann der Cursor schon weiter sein.
    fn play_effect(&mut self, wid: WindowId, input: effects::Input) {
        if !self.fx_on {
            return;
        }
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        let pane = st.tab().focused;
        let (panes, _) = st.tab().layout(st.content_area());
        let Some(&(_, rect)) = panes.iter().find(|(id, _)| *id == pane) else {
            return;
        };
        let area = rect.inset(self.config.padding as usize);
        let cell = (st.font.cell_w, st.font.cell_h);
        let (cursor, input) = {
            let term = st.tab().focused_pane().term.lock();
            let cursor = term.grid().cursor.point;
            let input = match input {
                effects::Input::Delete(_) if cursor.column.0 > 0 => {
                    let c = term.grid()[Point::new(cursor.line, cursor.column - 1)].c;
                    effects::Input::Delete(Some(c).filter(|c| !c.is_whitespace() && *c != '\0'))
                }
                other => other,
            };
            (cursor, input)
        };
        let spot = Spot {
            pane,
            area,
            at: (
                area.x + cursor.column.0 * cell.0,
                area.y + cursor.line.0.max(0) as usize * cell.1,
            ),
            cell,
            fg: self.theme.foreground,
        };
        st.fx.trigger(&self.config.effects, input, &spot);
        st.window.request_redraw();
    }

    /// Laufende Effekte, Röhre an/aus und Bildschirmschoner weiterrechnen.
    /// Gibt zurück, wann das nächste Bild fällig ist (`None`: nichts läuft).
    fn animate(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut frame_in = |d: Duration| {
            let at = now + d;
            next = Some(next.map_or(at, |n| n.min(at)));
        };
        for st in self.windows.values_mut().filter(|w| w.fx.active()) {
            st.fx.tick(now);
            st.window.request_redraw();
            if st.fx.active() {
                frame_in(effects::FRAME);
            }
        }
        // Röhre an/aus; ist sie fertig, noch ein letztes Bild ohne sie
        for st in self.windows.values_mut() {
            if let Some((kind, since)) = st.tube {
                st.window.request_redraw();
                if crt::tube(kind, now.saturating_duration_since(since)).is_some() {
                    frame_in(effects::FRAME);
                } else {
                    st.tube = None;
                }
            }
        }
        // Bildschirmschoner; ist er aufgewacht, noch ein letztes Bild ohne ihn
        for st in self.windows.values_mut() {
            let Some(saver) = st.saver.as_mut() else {
                continue;
            };
            saver.tick(now);
            if saver.finished() {
                st.saver = None;
                st.window.request_redraw();
            } else if let Some(d) = saver.frame() {
                st.window.request_redraw();
                frame_in(d);
            }
        }
        for st in self.windows.values_mut() {
            let Some(n) = st.nibbles.as_mut() else {
                continue;
            };
            if n.tick(now) {
                st.window.request_redraw();
            }
            if let Some(d) = n.frame(now) {
                frame_in(d);
            }
        }
        next
    }

    /// Nibbles in einem Fenster öffnen (Konami-Code in Ctrl+Shift+P): ein Streifen oben,
    /// die Panes rücken nach unten. Ist es schon offen, bekommt es nur den Fokus.
    fn start_nibbles(&mut self, wid: WindowId) {
        let padding = self.config.padding;
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        if st.nibbles.is_none() {
            log::info!("Nibbles");
            st.nibbles = Some(Nibbles::new(&self.config.nibbles, padding as usize));
            st.relayout(padding);
        }
        st.focus_nibbles(true);
    }

    /// Nibbles schließen, die Panes bekommen den Platz und den Fokus zurück.
    fn close_nibbles(&mut self, wid: WindowId) {
        let padding = self.config.padding;
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        st.nibbles = None;
        st.focus_nibbles(false);
        st.relayout(padding);
    }

    /// Tastatur und Maus für Nibbles. `true`: das Ereignis ist verbraucht.
    /// Hat Nibbles den Fokus, gehen Tasten ans Spiel – außer Tastenkürzeln; Ctrl+Shift+J
    /// (Fokus nach unten) wechselt zurück in die Panes, `close_pane` schließt Nibbles.
    fn nibbles_input(&mut self, wid: WindowId, event: &WindowEvent) -> bool {
        let Some(st) = self.windows.get_mut(&wid) else {
            return false;
        };
        let Some(strip) = st.nibbles_rect() else {
            return false;
        };
        let (x, y) = st.cursor_pos;
        // Prefpane oder Copy-Mode offen: die Tasten gehören ihnen, das Spiel wartet
        let overlay = self.picker.as_ref().is_some_and(|(p, _)| *p == wid) || st.copy.is_some();
        if overlay {
            if let Some(n) = st.nibbles.as_mut() {
                n.pause();
            }
            st.window.request_redraw();
            return false;
        }
        let flow = match event {
            // AltGr-Zustand weiter mitführen (Arm in `window_event`)
            WindowEvent::KeyboardInput { event, .. } if is_altgr_key(event) => return false,
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) if !st.nibbles_focused => {
                return false
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return true;
                }
                let mods = input::mods(st.modifiers, st.altgr);
                let action = input::key_name(event).and_then(|k| self.keymap.lookup(&k, mods));
                match action {
                    Some(Action::Focus(Direction::Down)) => {
                        st.focus_nibbles(false);
                        return true;
                    }
                    Some(Action::ClosePane) => nibbles::Flow::Exit,
                    Some(Action::Focus(_)) => return true,
                    Some(_) => return false,
                    None => {
                        let Some(p) = nibbles_press(event, st.modifiers) else {
                            return true;
                        };
                        let n = st.nibbles.as_mut().expect("nibbles_rect");
                        n.key(&p, Instant::now())
                    }
                }
            }
            WindowEvent::Ime(_) => return true,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } => {
                if strip.contains(x, y) {
                    st.focus_nibbles(true);
                    return true;
                }
                // Klick in eine Pane: die bekommt den Fokus (weiter in `mouse_button`)
                if st.nibbles_focused && st.content_area().contains(x, y) {
                    st.focus_nibbles(false);
                }
                return false;
            }
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } => {
                return strip.contains(x, y)
            }
            _ => return false,
        };
        if flow == nibbles::Flow::Exit {
            self.close_nibbles(wid);
        } else {
            st.window.request_redraw();
        }
        true
    }

    /// Bildschirmschoner in allen Fenstern starten (überall derselbe).
    fn start_screensaver(&mut self, kind: screensaver::Kind) {
        log::info!("Bildschirmschoner: {kind:?}");
        let padding = self.config.padding as usize;
        for st in self.windows.values_mut() {
            st.saver = Some(saver_for(st, kind, &self.theme, padding));
            st.saver_anchor = None;
            st.apply_cursor();
            st.window.request_redraw();
        }
    }

    /// Läuft ein Bildschirmschoner (und wacht nicht schon auf)?
    fn saver_running(&self) -> bool {
        self.windows
            .values()
            .any(|w| w.saver.as_ref().is_some_and(|s| !s.waking()))
    }

    /// Eingabe: Leerlauf-Uhr zurücksetzen und laufende Bildschirmschoner wecken.
    /// `true`: einer lief – die Eingabe hat nur geweckt.
    fn wake_screensaver(&mut self) -> bool {
        self.last_input = Instant::now();
        let mut woke = false;
        for st in self.windows.values_mut() {
            if let Some(saver) = st.saver.as_mut().filter(|s| !s.waking()) {
                saver.wake();
                st.apply_cursor();
                st.window.request_redraw();
                woke = true;
            }
        }
        woke
    }

    /// Tastatur und Maus für den Bildschirmschoner: Leerlauf-Uhr und Aufwachen.
    /// `true`: das Ereignis hat nur geweckt und geht nicht weiter (auch nicht an das Terminal).
    fn screensaver_input(&mut self, wid: WindowId, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if self.saver_running() {
                    // Gehaltene Tasten (Wiederholung) wecken nicht, gehen aber auch nicht durch
                    return event.repeat || self.wake_screensaver();
                }
                self.last_input = Instant::now();
                false
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::Ime(Ime::Commit(_)) => self.wake_screensaver(),
            WindowEvent::CursorMoved { position, .. } => {
                self.last_input = Instant::now();
                let Some(st) = self.windows.get_mut(&wid) else {
                    return false;
                };
                if !st.saver.as_ref().is_some_and(|s| !s.waking()) {
                    return false;
                }
                let p = (position.x, position.y);
                let (ax, ay) = *st.saver_anchor.get_or_insert(p);
                if (p.0 - ax).hypot(p.1 - ay) > SAVER_WAKE_DISTANCE * st.window.scale_factor() {
                    self.wake_screensaver();
                }
                false
            }
            _ => false,
        }
    }

    /// GPU-Backend für ein neues Fenster; `Err` → Aufrufer entscheidet über den CPU-Rückfall.
    fn gpu_backend(&mut self, window: &Arc<Window>) -> anyhow::Result<Backend> {
        let surface = match &self.gpu {
            Some(ctx) => ctx.create_surface(Arc::clone(window))?,
            None => {
                let (ctx, surface) = GpuContext::new(Arc::clone(window))?;
                self.gpu = Some(ctx);
                surface
            }
        };
        let ctx = Arc::clone(self.gpu.as_ref().expect("GPU-Kontext gerade angelegt"));
        let size = window.inner_size();
        Ok(Backend::Gpu(Box::new(GpuRenderer::new(
            ctx,
            surface,
            size.width,
            size.height,
        )?)))
    }

    fn cpu_backend(window: &Arc<Window>) -> anyhow::Result<Backend> {
        let context =
            softbuffer::Context::new(Arc::clone(window)).map_err(|e| anyhow::anyhow!("{e}"))?;
        let surface = softbuffer::Surface::new(&context, Arc::clone(window))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Backend::Cpu {
            _context: context,
            surface,
        })
    }

    /// Backend nach `renderer` aus der Config: "auto" probiert die GPU und fällt auf die CPU zurück.
    fn create_backend(&mut self, window: &Arc<Window>) -> anyhow::Result<Backend> {
        let mode = self.config.renderer.to_lowercase();
        if mode == "cpu" || (mode == "auto" && self.gpu_failed) {
            return Self::cpu_backend(window);
        }
        match self.gpu_backend(window) {
            Ok(b) => Ok(b),
            Err(e) if mode == "gpu" => {
                Err(e.context("renderer = \"gpu\" verlangt, GPU nicht nutzbar"))
            }
            Err(e) => {
                log::warn!("GPU nicht nutzbar, zeichne mit der CPU: {e:#}");
                self.gpu_failed = true;
                Self::cpu_backend(window)
            }
        }
    }

    /// Wechselt das Schema für alle Fenster.
    fn set_theme(&mut self, idx: usize) {
        if idx == self.theme_idx || idx >= self.themes.entries.len() {
            return;
        }
        self.theme_idx = idx;
        self.theme = self.themes.entries[idx].theme.clone();
        for w in self.windows.values() {
            w.window.request_redraw();
        }
    }

    /// Merkt sich das Schema in der config.toml. Dateien außerhalb des Theme-Ordners werden per Pfad gespeichert.
    fn save_theme(&self) {
        let entry = &self.themes.entries[self.theme_idx];
        let in_theme_dir =
            |p: &std::path::Path| ThemeLibrary::dir().is_some_and(|d| p.starts_with(d));
        let spec = match &entry.path {
            Some(p) if !in_theme_dir(p) => p.display().to_string(),
            _ => entry.name.clone(),
        };
        let Some(path) = Config::path() else { return };
        match persist::save_theme(&path, &spec) {
            Ok(()) => log::info!("Farbschema „{spec}“ in {} gespeichert", path.display()),
            Err(e) => log::error!("Config schreiben ({}): {e}", path.display()),
        }
    }

    /// Mauszeiger-Stil wechseln (Vorschau in der Auswahl): alle Fenster bekommen ihn sofort.
    fn set_pointer(&mut self, event_loop: &ActiveEventLoop, style: PointerStyle) {
        if style == self.config.pointer {
            return;
        }
        self.config.pointer = style;
        let padding = self.config.padding as usize;
        for st in self.windows.values_mut() {
            st.load_pointers(event_loop, style);
            // `dos`: die invertierte Zelle gleich zeigen, nicht erst nach der nächsten Bewegung
            if st.mouse.inside {
                let (x, y) = st.cursor_pos;
                st.update_mouse_cell(padding, x, y);
            }
            st.window.request_redraw();
        }
    }

    /// Merkt sich den Mauszeiger-Stil in der config.toml.
    fn save_pointer(&self) {
        let Some(path) = Config::path() else { return };
        let key = self.config.pointer.key();
        match persist::save_top_level(&path, "pointer", key) {
            Ok(()) => log::info!("Mauszeiger „{key}“ in {} gespeichert", path.display()),
            Err(e) => log::error!("Config schreiben ({}): {e}", path.display()),
        }
    }

    /// Tastatur, solange die Auswahl offen ist: Vorschau sofort, Enter übernimmt, Esc setzt zurück.
    /// Tab/→ bzw. Shift+Tab/← wechselt zwischen den Reitern Farbschema, Mauszeiger, Textcursor und
    /// Bildschirmschoner.
    fn picker_key(&mut self, event_loop: &ActiveEventLoop, wid: WindowId, event: &KeyEvent) {
        enum Outcome {
            Stay,
            Apply,
            Cancel,
        }
        let (ctrl, shift) = self.windows.get(&wid).map_or((false, false), |w| {
            (w.modifiers.control_key(), w.modifiers.shift_key())
        });
        let Some((_, picker)) = self.picker.as_mut() else {
            return;
        };
        let names = self.themes.names();
        // Mauszeiger und Textcursor: feste Liste, kein Filter
        let on_list = picker.tab != PickerTab::Theme;
        let count = match picker.tab {
            PickerTab::Theme => 0,
            PickerTab::Pointer => PointerStyle::ALL.len(),
            PickerTab::Cursor => CursorStyle::ALL.len(),
            PickerTab::Saver => screensaver::Style::ALL.len(),
        };
        // Zeile hoch/runter im aktiven Reiter
        let step = |picker: &mut ThemePicker, delta: isize| {
            if on_list {
                picker.move_choice(count, delta);
            } else {
                picker.move_by(&names, delta);
            }
        };
        let mut outcome = Outcome::Stay;
        let mut preview = false;
        let saver_tab = picker.tab == PickerTab::Saver;
        // Konami-Code: alles zurücksetzen wie mit Esc, dann Nibbles
        let konami = !event.repeat && self.konami.push(&nibbles_key(event));
        match &event.logical_key {
            _ if konami => outcome = Outcome::Cancel,
            Key::Named(NamedKey::Tab) => picker.switch_tab(!shift),
            Key::Named(NamedKey::ArrowRight) => picker.switch_tab(true),
            Key::Named(NamedKey::ArrowLeft) => picker.switch_tab(false),
            Key::Named(NamedKey::ArrowUp) => step(picker, -1),
            Key::Named(NamedKey::ArrowDown) => step(picker, 1),
            Key::Named(NamedKey::PageUp) => step(picker, -8),
            Key::Named(NamedKey::PageDown) => step(picker, 8),
            Key::Named(NamedKey::Home) => step(picker, -10_000),
            Key::Named(NamedKey::End) => step(picker, 10_000),
            Key::Named(NamedKey::Enter) => outcome = Outcome::Apply,
            Key::Named(NamedKey::Escape) => outcome = Outcome::Cancel,
            Key::Named(NamedKey::Backspace) if !on_list => picker.pop(),
            Key::Named(NamedKey::Space) if picker.tab == PickerTab::Cursor => {
                picker.cycle_blink(CursorBlink::ALL.len())
            }
            // Bildschirmschoner: Vorschau, +/− Wartezeit (auch = für + ohne Shift, Ziffernblock)
            Key::Named(NamedKey::Space) if saver_tab => preview = true,
            Key::Character(c) if saver_tab && matches!(c.as_str(), "+" | "=") => {
                picker.step_timeout(true)
            }
            Key::Character(c) if saver_tab && matches!(c.as_str(), "-" | "−") => {
                picker.step_timeout(false)
            }
            Key::Character(c) if ctrl => match c.to_lowercase().as_str() {
                "p" | "k" => step(picker, -1),
                "n" | "j" => step(picker, 1),
                _ => {}
            },
            _ if on_list => {}
            _ => {
                if let Some(text) = &event.text {
                    for c in text.chars().filter(|c| !c.is_control()) {
                        picker.push(c);
                    }
                }
            }
        }
        let selected = picker.selected(&names);
        let original = picker.original;
        let pointer = PointerStyle::ALL[picker.pointer];
        let pointer_original = PointerStyle::ALL[picker.pointer_original];
        let look = (
            CursorStyle::ALL[picker.cursor_style],
            CursorBlink::ALL[picker.cursor_blink],
        );
        let look_original = (
            CursorStyle::ALL[picker.cursor_style_original],
            CursorBlink::ALL[picker.cursor_blink_original],
        );
        let saver = (
            screensaver::Style::ALL[picker.saver.style],
            picker.saver.timeout,
        );
        let saver_original = (
            screensaver::Style::ALL[picker.saver_original.style],
            picker.saver_original.timeout,
        );

        match outcome {
            Outcome::Stay => {
                if let Some(i) = selected {
                    self.set_theme(i);
                }
                self.set_pointer(event_loop, pointer);
                self.set_cursor_look(look.0, look.1);
                self.set_screensaver(saver.0, saver.1);
                if preview {
                    self.start_screensaver(saver.0.pick());
                }
            }
            Outcome::Apply => {
                self.picker = None;
                self.set_theme(selected.unwrap_or(original));
                self.save_theme();
                self.set_pointer(event_loop, pointer);
                if pointer != pointer_original {
                    self.save_pointer();
                }
                self.set_cursor_look(look.0, look.1);
                if look != look_original {
                    self.save_cursor_look();
                }
                self.set_screensaver(saver.0, saver.1);
                if saver != saver_original {
                    self.save_screensaver();
                }
            }
            Outcome::Cancel => {
                self.picker = None;
                self.set_theme(original);
                self.set_pointer(event_loop, pointer_original);
                self.set_cursor_look(look_original.0, look_original.1);
                self.set_screensaver(saver_original.0, saver_original.1);
            }
        }
        if konami {
            self.start_nibbles(wid);
        }
        if let Some(w) = self.windows.get(&wid) {
            w.window.request_redraw();
        }
    }

    /// Einstellungen des Terminal-Kerns für neue Panes (OSC 52, Standard-Cursor).
    fn term_config(&self) -> alacritty_terminal::term::Config {
        pane::term_config(
            self.config.osc52,
            self.config.cursor_style,
            self.config.cursor_blink,
        )
    }

    /// Textcursor wechseln (Vorschau in der Auswahl): gilt sofort für alle Panes.
    fn set_cursor_look(&mut self, style: CursorStyle, blink: CursorBlink) {
        if (style, blink) == (self.config.cursor_style, self.config.cursor_blink) {
            return;
        }
        self.config.cursor_style = style;
        self.config.cursor_blink = blink;
        let config = self.term_config();
        let now = Instant::now();
        for st in self.windows.values_mut() {
            for pane in st.tabs.iter().flat_map(|t| t.panes.values()) {
                pane.set_config(config.clone());
            }
            st.blink_since = now;
            st.window.request_redraw();
        }
    }

    /// Merkt sich Form und Blinken des Textcursors in der config.toml.
    fn save_cursor_look(&self) {
        let Some(path) = Config::path() else { return };
        let style = self.config.cursor_style.key();
        let blink = self.config.cursor_blink.key();
        let saved = persist::save_top_level(&path, "cursor_style", style)
            .and_then(|()| persist::save_top_level(&path, "cursor_blink", blink));
        match saved {
            Ok(()) => log::info!(
                "Textcursor „{style}“, Blinken „{blink}“ in {} gespeichert",
                path.display()
            ),
            Err(e) => log::error!("Config schreiben ({}): {e}", path.display()),
        }
    }

    /// Art und Wartezeit (Minuten) des Bildschirmschoners; die Leerlauf-Uhr läuft weiter.
    fn set_screensaver(&mut self, style: screensaver::Style, timeout: f32) {
        self.config.screensaver.style = style;
        self.config.screensaver.timeout = timeout;
    }

    /// Merkt sich Art und Wartezeit des Bildschirmschoners in der config.toml (`[screensaver]`).
    fn save_screensaver(&self) {
        let Some(path) = Config::path() else { return };
        let style = self.config.screensaver.style.key();
        let timeout = screensaver::toml_number(self.config.screensaver.timeout);
        let saved =
            persist::save_in_section(&path, "screensaver", "style", &format!("\"{style}\""))
                .and_then(|()| persist::save_in_section(&path, "screensaver", "timeout", &timeout));
        match saved {
            Ok(()) => log::info!(
                "Bildschirmschoner „{style}“, {timeout} min in {} gespeichert",
                path.display()
            ),
            Err(e) => log::error!("Config schreiben ({}): {e}", path.display()),
        }
    }

    /// Textcursor blinken lassen: Fenster mit Fokus neu zeichnen, wenn sich die Deckkraft ändert.
    /// Gibt den nächsten Zeitpunkt zurück, zu dem das wieder nötig ist.
    fn blink_cursors(&mut self, now: Instant) -> Option<Instant> {
        let (style, blink) = (self.config.cursor_style, self.config.cursor_blink);
        if cursor::effective(style, blink) == CursorBlink::Off {
            return None;
        }
        let mut next: Option<Instant> = None;
        for st in self
            .windows
            .values()
            .filter(|w| w.focused && w.saver.is_none())
        {
            let blinking = {
                let term = st.tab().focused_pane().term.lock();
                term.cursor_style().blinking && term.mode().contains(TermMode::SHOW_CURSOR)
            };
            if !blinking {
                continue;
            }
            let elapsed = now.saturating_duration_since(st.blink_since);
            if cursor::alpha(style, blink, elapsed) != st.blink_alpha {
                st.window.request_redraw();
            }
            if let Some(d) = cursor::next_change(style, blink, elapsed) {
                let at = st.blink_since + d;
                next = Some(next.map_or(at, |n| n.min(at)));
            }
        }
        next
    }

    /// Neue Pane mit der Shell aus der Config (bzw. der Login-Shell).
    fn spawn_pane(&mut self, size: WindowSize) -> anyhow::Result<Pane> {
        let shell = self.config.shell.as_deref().and_then(pane::Command::parse);
        self.spawn_pane_with(size, shell)
    }

    /// Neue Pane mit einem bestimmten Programm (`None` = Login-Shell).
    fn spawn_pane_with(
        &mut self,
        size: WindowSize,
        command: Option<pane::Command>,
    ) -> anyhow::Result<Pane> {
        let id = PaneId(self.next_pane_id);
        self.next_pane_id += 1;
        // Direkt nach dem Start läuft die Shell evtl. noch nicht (/proc meldet dann noch rterm2)
        self.poll.follow_up(Instant::now());
        Pane::spawn(id, self.proxy.clone(), size, command, self.term_config())
    }

    /// Fokussierte Pane teilen; `command` = Programm der neuen Pane (`None` = Shell).
    fn split_pane(&mut self, wid: WindowId, dir: SplitDir, command: Option<pane::Command>) {
        let padding = self.config.padding;
        let Some(st) = self.windows.get(&wid) else {
            return;
        };
        // Gleich mit der endgültigen Größe starten (relayout() setzt sie danach ohnehin)
        let rect = st.tab().split_rect(dir, st.content_area());
        let size = grid_size(rect, &st.font, padding);
        let pane = match command {
            Some(c) => self.spawn_pane_with(size, Some(c)),
            None => self.spawn_pane(size),
        };
        match pane {
            Ok(pane) => {
                let st = self.windows.get_mut(&wid).unwrap();
                st.tab_mut().split(dir, pane);
                st.relayout(padding);
                st.update_title();
            }
            Err(e) => log::error!("Neue Pane: {e:#}"),
        }
    }

    /// Link öffnen. Markdown-Dateien gerendert in einer neuen Pane rechts (mdv + less),
    /// alles andere wie bisher im Browser bzw. Dateimanager.
    fn open_link(&mut self, wid: WindowId, target: &links::Target) {
        if let links::Target::Path(path) = target {
            if self.config.links.markdown_viewer && markdown::is_markdown(path) {
                match markdown::find_mdv() {
                    Some(mdv) => {
                        log::info!("Markdown anzeigen: {}", path.display());
                        let cmd = markdown::viewer_command(&mdv, path);
                        self.split_pane(wid, SplitDir::Right, Some(cmd));
                        return;
                    }
                    None => log::warn!("mdv nicht gefunden (weder neben rterm2 noch im PATH)"),
                }
            }
        }
        links::open(target);
    }

    fn create_window(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<()> {
        let attrs = with_app_id(Window::default_attributes().with_title(APP_NAME))
            .with_inner_size(winit::dpi::LogicalSize::new(900.0, 560.0))
            // "none": ohne Titelleiste (Verschieben z. B. mit Super+Ziehen);
            // "minimal": ohne die des Fenstermanagers, rterm2 zeichnet eine eigene (`decor.rs`)
            .with_decorations(self.config.decorations == Decorations::Full);
        let window = Arc::new(event_loop.create_window(attrs)?);
        // macOS: Tottasten (Option+N → ~, ^, ´, `) setzt AppKit über die Texteingabe zusammen –
        // das fertige Zeichen kommt als `Ime::Commit`. Unter Linux bleibt IME aus.
        #[cfg(target_os = "macos")]
        window.set_ime_allowed(true);

        let font = FontAtlas::load(
            self.config.font.path.as_deref(),
            self.config.font.size,
            window.scale_factor(),
        )?;
        let backend = self.create_backend(&window)?;

        let s = window.inner_size();
        let area = Rect {
            x: 0,
            y: 0,
            w: s.width as usize,
            h: s.height as usize,
        };
        let pane = self.spawn_pane(grid_size(area, &font, self.config.padding))?;
        let tab = Tab::new(pane, min_pane_height(&font, self.config.padding));

        let mut st = WindowState {
            window,
            backend,
            font,
            tabs: vec![tab],
            active: 0,
            modifiers: ModifiersState::empty(),
            altgr: false,
            focused: false,
            cursor_pos: (0.0, 0.0),
            raw_pos: (0.0, 0.0),
            font_size: self.config.font.size,
            mouse: MouseState::default(),
            copy: None,
            minimal: self.config.decorations == Decorations::Minimal,
            maximized: false,
            fx: Effects::default(),
            pointers: None,
            blink_since: Instant::now(),
            blink_alpha: 255,
            tube: None,
            saver: None,
            saver_anchor: None,
            nibbles: None,
            nibbles_focused: false,
        };
        st.load_pointers(event_loop, self.config.pointer);
        self.windows.insert(st.window.id(), st);
        Ok(())
    }

    /// In welchem Fenster und Tab steckt die Pane?
    fn locate(&self, id: PaneId) -> Option<(WindowId, usize)> {
        self.windows.iter().find_map(|(wid, w)| {
            w.tabs
                .iter()
                .position(|t| t.panes.contains_key(&id))
                .map(|ti| (*wid, ti))
        })
    }

    fn perform(&mut self, event_loop: &ActiveEventLoop, wid: WindowId, action: Action) {
        // Tab-/Pane-Wechsel, neue oder geschlossene Pane: Beschriftung gleich aktualisieren.
        // (Die Abfrage selbst läuft in about_to_wait, also nach dieser Aktion.)
        self.poll.request_at(Instant::now());
        let padding = self.config.padding;
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        match action {
            Action::NewWindow => {
                if let Err(e) = self.create_window(event_loop) {
                    log::error!("Neues Fenster: {e:#}");
                }
            }
            Action::NewTab => {
                let size = st.tab().focused_pane().size();
                match self.spawn_pane(size) {
                    Ok(pane) => {
                        let st = self.windows.get_mut(&wid).unwrap();
                        st.tabs
                            .push(Tab::new(pane, min_pane_height(&st.font, padding)));
                        st.active = st.tabs.len() - 1;
                        st.relayout(padding);
                        st.update_title();
                    }
                    Err(e) => log::error!("Neuer Tab: {e:#}"),
                }
            }
            Action::NextTab => {
                let i = (st.active + 1) % st.tabs.len();
                st.select_tab(i);
            }
            Action::PrevTab => {
                let n = st.tabs.len();
                st.select_tab((st.active + n - 1) % n);
            }
            Action::SelectTab(i) => st.select_tab(i),
            Action::Split(dir) => self.split_pane(wid, dir, None),
            Action::ClosePane => {
                let id = st.tab().focused;
                self.close_pane(event_loop, id);
            }
            Action::ToggleZoom => {
                let tab = st.tab_mut();
                if tab.panes.len() > 1 {
                    tab.zoomed = !tab.zoomed;
                    st.relayout(padding);
                }
            }
            Action::Focus(dir) => {
                let area = st.content_area();
                if st.tab_mut().focus_dir(area, dir) {
                    st.update_title();
                    st.window.request_redraw();
                } else if dir == Direction::Up && st.nibbles.is_some() {
                    // Über der obersten Pane liegt Nibbles
                    st.focus_nibbles(true);
                }
            }
            Action::ResizeSplit(dir) => {
                let area = st.content_area();
                if st.tab_mut().resize_split(area, dir) {
                    st.relayout(padding);
                }
            }
            Action::ScrollPageUp | Action::ScrollPageDown => {
                let s = if action == Action::ScrollPageUp {
                    Scroll::PageUp
                } else {
                    Scroll::PageDown
                };
                st.tab().focused_pane().term.lock().scroll_display(s);
                st.window.request_redraw();
            }
            Action::Search | Action::CopyMode => {
                let pane = st.tab().focused_pane();
                let id = pane.id;
                let cwd = pane.cwd();
                let mut term = pane.term.lock();
                let mut state = CopyState::enter(id, &mut *term, action == Action::Search);
                state.link = links::link_at(&*term, term.vi_mode_cursor.point, cwd.as_deref());
                drop(term);
                st.copy = Some(state);
                st.window.request_redraw();
            }
            Action::ToggleCrt => {
                self.crt_on = !self.crt_on;
                log::info!("CRT-Filter {}", if self.crt_on { "an" } else { "aus" });
                if self.crt_on && !matches!(st.backend, Backend::Gpu(_)) {
                    log::warn!("Der CRT-Filter braucht den GPU-Renderer (renderer = \"gpu\")");
                }
                // Wie ein alter Fernseher: die Röhre geht an bzw. aus (beim Ausschalten läuft
                // der Filter noch, bis der Punkt verglommen ist)
                let kind = if self.crt_on {
                    crt::TubeKind::On
                } else {
                    crt::TubeKind::Off
                };
                let now = Instant::now();
                for w in self.windows.values_mut() {
                    if matches!(w.backend, Backend::Gpu(_)) {
                        w.tube = Some((kind, now));
                    }
                    w.window.request_redraw();
                }
            }
            Action::ToggleEffects => {
                self.fx_on = !self.fx_on;
                log::info!("Tipp-Effekte {}", if self.fx_on { "an" } else { "aus" });
                // Sofort sichtbar: eine Welle läuft durch die Zeichen – beim Ausschalten ein
                // letztes Mal (sie läuft ab, danach wird nichts mehr animiert)
                let kind = if self.fx_on {
                    WaveKind::Wake
                } else {
                    WaveKind::Sleep
                };
                for w in self.windows.values_mut() {
                    w.fx.clear();
                    let area = w.content_area();
                    w.fx.wave(&self.config.effects, kind, area, w.font.cell_h);
                    w.window.request_redraw();
                }
            }
            Action::Screensaver => self.start_screensaver(self.config.screensaver.style.pick()),
            Action::ThemePicker => {
                let names = self.themes.names();
                let pointer = PointerStyle::ALL
                    .iter()
                    .position(|&p| p == self.config.pointer)
                    .unwrap_or(0);
                let look = (
                    CursorStyle::ALL
                        .iter()
                        .position(|&s| s == self.config.cursor_style)
                        .unwrap_or(0),
                    CursorBlink::ALL
                        .iter()
                        .position(|&b| b == self.config.cursor_blink)
                        .unwrap_or(0),
                );
                let saver = SaverChoice {
                    style: screensaver::Style::ALL
                        .iter()
                        .position(|&s| s == self.config.screensaver.style)
                        .unwrap_or(0),
                    timeout: self.config.screensaver.timeout,
                };
                self.picker = Some((
                    wid,
                    ThemePicker::new(&names, self.theme_idx, pointer, look, saver),
                ));
                st.window.request_redraw();
            }
            Action::Copy => {
                let text = st.tab().focused_pane().term.lock().selection_to_string();
                if let Some(t) = text {
                    clip_set(&mut self.clipboard, false, t);
                }
            }
            Action::Paste => {
                if let Some(text) = clip_get(&mut self.clipboard, false) {
                    self.play_effect(wid, effects::Input::Paste);
                    if let Some(st) = self.windows.get(&wid) {
                        paste_into(st.tab().focused_pane(), &text);
                    }
                }
            }
            Action::FontBigger | Action::FontSmaller | Action::FontReset => {
                let size = match action {
                    Action::FontBigger => st.font_size + 1.0,
                    Action::FontSmaller => (st.font_size - 1.0).max(6.0),
                    _ => self.config.font.size,
                };
                match FontAtlas::load(
                    self.config.font.path.as_deref(),
                    size,
                    st.window.scale_factor(),
                ) {
                    Ok(font) => {
                        st.font = font;
                        st.font_size = size;
                        st.relayout(padding);
                        st.load_pointers(event_loop, self.config.pointer);
                    }
                    Err(e) => log::error!("Schriftgröße: {e:#}"),
                }
            }
        }
    }

    /// Tastatur im Copy-Mode.
    fn copy_key(&mut self, wid: WindowId, event: &KeyEvent) {
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        let (ctrl, shift) = (st.modifiers.control_key(), st.modifiers.shift_key());
        let Some(copy) = st.copy.as_mut() else { return };
        let Some(pane) = st.tabs[st.active].panes.get(&copy.pane) else {
            // Pane gibt es nicht mehr (geschlossen oder anderer Tab)
            st.copy = None;
            return;
        };
        let cwd = pane.cwd();
        let outcome = {
            let mut term = pane.term.lock();
            let outcome = match link_key(copy, event, shift) {
                Some(LinkKey::Next(backward)) => {
                    jump_to_link(&mut *term, cwd.as_deref(), backward);
                    Outcome::Stay
                }
                Some(LinkKey::Open) => match copy.link.take() {
                    Some(link) => Outcome::Open(link),
                    None => copy.handle_key(&mut *term, event, ctrl, shift),
                },
                None => copy.handle_key(&mut *term, event, ctrl, shift),
            };
            if matches!(outcome, Outcome::Stay) {
                let point = term.vi_mode_cursor.point;
                copy.link = links::link_at(&*term, point, cwd.as_deref());
            } else {
                CopyState::leave(&mut *term);
            }
            outcome
        };
        let mut open = None;
        match outcome {
            Outcome::Stay => {}
            Outcome::Exit => st.copy = None,
            Outcome::Open(link) => {
                st.copy = None;
                open = Some(link.target);
            }
            Outcome::Yank(text) => {
                st.copy = None;
                clip_set(&mut self.clipboard, true, text.clone());
                clip_set(&mut self.clipboard, false, text);
            }
        }
        st.window.request_redraw();
        if let Some(target) = open {
            self.open_link(wid, &target);
        }
    }

    fn mouse_button(
        &mut self,
        event_loop: &ActiveEventLoop,
        wid: WindowId,
        button: MouseButton,
        pressed: bool,
    ) {
        let padding = self.config.padding as usize;
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        if pressed {
            st.leave_copy();
            self.poll.request_at(Instant::now());
        }
        let (x, y) = st.cursor_pos;
        let mods = st.modifiers;

        if !pressed {
            if button == MouseButton::Left {
                st.mouse.bar_press = None;
                if let Some(b) = st.mouse.button_pressed.take() {
                    let released_on = st
                        .titlebar_rect()
                        .and_then(|bar| decor::button_at(bar, x, y));
                    if released_on == Some(b) {
                        self.window_button(event_loop, wid, b);
                    }
                    return;
                }
            }
            if button == MouseButton::Left && st.mouse.divider.take().is_some() {
                return;
            }
            if let Some((id, code)) = st.mouse.reported.take() {
                if let Some(p) = st.tab().panes.get(&id) {
                    let mode = *p.term.lock().mode();
                    let (col, row) = st.mouse.last_cell.unwrap_or((0, 0));
                    p.write(mouse::encode(mode, code, col, row, false, mods));
                }
                return;
            }
            if button == MouseButton::Left {
                if let Some(id) = st.mouse.selecting.take() {
                    let dragged = st.mouse.dragged;
                    let text = st.tab().panes.get(&id).and_then(|p| {
                        let mut term = p.term.lock();
                        if dragged {
                            term.selection_to_string()
                        } else {
                            // Einfacher Klick ohne Ziehen hebt die Markierung auf.
                            term.selection = None;
                            None
                        }
                    });
                    st.window.request_redraw();
                    // Wie in iTerm2/X11 üblich: Markiertes landet sofort in der PRIMARY-Auswahl.
                    if let Some(t) = text {
                        clip_set(&mut self.clipboard, true, t);
                    }
                }
            }
            return;
        }

        // Eigener Rahmen (`minimal`): Kanten ändern die Größe, die Titelleiste verschiebt
        if button == MouseButton::Left {
            if let Some(dir) = st.resize_dir() {
                if let Err(e) = st.window.drag_resize_window(dir) {
                    log::debug!("Fenstergröße ändern: {e}");
                }
                return;
            }
        }
        if let Some(bar) = st.titlebar_rect().filter(|b| b.contains(x, y)) {
            if let Some(b) = decor::button_at(bar, x, y) {
                if button == MouseButton::Left {
                    st.mouse.button_pressed = Some(b);
                }
                return;
            }
            match button {
                MouseButton::Left => {
                    let now = Instant::now();
                    let double = st.mouse.last_bar_click.is_some_and(|(t, (cx, cy))| {
                        now.duration_since(t) < Duration::from_millis(400)
                            && (x - cx).abs() + (y - cy).abs() <= 4.0
                    });
                    if double {
                        st.mouse.last_bar_click = None;
                        st.window.set_maximized(!st.window.is_maximized());
                        return;
                    }
                    st.mouse.last_bar_click = Some((now, (x, y)));
                    st.mouse.bar_press = Some(st.raw_pos);
                    if let Some(i) = st
                        .tabbar_rect()
                        .and_then(|tb| tabbar::hit(tb, st.tabs.len(), x, y))
                    {
                        st.select_tab(i);
                    }
                    return;
                }
                MouseButton::Right => {
                    let (rx, ry) = st.raw_pos;
                    st.window
                        .show_window_menu(winit::dpi::PhysicalPosition::new(rx, ry));
                    return;
                }
                // Mittelklick auf einen Tab: weiter unten (schließen)
                _ => {}
            }
        }

        // Tab-Leiste: Links = auswählen, Mitte = schließen
        if let Some(bar) = st.tabbar_rect() {
            if bar.contains(x, y) {
                let Some(i) = tabbar::hit(bar, st.tabs.len(), x, y) else {
                    return;
                };
                match button {
                    MouseButton::Left => st.select_tab(i),
                    MouseButton::Middle => {
                        let ids: Vec<PaneId> = st.tabs[i].panes.keys().copied().collect();
                        for id in ids {
                            self.close_pane(event_loop, id);
                        }
                    }
                    _ => {}
                }
                return;
            }
        }

        let area = st.content_area();
        if button == MouseButton::Left {
            if let Some(d) = st
                .tab()
                .dividers(area)
                .into_iter()
                .find(|d| d.rect.grow(3).contains(x, y))
            {
                st.mouse.divider = Some(d);
                return;
            }
        }

        let Some((id, rect)) = st.tab().pane_at(area, x, y) else {
            return;
        };
        if st.tab_mut().focus_at(area, x, y) {
            st.update_title();
            st.window.request_redraw();
        }

        let (cw, ch) = (st.font.cell_w, st.font.cell_h);
        let Some(pane) = st.tabs[st.active].panes.get(&id) else {
            return;
        };
        let mut term = pane.term.lock();
        let mode = *term.mode();
        let (col, row, side) = mouse::cell_at(
            rect.inset(padding),
            cw,
            ch,
            term.columns(),
            term.screen_lines(),
            x,
            y,
        );

        // Ctrl+Klick (auf dem Mac auch ⌘+Klick) öffnet einen Link – auch in mc, htop, vim …
        if button == MouseButton::Left && (mods.control_key() || mods.super_key()) {
            let point = mouse::grid_point(col, row, term.grid().display_offset());
            if let Some(link) = links::link_at(&*term, point, pane.cwd().as_deref()) {
                drop(term);
                self.open_link(wid, &link.target);
                return;
            }
        }

        // Programm (mc, htop, vim …) will die Maus haben – außer Shift ist gedrückt.
        if mouse::reporting(mode, mods) {
            let code = match button {
                MouseButton::Left => mouse::BTN_LEFT,
                MouseButton::Middle => mouse::BTN_MIDDLE,
                MouseButton::Right => mouse::BTN_RIGHT,
                _ => return,
            };
            pane.write(mouse::encode(mode, code, col, row, true, mods));
            drop(term);
            st.mouse.reported = Some((id, code));
            st.mouse.last_cell = Some((col, row));
            return;
        }

        match button {
            MouseButton::Left => {
                let point = mouse::grid_point(col, row, term.grid().display_offset());
                let now = Instant::now();
                let clicks = match st.mouse.last_click {
                    Some((t, pid, p))
                        if pid == id
                            && p == point
                            && now.duration_since(t) < Duration::from_millis(400) =>
                    {
                        st.mouse.clicks % 3 + 1
                    }
                    _ => 1,
                };
                st.mouse.clicks = clicks;
                st.mouse.last_click = Some((now, id, point));
                let ty = match clicks {
                    1 => SelectionType::Simple,
                    2 => SelectionType::Semantic,
                    _ => SelectionType::Lines,
                };
                term.selection = Some(Selection::new(ty, point, side));
                st.mouse.selecting = Some(id);
                // Doppel-/Dreifachklick markiert sofort Wort bzw. Zeile.
                st.mouse.dragged = clicks > 1;
                drop(term);
                st.window.request_redraw();
            }
            MouseButton::Middle => {
                drop(term);
                if let Some(text) = clip_get(&mut self.clipboard, true) {
                    paste_into(pane, &text);
                }
            }
            _ => {}
        }
    }

    fn mouse_moved(&mut self, wid: WindowId, raw_x: f64, raw_y: f64) {
        let padding = self.config.padding;
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        // Gewölbtes CRT-Glas: Der Zeiger zeigt auf die Zelle, die man dort sieht
        let (x, y) = if self.crt_on && matches!(st.backend, Backend::Gpu(_)) {
            let size = st.window.inner_size();
            crt::source_pos(
                raw_x,
                raw_y,
                size.width as f64,
                size.height as f64,
                self.config.crt.params(1.0).curvature,
            )
        } else {
            (raw_x, raw_y)
        };
        st.cursor_pos = (x, y);
        st.raw_pos = (raw_x, raw_y);
        st.mouse.inside = true;
        st.update_mouse_cell(padding as usize, x, y);
        let mods = st.modifiers;

        // Titelleiste gedrückt und Maus bewegt: Fenster verschieben (übernimmt der Fenstermanager)
        if let Some((px, py)) = st.mouse.bar_press {
            if (raw_x - px).abs() + (raw_y - py).abs() > 4.0 {
                st.mouse.bar_press = None;
                st.mouse.last_bar_click = None;
                if let Err(e) = st.window.drag_window() {
                    log::debug!("Fenster verschieben: {e}");
                }
            }
            return;
        }
        if st.mouse.button_pressed.is_some() {
            return;
        }

        if let Some(d) = st.mouse.divider.clone() {
            let ratio = d.ratio_at(x, y);
            st.tab_mut().set_ratio(&d.path, ratio);
            st.relayout(padding);
            return;
        }

        let area = st.content_area();
        let (cw, ch) = (st.font.cell_w, st.font.cell_h);
        let target = st.mouse.reported.map(|(id, _)| id).or(st.mouse.selecting);
        if let Some(id) = target {
            let (panes, _) = st.tab().layout(area);
            let Some(&(_, rect)) = panes.iter().find(|(p, _)| *p == id) else {
                return;
            };
            let Some(pane) = st.tabs[st.active].panes.get(&id) else {
                return;
            };
            let mut term = pane.term.lock();
            let mode = *term.mode();
            let (col, row, side) = mouse::cell_at(
                rect.inset(padding as usize),
                cw,
                ch,
                term.columns(),
                term.screen_lines(),
                x,
                y,
            );

            if let Some((_, code)) = st.mouse.reported {
                if mouse::reports_motion(mode) && st.mouse.last_cell != Some((col, row)) {
                    pane.write(mouse::encode(
                        mode,
                        code + mouse::MOTION,
                        col,
                        row,
                        true,
                        mods,
                    ));
                    st.mouse.last_cell = Some((col, row));
                }
                return;
            }
            let point = mouse::grid_point(col, row, term.grid().display_offset());
            if let Some(sel) = term.selection.as_mut() {
                sel.update(point, side);
            }
            st.mouse.dragged = true;
            drop(term);
            st.window.request_redraw();
            return;
        }

        let on_link = st.update_hover(area, padding as usize, x, y);

        let button = st
            .titlebar_rect()
            .and_then(|bar| decor::button_at(bar, x, y));
        if button != st.mouse.button_hover {
            st.mouse.button_hover = button;
            st.window.request_redraw();
        }

        // Mauszeiger passend zur Position
        let divider = st
            .tab()
            .dividers(area)
            .into_iter()
            .find(|d| d.rect.grow(3).contains(x, y));
        let icon = match (st.resize_dir(), divider) {
            (Some(dir), _) => decor::resize_cursor(dir),
            (None, Some(d)) if d.dir == SplitDir::Right => CursorIcon::ColResize,
            (None, Some(_)) => CursorIcon::RowResize,
            (None, None) if on_link => CursorIcon::Pointer,
            (None, None) if area.contains(x, y) => CursorIcon::Text,
            (None, None) => CursorIcon::Default,
        };
        if icon != st.mouse.icon {
            let had_cell = st.cell_pointer();
            st.mouse.icon = icon;
            st.apply_cursor();
            if had_cell != st.cell_pointer() {
                st.window.request_redraw();
            }
        }
    }

    fn mouse_wheel(&mut self, wid: WindowId, delta: MouseScrollDelta) {
        let padding = self.config.padding as usize;
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        st.clear_hover();
        let (x, y) = st.cursor_pos;
        let mods = st.modifiers;
        let Some((id, rect)) = st.tab().pane_at(st.content_area(), x, y) else {
            return;
        };
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, dy) => (dy * 3.0) as i32,
            MouseScrollDelta::PixelDelta(p) => (p.y / st.font.cell_h as f64) as i32,
        };
        if lines == 0 {
            return;
        }
        let (cw, ch) = (st.font.cell_w, st.font.cell_h);
        let Some(pane) = st.tab().panes.get(&id) else {
            return;
        };
        let mut term = pane.term.lock();
        let mode = *term.mode();

        if mouse::reporting(mode, mods) {
            let (col, row, _) = mouse::cell_at(
                rect.inset(padding),
                cw,
                ch,
                term.columns(),
                term.screen_lines(),
                x,
                y,
            );
            let code = if lines > 0 {
                mouse::WHEEL_UP
            } else {
                mouse::WHEEL_DOWN
            };
            let mut buf = Vec::new();
            for _ in 0..lines.unsigned_abs() {
                buf.extend(mouse::encode(mode, code, col, row, true, mods));
            }
            pane.write(buf);
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL)
            && !mods.shift_key()
        {
            // less, man & Co. im Vollbild: Mausrad wird zu Pfeiltasten
            let seq: &[u8] = match (lines > 0, mode.contains(TermMode::APP_CURSOR)) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            pane.write(seq.repeat(lines.unsigned_abs() as usize));
        } else {
            term.scroll_display(Scroll::Delta(lines));
            drop(term);
            st.window.request_redraw();
        }
    }

    /// Schließt eine Pane; leere Tabs, Fenster und zuletzt die App werden mit geschlossen.
    fn close_pane(&mut self, event_loop: &ActiveEventLoop, id: PaneId) {
        self.poll.request_at(Instant::now());
        let padding = self.config.padding;
        let Some((wid, ti)) = self.locate(id) else {
            return;
        };
        let st = self.windows.get_mut(&wid).unwrap();
        if st.tabs[ti].remove(id) {
            st.tabs.remove(ti);
            if st.tabs.is_empty() {
                self.close_window(event_loop, wid);
                return;
            }
            if st.active > ti {
                st.active -= 1;
            }
            st.active = st.active.min(st.tabs.len() - 1);
        }
        st.relayout(padding);
        st.update_title();
    }

    /// Knopf in der eigenen Titelleiste wurde geklickt.
    fn window_button(&mut self, event_loop: &ActiveEventLoop, wid: WindowId, b: decor::Button) {
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        match b {
            decor::Button::Minimize => st.window.set_minimized(true),
            decor::Button::Maximize => st.window.set_maximized(!st.window.is_maximized()),
            decor::Button::Close => self.close_window(event_loop, wid),
        }
    }

    fn close_window(&mut self, event_loop: &ActiveEventLoop, wid: WindowId) {
        if let Some((pwid, picker)) = &self.picker {
            if *pwid == wid {
                let original = picker.original;
                let pointer = PointerStyle::ALL[picker.pointer_original];
                let look = (
                    CursorStyle::ALL[picker.cursor_style_original],
                    CursorBlink::ALL[picker.cursor_blink_original],
                );
                self.picker = None;
                self.set_theme(original);
                self.set_pointer(event_loop, pointer);
                self.set_cursor_look(look.0, look.1);
            }
        }
        // Drop der Panes beendet die Shells.
        self.windows.remove(&wid);
        if self.windows.is_empty() {
            event_loop.exit();
        }
    }

    fn redraw(&mut self, wid: WindowId) {
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        let size = st.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let tube = st.tube.and_then(|(kind, since)| {
            crt::tube(kind, Instant::now().saturating_duration_since(since))
        });
        let crt = (self.crt_on || tube.is_some()).then(|| crt::CrtParams {
            tube: tube.unwrap_or(crt::Tube::IDLE),
            ..self.config.crt.params(st.window.scale_factor())
        });
        let full = st.full_area();
        let area = st.content_area();
        let bar = st.tabbar_rect();
        let titles: Vec<String> = st
            .tabs
            .iter()
            .map(|t| t.focused_pane().tab_label().to_string())
            .collect();
        let active = st.active;
        let (panes, dividers) = st.tabs[active].layout(area);
        let picker = match &self.picker {
            Some((pwid, p)) if *pwid == wid => Some((p, &self.themes)),
            _ => None,
        };
        let mut marks = Vec::new();
        let mut cursor_row = None;
        if let Some(copy) = st.copy.as_mut() {
            if let Some(pane) = st.tabs[active].panes.get(&copy.pane) {
                let term = pane.term.lock();
                marks = copy.visible_matches(&*term);
                let row = term.vi_mode_cursor.point.line.0 + term.grid().display_offset() as i32;
                cursor_row = usize::try_from(row)
                    .ok()
                    .filter(|&r| r < term.screen_lines());
            }
        }
        let copy = st.copy.as_ref().map(|c| CopyView {
            pane: c.pane,
            marks: &marks,
            current: c.current.as_ref(),
            prompt: c.prompt.as_ref().map(|p| (p.backward, p.query.as_str())),
            no_match: c.no_match(),
            cursor_row,
            link: c.link.as_ref().map(|l| &l.range),
        });
        let hover = match &st.mouse.hover {
            Some((id, _, Some(link))) => Some((*id, &link.range)),
            _ => None,
        };
        let border = st.border();
        let title = st.tab().focused_pane().window_title().to_string();
        let titlebar = st.titlebar_rect().map(|rect| decor::TitleBar {
            rect,
            title: (st.tabs.len() == 1).then_some(title.as_str()),
            hover: st.mouse.button_hover,
            maximized: st.maximized,
            focused: st.focused,
        });
        let cursor_alpha = if st.focused {
            let elapsed = Instant::now().saturating_duration_since(st.blink_since);
            cursor::alpha(self.config.cursor_style, self.config.cursor_blink, elapsed)
        } else {
            255
        };
        st.blink_alpha = cursor_alpha;
        let scene = Scene {
            full,
            area,
            bar,
            titles: &titles,
            active,
            panes: &panes,
            dividers: &dividers,
            tab: &st.tabs[active],
            theme: &self.theme,
            padding: self.config.padding as usize,
            picker,
            copy,
            hover,
            mouse_cell: st.mouse.cell.filter(|_| st.cell_pointer()),
            titlebar,
            border,
            fx: &st.fx,
            cursor_style: self.config.cursor_style,
            cursor_alpha,
            saver: st.saver.as_ref(),
            nibbles: st
                .nibbles
                .as_ref()
                .zip(st.nibbles_rect())
                .map(|(n, rect)| (n, rect, st.nibbles_focused)),
        };
        let font = &mut st.font;

        match &mut st.backend {
            Backend::Gpu(gpu) => gpu.render(size.width, size.height, crt, |canvas| {
                paint(canvas, font, &scene)
            }),
            Backend::Cpu { surface, .. } => {
                let (Some(w), Some(h)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                else {
                    return;
                };
                if let Err(e) = surface.resize(w, h) {
                    log::error!("Surface resize: {e}");
                    return;
                }
                let mut buffer = match surface.buffer_mut() {
                    Ok(b) => b,
                    Err(e) => {
                        log::error!("Framebuffer: {e}");
                        return;
                    }
                };
                let mut frame = Frame {
                    buf: &mut buffer[..],
                    width: full.w,
                    height: full.h,
                };
                paint(&mut frame, font, &scene);
                if let Err(e) = buffer.present() {
                    log::error!("present: {e}");
                }
            }
        }
    }
}

/// App-ID (Wayland) bzw. WM_CLASS (X11), damit Desktop und Taskleiste das Programm erkennen.
#[cfg(all(unix, not(target_os = "macos")))]
fn with_app_id(attrs: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
    use winit::platform::{wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11};
    let attrs = WindowAttributesExtWayland::with_name(attrs, APP_NAME, APP_NAME);
    WindowAttributesExtX11::with_name(attrs, APP_NAME, APP_NAME)
}

/// macOS: der Programmname kommt aus dem App-Bündel (Info.plist).
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn with_app_id(attrs: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
    attrs
}

/// Fügt Text in eine Pane ein (mit Bracketed Paste, falls das Programm es wünscht).
fn paste_into(pane: &Pane, text: &str) {
    let mode = {
        let mut term = pane.term.lock();
        term.scroll_display(Scroll::Bottom);
        *term.mode()
    };
    pane.write(mouse::paste_bytes(text, mode));
}

/// Welcher Tipp-Effekt zu einer Taste passt (`None`: Pfeile, Kürzel u. Ä. – kein Effekt).
/// Taste für Nibbles und den Konami-Code: Zeichen ohne Modifikatoren, klein.
fn nibbles_key(event: &KeyEvent) -> nibbles::Key {
    use nibbles::Key as N;
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
    match event.key_without_modifiers() {
        Key::Named(NamedKey::ArrowUp) => N::Up,
        Key::Named(NamedKey::ArrowDown) => N::Down,
        Key::Named(NamedKey::ArrowLeft) => N::Left,
        Key::Named(NamedKey::ArrowRight) => N::Right,
        Key::Named(NamedKey::Enter) => N::Enter,
        Key::Named(NamedKey::Escape) => N::Escape,
        Key::Named(NamedKey::Backspace) => N::Backspace,
        Key::Named(NamedKey::Space) => N::Space,
        Key::Character(s) => s
            .chars()
            .next()
            .map_or(N::Other, |c| N::Char(c.to_ascii_lowercase())),
        _ => N::Other,
    }
}

/// Tastendruck für Nibbles; `None` für reine Modifikatortasten.
fn nibbles_press(event: &KeyEvent, mods: ModifiersState) -> Option<nibbles::Press> {
    if matches!(
        event.logical_key,
        Key::Named(
            NamedKey::Shift
                | NamedKey::Control
                | NamedKey::Alt
                | NamedKey::AltGraph
                | NamedKey::Super
                | NamedKey::Meta
        )
    ) {
        return None;
    }
    Some(nibbles::Press {
        key: nibbles_key(event),
        text: event.text.as_ref().and_then(|t| t.chars().next()),
        cheat: mods.shift_key() && mods.control_key() && mods.alt_key(),
        repeat: event.repeat,
    })
}

fn typed_input(event: &KeyEvent) -> Option<effects::Input> {
    match &event.logical_key {
        Key::Named(NamedKey::Enter) => Some(effects::Input::Enter),
        Key::Named(NamedKey::Backspace) => Some(effects::Input::Delete(None)),
        Key::Named(NamedKey::Space | NamedKey::Tab) => Some(effects::Input::Space),
        _ => event
            .text
            .as_ref()?
            .chars()
            .next()
            .filter(|c| !c.is_control())
            .map(effects::Input::Char),
    }
}

/// AltGr gedrückt/losgelassen? Beim Loslassen liefern manche Layouts (z. B. „Deutsch (Macintosh)“)
/// nicht `AltGraph` als logische Taste – deshalb zusätzlich die physischen Alt-Tasten.
fn is_altgr_key(event: &KeyEvent) -> bool {
    use winit::keyboard::{KeyCode, PhysicalKey};
    event.logical_key == Key::Named(NamedKey::AltGraph)
        || (event.state == ElementState::Released
            && matches!(
                event.physical_key,
                PhysicalKey::Code(KeyCode::AltLeft | KeyCode::AltRight)
            ))
}

/// Eine vollständige Terminalzeile plus oberer und unterer Innenabstand.
fn min_pane_height(font: &FontAtlas, padding: u32) -> usize {
    font.cell_h + 2 * padding as usize
}

/// Grid-Größe einer Pane, die das Pixel-Rechteck `rect` belegt.
fn grid_size(rect: Rect, font: &FontAtlas, padding: u32) -> WindowSize {
    let inner = rect.inset(padding as usize);
    WindowSize {
        num_cols: (inner.w / font.cell_w).max(2) as u16,
        num_lines: (inner.h / font.cell_h).max(1) as u16,
        cell_width: font.cell_w as u16,
        cell_height: font.cell_h as u16,
    }
}

impl App {
    /// Vordergrund-Programm der aktiven Pane jedes Tabs abfragen (nur deren Name wird angezeigt);
    /// Tab-Leiste und Titel bei Änderung neu zeichnen. Ca. 5 µs pro Pane.
    fn poll_processes(&mut self) {
        for st in self.windows.values_mut() {
            let mut changed = false;
            for tab in &mut st.tabs {
                let focused = tab.focused;
                if let Some(pane) = tab.panes.get_mut(&focused) {
                    changed |= pane.refresh_process();
                }
            }
            if changed {
                st.update_title();
                st.window.request_redraw();
            }
        }
    }
}

impl App {
    /// Rate-Limit wie iTerm2: 0,5 s, solange ein rterm2-Fenster den Fokus hat, sonst 5 s.
    fn poll_interval(&self) -> Duration {
        if self.windows.values().any(|w| w.focused) {
            poll::INTERVAL_FOCUSED
        } else {
            poll::INTERVAL_BACKGROUND
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    /// Läuft, bevor die Eventloop wartet: fällige Abfrage ausführen, dann bis zum nächsten Termin
    /// schlafen – oder ganz, wenn nichts geplant ist (untätiges Terminal = keine Aufwachvorgänge).
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if self.poll.take_due(now) {
            self.poll_processes();
        }
        use winit::event_loop::ControlFlow;
        let mut next = self.poll.next();
        // Bildschirmschoner nach der eingestellten Zeit ohne Tastatur- und Mauseingabe
        if let Some(timeout) = self.config.screensaver.timeout() {
            if !self
                .windows
                .values()
                .any(|w| w.saver.is_some() || w.nibbles.as_ref().is_some_and(Nibbles::busy))
            {
                let at = self.last_input + timeout;
                if now >= at {
                    self.start_screensaver(self.config.screensaver.style.pick());
                } else {
                    next = Some(next.map_or(at, |n| n.min(at)));
                }
            }
        }
        if let Some(frame) = self.animate(now) {
            next = Some(next.map_or(frame, |at| at.min(frame)));
        }
        if let Some(at) = self.blink_cursors(now) {
            next = Some(next.map_or(at, |n| n.min(at)));
        }
        event_loop.set_control_flow(match next {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.windows.is_empty() {
            return;
        }
        if let Err(e) = self.create_window(event_loop) {
            eprintln!("{APP_NAME}: {e:#}");
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, wid: WindowId, event: WindowEvent) {
        let padding = self.config.padding;
        if self.screensaver_input(wid, &event) {
            return;
        }
        if self.nibbles_input(wid, &event) {
            return;
        }
        let Some(st) = self.windows.get_mut(&wid) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => self.close_window(event_loop, wid),

            WindowEvent::Resized(_) => {
                st.maximized = st.window.is_maximized();
                st.relayout(padding);
                // Bildschirmschoner an die neue Größe anpassen (beim Aufwachen: gleich weg)
                if let Some(kind) = st.saver.as_ref().map(|s| (s.kind(), s.waking())) {
                    st.saver = match kind {
                        (kind, false) => Some(saver_for(st, kind, &self.theme, padding as usize)),
                        (_, true) => None,
                    };
                }
            }

            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                match FontAtlas::load(self.config.font.path.as_deref(), st.font_size, scale_factor)
                {
                    Ok(font) => st.font = font,
                    Err(e) => log::error!("Schrift neu laden: {e:#}"),
                }
                st.relayout(padding);
                st.load_pointers(event_loop, self.config.pointer);
            }

            WindowEvent::ModifiersChanged(m) => st.modifiers = m.state(),

            WindowEvent::KeyboardInput { event, .. } if is_altgr_key(&event) => {
                st.altgr = event.state == ElementState::Pressed;
            }

            // Beim Fokuswechsel kann das Loslassen von AltGr verloren gehen.
            WindowEvent::Focused(focused) => {
                if !focused {
                    st.altgr = false;
                }
                st.focused = focused;
                st.blink_since = Instant::now();
                if st.nibbles.is_some() {
                    st.focus_nibbles(st.nibbles_focused);
                }
                let blinks = cursor::effective(self.config.cursor_style, self.config.cursor_blink)
                    != CursorBlink::Off;
                if st.minimal || blinks {
                    // Titelleiste abgeblendet bzw. hell; blinkender Cursor ruhig bzw. wieder an
                    st.window.request_redraw();
                }
                // Beim Zurückkommen gleich nachsehen – im Hintergrund galt das lange Intervall.
                if focused {
                    self.poll.request_at(Instant::now());
                }
            }

            // Zusammengesetztes Zeichen aus einer Tottaste (nur macOS, siehe `create_window`)
            WindowEvent::Ime(Ime::Commit(text)) => {
                if text.is_empty() || st.copy.is_some() || self.picker.is_some() {
                    return;
                }
                st.tab()
                    .focused_pane()
                    .term
                    .lock()
                    .scroll_display(Scroll::Bottom);
                if let Some(c) = text.chars().next() {
                    self.play_effect(wid, effects::Input::Char(c));
                }
                if let Some(st) = self.windows.get(&wid) {
                    st.tab().focused_pane().write(text.into_bytes());
                }
            }

            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // Beim Tippen ist der Cursor immer sichtbar; das Blinken beginnt von vorn
                st.blink_since = Instant::now();
                if self.picker.as_ref().is_some_and(|(p, _)| *p == wid) {
                    self.picker_key(event_loop, wid, &event);
                    return;
                }
                if st.copy.is_some() {
                    self.copy_key(wid, &event);
                    return;
                }
                st.clear_hover();
                let mods = input::mods(st.modifiers, st.altgr);
                let action = if input::option_types_char(&event, st.modifiers) {
                    None
                } else {
                    input::key_name(&event).and_then(|k| self.keymap.lookup(&k, mods))
                };
                log::debug!(
                    "Taste {:?} → {:?}, {mods:?} → {action:?}",
                    event.logical_key,
                    input::key_name(&event)
                );
                if let Some(action) = action {
                    self.perform(event_loop, wid, action);
                    return;
                }
                // Schutz: Ctrl+Shift+Buchstabe ohne Belegung nicht als Ctrl+Buchstabe an die Shell
                // geben – sonst wird aus einem vertippten Kürzel z. B. Ctrl+D (Shell beendet sich).
                if mods.ctrl && mods.shift && !mods.alt {
                    if let Some(k) = input::key_name(&event) {
                        if k.len() == 1 && k.as_bytes()[0].is_ascii_lowercase() {
                            log::info!(
                                "Ctrl+Shift+{} ist nicht belegt – ignoriert",
                                k.to_uppercase()
                            );
                            return;
                        }
                    }
                }
                let pane = st.tab().focused_pane();
                let mode = *pane.term.lock().mode();
                let Some(bytes) = input::key_to_bytes(&event, st.modifiers, mode) else {
                    return;
                };
                pane.term.lock().scroll_display(Scroll::Bottom);
                // Enter, Ctrl+C, Ctrl+Z, Ctrl+D wechseln meist das Vordergrund-Programm
                if bytes
                    .iter()
                    .any(|b| matches!(b, b'\r' | 0x03 | 0x1a | 0x04))
                {
                    self.poll.follow_up(Instant::now());
                }
                if let Some(typed) = typed_input(&event) {
                    self.play_effect(wid, typed);
                }
                if let Some(st) = self.windows.get(&wid) {
                    st.tab().focused_pane().write(bytes);
                }
            }

            WindowEvent::CursorLeft { .. } => {
                st.mouse.inside = false;
                st.clear_hover();
                if st.mouse.cell.take().is_some() {
                    st.window.request_redraw();
                }
                if st.mouse.button_hover.take().is_some() {
                    st.window.request_redraw();
                }
            }

            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_moved(wid, position.x, position.y)
            }

            WindowEvent::MouseInput { state, button, .. } => {
                self.mouse_button(event_loop, wid, button, state == ElementState::Pressed)
            }

            WindowEvent::MouseWheel { delta, .. } => self.mouse_wheel(wid, delta),

            WindowEvent::RedrawRequested => self.redraw(wid),
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        let interval = self.poll_interval();
        if let UserEvent::Exit(id) = event {
            self.close_pane(event_loop, id);
            return;
        }
        let id = match &event {
            UserEvent::Wakeup(id)
            | UserEvent::PtyWrite(id, _)
            | UserEvent::Title(id, _)
            | UserEvent::Bell(id)
            | UserEvent::ClipboardStore(id, ..)
            | UserEvent::ClipboardLoad(id, ..) => *id,
            UserEvent::Exit(_) => unreachable!(),
        };
        let Some((wid, ti)) = self.locate(id) else {
            return;
        };
        let st = self.windows.get_mut(&wid).unwrap();
        match event {
            // Nur neu zeichnen, wenn der Tab gerade sichtbar ist.
            UserEvent::Wakeup(_) => {
                // Neue Ausgabe: Anlass zum Nachsehen (rate-limited, wie iTerm2)
                self.poll.request(Instant::now(), interval);
                if ti == st.active {
                    st.window.request_redraw();
                }
            }
            UserEvent::PtyWrite(_, text) => {
                if let Some(p) = st.tabs[ti].panes.get(&id) {
                    p.write(text.into_bytes());
                }
            }
            UserEvent::Title(_, title) => {
                if let Some(p) = st.tabs[ti].panes.get_mut(&id) {
                    p.title = title;
                }
                if ti == st.active && st.tab().focused == id {
                    st.update_title();
                }
                st.window.request_redraw(); // Tab-Leiste
            }
            UserEvent::Bell(_) => st
                .window
                .request_user_attention(Some(winit::window::UserAttentionType::Informational)),
            UserEvent::ClipboardStore(_, ty, text) => {
                log::info!(
                    "OSC 52: {} Zeichen in die Zwischenablage",
                    text.chars().count()
                );
                clip_set(&mut self.clipboard, is_primary(ty), text);
            }
            UserEvent::ClipboardLoad(_, ty, reply) => {
                let text = clip_get(&mut self.clipboard, is_primary(ty)).unwrap_or_default();
                if let Some(p) = st.tabs[ti].panes.get(&id) {
                    p.write((reply.0)(&text).into_bytes());
                }
            }
            UserEvent::Exit(_) => {}
        }
    }
}
