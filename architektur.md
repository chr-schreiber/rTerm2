# rTerm2 – Architektur

Stand: 08.12.2026 · Entscheidung: **Rust, Variante A** (Terminal-Kern von `alacritty_terminal`, alles andere selbst)

## Ziel
VT100/xterm-kompatibles Terminal für Linux (X11 + Wayland) und macOS, das sich wie iTerm2 anfühlt:
Tabs und neue Fenster per Tastenkombination, Split Panes, iTerm2-Farbschemas.
Alles Wichtige muss **ohne Maus** gehen (Nutzerwunsch).

## Name, Repo, Veröffentlichung
- **rTerm2** (Schreibweise im README; Binary, Crate, Config-Ordner und App-ID kleingeschrieben `rterm2`) – in Anlehnung an iTerm2 (vorher `rterm`, umbenannt am 26.11.2026).
- **Repo:** https://github.com/chr-schreiber/rTerm2 – der maßgebliche Stand.
- **Arbeitsweise (ab 08.12.2026):** Quellcode wird **direkt in der lokalen Arbeitskopie** bearbeitet – keine Patches/`git am` mehr. Commits, Tags und Pushes macht der Nutzer selbst.
- **Sitzungsumgebung:** Rust-Toolchain bei Bedarf lokal unter `/tmp/opencode` (rustup, `RUSTUP_HOME`/`CARGO_HOME` dorthin) – damit lässt sich hier kompilieren und testen (`cargo test --workspace`, clippy, fmt); ohne Bildschirm nur kein Start der Oberfläche. Der Nutzer testet die GUI (`make test && make run`).
- **Releases:** v0.1.0, v0.1.1 (Debian), v0.2.0 (macOS-Port, PR #1), v0.3.x (Links, CRT-Filter, PR #2; OSC 52). Achtung: Tag `v0.3.3` zeigt auf einen Stand mit `version = "0.3.1"` → Tag-Prüfung im Workflow schlägt fehl.
- Ein zentraler Name: `config::APP_NAME` → Crate/Binary `rterm2`, Fenstertitel, Wayland-App-ID und X11-`WM_CLASS`, Config-Ordner `~/.config/rterm2`, Log-Target (`RUST_LOG=rterm2=debug`).
- Keine automatische Migration von `~/.config/rterm` im Code (Nutzerentscheidung).
- `rterm2.desktop` für das Startmenü (`StartupWMClass=rterm2`); Englisch als Standard, Deutsch als `[de]`.
- **Doku:** `README.md` (Englisch, Hauptsprache) + `README.de.md` (Deutsch), beide bei jeder Funktion mitpflegen. Screenshot `docs/screenshot.png`, Danksagung an alacritty (Code, Apache-2.0) und iTerm2 (nur Vorbild, kein Code – iTerm2 ist GPLv2). Benutzerdoku als Docs-Artifact „rterm2 – Kurzanleitung“. Vollständige Config-Vorlage: `config.example.toml`.
- **Lizenz: MIT**. **Maintainer:** Christian Schreiber <chr.schreiber@gmx.de>.

## Plattformen
- **Linux** (X11 + Wayland): Hauptplattform, Debian-Pakete (CI).
- **macOS** (ab macOS 11, **nur arm64**): auf dem Mac des Nutzers getestet und lauffähig. Kein macOS-Job mehr in CI (Runner-Engpässe; Nutzer hat ihn entfernt) → Bauen lokal mit `make install-app`. READMEs verweisen im macOS-Abschnitt evtl. noch auf ein Release-ZIP (offen).
  - **Gleiche Tastenkürzel wie Linux** (Nutzerwunsch, keine ⌘-Belegung). ⌘Q tut nichts, keine PRIMARY-Auswahl.
  - **Option-Taste:** Option + Zeichentaste tippt das Sonderzeichen (`~ | [ ] { } ≠`) – kein Alt-Kürzel, kein ESC (`input::option_types_char`). Daher Alt+1…9 (Tab wählen) auf dem Mac nicht nutzbar. Option + Pfeile bleibt Alt.
  - **Tottasten** (Option+N → ~, ^, ´): IME ist nur auf macOS an (`set_ime_allowed(true)`), fertiges Zeichen kommt als `Ime::Commit`.
  - Nicht notarisiert, ad-hoc signiert. Warnung `block v0.1.6` (future-incompat) kommt vermutlich über wgpu/Metal – harmlos.
- **Plattform-Weichen** bleiben klein: `clipboard.rs` (PRIMARY nur Linux; OSC-52-Auswahl auf dem Mac → Zwischenablage), `procname.rs` (Name + Arbeitsverzeichnis: `/proc` vs. `proc_name`/`proc_pidinfo`), `app.rs::with_app_id`, `main.rs::ensure_utf8_locale`, `input::option_types_char`, IME in `create_window`, `links::commands` (`xdg-open`/dbus vs. `open`/`open -R`).

## Bauen, Installieren, Pakete
- **Makefile:** alles mit `--workspace` (rterm2 + mdv). `make`, `make install`, `make config`, `make uninstall`, `make deb`, `make bundle`/`make app`/`make install-app` (macOS), `make help`, **neu: `make tag V=X.Y.Z`** (Version in Cargo.toml und mdv/Cargo.toml + `cargo update -p rterm2 -p mdv --offline` für Cargo.lock, Commit „Version X.Y.Z“, annotierter Tag vX.Y.Z; prüft Format, saubere Arbeitskopie, vorhandenen Tag, gleiche Version; warnt außerhalb von `main`) und **`make release V=X.Y.Z`** (tag + `git push` + Tag pushen). Version per `sed -i.bak` ersetzt (portabel für macOS/Linux).
- **Debian-Paket** über `cargo-deb`, enthält auch `/usr/bin/mdv`; `less` als `recommends`. Offen: `xdg-utils` als `recommends` (für Links unter Linux).
- **GitHub Actions** (`.github/workflows/build.yml`): Debian amd64/arm64 (Container `debian:bookworm`, `cargo test --release --locked --workspace`, cargo-deb), Release-Job bei Tag `v*`. Tag-/Versionsprüfung: Tag muss zu `version` in `Cargo.toml` und `mdv/Cargo.toml` passen; `--locked` verlangt passende `Cargo.lock` (Fehler „cannot update the lock file“ = Version nur in Cargo.toml erhöht).

## Crates
| Bereich | Crate | Bemerkung |
|---|---|---|
| VT-Parser, Grid, Scrollback, Selektion, vi-Modus, Regex-Suche, PTY-Loop, OSC 52 | `alacritty_terminal` 0.25 | `term::Config { osc52 }`, Events `ClipboardStore`/`ClipboardLoad` |
| Fenster / Eingabe | `winit` 0.30 | X11 + Wayland + macOS |
| Rendering GPU (Standard) | `wgpu` 25 + `pollster` | Vulkan/GL ES bzw. Metal |
| Rendering CPU (Rückfall) | `softbuffer` | |
| Glyphen | `fontdue` | |
| Farbschemas | `plist` | `.itermcolors` |
| Config | `serde` + `toml` | |
| Zwischenablage | `arboard` 3 (`wayland-data-control`) | CLIPBOARD überall, PRIMARY nur Linux |
| Markdown (nur `mdv`) | `pulldown-cmark` 0.13, `unicode-width`, `libc` | ohne Default-Features |

## Datenmodell
```
App { windows, clipboard, keymap, themes, theme_idx, picker, gpu, poll, crt_on }       app.rs
└── WindowState (Fenster, Backend, Schrift, MouseState{…, hover}, altgr, focused, copy: Option<CopyState>)
    ├── backend: Gpu(GpuRenderer{…, crt: CrtPass}) | Cpu(softbuffer)
    ├── tabs: Vec<Tab>, active
    └── Tab { panes: HashMap<PaneId, Pane>, focused, zoomed, tree: Node }
        Pane = PTY + Term + EventProxy + Titel + master (PTY-fd-Kopie) + shell_pid + process
```
- PTY-Threads → `UserEvent` (`Wakeup`, `PtyWrite`, `Title`, `Bell`, `Exit`, `ClipboardStore`, `ClipboardLoad`) mit `PaneId`.
- **Tab-Titel:** `tcgetpgrp()` auf den PTY-Master + Name aus `/proc` bzw. `proc_name()`; abgefragt nur nach Anlässen (`poll.rs`, wie iTerm2).
- **Copy-Mode** (`copymode.rs`): vi-Modus von alacritty_terminal; Statuszeile unten, **springt nach oben**, wenn der Cursor unter ihr steht; Tab/Shift+Tab springt zwischen Links, `o` (oder Enter ohne Markierung) öffnet.
- **Links** (`links.rs` + `links/text.rs`, Text-Teil unit-getestet): URLs (`https`, `http`, `ftp`, `file`, `mailto`), Dateipfade (absolut, `~/`, relativ zum Arbeitsverzeichnis des Vordergrund-Programms, mit `:Zeile:Spalte`; nur wenn die Datei existiert), OSC-8-Hyperlinks (`Cell::hyperlink()`). Wörter über umgebrochene Zeilen hinweg; Satzzeichen und unbalancierte Klammern am Ende abgeschnitten. Hover unterstreicht + Hand-Zeiger; **Ctrl+Klick** (Mac zusätzlich ⌘+Klick) öffnet, auch in mc/htop/vim. Öffnen im Hintergrund-Thread mit Rückfallkette: URL → `xdg-open`/`open`; Datei → Dateimanager mit Markierung (dbus `org.freedesktop.FileManager1.ShowItems`, sonst Ordner; Mac `open -R`).
- **Zwischenablage / OSC 52** (`clipboard.rs`): `osc52 = "copy"` (Standard) | `"paste"` | `"copy-paste"` | `"off"` → `term::Osc52`. Lesen standardmäßig aus (Sicherheit). `c` → Zwischenablage, `p`/`s` → PRIMARY (Linux) bzw. Zwischenablage (Mac).

## Fenster
- **Titelleiste** (09.12.2026): `decorations = "full"` (Standard) | `"none"` → `Decorations`-Enum in `config.rs`, in `create_window` `with_decorations(…)`. X11: winit setzt `_MOTIF_WM_HINTS` (Mutter/GNOME beachtet das); Wayland: winit zeichnet keine Client-Rahmen; macOS: randloses Fenster. Kein eigenes Verschieben/Größe ändern (Ziehen über die Tab-Leiste, `drag_window`) und kein Umschalt-Kürzel – bewusst weggelassen, Fenstermanager-Kürzel reichen (GNOME: Super+Ziehen, Alt+F8).
- **Eigene Titelleiste** (10.12.2026): `decorations = "minimal"` → `with_decorations(false)`, rterm2 zeichnet selbst (`decor.rs`): 1-px-Rahmen (`bg.blend(fg, 70)`, entfällt maximiert), Titelleiste in `tabbar::background` (1 Tab: Titel mittig, `cell_h + 8` hoch; ab 2 Tabs: Tab-Leiste links, `tabbar_rect` = Titelleiste minus Knöpfe). Knöpfe – □ × aus Linien (`Canvas::fill`, schriftunabhängig), Hover hell bzw. Schließen rot (`ansi[1]`), Aktion beim Loslassen. Verschieben: `drag_window` erst nach > 4 px Bewegung (Tab-Klick und Doppelklick bleiben möglich); Doppelklick an derselben Stelle maximiert; Rechtsklick `show_window_menu`. Größe: Greifkanten 4 px × Skalierung (Ecken 3×) → `drag_resize_window`, Kanten nach Rohposition (ohne CRT-Entzerrung). `WindowState { minimal, maximized }`, `maximized` bei `Resized` aus `is_maximized()`.

## Rendering
- **Canvas** (`renderer::Canvas`): `clear`, `fill`, `tint`, `glyph`; `Highlights { marks, current, link }` – Link wird unterstrichen.
- **GPU** (`gpu.rs`, `shader.wgsl`): Instanzen, Glyph-Atlas, ein Draw-Call.
- **CRT-Filter** (`crt.rs` + `crt.wgsl`, Mathe unit-getestet): nur GPU. Bild erst in eine Textur (`CrtPass`, Größe = Fenster), dann Vollbild-Dreieck mit Nachbearbeitung: Wölbung pro Achse (`c * (1 + k * c.yx²)` – kein Inhalt geht verloren, außen schwarz), Farbsäume, Leuchten (8 Taps), Scanlines (Periode 2 px × Skalierung), Vignette. Mausposition wird mit derselben Formel umgerechnet (`crt::source_pos`). Umschalten **Ctrl+Shift+R** (`toggle_crt`), Config `[crt] enabled, curvature 0.06, scanlines 0.35, glow 0.3`. Kein Flimmern (würde Dauer-Redraw erzwingen). Schemas „Green Phosphor“ und „Amber Phosphor“ (12 eingebaute Schemas).

- **Tipp-Effekte** (`effects.rs`, 11.12.2026, Vorbild TEXTREME): Wackeln (`Shifted`-Canvas verschiebt Panes, Trennlinien und Partikel; Leisten/Overlays stehen), Farbblitz (Pane-Hintergrund vor `draw_terminal`), Partikel je Zeichen (`.` Explosion, `-` Striche, `!` Fontäne, `?` Ring, sonst Funken, Einfügen Konfetti), Laser bei Enter, Backspace schleudert das Zeichen links vom Cursor weg (ohne Drehung – Canvas kann nicht rotieren). Ausgelöst in `play_effect` **vor** dem Schreiben an die PTY (Cursor noch an alter Stelle). Animation nur solange aktiv: `about_to_wait` → `animate` (tick + redraw, `WaitUntil` 16 ms). Keine Sounds (Nutzerentscheidung). Umschalten **Ctrl+Shift+X** (`toggle_effects`), Config `[effects] enabled, shake, flash, particles, letters`; GPU und CPU.

- **Bildschirmschoner** (`screensaver.rs`, 12.12.2026, Mathe/Ablauf unit-getestet): Zerfall (`melt`), Matrix, Sternenfeld; Config `[screensaver] timeout` (Minuten, Standard 10, 0 = nur Kürzel), `style` (`random` Standard). Start nach `timeout` ohne Tastatur-/Mauseingabe (`App::last_input`; PTY-Ausgabe zählt nicht – Nutzerentscheidung) in `about_to_wait`, oder **Ctrl+Shift+S** (`screensaver`) – immer in **allen Fenstern**, gleiche Art, deckt das ganze Fenster ab (über Picker, unter dem CRT-Pass). Aufwachen (`App::screensaver_input`, vor allem anderen in `window_event`): Taste (ohne Wiederholung), Klick, Mausrad, IME, Mausbewegung > 12 logische px ab erster Position (`saver_anchor`); die weckende Taste/der Klick wird verschluckt, gehaltene Tasten ebenfalls. Mauszeiger versteckt (`apply_cursor`), Cursor-Blinken pausiert. Zerfall: Schnappschuss der sichtbaren Zellen (`melt_pieces`, Farben wie `draw_terminal`, inaktive Panes gedimmt) → fallen senkrecht in ihren Spalten auf einen Haufen (Platz k von unten = k-unterste Zelle der Spalte, untere lösen sich nie später → nichts fällt durch), Leisten/Trennlinien blenden aus; liegt alles, nach `MELT_PAUSE` Ausbruch (`Melt::toss`): neuer Haufen = alte Spaltenhöhen gespiegelt und/oder zyklisch verschoben, Plätze zufällig verteilt, jedes Zeichen springt ballistisch exakt auf seinen Platz (Flugzeit so, dass der Scheitel im Bild bleibt; obere springen zuerst, in einer Spalte landet die untere zuerst), dann wieder Pause usw. – `frame()` ist beim Zerfall immer `Some` (nur ohne Zeichen `None`). Sternenfeld im DOS-Stil: 1–2 Bildpunkte (× Zellhöhe/16), drei Helligkeitsstufen, keine Leuchtspur. Aufwachen: Rückflug (ease-out), Matrix/Sterne blenden aus. Matrix 30 Hz, sonst 60 Hz (`animate` liefert jetzt den nächsten Bildzeitpunkt). Größenänderung baut ihn neu auf. Matrix nutzt Halbbreiten-Katakana, wenn `FontAtlas::has_glyph`. **Prefpane-Reiter „Bildschirmschoner“** (`PickerTab::Saver`, `SaverChoice`): ↑↓ Art, +/− (auch `=`) Wartezeit in Stufen `TIMEOUT_STEPS` (0 = aus … 120 min; Zwischenwerte aus der Config rasten auf die nächste Stufe), Leertaste = Vorschau (startet den Schoner über dem offenen Prefpane; die weckende Taste wird verschluckt, das Prefpane bleibt). Live übernommen, Enter speichert mit `persist::save_in_section` in `[screensaver]` (Sektion/Schlüssel werden bei Bedarf angelegt, Kommentar hinter dem Wert bleibt in seiner Spalte), Esc setzt zurück.

- **Nibbles** (`nibbles.rs` + `nibbles/stages.rs`, 13.12.2026, Spiellogik unit-getestet): verstecktes Spiel aus Fasttracker II, Regeln nach ft2-clone `ft2_nibbles.c`, aber fest **ein Spieler, Wrap und Grid, kein Surround** (Feld 51 × 23, Tempo 12/8/6/4 Bilder à 70 Hz, erster Schritt immer im Pro-Tempo, 8 Richtungen gepuffert, Zahlen 1–9 nur auf Blöcken mit freiem Block darunter, Fressen: `Zahl × 999 × (Level+1)` und Wachstum um `Länge/2`, −17 je Schritt, 5 Leben, Level-Bonus samt int16-Überlauf, Highscore „You've probably cheated!“ auf Platz 1; Cheats mit Shift+Ctrl+Alt: `skip` im Spiel, `triton` ohne Spiel = unendliche Leben). Tempo per `[nibbles] speed` in der config.toml (`novice` Standard, `average`, `pro`, `triton`), im Spiel nicht sichtbar. Level und Logo per Skript aus `nibblesStages.bmp`/`nibblesLogo.bmp` von ft2-clone in ASCII umgesetzt (BSD-3-Clause → `LICENSE.ft2-clone`, auch im Debian-Paket). **Start:** Konami-Code (↑↑↓↓←→←→BA) im Prefpane – `App::konami` merkt sich die letzten 10 Tasten (ohne Wiederholungen) vor `picker_key`; passt der Code, wird das Prefpane wie mit Esc zurückgesetzt. **Wie eine Pane oben:** kein Knoten im Split-Baum (der kennt nur Terminals), sondern ein Streifen des Fensters über allen Tabs – `WindowState::nibbles_rect` (Rand + Statuszeile + 23 Blöcke; Blöcke quadratisch, Kante = Zellbreite der Schrift – die Ziffer wird per `FontAtlas::rasterize_scaled` auf 70 % gerastert und mit ihrer Tinte mittig über den Block gelegt (Pixel per `tint`, damit CPU und GPU gleich zeichnen); zu schmal → nur die Hinweiszeile; den Panes bleiben ≥ 4 Zeilen), `content_area` liegt darunter (Trennlinie `DIVIDER`), Öffnen/Schließen ruft `relayout`. Fokus `nibbles_focused`: Klick in den Streifen bzw. Ctrl+Shift+K aus der obersten Pane → Nibbles; Ctrl+Shift+J, Klick in eine Pane → zurück. Unfokussiert wird gedimmt wie eine inaktive Pane (`INACTIVE_DIM`), mit Fokus ist keine Terminal-Pane aktiv. `App::nibbles_input` (nach `screensaver_input`): mit Fokus gehen Tasten ans Spiel, Tastenkürzel laufen normal weiter, `close_pane` schließt Nibbles; Prefpane oder Copy-Mode offen → Tasten an sie, das Spiel pausiert. Spielfeld und Statuszeile mittig, rechts neben dem Spielfeld das Logo „FT Nibbles“ (oben bündig, ganzzahlig skaliert auf höchstens die halbe Spielfeldhöhe, entfällt ohne Platz; Schrift in Vordergrundfarbe, Schatten abgeschwächt, Hintergrund transparent). Ohne Knöpfe und Dialoge: `p` spielen/pausieren/weiter, `r` nach einem Tod: Runde neu bzw. nach Game Over neues Spiel, `h` Highscores, Esc schließt; Meldungen und Namenseingabe in der Statuszeile (links Level, Punkte hex, Leben). Farben: Hintergrund und Vordergrund des Schemas, Mauern als Abstufungen (FT2-Palettenwerte → Deckkraft), Wurm voll, Gitter schwach. Fokusverlust pausiert. Takt über `animate` (`tick`/`frame`). Highscores in `~/.config/rterm2/nibbles.toml` (Original-Tabelle als Standard). Nur ein laufendes Spiel hält den Bildschirmschoner ab.

## Tastenkürzel (Linux und macOS gleich, alles über `[keybindings]` änderbar)
| Aktion | rTerm2 | Config-Name |
|---|---|---|
| Neues Fenster / Tab | Ctrl+Shift+N / Ctrl+Shift+T | `new_window`, `new_tab` |
| Tab wechseln | Ctrl+PageUp/Down, Ctrl+(Shift+)Tab, Alt+1…9 (nicht auf dem Mac) | `next_tab`, `prev_tab`, `select_tab_N` |
| Teilen rechts / unten | Ctrl+Shift+D / Ctrl+Shift+E | `split_right`, `split_down` |
| Pane schließen | Ctrl+Shift+W | `close_pane` |
| Pane wechseln | Ctrl+Shift+H/J/K/L, Alt(Gr)+Pfeile | `focus_*` |
| Trennlinie / Zoom | Ctrl+Shift+Pfeile / Ctrl+Shift+Enter | `resize_*`, `toggle_zoom` |
| Kopieren / Einfügen | Ctrl+Shift+C / V | `copy`, `paste` |
| Schrift | Ctrl++ / Ctrl+− / Ctrl+0 | `font_*` |
| Farbschema | Ctrl+Shift+P | `theme_picker` |
| CRT-Filter | Ctrl+Shift+R | `toggle_crt` |
| Tipp-Effekte | Ctrl+Shift+X | `toggle_effects` |
| Bildschirmschoner | Ctrl+Shift+S | `screensaver` |
| Suche / Copy-Mode | Ctrl+Shift+F / Ctrl+Shift+Space | `search`, `copy_mode` |
| Link öffnen (`.md` → mdv-Pane) | Ctrl+Klick (Mac auch ⌘+Klick), Copy-Mode `o` | – |

## Fahrplan
1–6 Grundgerüst, Splits, Tabs, Maus, Farbschemas, GPU ✅ · 7a Suche/Copy-Mode/Kürzel/Tab-Titel ✅ · 8 Veröffentlichung ✅ · 9 macOS ✅ (arm64, lokal gebaut)
10. **iTerm2-Funktionen** – klickbare Links ✅ · CRT-Filter ✅ · OSC 52 ✅ · Markdown-Viewer `mdv` ✅ (GUI-Test offen)
11. **7b** Bold/Italic, Schrift-Fallback (Emoji/CJK), Auto-Scroll beim Markieren – offen
12. **Feinschliff** – Ligaturen, Damage-Tracking, Konfig-Reload, Tabs per Drag & Drop, wgpu-Update (Warnung `block`).

## Markdown-Viewer `mdv` (08.12.2026)
Variante „Befehl im Terminal“ wie glow/mdcat. Entscheidungen des Nutzers: eigenes Binary **`mdv`** (Name bleibt, trotz gleichnamigem Python-Paket), Ctrl+Klick öffnet in **neuer Pane rechts**, Pager **`less -R`**.
- **Aufbau:** Cargo-Workspace (`members`/`default-members = [".", "mdv"]`, eine `Cargo.lock`), rterm2 mit `default-run = "rterm2"`. Crate `mdv/` hängt nicht von rterm2 ab und umgekehrt – rterm2 startet nur das Programm. Abhängigkeiten: `pulldown-cmark` 0.13 (ohne Default-Features), `unicode-width`, `libc`. `cargo build --release -p mdv` geht ohne Grafik-Bibliotheken. Version in `mdv/Cargo.toml` läuft mit (`make tag`, CI-Prüfung).
- **Module** (alle unit-getestet): `main.rs` (CLI, Breite, Ein-/Ausgabe, `BrokenPipe` = ok), `render.rs` (Ereignisse → Zeilen; Container-Stapel `Quote`/`Item` liefert die Präfixe; lockere vs. enge Listen per Vorausschau `scan_list`), `wrap.rs` (Umbruch nach Anzeigebreite, Wörter über Spans hinweg, `chunks` für Code), `table.rs` (Spaltenbreiten: breiteste zuerst schmaler, danach auf tatsächliche Breite), `style.rs` (Spans, SGR, OSC 8 mit `id=`, `sanitize`).
- **CLI:** `mdv [DATEI…]` (ohne/`-` → stdin), `-w N`, `--max-width N` (Fließtext, Standard 100, 0 = aus), `--color always|never|auto` (Standard `always`, auch in Pipes), `--no-links`, `NO_COLOR`. Breite: `-w` › `TIOCGWINSZ` auf stdout/stderr/stdin/`/dev/tty` › `$COLUMNS` › 80. Exit 1 bei Lesefehler, 2 bei falschen Optionen.
- **Ausgabe:** nur 16 ANSI-Farben (Schema gilt). H1 fett+unterstrichen Magenta, H2 Blau, H3 Cyan · Listen `•◦▪` (Cyan), Nummern rechtsbündig, Aufgaben `☐`/`☑` statt Punkt · Zitate `│`, GitHub-Hinweise (`[!NOTE]` …) farbig mit Titel · Code im Rahmen `╭─ lang ─╮`, Tabs → 4, zu lange Zeilen mit `↪` · Tabellen mit Rahmen und Ausrichtung · Bilder `▣ Alt` (kein Emoji – Breite in Terminals uneinheitlich) · Fußnoten `[n]` · HTML gedimmt, reine Kommentare und Front-Matter weg, `<br>` = Umbruch.
- **Links:** `http(s)`, `ftp`, `file`, `mailto` → OSC 8; relative Pfade → `file://` relativ zur Datei (Anker/Query abgeschnitten, `.`/`..` aufgelöst) → in rTerm2 Ctrl+Klick von `.md` zu `.md`; Anker und andere Schemata (z. B. `javascript:`) → nur Text. Ohne Links/Farben: URL in Klammern.
- **Sicherheit:** Steuerzeichen (C0 außer Tab/LF, DEL, C1, also ESC) aus allem Text entfernt; URLs nur als druckbares ASCII (Rest prozent-kodiert).
- **rterm2-Anbindung:** `pane::Command { program, args }` statt Shell-String (`Command::parse` für `shell =` aus der Config). `app.rs::open_link` (Ctrl+Klick und Copy-Mode `o`): `Target::Path` mit Endung `md/markdown/mdown/mkd/mkdn` + `[links] markdown_viewer` (Standard an) → `split_pane(Right, viewer_command)`, sonst `links::open`. `markdown.rs`: `find_mdv` (neben `current_exe()`, dann `PATH`; fehlt → Rückfall aufs alte Öffnen + Warnung), `viewer_command` = `/bin/sh -c '"$1" -- "$2" | less -R -+F' mdv MDV DATEI` (Pfade als Argumente; `-+F` hebt ein `F` aus `$LESS` auf, sonst ginge die Pane bei kurzen Dateien sofort zu). `Tab::split_rect` liefert die exakte Größe der neuen Pane vor dem Start (gilt jetzt für alle Splits). `q` → less endet → `UserEvent::Exit` → Pane zu.
- **Pakete:** Makefile baut/testet/installiert mit `--workspace`, `install`/`uninstall` mit `mdv`, `app` legt `mdv` nach `Contents/MacOS/`; Debian-Asset `usr/bin/mdv`, `less` in `recommends`; CI `--workspace`.
- **Grenzen:** kein Neu-Umbruch bei Größenänderung (Pane neu öffnen), kein Live-Reload, keine Grafik-Bilder, kein Syntax-Highlighting (später `syntect` möglich). OSC 8 in less ab 566 (bookworm 590), sonst `--no-links`.
- **Getestet:** `cargo test --workspace` (rterm2 44, mdv 25), clippy/fmt für die neuen Teile sauber. GUI (Ctrl+Klick → Pane) muss der Nutzer prüfen.

## Später / Ideen
- Nahtlose Navigation zwischen vim-Splits und rTerm2-Panes (wie vim-tmux-navigator).
- Eigenes Icon; macOS-Notarisierung, optional Menüleiste/⌘Q.
- Copy-Mode-Tasten konfigurierbar; Link-Öffnen per einfachem Klick als Option.
- Tab-Titel mit Verzeichnis/Format.
- Weitere Paketformate (rpm, AUR, Flatpak, Homebrew-Cask).
- Referenz: iTerm2-Quellcode (`github.com/gnachman/iTerm2`).
