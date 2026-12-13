//! Zustand der Auswahl (Ctrl+Shift+P) mit den Reitern Farbschema, Mauszeiger, Textcursor und
//! Bildschirmschoner:
//! Filter, Cursor, Ursprungswerte zum Zurücksetzen.
//! Bewusst ohne Abhängigkeiten, damit die Logik unit-testbar ist.

/// Passt `filter` als Teilfolge (Groß/Klein egal) in `name`? „tn“ findet „Tokyo Night“.
pub fn fuzzy_match(name: &str, filter: &str) -> bool {
    let mut chars = name.chars().flat_map(char::to_lowercase);
    filter
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !c.is_whitespace())
        .all(|f| chars.any(|c| c == f))
}

/// Index von „wie im Original“ in `CursorBlink::ALL`
pub const BLINK_AUTO: usize = 0;

/// Reiter der Auswahl (Tab wechselt)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerTab {
    Theme,
    Pointer,
    Cursor,
    Saver,
}

impl PickerTab {
    const ALL: [PickerTab; 4] = [Self::Theme, Self::Pointer, Self::Cursor, Self::Saver];
}

/// Bildschirmschoner beim Öffnen: Art (Index in `screensaver::Style::ALL`) und Wartezeit (Minuten)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaverChoice {
    pub style: usize,
    pub timeout: f32,
}

pub struct ThemePicker {
    pub tab: PickerTab,
    pub filter: String,
    /// Position in der gefilterten Liste
    pub cursor: usize,
    /// Schema beim Öffnen (Index in der Bibliothek) – Esc kehrt dorthin zurück
    pub original: usize,
    /// Markierter Mauszeiger-Stil (Index in `PointerStyle::ALL`)
    pub pointer: usize,
    /// Mauszeiger-Stil beim Öffnen
    pub pointer_original: usize,
    /// Markierte Textcursor-Form (Index in `CursorStyle::ALL`)
    pub cursor_style: usize,
    pub cursor_style_original: usize,
    /// Blinken des Textcursors (Index in `CursorBlink::ALL`), Leertaste schaltet weiter
    pub cursor_blink: usize,
    pub cursor_blink_original: usize,
    /// Bildschirmschoner: ↑↓ Art, +/− Wartezeit
    pub saver: SaverChoice,
    pub saver_original: SaverChoice,
}

impl ThemePicker {
    /// `cursor`: Form und Blinken des Textcursors (Indizes)
    pub fn new(
        names: &[&str],
        current: usize,
        pointer: usize,
        cursor: (usize, usize),
        saver: SaverChoice,
    ) -> Self {
        let mut p = Self {
            tab: PickerTab::Theme,
            filter: String::new(),
            cursor: 0,
            original: current,
            pointer,
            pointer_original: pointer,
            cursor_style: cursor.0,
            cursor_style_original: cursor.0,
            cursor_blink: cursor.1,
            cursor_blink_original: cursor.1,
            saver,
            saver_original: saver,
        };
        p.cursor = p
            .visible(names)
            .iter()
            .position(|&i| i == current)
            .unwrap_or(0);
        p
    }

    /// Indizes (in der Bibliothek) der Schemas, die zum Filter passen.
    pub fn visible(&self, names: &[&str]) -> Vec<usize> {
        (0..names.len())
            .filter(|&i| fuzzy_match(names[i], &self.filter))
            .collect()
    }

    /// Aktuell markiertes Schema (Index in der Bibliothek).
    pub fn selected(&self, names: &[&str]) -> Option<usize> {
        self.visible(names).get(self.cursor).copied()
    }

    pub fn move_by(&mut self, names: &[&str], delta: isize) {
        let len = self.visible(names).len();
        if len == 0 {
            self.cursor = 0;
            return;
        }
        self.cursor = (self.cursor as isize + delta).clamp(0, len as isize - 1) as usize;
    }

    /// Nächster (bzw. vorheriger) Reiter, im Kreis.
    pub fn switch_tab(&mut self, forward: bool) {
        let n = PickerTab::ALL.len();
        let i = PickerTab::ALL.iter().position(|&t| t == self.tab).unwrap_or(0);
        let i = if forward { (i + 1) % n } else { (i + n - 1) % n };
        self.tab = PickerTab::ALL[i];
    }

    /// Im Reiter Mauszeiger bzw. Textcursor die Auswahl verschieben; `count`: Anzahl der Einträge.
    /// Eine andere Textcursor-Form blinkt wieder wie im Original (`BLINK_AUTO`) – die Leertaste
    /// weicht davon nur für die gewählte Form ab.
    pub fn move_choice(&mut self, count: usize, delta: isize) {
        let v = match self.tab {
            PickerTab::Theme => return,
            PickerTab::Pointer => &mut self.pointer,
            PickerTab::Cursor => &mut self.cursor_style,
            PickerTab::Saver => &mut self.saver.style,
        };
        let old = *v;
        *v = (*v as isize + delta).clamp(0, count as isize - 1) as usize;
        if self.tab == PickerTab::Cursor && *v != old {
            self.cursor_blink = BLINK_AUTO;
        }
    }

    /// Nächste Blink-Art des Textcursors, im Kreis; `count`: Anzahl der Arten
    pub fn cycle_blink(&mut self, count: usize) {
        self.cursor_blink = (self.cursor_blink + 1) % count.max(1);
    }

    /// Wartezeit des Bildschirmschoners eine Stufe länger bzw. kürzer
    pub fn step_timeout(&mut self, up: bool) {
        self.saver.timeout = crate::screensaver::step_timeout(self.saver.timeout, up);
    }

    pub fn push(&mut self, c: char) {
        self.filter.push(c);
        self.cursor = 0;
    }

    pub fn pop(&mut self) {
        self.filter.pop();
        self.cursor = 0;
    }

    /// Erste sichtbare Zeile, damit der Cursor in einem Fenster von `rows` Zeilen sichtbar bleibt.
    pub fn scroll_offset(&self, rows: usize) -> usize {
        if rows == 0 {
            return 0;
        }
        self.cursor.saturating_sub(rows - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 5] = [
        "Dracula",
        "Gruvbox Dark",
        "iTerm2 Default",
        "Nord",
        "Tokyo Night",
    ];
    const SAVER: SaverChoice = SaverChoice {
        style: 0,
        timeout: 10.0,
    };

    #[test]
    fn fuzzy() {
        assert!(fuzzy_match("Tokyo Night", "tn"));
        assert!(fuzzy_match("Tokyo Night", "TOKYO"));
        assert!(fuzzy_match("Gruvbox Dark", "gruv dark"));
        assert!(!fuzzy_match("Nord", "nt"));
        assert!(fuzzy_match("Nord", ""));
    }

    #[test]
    fn navigate_and_filter() {
        let mut p = ThemePicker::new(&NAMES, 2, 0, (0, 0), SAVER);
        assert_eq!(p.selected(&NAMES), Some(2));
        p.move_by(&NAMES, 10);
        assert_eq!(p.selected(&NAMES), Some(4));
        p.move_by(&NAMES, -10);
        assert_eq!(p.selected(&NAMES), Some(0));

        p.push('d');
        p.push('a');
        // „da“: Dracula, Gruvbox Dark, iTerm2 Default
        assert_eq!(p.visible(&NAMES), vec![0, 1, 2]);
        p.move_by(&NAMES, 1);
        assert_eq!(p.selected(&NAMES), Some(1));
        p.push('x');
        assert_eq!(p.selected(&NAMES), None);
        p.pop();
        assert_eq!(p.selected(&NAMES), Some(0));
        assert_eq!(p.original, 2);
    }

    #[test]
    fn pointer_tab() {
        let mut p = ThemePicker::new(&NAMES, 0, 1, (2, 0), SAVER);
        assert_eq!(p.tab, PickerTab::Theme);
        p.move_choice(4, 1); // im Farbschema-Reiter wirkungslos
        assert_eq!((p.pointer, p.cursor_style), (1, 2));
        p.switch_tab(true);
        assert_eq!(p.tab, PickerTab::Pointer);
        p.move_choice(4, 10);
        assert_eq!(p.pointer, 3);
        p.move_choice(4, -10);
        assert_eq!(p.pointer, 0);
        assert_eq!(p.pointer_original, 1);
        p.switch_tab(true);
        assert_eq!(p.tab, PickerTab::Cursor);
        p.move_choice(10, 1);
        assert_eq!((p.pointer, p.cursor_style, p.cursor_style_original), (0, 3, 2));
        p.cycle_blink(4);
        p.cycle_blink(4);
        assert_eq!(p.cursor_blink, 2);
        p.cycle_blink(4);
        p.cycle_blink(4);
        assert_eq!((p.cursor_blink, p.cursor_blink_original), (0, 0));
        // Andere Form gewählt: Blinken wieder wie im Original
        p.cycle_blink(4);
        p.move_choice(10, 1);
        assert_eq!((p.cursor_style, p.cursor_blink), (4, BLINK_AUTO));
        // Am Listenende bleibt die Form gleich – dann auch das gewählte Blinken
        p.cycle_blink(4);
        p.move_choice(10, 100);
        p.cycle_blink(4);
        p.move_choice(10, 1);
        assert_eq!((p.cursor_style, p.cursor_blink), (9, 1));
        p.switch_tab(true);
        assert_eq!(p.tab, PickerTab::Saver);
        p.move_choice(4, 2);
        p.step_timeout(true);
        p.step_timeout(true);
        assert_eq!(p.saver, SaverChoice { style: 2, timeout: 20.0 });
        assert_eq!(p.saver_original, SAVER);
        p.move_choice(4, 10);
        assert_eq!(p.saver.style, 3);
        assert_eq!(p.cursor_style, 9, "andere Reiter bleiben unberührt");
        p.switch_tab(true);
        assert_eq!(p.tab, PickerTab::Theme);
        p.switch_tab(false);
        assert_eq!(p.tab, PickerTab::Saver);
    }

    #[test]
    fn scrolling() {
        let mut p = ThemePicker::new(&NAMES, 0, 0, (0, 0), SAVER);
        assert_eq!(p.scroll_offset(3), 0);
        p.move_by(&NAMES, 4);
        assert_eq!(p.scroll_offset(3), 2);
    }
}
