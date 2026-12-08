//! Tabellen mit Rahmen: Spaltenbreiten, Ausrichtung, Umbruch in Zellen.

use crate::style::{self, Align, Span, Style, GRAY};
use crate::wrap::wrap;

/// Zelle = Inline-Text als Spans
pub type Cell = Vec<Span>;

/// Breite der Spalten: natürliche Breite, bei Platzmangel wird jeweils die breiteste
/// Spalte schmaler (mindestens 1). `avail` = Platz für den Inhalt ohne Rahmen.
pub fn column_widths(natural: &[usize], avail: usize) -> Vec<usize> {
    let mut w: Vec<usize> = natural.iter().map(|&n| n.max(1)).collect();
    let mut total: usize = w.iter().sum();
    while total > avail {
        let Some((i, &max)) = w.iter().enumerate().max_by_key(|(_, &v)| v) else {
            break;
        };
        if max <= 1 {
            break;
        }
        w[i] -= 1;
        total -= 1;
    }
    w
}

/// Zeichnet die Tabelle; `rows[0]` ist der Kopf. `width` = verfügbare Breite insgesamt.
pub fn render(rows: &[Vec<Cell>], aligns: &[Align], width: usize) -> Vec<Vec<Span>> {
    let ncols = rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(aligns.len());
    if ncols == 0 {
        return Vec::new();
    }
    let mut natural = vec![0; ncols];
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            natural[i] = natural[i].max(style::width(cell));
        }
    }
    // „│ a │ b │“: je Spalte 3 Zeichen Rahmen + Abstand, dazu 1
    let avail = width.saturating_sub(3 * ncols + 1);
    let mut widths = column_widths(&natural, avail);

    // Umbrechen; danach jede Spalte auf ihre tatsächlich breiteste Zeile verkleinern
    let empty = Vec::new();
    let wrapped: Vec<Vec<Vec<Vec<Span>>>> = rows
        .iter()
        .map(|row| {
            (0..ncols)
                .map(|i| wrap(row.get(i).unwrap_or(&empty), widths[i]))
                .collect()
        })
        .collect();
    for (i, w) in widths.iter_mut().enumerate() {
        *w = wrapped
            .iter()
            .flat_map(|row| row[i].iter())
            .map(|l| style::width(l))
            .max()
            .unwrap_or(1)
            .max(1);
    }

    let border = Style::fg(GRAY);
    let rule = |l: &str, m: &str, r: &str| {
        let mut s = String::from(l);
        for (i, w) in widths.iter().enumerate() {
            if i > 0 {
                s.push_str(m);
            }
            s.push_str(&"─".repeat(w + 2));
        }
        s.push_str(r);
        vec![Span::new(s, border.clone())]
    };

    let mut out = vec![rule("┌", "┬", "┐")];
    for (ri, cells) in wrapped.iter().enumerate() {
        let height = cells.iter().map(Vec::len).max().unwrap_or(1);
        for li in 0..height {
            let mut line = vec![Span::new("│ ", border.clone())];
            for (i, cell) in cells.iter().enumerate() {
                if i > 0 {
                    line.push(Span::new(" │ ", border.clone()));
                }
                let mut part = cell.get(li).cloned().unwrap_or_default();
                style::pad(
                    &mut part,
                    widths[i],
                    aligns.get(i).copied().unwrap_or(Align::Left),
                );
                line.extend(part);
            }
            line.push(Span::new(" │", border.clone()));
            out.push(line);
        }
        if ri == 0 && rows.len() > 1 {
            out.push(rule("├", "┼", "┤"));
        }
    }
    out.push(rule("└", "┴", "┘"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::paint;

    fn cell(s: &str) -> Cell {
        vec![Span::plain(s)]
    }

    #[test]
    fn widths_shrink_widest_first() {
        assert_eq!(column_widths(&[3, 10, 4], 100), [3, 10, 4]);
        assert_eq!(column_widths(&[3, 10, 4], 12), [3, 5, 4]);
        assert_eq!(column_widths(&[0, 2], 0), [1, 1]);
    }

    #[test]
    fn draws_frame_and_aligns() {
        let rows = vec![
            vec![cell("Name"), cell("Wert")],
            vec![cell("a"), cell("12")],
        ];
        let lines: Vec<String> = render(&rows, &[Align::Left, Align::Right], 80)
            .iter()
            .map(|l| paint(l, false, false))
            .collect();
        assert_eq!(
            lines,
            [
                "┌──────┬──────┐",
                "│ Name │ Wert │",
                "├──────┼──────┤",
                "│ a    │   12 │",
                "└──────┴──────┘",
            ]
        );
    }

    #[test]
    fn wraps_cells_when_narrow() {
        let rows = vec![vec![cell("x"), cell("eins zwei")]];
        let lines: Vec<String> = render(&rows, &[], 13)
            .iter()
            .map(|l| paint(l, false, false))
            .collect();
        assert_eq!(
            lines,
            [
                "┌───┬──────┐",
                "│ x │ eins │",
                "│   │ zwei │",
                "└───┴──────┘",
            ]
        );
    }
}
