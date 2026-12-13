use crate::config::{CursorBlink, CursorStyle, PointerStyle};
use crate::font::FontAtlas;
use crate::picker::{PickerTab, ThemePicker};
use crate::pointer;
use crate::renderer::{self, Canvas, CursorCell, Rect};
use crate::screensaver::{self, Style};
use crate::theme::{Rgb, Theme, ThemeLibrary};

/// Maximal sichtbare Einträge in der Liste.
const MAX_ROWS: usize = 12;
/// Fußzeilen – die längere bestimmt auch die Mindestbreite, damit sie nie abgeschnitten wird.
const HINT: &str = "Tab Reiter · ↑↓ wählen · tippen filtert · Enter übernehmen · Esc zurück";
const POINTER_HINT: &str = "Tab Reiter · ↑↓ wählen · Enter übernehmen · Esc zurück";
const CURSOR_HINT: &str = "Tab Reiter · ↑↓ Form · Leertaste Blinken · Enter übernehmen · Esc zurück";
const SAVER_HINT: &str = "Tab Reiter · ↑↓ Art · +/− Wartezeit · Leertaste Vorschau · Enter · Esc";
/// Reiter in der Kopfzeile
const TABS: [(PickerTab, &str); 4] = [
    (PickerTab::Theme, "Farbschema"),
    (PickerTab::Pointer, "Mauszeiger"),
    (PickerTab::Cursor, "Textcursor"),
    (PickerTab::Saver, "Bildschirmschoner"),
];
/// Innenabstand des Panels
const PAD: usize = 8;

/// Zeichnet die Auswahl (Farbschema, Mauszeiger bzw. Textcursor) oben mittig ins Fenster.
/// `ui` ist das gerade aktive (Vorschau-)Schema.
pub fn draw_theme_picker(
    frame: &mut dyn Canvas,
    area: Rect,
    font: &mut FontAtlas,
    ui: &Theme,
    lib: &ThemeLibrary,
    picker: &ThemePicker,
) {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let names = lib.names();
    let visible = picker.visible(&names);
    let row_h = ch + 6;
    // Beide Reiter gleich hoch, damit das Panel beim Wechseln nicht springt
    let rows = visible
        .len()
        .clamp(1, MAX_ROWS)
        .max(PointerStyle::ALL.len())
        .max(CursorStyle::ALL.len())
        .max(Style::ALL.len());

    // Breit genug für die Fußzeile (+2 Zeichen Luft), aber nie breiter als das Fenster
    let hint_chars = [HINT, POINTER_HINT, CURSOR_HINT, SAVER_HINT]
        .iter()
        .map(|h| h.chars().count())
        .max()
        .unwrap_or(0);
    let wanted = (56 * cw).max((hint_chars + 2) * cw + 2 * PAD);
    let w = wanted
        .min(area.w.saturating_sub(40))
        .max(20 * cw)
        .min(area.w);
    // Kopfzeile + Trennlinie + Liste + Fußzeile, oben und unten gleicher Rand
    let h = 2 * PAD + row_h + 2 + rows * row_h + 2 + ch + 4;
    let x = area.x + area.w.saturating_sub(w) / 2;
    let y = area.y + (area.h / 8).min(60);
    let panel = Rect {
        x,
        y,
        w,
        h: h.min(area.h.saturating_sub(y - area.y)),
    };

    let bg = ui.background.blend(ui.foreground, 22);
    let border = ui.background.blend(ui.foreground, 110);
    let dim = ui.background.blend(ui.foreground, 150);
    frame.fill(area, panel.x, panel.y, panel.w, panel.h, bg);
    frame.fill(area, panel.x, panel.y, panel.w, 1, border);
    frame.fill(area, panel.x, panel.y + panel.h - 1, panel.w, 1, border);
    frame.fill(area, panel.x, panel.y, 1, panel.h, border);
    frame.fill(area, panel.x + panel.w - 1, panel.y, 1, panel.h, border);

    let inner = panel.inset(PAD);
    let text_y = |row: usize| inner.y + row * row_h + 3;

    // Kopfzeile: Reiter, im Farbschema-Reiter dazu Filter und Trefferzahl
    let mut tx = inner.x;
    for (tab, label) in TABS {
        let w = (label.chars().count() + 2) * cw;
        let fg = if tab == picker.tab {
            frame.fill(inner, tx, inner.y, w, row_h, ui.selection);
            ui.selection_text.unwrap_or(ui.foreground)
        } else {
            dim
        };
        renderer::draw_text(frame, inner, font, label, tx + cw, text_y(0), fg);
        tx += w + cw;
    }
    match picker.tab {
        PickerTab::Theme => {
            let filter = format!(" {}_", picker.filter);
            renderer::draw_text(frame, inner, font, &filter, tx, text_y(0), ui.foreground);
            let count = format!("{}/{}", visible.len(), names.len());
            let count_x = inner.x + inner.w.saturating_sub(count.chars().count() * cw);
            renderer::draw_text(frame, inner, font, &count, count_x, text_y(0), dim);
        }
        PickerTab::Cursor => {
            let blink = format!("Blinken: {}", CursorBlink::ALL[picker.cursor_blink].label());
            let blink_x = inner.x + inner.w.saturating_sub(blink.chars().count() * cw);
            renderer::draw_text(frame, inner, font, &blink, blink_x, text_y(0), ui.foreground);
        }
        PickerTab::Saver => {
            let wait = format!(
                "Wartezeit: {}",
                screensaver::timeout_label(picker.saver.timeout)
            );
            let wait_x = inner.x + inner.w.saturating_sub(wait.chars().count() * cw);
            renderer::draw_text(frame, inner, font, &wait, wait_x, text_y(0), ui.foreground);
        }
        PickerTab::Pointer => {}
    }
    frame.fill(inner, inner.x, inner.y + row_h, inner.w, 1, border);

    let list_top = inner.y + row_h + 2;
    match picker.tab {
        PickerTab::Theme => draw_themes(frame, inner, font, ui, lib, picker, list_top, rows),
        PickerTab::Pointer => draw_pointers(frame, inner, font, ui, picker, list_top),
        PickerTab::Cursor => draw_cursor_looks(frame, inner, font, ui, picker, list_top),
        PickerTab::Saver => draw_savers(frame, inner, font, ui, picker, list_top),
    }

    // Fußzeile
    let hint_y = list_top + rows * row_h + 2;
    let hint = match picker.tab {
        PickerTab::Theme => HINT,
        PickerTab::Pointer => POINTER_HINT,
        PickerTab::Cursor => CURSOR_HINT,
        PickerTab::Saver => SAVER_HINT,
    };
    // Nur bei sehr schmalen Fenstern kürzen – dann sichtbar mit …
    let max = inner.w / cw.max(1);
    let hint: String = if hint.chars().count() <= max {
        hint.to_string()
    } else {
        hint.chars()
            .take(max.saturating_sub(1))
            .chain(['…'])
            .collect()
    };
    renderer::draw_text(
        frame,
        inner,
        font,
        &hint,
        inner.x,
        hint_y.min(inner.y + inner.h.saturating_sub(ch)),
        dim,
    );
}

/// Liste der Farbschemas mit Farbmustern.
#[allow(clippy::too_many_arguments)]
fn draw_themes(
    frame: &mut dyn Canvas,
    inner: Rect,
    font: &mut FontAtlas,
    ui: &Theme,
    lib: &ThemeLibrary,
    picker: &ThemePicker,
    list_top: usize,
    rows: usize,
) {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let row_h = ch + 6;
    let dim = ui.background.blend(ui.foreground, 150);
    let names = lib.names();
    let visible = picker.visible(&names);
    if visible.is_empty() {
        renderer::draw_text(
            frame,
            inner,
            font,
            "keine Treffer",
            inner.x,
            list_top + 3,
            dim,
        );
    }
    let offset = picker.scroll_offset(rows);
    let swatch_w = cw.max(6);
    let swatches_w = 8 * swatch_w + 7 * 2;
    for (row, &idx) in visible.iter().skip(offset).take(rows).enumerate() {
        let entry = &lib.entries[idx];
        let ry = list_top + row * row_h;
        let selected = offset + row == picker.cursor;
        let fg = if selected {
            frame.fill(inner, inner.x, ry, inner.w, row_h, ui.selection);
            ui.selection_text.unwrap_or(ui.foreground)
        } else {
            ui.foreground
        };

        let mark = if idx == picker.original { "● " } else { "  " };
        let max_chars = inner.w.saturating_sub(swatches_w + 3 * cw) / cw;
        let label: String = format!("{mark}{}", entry.name)
            .chars()
            .take(max_chars)
            .collect();
        renderer::draw_text(frame, inner, font, &label, inner.x, ry + 3, fg);

        // Farbmuster des Schemas: Hintergrund als Rahmen, darin die 8 Grundfarben
        let sx = inner.x + inner.w.saturating_sub(swatches_w);
        let t = &entry.theme;
        frame.fill(
            inner,
            sx.saturating_sub(4),
            ry + 1,
            swatches_w + 8,
            row_h - 2,
            t.background,
        );
        for (i, c) in t.ansi[..8].iter().enumerate() {
            frame.fill(
                inner,
                sx + i * (swatch_w + 2),
                ry + 4,
                swatch_w,
                row_h.saturating_sub(8),
                *c,
            );
        }
    }
}

/// Liste der Mauszeiger-Stile mit Vorschau der Zeiger (in Originalpixeln, auf Zeilenhöhe skaliert).
fn draw_pointers(
    frame: &mut dyn Canvas,
    inner: Rect,
    font: &mut FontAtlas,
    ui: &Theme,
    picker: &ThemePicker,
    list_top: usize,
) {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let row_h = ch + 6;
    for (idx, style) in PointerStyle::ALL.into_iter().enumerate() {
        let ry = list_top + idx * row_h;
        let (fg, bg) = if idx == picker.pointer {
            frame.fill(inner, inner.x, ry, inner.w, row_h, ui.selection);
            (ui.selection_text.unwrap_or(ui.foreground), ui.selection)
        } else {
            (ui.foreground, ui.background.blend(ui.foreground, 22))
        };
        let mark = if idx == picker.pointer_original { "● " } else { "  " };
        let label = format!("{mark}{}", style.label());
        renderer::draw_text(frame, inner, font, &label, inner.x, ry + 3, fg);

        // Vorschau rechtsbündig: Zeiger nebeneinander, bei DOS der Block als invertierte Zelle
        let sprites = pointer::preview(style);
        let scale = sprites
            .iter()
            .map(|s| row_h.saturating_sub(4) / s.h.max(1))
            .min()
            .unwrap_or(1)
            .max(1);
        let gap = cw;
        let cell = style == PointerStyle::Dos;
        let total: usize = sprites.iter().map(|s| s.w * scale + gap).sum::<usize>()
            + if cell { cw + gap } else { 0 };
        let mut x = inner.x + inner.w.saturating_sub(total + PAD);
        for s in &sprites {
            let y = ry + row_h.saturating_sub(s.h * scale) / 2;
            for &(px, py, [r, g, b, _]) in &s.pixels {
                let color = Rgb::hex(u32::from_be_bytes([0, r, g, b]));
                frame.fill(inner, x + px * scale, y + py * scale, scale, scale, color);
            }
            x += s.w * scale + gap;
        }
        if cell {
            frame.fill(inner, x, ry + 3, cw, ch, fg);
            frame.glyph(inner, font, 'A', x, ry + 3, bg);
        }
    }
}

/// Liste der Textcursor-Formen, je mit Beispiel „ls“ und dem Cursor dahinter (wie am Prompt).
fn draw_cursor_looks(
    frame: &mut dyn Canvas,
    inner: Rect,
    font: &mut FontAtlas,
    ui: &Theme,
    picker: &ThemePicker,
    list_top: usize,
) {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let row_h = ch + 6;
    for (idx, style) in CursorStyle::ALL.into_iter().enumerate() {
        let ry = list_top + idx * row_h;
        let fg = if idx == picker.cursor_style {
            frame.fill(inner, inner.x, ry, inner.w, row_h, ui.selection);
            ui.selection_text.unwrap_or(ui.foreground)
        } else {
            ui.foreground
        };
        let mark = if idx == picker.cursor_style_original {
            "● "
        } else {
            "  "
        };
        let label = format!("{mark}{}", style.label());
        renderer::draw_text(frame, inner, font, &label, inner.x, ry + 3, fg);

        let x = inner.x + inner.w.saturating_sub(3 * cw + PAD);
        let y = ry + 3;
        frame.fill(
            inner,
            x.saturating_sub(4),
            ry + 1,
            3 * cw + 8,
            row_h - 2,
            ui.background,
        );
        renderer::draw_text(frame, inner, font, "ls", x, y, ui.foreground);
        let shape = renderer::term_shape(style.base_shape());
        let at = CursorCell {
            x: x + 2 * cw,
            y,
            c: ' ',
            fg: ui.foreground,
            bg: ui.background,
        };
        renderer::draw_cursor(frame, inner, font, ui, style, shape, at, 255);
    }
}

/// Liste der Bildschirmschoner, je mit kurzer Beschreibung rechts.
fn draw_savers(
    frame: &mut dyn Canvas,
    inner: Rect,
    font: &mut FontAtlas,
    ui: &Theme,
    picker: &ThemePicker,
    list_top: usize,
) {
    let (cw, ch) = (font.cell_w, font.cell_h);
    let row_h = ch + 6;
    let dim = ui.background.blend(ui.foreground, 150);
    for (idx, style) in Style::ALL.into_iter().enumerate() {
        let ry = list_top + idx * row_h;
        let selected = idx == picker.saver.style;
        let fg = if selected {
            frame.fill(inner, inner.x, ry, inner.w, row_h, ui.selection);
            ui.selection_text.unwrap_or(ui.foreground)
        } else {
            ui.foreground
        };
        let mark = if idx == picker.saver_original.style {
            "● "
        } else {
            "  "
        };
        let (name, about) = style.label();
        renderer::draw_text(frame, inner, font, &format!("{mark}{name}"), inner.x, ry + 3, fg);
        let about_x = inner.x + inner.w.saturating_sub(about.chars().count() * cw + PAD);
        let about_fg = if selected { fg } else { dim };
        renderer::draw_text(frame, inner, font, about, about_x, ry + 3, about_fg);
    }
}
