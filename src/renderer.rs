use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::CursorShape;

use crate::config::{BaseShape, CursorStyle};
use crate::font::FontAtlas;
use crate::theme::{Rgb, Theme};

/// Rechteck in Pixeln innerhalb des Framebuffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    /// Verkleinert das Rechteck auf allen Seiten um `p` Pixel.
    pub fn inset(self, p: usize) -> Rect {
        Rect {
            x: self.x + p,
            y: self.y + p,
            w: self.w.saturating_sub(2 * p),
            h: self.h.saturating_sub(2 * p),
        }
    }

    /// Vergrößert das Rechteck auf allen Seiten um `p` Pixel (Trefferzone für Trennlinien).
    pub fn grow(self, p: usize) -> Rect {
        Rect {
            x: self.x.saturating_sub(p),
            y: self.y.saturating_sub(p),
            w: self.w + 2 * p,
            h: self.h + 2 * p,
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && y >= self.y as f64
            && x < (self.x + self.w) as f64
            && y < (self.y + self.h) as f64
    }
}

/// Zeichenfläche, auf die Terminal, Tab-Leiste und Overlays zeichnen.
/// Zwei Umsetzungen: [`Frame`] (CPU-Framebuffer) und `gpu::GpuCanvas` (wgpu).
/// Reihenfolge der Aufrufe = Zeichenreihenfolge (Späteres liegt oben).
pub trait Canvas {
    /// Ganze Fläche mit einer Farbe füllen.
    fn clear(&mut self, color: Rgb);
    /// Rechteck füllen, auf `clip` beschnitten.
    fn fill(&mut self, clip: Rect, x: usize, y: usize, w: usize, h: usize, color: Rgb);
    /// `color` mit Deckkraft `alpha` (0..=255) über ein Rechteck legen.
    fn tint(&mut self, r: Rect, color: Rgb, alpha: u8);
    /// Ein Zeichen in die Zelle mit linker oberer Ecke (x, y) setzen, auf `clip` beschnitten.
    fn glyph(&mut self, clip: Rect, font: &mut FontAtlas, c: char, x: usize, y: usize, color: Rgb);
}

/// Framebuffer (0x00RRGGBB pro Pixel), Zeile für Zeile.
pub struct Frame<'a> {
    pub buf: &'a mut [u32],
    pub width: usize,
    pub height: usize,
}

impl Canvas for Frame<'_> {
    fn clear(&mut self, color: Rgb) {
        self.buf.fill(color.to_u32());
    }

    fn fill(&mut self, clip: Rect, x: usize, y: usize, w: usize, h: usize, color: Rgb) {
        let x0 = x.max(clip.x);
        let y0 = y.max(clip.y);
        let x1 = (x + w).min(clip.x + clip.w).min(self.width);
        let y1 = (y + h).min(clip.y + clip.h).min(self.height);
        let c = color.to_u32();
        for yy in y0..y1 {
            let row = yy * self.width;
            self.buf[row + x0..row + x1.max(x0)].fill(c);
        }
    }

    fn tint(&mut self, r: Rect, color: Rgb, alpha: u8) {
        let x1 = (r.x + r.w).min(self.width);
        let y1 = (r.y + r.h).min(self.height);
        for yy in r.y..y1 {
            let row = yy * self.width;
            for px in &mut self.buf[row + r.x.min(x1)..row + x1] {
                *px = Rgb::from_u32(*px).blend(color, alpha).to_u32();
            }
        }
    }

    fn glyph(&mut self, clip: Rect, font: &mut FontAtlas, c: char, x: usize, y: usize, color: Rgb) {
        let ascent = font.ascent;
        let g = font.glyph(c);
        let m = g.metrics;
        let baseline = y as isize + ascent.round() as isize;
        let gx = x as isize + m.xmin as isize;
        let gy = baseline - (m.height as isize + m.ymin as isize);
        for row in 0..m.height {
            for col in 0..m.width {
                let a = g.coverage[row * m.width + col];
                if a > 0 {
                    blend_px(self, clip, gx + col as isize, gy + row as isize, color, a);
                }
            }
        }
    }
}

fn blend_px(frame: &mut Frame, clip: Rect, x: isize, y: isize, color: Rgb, alpha: u8) {
    if x < clip.x as isize || y < clip.y as isize {
        return;
    }
    let (x, y) = (x as usize, y as usize);
    if x >= (clip.x + clip.w).min(frame.width) || y >= (clip.y + clip.h).min(frame.height) {
        return;
    }
    let i = y * frame.width + x;
    frame.buf[i] = Rgb::from_u32(frame.buf[i]).blend(color, alpha).to_u32();
}

/// Farben der Suchtreffer (wie iTerm2: gelb, der aktuelle orange) – unabhängig vom Schema gut sichtbar.
const MATCH_BG: Rgb = Rgb::hex(0xffe066);
const CURRENT_MATCH_BG: Rgb = Rgb::hex(0xff9632);
const MATCH_FG: Rgb = Rgb::hex(0x000000);

/// Suchtreffer, die in einer Pane hervorgehoben werden.
#[derive(Default)]
pub struct Highlights<'a> {
    pub marks: &'a [Match],
    pub current: Option<&'a Match>,
    /// Link unter Maus oder Copy-Cursor – wird unterstrichen
    pub link: Option<&'a Match>,
    /// Zelle unter der Maus (Spalte, Bildschirmzeile) – wird invertiert (`pointer = "dos"`)
    pub mouse: Option<(usize, usize)>,
}

/// Zeichnet den sichtbaren Bereich eines Terminals in `rect`.
/// `cursor_style`: Form aus der Config (Retro-Stile siehe `draw_cursor`);
/// `cursor_alpha`: Deckkraft eines blinkenden Cursors (255 = voll), siehe `cursor.rs`.
#[allow(clippy::too_many_arguments)]
pub fn draw_terminal<T: EventListener>(
    frame: &mut dyn Canvas,
    rect: Rect,
    term: &Term<T>,
    font: &mut FontAtlas,
    theme: &Theme,
    focused: bool,
    highlights: &Highlights,
    cursor_style: CursorStyle,
    cursor_alpha: u8,
) {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let screen_lines = term.screen_lines() as i32;
    let content = term.renderable_content();
    let offset = content.display_offset as i32;

    for indexed in content.display_iter {
        let row = indexed.point.line.0 + offset;
        if row < 0 || row >= screen_lines {
            continue;
        }
        let cell = indexed.cell;
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }

        let mut fg = theme.resolve(cell.fg);
        let mut bg = theme.resolve(cell.bg);
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        let point = indexed.point;
        if highlights.current.is_some_and(|m| m.contains(&point)) {
            bg = CURRENT_MATCH_BG;
            fg = MATCH_FG;
        } else if highlights.marks.iter().any(|m| m.contains(&point)) {
            bg = MATCH_BG;
            fg = MATCH_FG;
        }
        let selected = content.selection.as_ref().is_some_and(|sel| {
            sel.contains_cell(&indexed, content.cursor.point, content.cursor.shape)
        });
        if selected {
            bg = theme.selection;
            fg = theme.selection_text.unwrap_or(fg);
        }

        let x = rect.x + indexed.point.column.0 * cw;
        let y = rect.y + row as usize * ch;
        let w = if cell.flags.contains(Flags::WIDE_CHAR) {
            2 * cw
        } else {
            cw
        };
        if highlights.mouse.is_some_and(|(col, r)| {
            r == row as usize && (point.column.0..point.column.0 + w / cw.max(1)).contains(&col)
        }) {
            std::mem::swap(&mut fg, &mut bg);
        }

        if bg != theme.background {
            frame.fill(rect, x, y, w, ch, bg);
        }
        if cell.c != ' ' && cell.c != '\0' && !cell.flags.contains(Flags::HIDDEN) {
            frame.glyph(rect, font, cell.c, x, y, fg);
        }
        if cell.flags.contains(Flags::UNDERLINE)
            || highlights.link.is_some_and(|l| l.contains(&point))
        {
            frame.fill(rect, x, y + ch - 2, w, 1, fg);
        }
        if cell.flags.contains(Flags::STRIKEOUT) {
            frame.fill(rect, x, y + ch / 2, w, 1, fg);
        }
    }

    // Cursor
    let mut cursor = content.cursor;
    // Inaktive Panes zeigen den Cursor nur als Rahmen (wie iTerm2).
    if !focused && cursor.shape == CursorShape::Block {
        cursor.shape = CursorShape::HollowBlock;
    }
    let row = cursor.point.line.0 + offset;
    // Blinken nur, wo der Cursor blinken soll (Config bzw. DECSCUSR) und nur in der aktiven Pane
    let alpha = if focused && term.cursor_style().blinking {
        cursor_alpha
    } else {
        255
    };
    if cursor.shape != CursorShape::Hidden && row >= 0 && row < screen_lines {
        let cell = &term.grid()[cursor.point];
        let (mut fg, mut bg) = (theme.resolve(cell.fg), theme.resolve(cell.bg));
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        let at = CursorCell {
            x: rect.x + cursor.point.column.0 * cw,
            y: rect.y + row as usize * ch,
            c: cell.c,
            fg,
            bg,
        };
        draw_cursor(frame, rect, font, theme, cursor_style, cursor.shape, at, alpha);
    }
}

/// Zelle unter dem Textcursor: Position in Pixeln, Zeichen und seine Farben.
pub struct CursorCell {
    pub x: usize,
    pub y: usize,
    pub c: char,
    pub fg: Rgb,
    pub bg: Rgb,
}

/// Grundform als Cursorform des Terminal-Kerns.
pub fn term_shape(base: BaseShape) -> CursorShape {
    match base {
        BaseShape::Block => CursorShape::Block,
        BaseShape::Beam => CursorShape::Beam,
        BaseShape::Underline => CursorShape::Underline,
    }
}

/// Oranger Cursor der AmigaShell 1.3 (Farbe 3 der Workbench-Palette)
const AMIGA_CURSOR: Rgb = Rgb::hex(0xff8800);

/// Zeichnet den Textcursor. `shape`: aktuelle Form laut Terminal (ggf. vom Programm gesetzt);
/// passt sie zur Grundform eines Retro-Stils, wird dessen Cursor gezeichnet. `alpha`: Deckkraft
/// beim Blinken – halb sichtbar wird die Cursorfarbe über Zellhintergrund bzw. Schrift gemischt.
#[allow(clippy::too_many_arguments)]
pub fn draw_cursor(
    frame: &mut dyn Canvas,
    clip: Rect,
    font: &mut FontAtlas,
    theme: &Theme,
    style: CursorStyle,
    shape: CursorShape,
    at: CursorCell,
    alpha: u8,
) {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let CursorCell { x, y, c, fg, bg } = at;
    let has_char = c != ' ' && c != '\0';
    let base = term_shape(style.base_shape());
    let plain = matches!(
        style,
        CursorStyle::Block | CursorStyle::Beam | CursorStyle::Underline
    );

    if !plain && shape == base {
        // Retro-Stile zeichnen in der Textfarbe der Zelle, wie die Originale
        let ink = bg.blend(fg, alpha);
        match style {
            CursorStyle::C64 | CursorStyle::Atari | CursorStyle::Spectrum => {
                // Inverser Block; ZX Spectrum zeigt auf leerer Zelle das Modus-Zeichen „L“,
                // auch in der dunklen Phase (FLASH tauscht nur Tinte und Papier)
                let glyph = match (has_char, style) {
                    (true, _) => Some(c),
                    (false, CursorStyle::Spectrum) => Some('L'),
                    _ => None,
                };
                if alpha > 0 {
                    frame.fill(clip, x, y, cw, ch, ink);
                }
                if let Some(g) = glyph.filter(|_| alpha > 0 || !has_char) {
                    frame.glyph(clip, font, g, x, y, fg.blend(bg, alpha));
                }
            }
            CursorStyle::Dos => {
                // Zwei von 16 Rasterzeilen
                let h = (ch / 8).max(2);
                frame.fill(clip, x, y + ch - h, cw, h, ink);
            }
            CursorStyle::Amiga => {
                if alpha > 0 {
                    frame.fill(clip, x, y, cw, ch, bg.blend(AMIGA_CURSOR, alpha));
                    if has_char {
                        frame.glyph(clip, font, c, x, y, fg.blend(bg, alpha));
                    }
                }
            }
            CursorStyle::Mac => {
                let w = (ch / 16).max(1);
                frame.fill(clip, x, y, w, ch, ink);
            }
            CursorStyle::Apple2 => {
                // Schachbrett aus Apple-Pixeln (Zeichen 7×8)
                let s = (ch / 8).max(1);
                for j in (0..ch).step_by(s) {
                    for i in (0..cw).step_by(s) {
                        if ((i / s) + (j / s)) % 2 == 0 {
                            frame.fill(clip, x + i, y + j, s.min(cw - i), s.min(ch - j), ink);
                        }
                    }
                }
            }
            CursorStyle::Block | CursorStyle::Beam | CursorStyle::Underline => {}
        }
        return;
    }

    if alpha == 0 {
        return;
    }
    let color = bg.blend(theme.cursor, alpha);
    match shape {
        CursorShape::Block => {
            frame.fill(clip, x, y, cw, ch, color);
            if has_char {
                frame.glyph(clip, font, c, x, y, fg.blend(theme.cursor_text, alpha));
            }
        }
        CursorShape::Beam => frame.fill(clip, x, y, 2, ch, color),
        CursorShape::Underline => frame.fill(clip, x, y + ch - 2, cw, 2, color),
        CursorShape::HollowBlock => {
            frame.fill(clip, x, y, cw, 1, theme.cursor);
            frame.fill(clip, x, y + ch - 1, cw, 1, theme.cursor);
            frame.fill(clip, x, y, 1, ch, theme.cursor);
            frame.fill(clip, x + cw - 1, y, 1, ch, theme.cursor);
        }
        CursorShape::Hidden => {}
    }
}

/// Einzeilige Beschriftung (Tab-Leiste u. Ä.), monospaced.
pub fn draw_text(
    frame: &mut dyn Canvas,
    clip: Rect,
    font: &mut FontAtlas,
    text: &str,
    x: usize,
    y: usize,
    color: Rgb,
) {
    let mut cx = x;
    for c in text.chars() {
        if c != ' ' {
            frame.glyph(clip, font, c, cx, y, color);
        }
        cx += font.cell_w;
    }
}
