//! Eigener, schlanker Fensterrahmen für `decorations = "minimal"`: 1-px-Rahmen und eine schmale
//! Titelleiste in den Farben des Schemas (bei mehreren Tabs ist die Tab-Leiste die Titelleiste),
//! rechts Minimieren, Maximieren und Schließen.

use winit::window::{CursorIcon, ResizeDirection};

use crate::font::FontAtlas;
use crate::renderer::{self, Canvas, Rect};
use crate::tabbar;
use crate::theme::{Rgb, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

const BUTTONS: [Button; 3] = [Button::Minimize, Button::Maximize, Button::Close];

/// Höhe der Titelleiste bei nur einem Tab (etwas schmaler als die Tab-Leiste).
pub fn title_height(font: &FontAtlas) -> usize {
    font.cell_h + 8
}

fn button_w(bar: Rect) -> usize {
    bar.h * 3 / 2
}

/// Platz, den die Knöpfe rechts in der Leiste belegen.
pub fn buttons_width(bar: Rect) -> usize {
    (button_w(bar) * BUTTONS.len()).min(bar.w)
}

fn button_rect(bar: Rect, i: usize) -> Rect {
    let bw = button_w(bar);
    let x0 = (bar.x + bar.w).saturating_sub(bw * BUTTONS.len());
    Rect {
        x: x0 + i * bw,
        y: bar.y,
        w: bw,
        h: bar.h,
    }
}

/// Welcher Knopf liegt unter der Maus?
pub fn button_at(bar: Rect, x: f64, y: f64) -> Option<Button> {
    if !bar.contains(x, y) {
        return None;
    }
    (0..BUTTONS.len())
        .find(|&i| button_rect(bar, i).contains(x, y))
        .map(|i| BUTTONS[i])
}

/// Kante bzw. Ecke des Fensters unter der Maus (`zone` = Breite des Greifbereichs in Pixeln).
/// Ecken greifen auf den äußeren `3 * zone` Pixeln jeder Kante.
pub fn resize_dir(full: Rect, zone: usize, x: f64, y: f64) -> Option<ResizeDirection> {
    if !full.contains(x, y) {
        return None;
    }
    let (x, y) = (x as usize - full.x, y as usize - full.y);
    let (w, h) = (full.w, full.h);
    let corner = zone * 3;
    let (left, right) = (x < zone, x + zone >= w);
    let (top, bottom) = (y < zone, y + zone >= h);
    let (near_left, near_right) = (x < corner, x + corner >= w);
    let (near_top, near_bottom) = (y < corner, y + corner >= h);
    use ResizeDirection::*;
    Some(if (top && near_left) || (left && near_top) {
        NorthWest
    } else if (top && near_right) || (right && near_top) {
        NorthEast
    } else if (bottom && near_left) || (left && near_bottom) {
        SouthWest
    } else if (bottom && near_right) || (right && near_bottom) {
        SouthEast
    } else if top {
        North
    } else if bottom {
        South
    } else if left {
        West
    } else if right {
        East
    } else {
        return None;
    })
}

pub fn resize_cursor(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::North => CursorIcon::NResize,
        ResizeDirection::South => CursorIcon::SResize,
        ResizeDirection::West => CursorIcon::WResize,
        ResizeDirection::East => CursorIcon::EResize,
        ResizeDirection::NorthWest => CursorIcon::NwResize,
        ResizeDirection::NorthEast => CursorIcon::NeResize,
        ResizeDirection::SouthWest => CursorIcon::SwResize,
        ResizeDirection::SouthEast => CursorIcon::SeResize,
    }
}

/// Was die Titelleiste zum Zeichnen braucht.
pub struct TitleBar<'a> {
    pub rect: Rect,
    /// Fenstertitel – nur bei einem Tab; sonst zeichnet die Tab-Leiste darüber.
    pub title: Option<&'a str>,
    pub hover: Option<Button>,
    pub maximized: bool,
    pub focused: bool,
}

pub fn draw_titlebar(
    canvas: &mut dyn Canvas,
    font: &mut FontAtlas,
    theme: &Theme,
    t: &TitleBar,
) {
    let bar = t.rect;
    canvas.fill(bar, bar.x, bar.y, bar.w, bar.h, tabbar::background(theme));
    let dim_fg = theme.background.blend(theme.foreground, 140);

    if let Some(title) = t.title {
        // Mittig über die ganze Breite, aber nie unter die Knöpfe
        let free = Rect {
            w: bar.w.saturating_sub(buttons_width(bar)),
            ..bar
        };
        let max_chars = free.w.saturating_sub(16) / font.cell_w.max(1);
        let label = tabbar::truncate(title, max_chars);
        let text_w = label.chars().count() * font.cell_w;
        let centered = bar.x + bar.w.saturating_sub(text_w) / 2;
        let tx = centered.min((free.x + free.w).saturating_sub(text_w + 8));
        let ty = bar.y + bar.h.saturating_sub(font.cell_h) / 2;
        let fg = if t.focused { theme.foreground } else { dim_fg };
        renderer::draw_text(canvas, free, font, &label, tx, ty, fg);
    }

    for (i, &b) in BUTTONS.iter().enumerate() {
        let r = button_rect(bar, i);
        let hovered = t.hover == Some(b);
        if hovered {
            let bg = match b {
                Button::Close => theme.ansi[1],
                _ => theme.background.blend(theme.foreground, 60),
            };
            canvas.fill(bar, r.x, r.y, r.w, r.h, bg);
        }
        let color = if hovered {
            theme.foreground
        } else if t.focused {
            theme.background.blend(theme.foreground, 180)
        } else {
            dim_fg
        };
        draw_icon(canvas, bar, r, b, t.maximized, color);
    }
}

/// Symbole aus Linien statt Schriftzeichen – sehen in jeder Schrift gleich aus.
fn draw_icon(canvas: &mut dyn Canvas, clip: Rect, r: Rect, b: Button, maximized: bool, c: Rgb) {
    let s = (r.h * 2 / 5).max(7);
    let t = ((r.h + 12) / 24).max(1);
    let x = r.x + r.w.saturating_sub(s) / 2;
    let y = r.y + r.h.saturating_sub(s) / 2;
    match b {
        Button::Minimize => canvas.fill(clip, x, y + s / 2, s, t, c),
        Button::Maximize if maximized => {
            // Wiederherstellen: zwei versetzte Fenster
            let off = (s / 4).max(2);
            outline(canvas, clip, x, y + off, s - off, s - off, t, c);
            canvas.fill(clip, x + off, y, s - off, t, c);
            canvas.fill(clip, x + s - t, y, t, s - off, c);
        }
        Button::Maximize => outline(canvas, clip, x, y, s, s, t, c),
        Button::Close => {
            for i in 0..=s - t {
                canvas.fill(clip, x + i, y + i, t, t, c);
                canvas.fill(clip, x + s - t - i, y + i, t, t, c);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn outline(
    canvas: &mut dyn Canvas,
    clip: Rect,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    t: usize,
    c: Rgb,
) {
    canvas.fill(clip, x, y, w, t, c);
    canvas.fill(clip, x, y + h - t, w, t, c);
    canvas.fill(clip, x, y, t, h, c);
    canvas.fill(clip, x + w - t, y, t, h, c);
}

/// Rahmen um das ganze Fenster.
pub fn draw_frame(canvas: &mut dyn Canvas, full: Rect, width: usize, theme: &Theme) {
    if width == 0 {
        return;
    }
    let c = theme.background.blend(theme.foreground, 70);
    let (x, y, w, h) = (full.x, full.y, full.w, full.h);
    canvas.fill(full, x, y, w, width, c);
    canvas.fill(full, x, (y + h).saturating_sub(width), w, width, c);
    canvas.fill(full, x, y, width, h, c);
    canvas.fill(full, (x + w).saturating_sub(width), y, width, h, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Rect = Rect {
        x: 0,
        y: 0,
        w: 400,
        h: 300,
    };

    #[test]
    fn buttons() {
        let bar = Rect {
            x: 1,
            y: 1,
            w: 398,
            h: 20,
        };
        // Knöpfe je 30 px breit, ganz rechts
        assert_eq!(buttons_width(bar), 90);
        assert_eq!(button_at(bar, 398.0, 10.0), Some(Button::Close));
        assert_eq!(button_at(bar, 340.0, 10.0), Some(Button::Maximize));
        assert_eq!(button_at(bar, 315.0, 10.0), Some(Button::Minimize));
        assert_eq!(button_at(bar, 300.0, 10.0), None);
        assert_eq!(button_at(bar, 398.0, 25.0), None);
    }

    #[test]
    fn edges() {
        let d = |x, y| resize_dir(FULL, 4, x, y);
        assert!(matches!(d(1.0, 1.0), Some(ResizeDirection::NorthWest)));
        assert!(matches!(d(10.0, 1.0), Some(ResizeDirection::NorthWest)));
        assert!(matches!(d(200.0, 1.0), Some(ResizeDirection::North)));
        assert!(matches!(d(399.0, 150.0), Some(ResizeDirection::East)));
        assert!(matches!(d(399.0, 295.0), Some(ResizeDirection::SouthEast)));
        assert!(matches!(d(0.0, 150.0), Some(ResizeDirection::West)));
        assert!(matches!(d(200.0, 299.0), Some(ResizeDirection::South)));
        assert!(d(200.0, 150.0).is_none());
        assert!(d(400.0, 150.0).is_none());
    }
}
