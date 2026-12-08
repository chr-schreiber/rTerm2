//! Markdown → Terminal-Text. Rein (ohne Ein-/Ausgabe), daher unit-getestet.
//!
//! Ablauf: pulldown-cmark liefert Ereignisse; Inline-Text sammelt sich als Spans und wird am
//! Blockende umbrochen. Container (Zitate, Listenpunkte) liefern das Präfix jeder Zeile.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, LinkType, Options as MdOptions,
    Parser, Tag, TagEnd,
};

use crate::style::{
    self, paint, sanitize, Align, Link, Span, Style, BLUE, CYAN, GRAY, GREEN, MAGENTA, RED, YELLOW,
};
use crate::table;
use crate::wrap::{chunks, wrap, HARD_BREAK};

#[derive(Clone, Debug)]
pub struct Options {
    /// Breite des Terminals
    pub width: usize,
    /// Fließtext höchstens so breit (0 = unbegrenzt); Tabellen und Code nutzen `width`
    pub max_width: usize,
    /// SGR-Farben und -Stile
    pub color: bool,
    /// OSC-8-Hyperlinks; sonst steht die URL in Klammern hinter dem Linktext
    pub links: bool,
    /// Ordner, gegen den relative Links aufgelöst werden (Ordner der Datei)
    pub base: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            width: 80,
            max_width: 100,
            color: true,
            links: true,
            base: None,
        }
    }
}

/// Rendert Markdown zu Text mit Escape-Sequenzen (eine Zeile je `\n`).
pub fn render(src: &str, opts: &Options) -> String {
    let md = MdOptions::ENABLE_TABLES
        | MdOptions::ENABLE_FOOTNOTES
        | MdOptions::ENABLE_STRIKETHROUGH
        | MdOptions::ENABLE_TASKLISTS
        | MdOptions::ENABLE_GFM
        | MdOptions::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | MdOptions::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS;
    let events: Vec<Event> = Parser::new_ext(src, md).collect();
    let mut r = Renderer::new(opts);
    for i in 0..events.len() {
        r.event(&events, i);
    }
    r.finish()
}

enum Container {
    /// Zitat; Farbe des Strichs (GFM-Hinweise wie `> [!NOTE]` farbig)
    Quote(u8),
    /// Listenpunkt/Fußnote: Markierung in der ersten Zeile, danach Einrückung
    Item {
        marker: Vec<Span>,
        indent: usize,
        first: bool,
    },
}

struct List {
    next: Option<u64>,
    loose: bool,
    /// Breite der Nummer (rechtsbündig) bei nummerierten Listen
    digits: usize,
}

struct TableState {
    aligns: Vec<Align>,
    rows: Vec<Vec<table::Cell>>,
}

struct LinkState {
    dest: String,
    resolved: bool,
    /// Position in `inline`, an der der Linktext beginnt
    start: usize,
}

struct Renderer<'a> {
    opts: &'a Options,
    out: Vec<Vec<Span>>,
    containers: Vec<Container>,
    lists: Vec<List>,
    inline: Vec<Span>,
    styles: Vec<Style>,
    /// Ein Block ist zu Ende: vor dem nächsten kommt eine Leerzeile.
    gap: bool,
    code: Option<(String, String)>,
    html: Option<String>,
    table: Option<TableState>,
    links: Vec<LinkState>,
    next_link: u32,
    metadata: bool,
}

impl<'a> Renderer<'a> {
    fn new(opts: &'a Options) -> Self {
        Self {
            opts,
            out: Vec::new(),
            containers: Vec::new(),
            lists: Vec::new(),
            inline: Vec::new(),
            styles: Vec::new(),
            gap: false,
            code: None,
            html: None,
            table: None,
            links: Vec::new(),
            next_link: 1,
            metadata: false,
        }
    }

    fn finish(self) -> String {
        let mut s = String::new();
        for line in &self.out {
            s.push_str(&paint(line, self.opts.color, self.opts.links));
            s.push('\n');
        }
        s
    }

    // ---------- Stil ----------

    fn style(&self) -> Style {
        self.styles.last().cloned().unwrap_or_default()
    }

    fn push_style(&mut self, f: impl FnOnce(&mut Style)) {
        let mut s = self.style();
        f(&mut s);
        self.styles.push(s);
    }

    fn text(&mut self, text: &str, style: &Style) {
        style::push(&mut self.inline, text, style);
    }

    // ---------- Zeilen und Präfixe ----------

    fn prefix_width(&self) -> usize {
        self.containers
            .iter()
            .map(|c| match c {
                Container::Quote(_) => 2,
                Container::Item { indent, .. } => *indent,
            })
            .sum()
    }

    /// Breite für Fließtext (begrenzt durch `max_width`)
    fn text_width(&self) -> usize {
        let w = match self.opts.max_width {
            0 => self.opts.width,
            m => self.opts.width.min(m),
        };
        w.saturating_sub(self.prefix_width()).max(8)
    }

    /// Breite für Tabellen, Code, Trennlinien
    fn full_width(&self) -> usize {
        self.opts.width.saturating_sub(self.prefix_width()).max(8)
    }

    fn emit(&mut self, body: Vec<Span>) {
        let mut line = Vec::new();
        for c in &mut self.containers {
            match c {
                Container::Quote(color) => line.push(Span::new("│ ", Style::fg(*color))),
                Container::Item {
                    marker,
                    indent,
                    first,
                } => {
                    if *first {
                        let mut m = marker.clone();
                        style::pad(&mut m, *indent, Align::Left);
                        line.extend(m);
                        *first = false;
                    } else {
                        line.push(Span::plain(" ".repeat(*indent)));
                    }
                }
            }
        }
        line.extend(body);
        self.out.push(line);
    }

    /// Leerzeile; nur der Zitatstrich bleibt stehen.
    fn emit_blank(&mut self) {
        let mut line = Vec::new();
        for c in &self.containers {
            match c {
                Container::Quote(color) => line.push(Span::new("│ ", Style::fg(*color))),
                Container::Item { indent, .. } => line.push(Span::plain(" ".repeat(*indent))),
            }
        }
        // Leerraum am Ende weg
        while let Some(last) = line.last_mut() {
            let t = last.text.trim_end().to_string();
            if t.is_empty() {
                line.pop();
            } else {
                last.text = t;
                break;
            }
        }
        self.out.push(line);
    }

    /// Beginn eines Blocks: Leerzeile, falls vorher einer zu Ende ging.
    fn block_start(&mut self) {
        self.flush_inline();
        if self.gap && !self.out.is_empty() {
            self.emit_blank();
        }
        self.gap = false;
    }

    fn block_end(&mut self) {
        self.flush_inline();
        self.gap = true;
    }

    /// Gesammelten Inline-Text umbrechen und ausgeben.
    fn flush_inline(&mut self) {
        let spans = std::mem::take(&mut self.inline);
        if spans.iter().all(|s| s.text.trim().is_empty()) {
            return;
        }
        for line in wrap(&spans, self.text_width()) {
            self.emit(line);
        }
    }

    // ---------- Ereignisse ----------

    fn event(&mut self, events: &[Event], i: usize) {
        match &events[i] {
            Event::Start(tag) => self.start(tag, events, i),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => {
                if self.metadata {
                } else if let Some((_, code)) = &mut self.code {
                    code.push_str(t);
                } else if let Some(html) = &mut self.html {
                    html.push_str(t);
                } else {
                    let t = sanitize(t).replace(['\t', '\n'], " ");
                    self.text(&t, &self.style());
                }
            }
            Event::Code(t) => {
                let mut s = self.style();
                s.fg = Some(YELLOW);
                self.text(&sanitize(t).replace(['\t', '\n'], " "), &s);
            }
            Event::Html(t) => {
                if let Some(html) = &mut self.html {
                    html.push_str(t);
                }
            }
            Event::InlineHtml(t) => {
                let tag = t.trim().to_ascii_lowercase();
                if matches!(tag.as_str(), "<br>" | "<br/>" | "<br />") {
                    self.text(HARD_BREAK, &Style::default());
                } else if !tag.starts_with("<!--") {
                    let mut s = self.style();
                    s.dim = true;
                    self.text(&sanitize(t), &s);
                }
            }
            Event::FootnoteReference(label) => {
                let mut s = self.style();
                s.fg = Some(CYAN);
                self.text(&format!("[{}]", sanitize(label)), &s);
            }
            Event::SoftBreak => self.text(" ", &self.style()),
            Event::HardBreak => self.text(HARD_BREAK, &Style::default()),
            Event::Rule => {
                self.block_start();
                let w = self.text_width();
                self.emit(vec![Span::new("─".repeat(w), Style::fg(GRAY))]);
                self.gap = true;
            }
            Event::TaskListMarker(done) => self.task_marker(*done),
            Event::InlineMath(t) | Event::DisplayMath(t) => {
                self.text(&sanitize(t), &self.style());
            }
        }
    }

    fn start(&mut self, tag: &Tag, events: &[Event], i: usize) {
        match tag {
            Tag::Paragraph => self.block_start(),
            Tag::Heading { level, .. } => {
                self.block_start();
                self.push_style(|s| {
                    s.bold = true;
                    match level {
                        HeadingLevel::H1 => {
                            s.underline = true;
                            s.fg = Some(MAGENTA);
                        }
                        HeadingLevel::H2 => s.fg = Some(BLUE),
                        HeadingLevel::H3 => s.fg = Some(CYAN),
                        _ => {}
                    }
                });
            }
            Tag::BlockQuote(kind) => {
                self.block_start();
                let (color, label) = match kind {
                    None => (GRAY, None),
                    Some(BlockQuoteKind::Note) => (BLUE, Some("Note")),
                    Some(BlockQuoteKind::Tip) => (GREEN, Some("Tip")),
                    Some(BlockQuoteKind::Important) => (MAGENTA, Some("Important")),
                    Some(BlockQuoteKind::Warning) => (YELLOW, Some("Warning")),
                    Some(BlockQuoteKind::Caution) => (RED, Some("Caution")),
                };
                self.containers.push(Container::Quote(color));
                if let Some(label) = label {
                    let s = Style {
                        bold: true,
                        fg: Some(color),
                        ..Style::default()
                    };
                    self.emit(vec![Span::new(label, s)]);
                }
            }
            Tag::CodeBlock(kind) => {
                self.block_start();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split(|c: char| c.is_whitespace() || c == ',' || c == '{')
                        .next()
                        .unwrap_or("")
                        .to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((sanitize(&lang), String::new()));
            }
            Tag::HtmlBlock => {
                self.block_start();
                self.html = Some(String::new());
            }
            Tag::List(start) => {
                self.block_start();
                let (loose, items) = scan_list(events, i);
                let digits = start.map_or(0, |s| (s + items.max(1) as u64 - 1).to_string().len());
                self.lists.push(List {
                    next: *start,
                    loose,
                    digits,
                });
            }
            Tag::Item => {
                self.flush_inline();
                let depth = self.lists.len().saturating_sub(1);
                let Some(list) = self.lists.last_mut() else {
                    return;
                };
                let loose = list.loose;
                let marker = match &mut list.next {
                    Some(n) => {
                        let m = format!("{n:>w$}. ", w = list.digits);
                        *n += 1;
                        vec![Span::plain(m)]
                    }
                    None => {
                        let b = ["•", "◦", "▪"][depth % 3];
                        vec![Span::new(format!("{b} "), Style::fg(CYAN))]
                    }
                };
                if loose {
                    self.block_start();
                } else {
                    self.gap = false;
                }
                let indent = style::width(&marker);
                self.containers.push(Container::Item {
                    marker,
                    indent,
                    first: true,
                });
            }
            Tag::FootnoteDefinition(label) => {
                self.block_start();
                let marker = vec![Span::new(
                    format!("[{}] ", sanitize(label)),
                    Style::fg(CYAN),
                )];
                let indent = style::width(&marker);
                self.containers.push(Container::Item {
                    marker,
                    indent,
                    first: true,
                });
            }
            Tag::Table(aligns) => {
                self.block_start();
                let aligns = aligns
                    .iter()
                    .map(|a| match a {
                        Alignment::Center => Align::Center,
                        Alignment::Right => Align::Right,
                        Alignment::Left | Alignment::None => Align::Left,
                    })
                    .collect();
                self.table = Some(TableState {
                    aligns,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead => {
                self.push_style(|s| s.bold = true);
                if let Some(t) = &mut self.table {
                    t.rows.push(Vec::new());
                }
            }
            Tag::TableRow => {
                if let Some(t) = &mut self.table {
                    t.rows.push(Vec::new());
                }
            }
            Tag::TableCell => self.inline.clear(),
            Tag::Emphasis => self.push_style(|s| s.italic = true),
            Tag::Strong => self.push_style(|s| s.bold = true),
            Tag::Strikethrough => self.push_style(|s| s.strike = true),
            Tag::Superscript | Tag::Subscript => self.push_style(|_| {}),
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                let dest = match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    _ => dest_url.to_string(),
                };
                self.start_link(dest, false);
            }
            Tag::Image { dest_url, .. } => {
                self.start_link(dest_url.to_string(), true);
            }
            Tag::MetadataBlock(_) => self.metadata = true,
            Tag::DefinitionList | Tag::DefinitionListTitle | Tag::DefinitionListDefinition => {
                self.block_start()
            }
        }
    }

    fn end(&mut self, tag: &TagEnd) {
        match tag {
            TagEnd::Paragraph => self.block_end(),
            TagEnd::Heading(_) => {
                self.styles.pop();
                self.block_end();
            }
            TagEnd::BlockQuote(_) => {
                self.flush_inline();
                self.containers.pop();
                self.gap = true;
            }
            TagEnd::CodeBlock => {
                if let Some((lang, text)) = self.code.take() {
                    self.code_block(&lang, &text);
                }
                self.gap = true;
            }
            TagEnd::HtmlBlock => {
                if let Some(html) = self.html.take() {
                    self.html_block(&html);
                }
            }
            TagEnd::List(_) => {
                self.flush_inline();
                self.lists.pop();
                self.gap = true;
            }
            TagEnd::Item => {
                self.flush_inline();
                self.containers.pop();
                if self.lists.last().is_some_and(|l| !l.loose) {
                    self.gap = false;
                }
            }
            TagEnd::FootnoteDefinition => {
                self.flush_inline();
                self.containers.pop();
                self.gap = true;
            }
            TagEnd::Table => {
                if let Some(t) = self.table.take() {
                    for line in table::render(&t.rows, &t.aligns, self.full_width()) {
                        self.emit(line);
                    }
                }
                self.gap = true;
            }
            TagEnd::TableHead => {
                self.styles.pop();
            }
            TagEnd::TableRow => {}
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.inline);
                if let Some(row) = self.table.as_mut().and_then(|t| t.rows.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript => {
                self.styles.pop();
            }
            TagEnd::Link | TagEnd::Image => self.end_link(),
            TagEnd::MetadataBlock(_) => self.metadata = false,
            TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition => self.block_end(),
        }
    }

    // ---------- Einzelne Elemente ----------

    fn task_marker(&mut self, done: bool) {
        let (sym, color) = if done { ("☑", GREEN) } else { ("☐", GRAY) };
        let bullet_list = self.lists.last().is_some_and(|l| l.next.is_none());
        match self.containers.last_mut() {
            // Aufzählung: Kästchen ersetzt den Punkt
            Some(Container::Item { marker, first, .. }) if bullet_list && *first => {
                *marker = vec![Span::new(format!("{sym} "), Style::fg(color))];
            }
            // nummerierte Liste: Kästchen hinter der Nummer
            _ => self.text(&format!("{sym} "), &Style::fg(color)),
        }
    }

    fn start_link(&mut self, dest: String, image: bool) {
        let url = resolve_url(&dest, self.opts.base.as_deref());
        let id = self.next_link;
        self.next_link += 1;
        self.push_style(|s| {
            s.fg = Some(BLUE);
            s.underline = !image;
            s.italic |= image;
            s.link = url.map(|u| Link {
                url: Rc::from(u),
                id,
            });
        });
        let resolved = self.style().link.is_some();
        if image {
            let s = self.style();
            self.text("▣ ", &s);
        }
        self.links.push(LinkState {
            dest: sanitize(&dest),
            resolved,
            start: self.inline_len(),
        });
    }

    /// Länge des gesammelten Inline-Texts in Bytes (Spans können verschmelzen, daher nicht deren Anzahl)
    fn inline_len(&self) -> usize {
        self.inline.iter().map(|s| s.text.len()).sum()
    }

    fn end_link(&mut self) {
        let Some(link) = self.links.pop() else {
            return;
        };
        let all: String = self.inline.iter().map(|s| s.text.as_str()).collect();
        let text = all.get(link.start..).unwrap_or("");
        if text.trim().is_empty() {
            // Bild ohne Alt-Text / leerer Link: Ziel zeigen
            let s = self.style();
            let name = link
                .dest
                .rsplit('/')
                .next()
                .unwrap_or(&link.dest)
                .to_string();
            self.text(&name, &s);
        }
        let shown =
            text.trim().is_empty() || text == link.dest || format!("mailto:{text}") == link.dest;
        self.styles.pop();
        if link.resolved && !self.opts.links && !shown {
            let s = Style {
                fg: Some(GRAY),
                ..Style::default()
            };
            self.text(" ", &Style::default());
            self.text(&format!("({})", link.dest), &s);
        }
    }

    fn code_block(&mut self, lang: &str, text: &str) {
        let text = text.strip_suffix('\n').unwrap_or(text);
        let lines: Vec<String> = text
            .split('\n')
            .map(|l| sanitize(&expand_tabs(l)))
            .collect();
        let border = Style::fg(GRAY);
        // „│ code │“
        let inner_max = self.full_width().saturating_sub(4).max(1);
        let content = lines
            .iter()
            .map(|l| unicode_width::UnicodeWidthStr::width(l.as_str()))
            .max()
            .unwrap_or(0);
        let label_w = if lang.is_empty() {
            0
        } else {
            unicode_width::UnicodeWidthStr::width(lang) + 3
        };
        let inner = content.max(label_w).clamp(1, inner_max);

        let mut top = vec![Span::new("╭", border.clone())];
        if label_w > 0 && label_w <= inner + 1 {
            top.push(Span::new("─ ", border.clone()));
            let mut l = border.clone();
            l.italic = true;
            top.push(Span::new(lang, l));
            top.push(Span::new(
                format!(" {}╮", "─".repeat(inner + 2 - label_w)),
                border.clone(),
            ));
        } else {
            top.push(Span::new(
                format!("{}╮", "─".repeat(inner + 2)),
                border.clone(),
            ));
        }
        self.emit(top);

        for line in &lines {
            let mut first = true;
            let mut rest = line.as_str().to_string();
            loop {
                let avail = if first { inner } else { inner - 1 };
                let mut parts = chunks(&rest, avail.max(1));
                let part = parts.remove(0);
                rest = parts.concat();
                let mut body = vec![Span::new("│ ", border.clone())];
                if !first {
                    body.push(Span::new("↪", border.clone()));
                }
                let mut code = vec![Span::plain(part)];
                style::pad(
                    &mut code,
                    if first { inner } else { inner - 1 },
                    Align::Left,
                );
                body.extend(code);
                body.push(Span::new(" │", border.clone()));
                self.emit(body);
                first = false;
                if rest.is_empty() || inner < 2 {
                    break;
                }
            }
        }
        self.emit(vec![Span::new(
            format!("╰{}╯", "─".repeat(inner + 2)),
            border,
        )]);
    }

    fn html_block(&mut self, html: &str) {
        let trimmed = html.trim();
        // Reine Kommentare (z. B. Markierungen für Werkzeuge) weglassen
        if trimmed.is_empty() || (trimmed.starts_with("<!--") && trimmed.ends_with("-->")) {
            return;
        }
        let s = Style {
            dim: true,
            ..Style::default()
        };
        let w = self.full_width();
        for line in html.trim_end_matches('\n').split('\n') {
            for part in chunks(&sanitize(&expand_tabs(line)), w) {
                self.emit(vec![Span::new(part, s.clone())]);
            }
        }
        self.gap = true;
    }
}

/// Lockere Liste (Absätze in den Punkten → Leerzeilen dazwischen)? Und wie viele Punkte?
fn scan_list(events: &[Event], start: usize) -> (bool, usize) {
    let (mut depth, mut quotes, mut loose, mut items) = (0usize, 0usize, false, 0usize);
    for e in &events[start + 1..] {
        match e {
            Event::Start(Tag::List(_)) => depth += 1,
            Event::End(TagEnd::List(_)) => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
            Event::End(TagEnd::BlockQuote(_)) => quotes = quotes.saturating_sub(1),
            Event::Start(Tag::Item) if depth == 0 => items += 1,
            Event::Start(Tag::Paragraph) if depth == 0 && quotes == 0 => loose = true,
            _ => {}
        }
    }
    (loose, items)
}

fn expand_tabs(line: &str) -> String {
    let mut out = String::new();
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = 4 - col % 4;
            out.push_str(&" ".repeat(n));
            col += n;
        } else {
            out.push(c);
            col += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        }
    }
    out
}

/// Linkziel für OSC 8: bekannte Schemata unverändert, relative Pfade als `file://`-URL
/// (relativ zu `base`), Anker und unbekannte Schemata → kein Link.
pub fn resolve_url(dest: &str, base: Option<&Path>) -> Option<String> {
    let dest = dest.trim();
    if dest.is_empty() || dest.starts_with('#') {
        return None;
    }
    if let Some((scheme, _)) = dest.split_once(':') {
        let is_scheme = scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
        if is_scheme {
            let known = ["http", "https", "ftp", "file", "mailto"];
            return known
                .contains(&scheme.to_ascii_lowercase().as_str())
                .then(|| encode_url(dest));
        }
    }
    // Pfad: Anker/Query abschneiden (rTerm2 öffnet die Datei), Prozent-Kodierung lösen
    let path = dest.split(['#', '?']).next().unwrap_or(dest);
    if path.is_empty() {
        return None;
    }
    let path = percent_decode(path);
    let path = Path::new(&path);
    let full = if let Some(rest) = path.to_str().and_then(|p| p.strip_prefix("~/")) {
        std::env::var_os("HOME").map(PathBuf::from)?.join(rest)
    } else if path.is_absolute() {
        path.to_path_buf()
    } else {
        match base {
            Some(b) => b.join(path),
            None => std::env::current_dir().ok()?.join(path),
        }
    };
    let full = std::fs::canonicalize(&full).unwrap_or_else(|_| normalize(&full));
    Some(file_uri(&full.to_string_lossy()))
}

/// `.` und `..` auflösen, ohne das Dateisystem zu fragen (Datei muss nicht existieren).
fn normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// Nur druckbares ASCII in OSC 8 (Spezifikation); alles andere prozent-kodiert.
fn encode_url(url: &str) -> String {
    let mut out = String::new();
    for b in url.bytes() {
        if (0x21..0x7f).contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(src: &str, width: usize) -> String {
        let opts = Options {
            width,
            color: false,
            links: false,
            base: Some(PathBuf::from("/doc")),
            ..Options::default()
        };
        render(src, &opts)
    }

    #[test]
    fn paragraphs_and_headings() {
        let out = plain("# Titel\n\nEin Satz, der\numbricht.\n\nZweiter Absatz", 12);
        assert_eq!(
            out,
            "Titel\n\nEin Satz,\nder\numbricht.\n\nZweiter\nAbsatz\n"
        );
    }

    #[test]
    fn max_width_limits_text_only() {
        let opts = Options {
            width: 200,
            max_width: 10,
            color: false,
            links: false,
            ..Options::default()
        };
        assert_eq!(
            render("aaa bbb ccc\n\n---", &opts),
            "aaa bbb\nccc\n\n──────────\n"
        );
    }

    #[test]
    fn tight_and_loose_lists() {
        assert_eq!(
            plain("Text\n\n- a\n- b\n  - c\n- d\n\nEnde", 40),
            "Text\n\n• a\n• b\n  ◦ c\n• d\n\nEnde\n"
        );
        assert_eq!(plain("- a\n\n- b", 40), "• a\n\n• b\n");
        // Folgezeilen eingerückt
        assert_eq!(plain("- eins zwei drei", 10), "• eins\n  zwei\n  drei\n");
    }

    #[test]
    fn ordered_and_tasks() {
        let src = "8. a\n9. b\n10. c\n\n- [ ] offen\n- [x] fertig\n\n1. [x] nummeriert";
        assert_eq!(
            plain(src, 40),
            " 8. a\n 9. b\n10. c\n\n☐ offen\n☑ fertig\n\n1. ☑ nummeriert\n"
        );
    }

    #[test]
    fn quotes() {
        assert_eq!(plain("> a\n>\n> > b\n\nc", 40), "│ a\n│\n│ │ b\n\nc\n");
        assert_eq!(plain("> [!NOTE]\n> Hinweis", 40), "│ Note\n│ Hinweis\n");
    }

    #[test]
    fn code_blocks() {
        assert_eq!(
            plain("```sh\nls\tx\n```", 40),
            "╭─ sh ──╮\n│ ls  x │\n╰───────╯\n"
        );
        // zu lange Zeilen werden umbrochen
        assert_eq!(
            plain("```\nabcdefghij\n```", 10),
            "╭────────╮\n│ abcdef │\n│ ↪ghij  │\n╰────────╯\n"
        );
    }

    #[test]
    fn tables() {
        assert_eq!(
            plain("| a | b |\n|---|--:|\n| x | 10 |", 40),
            "┌───┬────┐\n│ a │  b │\n├───┼────┤\n│ x │ 10 │\n└───┴────┘\n"
        );
    }

    #[test]
    fn links_without_osc8() {
        assert_eq!(
            plain(
                "[Text](https://x.de) <https://y.de> [rel](b.md#s) [anker](#s)",
                80
            ),
            "Text (https://x.de) https://y.de rel (b.md#s) anker\n"
        );
        assert_eq!(
            plain("![Alt](a.png) ![](b/c.png)", 80),
            "▣ Alt (a.png) ▣ c.png\n"
        );
    }

    #[test]
    fn links_with_osc8() {
        let opts = Options {
            color: false,
            links: true,
            base: Some(PathBuf::from("/doc")),
            ..Options::default()
        };
        assert_eq!(
            render("[b](../x/b%20c.md#s)", &opts),
            "\x1b]8;id=mdv1;file:///x/b%20c.md\x1b\\b\x1b]8;;\x1b\\\n"
        );
    }

    #[test]
    fn urls() {
        let base = Some(Path::new("/doc"));
        assert_eq!(
            resolve_url("https://a.b/ä", base).as_deref(),
            Some("https://a.b/%C3%A4")
        );
        assert_eq!(
            resolve_url("MAILTO:a@b.c", base).as_deref(),
            Some("MAILTO:a@b.c")
        );
        assert_eq!(resolve_url("javascript:alert(1)", base), None);
        assert_eq!(resolve_url("#anker", base), None);
        assert_eq!(
            resolve_url("./a b.md", base).as_deref(),
            Some("file:///doc/a%20b.md")
        );
        assert_eq!(
            resolve_url("/abs/x.md?q", base).as_deref(),
            Some("file:///abs/x.md")
        );
    }

    #[test]
    fn escape_sequences_from_the_file_are_removed() {
        assert_eq!(plain("a\x1b]0;boese\x07b `c\x1bd`", 40), "a]0;boeseb cd\n");
        let src = "```\n\x1b[31mrot\n```";
        assert_eq!(plain(src, 40), "╭─────────╮\n│ [31mrot │\n╰─────────╯\n");
    }

    #[test]
    fn skipped_and_html() {
        assert_eq!(plain("---\ntitle: x\n---\n\nText", 40), "Text\n");
        assert_eq!(plain("<!-- weg -->\n\nText", 40), "Text\n");
        assert_eq!(
            plain("<div>\nx\n</div>\n\nText", 40),
            "<div>\nx\n</div>\n\nText\n"
        );
        assert_eq!(plain("a<br>b", 40), "a\nb\n");
    }

    #[test]
    fn footnotes() {
        assert_eq!(
            plain("Satz[^n].\n\n[^n]: Erklärung", 40),
            "Satz[n].\n\n[n] Erklärung\n"
        );
    }
}
