# rTerm2

[English](README.md) · **Deutsch**

Terminal-Emulator für Linux (X11 und Wayland) und macOS in Rust, inspiriert von iTerm2: Tabs, Split Panes, iTerm2-Farbschemas und GPU-Rendering – komplett per Tastatur bedienbar. Den Terminal-Kern (VT100/xterm) liefert [`alacritty_terminal`](https://github.com/alacritty/alacritty).

![rterm2 mit drei Split Panes (vim, bash, cmatrix), zwei Tabs und geöffnetem Prefpane](docs/screenshot.png)

## Funktionen

- **Fenster, Tabs und Split Panes** per Tastenkürzel, angelehnt an iTerm2
- **Pane-Wechsel per Tastatur** (Ctrl+Shift+H/J/K/L), Pane maximieren, Trennlinien verschieben
- **Prefpane** (Ctrl+Shift+P) mit Live-Vorschau: Farbschema, Mauszeiger, Textcursor und Bildschirmschoner
- **Farbschemas:** 12 eingebaute, beliebige `.itermcolors`-Dateien
- **Retro-Mauszeiger:** C64, MS-DOS, Amiga Workbench 1.3/3.1, Atari ST, Classic Mac OS, OS/2 Warp
- **Textcursor:** Block, Balken, Unterstrich oder retro (C64, MS-DOS, AmigaShell, Atari ST, Classic Mac, Apple IIe, ZX Spectrum) – ruhig, blinkend, weich pulsierend oder im Originaltakt
- **GPU-Rendering** mit wgpu (Linux: Vulkan/OpenGL, macOS: Metal), CPU als Rückfall
- **Suche im Verlauf** und **Copy-Mode** (vim-artig) – Text markieren und kopieren ohne Maus
- **CRT-Filter** (Ctrl+Shift+R): gewölbtes Glas, Scanlines, Leuchten – wie ein alter Röhrenmonitor, ein- und ausgeschaltet wie ein alter Fernseher
- **Tipp-Effekte** (Ctrl+Shift+X) nach dem Vorbild von [TEXTREME](https://github.com/cis-ash/TEXTREME): Wackeln, Farbblitz, Funken, Laser bei Enter, gelöschte Zeichen fliegen weg – beim Einschalten läuft eine La-Ola-Welle durch den Text
- **Bildschirmschoner** (Ctrl+Shift+S oder nach 10 Minuten ohne Eingabe): der Text zerbröselt und türmt sich unten auf, Matrix-Regen oder ein Sternenfeld
- **Klickbare Links** wie in iTerm2: URLs, Dateipfade und OSC-8-Hyperlinks – Ctrl+Klick oder im Copy-Mode
- **Markdown-Viewer `mdv`:** Ctrl+Klick auf eine `.md`-Datei zeigt sie gerendert in einer neuen Pane – oder `mdv README.md` in jedem Terminal
- **Zwischenablage per OSC 52:** Kopieren in tmux, vim oder über SSH landet in der lokalen Zwischenablage (Linux und macOS)
- **Eigene Tastenkürzel** in der `config.toml`
- **Tab-Titel** zeigen das laufende Programm der aktiven Pane (`zsh`, `nvim`, `htop` …)
- Maus optional: markieren, PRIMARY-Auswahl, Mausmodus für mc/htop/vim, Trennlinien ziehen
- … und wer den richtigen Code kennt, findet im Prefpane ein kleines Spiel aus einem alten Tracker

## Debian-Paket

Fertige Pakete für **amd64** und **arm64** gibt es unter [Releases](../../releases) (gebaut auf Debian 12, laufen auch auf Debian 13 und aktuellen Ubuntu-Versionen):

```sh
sudo apt install ./rterm2_*_amd64.deb      # arm64: ./rterm2_*_arm64.deb
```

Selbst bauen: `cargo install cargo-deb`, dann `make deb` → `target/debian/`.

## macOS

Unter [Releases](../../releases) liegt `rTerm2-<version>-macos-arm64.zip` (Apple Silicon, ab macOS 11). Entpacken und `rTerm2.app` in den Ordner *Programme* ziehen.

Die App ist nicht von Apple notarisiert, deshalb blockiert Gatekeeper den ersten Start. Entweder Rechtsklick auf die App → *Öffnen* → *Öffnen*, oder einmalig die Quarantäne-Markierung entfernen:

```sh
xattr -dr com.apple.quarantine /Applications/rTerm2.app
```

Selbst bauen: `make bundle` → `target/rTerm2.app`, oder `make install-app` → `~/Applications`.

Unterschiede zu Linux:
- **Gleiche Tastenkürzel** wie unter Linux (Ctrl+Shift+…, nicht ⌘). Option + Zeichentaste tippt wie auf jedem Mac das Sonderzeichen (`~ | [ ] { } ≠ …`). Deshalb wechseln Alt+1 … Alt+9 auf dem Mac keine Tabs – dafür Ctrl+Tab / Ctrl+Shift+Tab, oder in der Config z. B. `select_tab_1 = "ctrl+1"` belegen. Option + Pfeiltasten wechseln weiterhin die Pane. Tottasten funktionieren wie gewohnt (Option+N, dann Leertaste → `~`).
- **Beenden** über das Schließen der letzten Pane bzw. des letzten Fensters (Ctrl+Shift+W, `exit`, roter Knopf); ⌘Q tut nichts.
- **Keine PRIMARY-Auswahl:** Markieren kopiert nicht automatisch; Mittelklick fügt die Zwischenablage ein.
- **Config** liegt wie unter Linux in `~/.config/rterm2/config.toml`. Standardschrift: Menlo.

## Bauen & installieren mit make

```sh
make              # Release-Build
make install      # rterm2 + mdv nach ~/.local/bin, Startmenü-Eintrag (systemweit: sudo make install PREFIX=/usr/local)
make config       # Config-Vorlage nach ~/.config/rterm2/config.toml (überschreibt nichts)
make uninstall    # wieder entfernen, die eigene Config bleibt
make help         # alle Ziele: run, test, check, fmt, clippy, deb, bundle, clean …
```

`~/.local/bin` muss in `PATH` stehen, damit das Startmenü rterm2 findet – `make install` weist darauf hin. Für Pakete: `make install DESTDIR=/tmp/pkg PREFIX=/usr`.

## Bauen & starten mit cargo

```sh
cargo run --release
RUST_LOG=info cargo run           # mit Log-Ausgabe
RUST_LOG=rterm2=debug cargo run   # zeigt jede Taste samt Modifikatoren
```

Benötigt: aktuelles Rust (stable, über [rustup](https://rustup.rs)). Unter Linux findet `fc-match` (fontconfig) die Schrift, unter macOS wird Menlo genutzt. Alternativ `[font] path` setzen.

Ohne make installieren:

```sh
cargo install --path .                                                     # Programm nach ~/.cargo/bin/rterm2
cargo install --path mdv                                                   # Markdown-Viewer ~/.cargo/bin/mdv
install -Dm644 rterm2.desktop ~/.local/share/applications/rterm2.desktop   # Eintrag im Startmenü
```

## Konfiguration

Eine vollständige Vorlage mit allen Einstellungen und ihren Standardwerten liegt in `config.example.toml`:

```sh
mkdir -p ~/.config/rterm2 && cp config.example.toml ~/.config/rterm2/config.toml
```

Kurzfassung von `~/.config/rterm2/config.toml`:

```toml
theme = "Dracula"   # Name (eingebaut oder aus ~/.config/rterm2/themes/) oder Pfad zu einer .itermcolors-Datei
shell = "/usr/bin/zsh -l"
padding = 6
renderer = "auto"   # "auto" (GPU, sonst CPU), "gpu" oder "cpu"
decorations = "full" # "minimal": schmale Titelleiste und Rahmen in Schemafarben; "none": ohne beides
pointer = "c64"     # Retro-Mauszeiger: "c64", "dos", "amiga" (WB 1.3), "amiga3", "atari", "mac", "os2" oder "system"
cursor_style = "block" # Textcursor: "block", "beam", "underline" oder retro: "c64", "dos", "amiga", "atari", "mac", "apple2", "spectrum"
cursor_blink = "auto"  # "auto" (wie im Original), "off", "blink" (an/aus) oder "fade" (weiches Pulsieren)

[font]
path = "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf"
size = 14.0
```

**Schlanke Titelleiste:** `decorations = "minimal"` ersetzt Titelleiste und Rahmen des Fenstermanagers durch eigene: 1-px-Rahmen und eine schmale Titelleiste in den Farben des Schemas. Ab zwei Tabs ist die Tab-Leiste zugleich die Titelleiste. Ziehen verschiebt das Fenster, Doppelklick maximiert, Rechtsklick öffnet das Fenstermenü (wo die Plattform das kann), an den Kanten ändert man die Größe. Rechts: Minimieren, Maximieren, Schließen.

**Ohne Titelleiste:** `decorations = "none"` entfernt Titelleiste und Fensterrahmen (X11, Wayland und macOS; gilt nach einem Neustart). Verschieben und Größe ändern dann über den Fenstermanager – in GNOME: Super + Ziehen verschiebt, Super + Mittelklick-Ziehen oder Alt+F8 ändert die Größe, Super+↑ maximiert, Super+←/→ legt das Fenster an den Rand.

## Tastenkürzel

| Aktion | rterm2 | iTerm2 |
|---|---|---|
| Neues Fenster | Ctrl+Shift+N | ⌘N |
| Neuer Tab | Ctrl+Shift+T | ⌘T |
| Nächster / vorheriger Tab | Ctrl+PageDown / Ctrl+PageUp, Ctrl+Tab / Ctrl+Shift+Tab | ⌘⇧] / ⌘⇧[ |
| Tab 1–9 wählen | Alt+1 … Alt+9 oder Klick auf den Tab | ⌘1 … ⌘9 |
| Tab schließen | Mittelklick auf den Tab | |
| Vertikal teilen (neue Pane rechts) | Ctrl+Shift+D | ⌘D |
| Horizontal teilen (neue Pane unten) | Ctrl+Shift+E | ⇧⌘D |
| Pane schließen (letzte Pane schließt Tab bzw. Fenster) | Ctrl+Shift+W | ⌘W |
| Pane wechseln | Ctrl+Shift+H/J/K/L (links/unten/oben/rechts), Alt+Pfeiltasten, Ctrl+Alt+Pfeiltasten (auch mit AltGr) oder Klick | ⌥⌘ Pfeile |
| Trennlinie verschieben | Ctrl+Shift+Pfeiltasten | ⌃⌘ Pfeile |
| Pane maximieren / zurück | Ctrl+Shift+Enter | ⇧⌘↩ |
| Zurückscrollen | Shift+PageUp/PageDown, Mausrad | |
| Kopieren / Einfügen | Ctrl+Shift+C / Ctrl+Shift+V | ⌘C / ⌘V |
| Prefpane: Farbschema, Mauszeiger, Textcursor, Bildschirmschoner | Ctrl+Shift+P | ⌘, |
| CRT-Filter an / aus | Ctrl+Shift+R | |
| Tipp-Effekte an / aus | Ctrl+Shift+X | |
| Bildschirmschoner | Ctrl+Shift+S | |
| Im Verlauf suchen | Ctrl+Shift+F | ⌘F |
| Copy-Mode | Ctrl+Shift+Space | ⇧⌘C |
| Link öffnen | Ctrl+Klick (macOS: auch ⌘+Klick), im Copy-Mode **o** | ⌘+Klick |
| Schrift größer / kleiner / zurücksetzen | Ctrl++ (bzw. Ctrl+=) / Ctrl+- / Ctrl+0 | ⌘+ / ⌘- / ⌘0 |

## Suchen und Kopieren per Tastatur (Copy-Mode)

**Ctrl+Shift+F** sucht im Verlauf (nach oben), **Ctrl+Shift+Space** startet den Copy-Mode ohne Suche. Unten in der Pane erscheint eine Statuszeile mit den wichtigsten Tasten – oben, solange der Cursor unten steht.

| Taste | Wirkung |
|---|---|
| h j k l / Pfeiltasten | Cursor bewegen |
| w b e (W B E) | Wort vor / zurück / Wortende (ganze WÖRTER) |
| 0 ^ $ | Zeilenanfang / erstes Zeichen / Zeilenende |
| gg / G | ganz nach oben / unten |
| H M L | oben / Mitte / unten im sichtbaren Bereich |
| Ctrl+U / Ctrl+D, Ctrl+B / Ctrl+F, PageUp / PageDown | halbe / ganze Seite |
| { } / % | Absatz hoch / runter, passende Klammer |
| v / V / Ctrl+V | Markieren: Zeichen / Zeilen / Block (nochmal = aufheben) |
| y oder Enter | Markierung kopieren (Zwischenablage + PRIMARY) und beenden |
| / bzw. ? | suchen nach unten bzw. oben – wörtlich; nur Kleinbuchstaben = Groß/Klein egal |
| Enter / Esc (in der Suche) | Treffer übernehmen / zurück zur Startposition |
| n / N | nächster / vorheriger Treffer |
| Tab / Shift+Tab | zum nächsten / vorigen Link im sichtbaren Bereich |
| o, oder Enter ohne Markierung | Link unter dem Cursor öffnen und beenden |
| Esc | Markierung aufheben, beim zweiten Mal beenden (auch q, Ctrl+C) |

Alle Treffer im sichtbaren Bereich sind gelb, der aktuelle orange hinterlegt. Ein Mausklick beendet den Copy-Mode.

## Eigene Tastenkürzel

In `config.toml` ersetzt ein Eintrag unter `[keybindings]` **alle** Standard-Kürzel der Aktion. Soll ein Standard-Kürzel bleiben, muss es mit in der Liste stehen:

```toml
[keybindings]
split_right = ["ctrl+shift+d", "super+d"]     # Standard behalten + zusätzliches Kürzel
focus_left  = ["ctrl+shift+h", "alt+left"]    # mehrere Kürzel
close_pane  = "none"                          # Aktion abschalten
```

Modifikatoren: `ctrl`, `shift`, `alt`, `altgr`, `super`. Tasten: Buchstaben/Ziffern/Zeichen, `plus`, `minus`, `equal`, `enter`, `tab`, `space`, `escape`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, `left`, `right`, `up`, `down`, `f1`–`f12`. Ist ein Kürzel schon einer anderen Aktion zugeordnet, gewinnt der Config-Eintrag. Fehler (unbekannte Aktion/Taste) werden beim Start gemeldet.

Aktionen: `new_window`, `new_tab`, `next_tab`, `prev_tab`, `select_tab_1` … `select_tab_9`, `split_right`, `split_down`, `close_pane`, `toggle_zoom`, `focus_left/right/up/down`, `resize_left/right/up/down`, `scroll_page_up`, `scroll_page_down`, `copy`, `paste`, `font_bigger`, `font_smaller`, `font_reset`, `theme_picker`, `toggle_crt`, `toggle_effects`, `screensaver`, `search`, `copy_mode`.

Welche Taste rterm2 wie sieht: `RUST_LOG=rterm2=debug rterm2`.

## Prefpane

**Ctrl+Shift+P** öffnet das Prefpane – komplett per Tastatur, jede Änderung ist **sofort live** zu sehen. Es hat vier Reiter:

| Reiter | Was | Gespeichert als |
|---|---|---|
| **Farbschema** | Farbschema, mit Farbmustern | `theme = "…"` |
| **Mauszeiger** | [Mauszeiger](#mauszeiger), mit Vorschau der Zeiger | `pointer = "…"` |
| **Textcursor** | [Textcursor](#textcursor), mit Beispiel-Prompt | `cursor_style = "…"`, `cursor_blink = "…"` |
| **Bildschirmschoner** | [Bildschirmschoner](#bildschirmschoner): Art und Wartezeit | `[screensaver] style = "…"`, `timeout = …` |

- **Tab** / **Shift+Tab** (oder →/←): nächster / vorheriger Reiter
- ↑/↓ (oder Ctrl+J/K, Ctrl+N/P), PageUp/PageDown, Home/End: wählen
- Farbschemas: tippen filtert (unscharf, „tn“ findet „Tokyo Night“), Backspace löscht
- Textcursor: die **Leertaste** schaltet das Blinken weiter (oben rechts angezeigt): wie im Original → ruhig → blinkt → pulsiert. Ein anderer Cursor blinkt wieder wie im Original.
- Bildschirmschoner: **+** / **−** ändert die Wartezeit (oben rechts angezeigt): aus, 1, 2, 3, 5, 10, 15, 20, 30, 45, 60, 90, 120 Minuten. Die **Leertaste** zeigt den gewählten Bildschirmschoner zur Probe – eine beliebige Taste beendet die Vorschau, das Prefpane bleibt offen.
- **Enter** übernimmt alles und speichert die Änderungen in der `config.toml` (Kommentare und Rest bleiben erhalten)
- **Esc** setzt alle Reiter auf den Stand beim Öffnen zurück

Das Zeichen ● markiert die Einstellung beim Öffnen des Prefpanes.

## Farbschemas

Wählbar im [Prefpane](#prefpane) (Ctrl+Shift+P) oder mit `theme = "…"` in der `config.toml`.

Eingebaut: iTerm2 Default, iTerm2 Light, Solarized Dark/Light, Dracula, Gruvbox Dark, Nord, One Dark, Tokyo Night, Catppuccin Mocha, dazu für den CRT-Filter die einfarbigen Green Phosphor und Amber Phosphor.

Eigene Schemas: jede `.itermcolors`-Datei in `~/.config/rterm2/themes/` erscheint unter ihrem Dateinamen in der Liste (gleicher Name ersetzt ein eingebautes Schema). Über 450 fertige Schemas gibt es unter https://iterm2colorschemes.com (Ordner `schemes/`):

```sh
mkdir -p ~/.config/rterm2/themes
git clone --depth 1 https://github.com/mbadolato/iTerm2-Color-Schemes /tmp/itcs
cp /tmp/itcs/schemes/*.itermcolors ~/.config/rterm2/themes/
```

Unterstützte Einträge: Ansi 0–15, Foreground, Background, Cursor, Cursor Text, Selection, Selected Text.

## Mauszeiger

rterm2 ersetzt den Mauszeiger durch einen klassischer Systeme – Pixel für Pixel nach den Originalen gezeichnet, mit Hand über Links und I-Balken über Text, wo das Original sie hatte. Wählbar im [Prefpane](#prefpane) oder in der `config.toml`:

```toml
pointer = "c64"   # "c64", "dos", "amiga", "amiga3", "atari", "mac", "os2" oder "system"
```

![Die Retro-Mauszeiger: Pfeil, I-Balken und Hand je System](docs/pointers.png)

| `pointer` | System | Hinweise |
|---|---|---|
| `c64` (Standard) | Commodore 64 | Schwarz und C64-Hellblau: Pfeil, I-Balken, Hand |
| `dos` | MS-DOS | der Block des DOS-Textmodus, eine Zelle groß: über Text die invertierte Zelle unter der Maus, die Zeichen für Zeichen und Zeile für Zeile springt |
| `amiga` | Amiga Workbench 1.3 | der rote Zeiger von Kickstart 1.3, überall |
| `amiga3` | Amiga Workbench 2.x/3.x | derselbe Zeiger in Schwarz, Weiß und Grau |
| `atari` | Atari ST | GEM-Mausformen: Pfeil, I-Balken, zeigende Hand |
| `mac` | Classic Mac OS | QuickDraw-Pfeil und -I-Beam, HyperCard-Hand |
| `os2` | OS/2 Warp | weißer Pfeil und I-Beam |
| `system` | – | die normalen Zeiger des Desktops |

C64 und Amiga haben grobe Pixel wie ihre niedrig auflösenden Originale, Atari ST, Mac und OS/2 feine. Schwarze I-Balken bekommen einen schmalen weißen Rand, damit sie auf dunklem Hintergrund sichtbar bleiben (die Originale haben dort invertiert). An Fensterkanten und Trennlinien erscheinen immer die Größen-Zeiger des Systems.

## Textcursor

Den Textcursor gibt es in den Grundformen oder im Stil klassischer Systeme – jeder Retro-Cursor blinkt im Takt seines Originals. Wählbar im [Prefpane](#prefpane) oder in der `config.toml`:

```toml
cursor_style = "block"  # "block", "beam", "underline", "c64", "dos", "amiga", "atari", "mac", "apple2", "spectrum"
cursor_blink = "auto"   # "auto" (wie im Original), "off", "blink" oder "fade"
```

![Alle Textcursor, blinkend im Originaltakt](docs/text-cursors.gif)

| `cursor_style` | Aussehen | Blinkt (`auto`) |
|---|---|---|
| `block` (Standard), `beam`, `underline` | Block, Balken `\|`, Unterstrich `_` in der Cursorfarbe des Schemas | ruhig |
| `c64` | inverser Block in Textfarbe | alle 333 ms |
| `dos` | dicker Unterstrich (VGA-Textmodus) | alle 229 ms |
| `amiga` | oranger Block der AmigaShell 1.3 | ruhig |
| `atari` | inverser Block (TOS/VT52) | alle 400 ms |
| `mac` | dünner Caret von 1 Pixel | alle 533 ms |
| `apple2` | Schachbrett des Apple IIe | alle 266 ms |
| `spectrum` | blinkendes inverses „L“ auf leerer Zelle, sonst blinkt das Zeichen | alle 320 ms |

`cursor_blink`: `auto` (Standard) blinkt wie im Original – Grundformen und AmigaShell-Cursor bleiben ruhig; `off` blinkt nie; `blink` blinkt an/aus (Retro-Cursor im Originaltakt, sonst alle 530 ms wie iTerm2); `fade` pulsiert weich. Beim Tippen bleibt der Cursor sichtbar; er blinkt nur in der aktiven Pane des Fensters mit Fokus. Programme wie vim oder zsh im vi-Modus können die Form weiterhin umschalten (z. B. Balken im Einfügemodus) – dann wird die gewünschte Grundform gezeichnet.

## CRT-Filter

**Ctrl+Shift+R** macht aus dem Fenster einen alten Röhrenmonitor: gewölbtes Glas, Scanlines, ein weicher Schein um helle Schrift, Farbsäume zum Rand hin und dunklere Ecken. Mausklicks treffen weiterhin die Zelle, die man unter dem Zeiger sieht. Dazu passen die eingebauten Schemas *Green Phosphor* und *Amber Phosphor*.

Ein- und Ausschalten sieht aus wie bei einem alten Fernseher: Beim Einschalten zieht sich ein Lichtpunkt zu einer hellen Linie, die zum Bild aufklappt, und das Weiß verglimmt; beim Ausschalten wird das Bild heller, klappt zur Linie und dann zum Punkt zusammen, der langsam verglimmt – danach blendet das normale Bild aus dem Schwarz auf, ohne harten Wechsel.

```toml
[crt]
enabled = false     # beim Start eingeschaltet
curvature = 0.06    # Wölbung: 0 = flach, 0.15 = stark
scanlines = 0.35    # 0 … 1
glow = 0.3          # Nachleuchten, 0 … 1
```

Der Filter braucht den GPU-Renderer; mit `renderer = "cpu"` hat er keine Wirkung.

## Tipp-Effekte

**Ctrl+Shift+X** macht Tippen wuchtig wie im Editor [TEXTREME](https://github.com/cis-ash/TEXTREME): Der Inhalt wackelt, der Hintergrund der Pane blitzt, am Cursor sprühen Funken (Explosion bei `.`, Striche bei `-`, Fontäne bei `!`, Ring bei `?`, Konfetti beim Einfügen), Enter feuert einen orangen Laser über die Zeile und Backspace schleudert das gelöschte Zeichen weg. Beim Einschalten läuft eine La-Ola-Welle durch alle Zeichen des Fensters – eins nach dem anderen springt hoch, an der Wellenfront sprühen Funken; beim Ausschalten sacken die Zeichen ab, federn einmal zurück und kommen zur Ruhe, dazu rieselt etwas grauer Staub. Rein optisch – an das Programm geht nichts anderes. Funktioniert mit GPU- und CPU-Renderer, auch zusammen mit dem CRT-Filter.

```toml
[effects]
enabled = false     # beim Start eingeschaltet
shake = 1.0         # 0 = aus, 1 = normal, bis 3
flash = 0.5         # Farbblitz im Hintergrund
particles = 1.0     # Funken, Explosionen, Laser
letters = true      # Backspace schleudert das Zeichen weg
```

## Bildschirmschoner

Nach 10 Minuten ohne Tastatur- oder Mauseingabe – Ausgaben der Programme zählen nicht, er startet also auch während eines laufenden Builds – oder sofort mit **Ctrl+Shift+S** deckt ein Bildschirmschoner alle rTerm2-Fenster ab:

- **Zerfall** (`melt`): der Text zerbröselt Zeichen für Zeichen und türmt sich unten im Fenster auf; liegt alles, bricht der Haufen aus: die Zeichen springen in hohem Bogen durchs Fenster und türmen sich zu einem neuen Haufen auf – immer wieder. Beim Aufwachen fliegt alles an seinen Platz zurück.
- **Matrix** (`matrix`): fallende Zeichenkolonnen im Grün des Farbschemas (Halbbreiten-Katakana, wenn die Schrift sie hat).
- **Sternenfeld** (`starfield`): Flug durch den Weltraum wie beim alten DOS-/Windows-Bildschirmschoner – feine Punkte ohne Leuchtspur.

Jede Taste, ein Klick, das Mausrad oder eine deutliche Mausbewegung beendet ihn – die Taste geht nicht an das Programm. Funktioniert mit GPU- und CPU-Renderer, auch zusammen mit dem CRT-Filter.

```toml
[screensaver]
timeout = 10        # Minuten ohne Eingabe, 0 = nur per Ctrl+Shift+S
style = "random"    # "random" (jedes Mal ein anderer), "melt", "matrix", "starfield"
```

Beides ist auch im [Prefpane](#prefpane) wählbar (Reiter „Bildschirmschoner“), mit Vorschau.

## Zwischenablage aus Programmen (OSC 52)

Programme im Terminal können mit der Escape-Sequenz OSC 52 in die Zwischenablage schreiben – auch über SSH und in tmux. Was du z. B. in neovim auf einem entfernten Server kopierst, landet in deiner lokalen Zwischenablage. Das funktioniert unter Linux (X11 und Wayland) und macOS.

```toml
osc52 = "copy"   # "copy" (Standard), "paste", "copy-paste" oder "off"
```

- **copy:** Programme dürfen in die Zwischenablage schreiben, sie aber nicht lesen.
- **paste / copy-paste:** Programme dürfen die Zwischenablage auch lesen. Nur einschalten, wenn du allem vertraust, was im Terminal läuft – auch entfernten Rechnern.
- `c` meint die Zwischenablage; `p`/`s` die PRIMARY-Auswahl unter Linux, auf dem Mac ebenfalls die Zwischenablage.
- **tmux:** `set -g set-clipboard on` in der `~/.tmux.conf`. **neovim** ab 0.10 nutzt OSC 52 über SSH von selbst, sonst `vim.g.clipboard = 'osc52'`.
- Test: `printf '\e]52;c;%s\a' "$(printf hallo | base64)"`, dann einfügen.

## Tab- und Fenstertitel

Jeder Tab zeigt das Programm, das in seiner aktiven Pane gerade im Vordergrund läuft – `zsh`, `nvim`, `htop` … (wie iTerm2). rterm2 fragt – wie iTerm2 – das PTY nach seiner Vordergrund-Prozessgruppe (`tcgetpgrp`, Name unter Linux aus `/proc`, unter macOS über `proc_name`), und zwar nur nach einem Anlass: bei neuer Ausgabe, nach Enter/Ctrl+C/Ctrl+Z (mit kurzem Nachfassen), bei Tab-/Pane-Wechsel. Höchstens alle 0,5 s, wenn ein rterm2-Fenster den Fokus hat, sonst alle 5 s. Ein untätiges Terminal wacht gar nicht auf. Der Fenstertitel zeigt einen Titel, den das Programm selbst setzt (OSC 0/2, z. B. `user@host: ~/code` vieler Shell-Prompts), sonst ebenfalls den Programmnamen.

## Maus

- **Markieren:** ziehen; Doppelklick = Wort, Dreifachklick = Zeile. Unter Linux landet Markiertes sofort in der PRIMARY-Auswahl, **Mittelklick** fügt sie ein (macOS: Mittelklick fügt die Zwischenablage ein).
- **Programme mit Mausunterstützung** (mc, htop, vim mit `mouse=a`) bekommen Klicks, Ziehen und Mausrad. Mit **Shift** gedrückt markiert man trotzdem Text.
- **Links:** Ctrl+Klick öffnet URLs und Dateien (siehe [Links](#links)).
- **Trennlinien** zwischen Panes lassen sich mit der Maus ziehen.
- **Mausrad** in `less`/`man` (Vollbild ohne Mausmodus) scrollt den Inhalt statt des Scrollbacks.
- **Zeiger:** Retro-Zeiger klassischer Systeme, siehe [Mauszeiger](#mauszeiger).

## Links

URLs (`https://`, `http://`, `ftp://`, `mailto:`), Dateipfade und OSC-8-Hyperlinks (`ls --hyperlink`, gcc, systemd …) sind klickbar. Der Link unter der Maus wird unterstrichen.

- **Ctrl+Klick** öffnet ihn (auf dem Mac geht auch ⌘+Klick) – auch in mc, htop und vim.
- **Ohne Maus:** Im Copy-Mode springt Tab / Shift+Tab von Link zu Link, **o** (oder Enter ohne Markierung) öffnet den unter dem Cursor.
- **Markdown-Dateien** (`.md`, `.markdown`) öffnen sich gerendert in einer neuen Pane rechts (siehe [Markdown-Viewer](#markdown-viewer-mdv)).
- **URLs** öffnen sich im Webbrowser, **Dateien und Ordner** im Dateimanager, die Datei ist dort markiert (Finder auf dem Mac, Nautilus/Dolphin/Nemo … unter Linux).
- **Dateien** werden erkannt, wenn es sie gibt: absolut, `~/…` oder relativ zum Arbeitsverzeichnis des Programms im Vordergrund. `src/app.rs:12:5` (Compiler- oder grep-Ausgabe) geht auch.
- **Linux** öffnet Links mit `xdg-open` (Paket `xdg-utils`); Dateien markiert der Dateimanager über die Schnittstelle `org.freedesktop.FileManager1`, sonst öffnet sich der Ordner.

## Markdown-Viewer (mdv)

`mdv` zeigt Markdown im Terminal an – ein eigenes kleines Programm ohne Grafik-Abhängigkeiten, läuft also auch über SSH und in jedem anderen Terminal:

```sh
mdv README.md               # gerendert ausgeben
mdv README.md | less -R     # zum Blättern
curl -s https://…/README.md | mdv
```

- Überschriften, *Hervorhebungen*, Listen und Aufgabenlisten (☐/☑), Zitate und GitHub-Hinweise (`> [!NOTE]`), Code-Blöcke im Rahmen (ohne Syntax-Highlighting), Tabellen mit Rahmen, Fußnoten. Front-Matter und HTML-Kommentare werden übersprungen.
- Farben sind die 16 ANSI-Farben – es gilt also das aktive Farbschema.
- **Links** werden zu OSC-8-Hyperlinks und sind in rterm2 klickbar. Relative Links (`./docs/setup.md`) zeigen auf die Datei neben dem Dokument – so klickt man sich von einer Markdown-Datei zur nächsten.
- **In rterm2:** Ctrl+Klick auf eine `.md`-Datei (oder **o** im Copy-Mode) öffnet `mdv DATEI | less -R` in einer neuen Pane rechts; **q** schließt sie. Abschalten mit `[links] markdown_viewer = false` (dann wird die Datei wie bisher im Dateimanager markiert).
- Escape-Sequenzen in der Datei werden entfernt – eine Markdown-Datei kann dem Terminal keine eigenen Steuersequenzen schicken.
- Optionen: `-w N` Breite (Standard: Terminalbreite), `--max-width N` Grenze für Fließtext (Standard 100, `0` = keine), `--color always|never|auto`, `--no-links` (URL in Klammern statt OSC 8; für `less` vor Version 566), `NO_COLOR`. `mdv --help` zeigt alles.
- Der Text wird beim Start einmal umbrochen; nach dem Ändern der Pane-Größe neu öffnen.
- Nur den Viewer bauen (z. B. auf einem Server): `cargo build --release -p mdv` → `target/release/mdv`.

## Rendering

rterm2 zeichnet standardmäßig auf der **GPU** (wgpu: unter Linux Vulkan, sonst OpenGL ES; unter macOS Metal). Jedes Zeichen wird einmal gerastert und in einer Textur auf der Grafikkarte abgelegt; pro Bild gehen nur noch die Rechtecke (Hintergründe, Cursor, Zeichen) an die GPU – ein einziger Draw-Call.

- `renderer = "auto"` (Standard): GPU, bei Problemen automatisch CPU
- `renderer = "gpu"`: nur GPU, Fehler beim Start statt Rückfall
- `renderer = "cpu"`: immer CPU (softbuffer)
- Welche GPU genutzt wird: `RUST_LOG=rterm2=info rterm2` → Zeile `GPU: …`
- Backend erzwingen (wgpu): `WGPU_BACKEND=gl rterm2` bzw. `WGPU_BACKEND=vulkan rterm2`
- Mit eingeschaltetem [CRT-Filter](#crt-filter) wird das Bild erst in eine Textur gezeichnet und dann von einem zweiten Shader nachbearbeitet.

rterm2 bevorzugt die stromsparende (integrierte) GPU.

## Aufbau

Dateien in `src/`, sofern nicht anders angegeben.

| Datei | Aufgabe |
|---|---|
| `main.rs` | Start, Config & Theme laden, winit-Eventloop |
| `app.rs` | Fenster, Event-Verteilung, Redraw |
| `tabbar.rs` | Tab-Leiste zeichnen, Klick-Erkennung |
| `procname.rs` | Vordergrund-Programm einer Pane und sein Arbeitsverzeichnis (`tcgetpgrp` + `/proc` bzw. `proc_name`/`proc_pidinfo`) – unit-getestet |
| `clipboard.rs` | Zwischenablage; PRIMARY-Auswahl nur unter Linux; Einstellung für OSC 52 |
| `poll.rs` | Wann abgefragt wird: Anlässe, Rate-Limit, Nachfassen – unit-getestet |
| `tab.rs` | Panes eines Tabs, Fokus, Zoom |
| `layout.rs` | Split-Baum, Layout in Rechtecke, Nachbarsuche – unit-getestet |
| `pane.rs` | PTY + `Term` + Event-Proxy (eine Pane = ein Terminal) |
| `gpu.rs` + `shader.wgsl` | GPU-Renderer: Glyph-Atlas, Instanzen, ein Draw-Call |
| `crt.rs` + `crt.wgsl` | CRT-Filter: Nachbearbeitung, Wölbung für die Maus, Röhre an/aus – unit-getestet |
| `effects.rs` | Tipp-Effekte: Wackeln, Blitz, Partikel, fliegende Zeichen, La-Ola-Welle beim Umschalten – unit-getestet |
| `quad.rs` | Beschneiden, Atlas-Packer, sRGB – unit-getestet |
| `renderer.rs` | `Canvas`-Schnittstelle, CPU-Framebuffer, Terminal zeichnen |
| `font.rs` | Schrift laden, Zellgröße, Glyph-Cache |
| `keymap.rs` | Aktionen, Standard-Kürzel, `[keybindings]` – unit-getestet |
| `copymode.rs` | Copy-Mode und Suche (auf dem vi-Modus von alacritty_terminal) |
| `links.rs` + `links/text.rs` | Links finden (URLs, Dateien, OSC 8) und öffnen – unit-getestet |
| `mouse.rs` | Pixel → Zelle, Maus-Escape-Sequenzen (SGR/X10), Paste-Aufbereitung |
| `input.rs` | winit-Taste → Name/Modifikatoren, Tasten → Escape-Sequenzen, Option-Taste auf dem Mac |
| `theme.rs` | Farbschema, eingebaute Schemas, Schema-Bibliothek, `.itermcolors`-Import, 256-Farben-Palette |
| `picker.rs` | Zustand des Prefpanes (Reiter, Filter, Auswahl) – unit-getestet |
| `screensaver.rs` | Bildschirmschoner: Zerfall, Matrix, Sternenfeld – unit-getestet |
| `nibbles.rs` + `nibbles/stages.rs` | ein verstecktes Spiel, Level und Logo aus Fasttracker II – unit-getestet |
| `overlay.rs` | Zeichnet das Prefpane (Farbschemas, Mauszeiger, Textcursor) |
| `pointer.rs` | Retro-Mauszeiger (C64, MS-DOS, Amiga, Atari ST, Mac, OS/2) als ASCII-Art |
| `docs/previews.py` | erzeugt `docs/pointers.png` und `docs/text-cursors.gif` aus den Zeiger-Zeichnungen (`pip install pillow`) |
| `cursor.rs` | Blinken des Textcursors (Originaltakte, an/aus, weiches Pulsieren) – unit-getestet |
| `persist.rs` | Schreibt `theme = …` in die config.toml zurück – unit-getestet |
| `config.rs` | TOML-Konfiguration |
| `markdown.rs` | `.md`-Links in mdv öffnen: `mdv` finden, Viewer-Befehl – unit-getestet |
| `mdv/src/render.rs` | Markdown-Viewer: pulldown-cmark-Ereignisse → Zeilen mit Präfixen (Zitate, Listen), Code-Blöcke, Links – unit-getestet |
| `mdv/src/wrap.rs`, `table.rs`, `style.rs` | Umbruch nach Anzeigebreite, Tabellen, SGR-/OSC-8-Ausgabe und Bereinigung – unit-getestet |
| `mdv/src/main.rs` | mdv-Befehlszeile, Terminalbreite, Ein-/Ausgabe |

## Danksagung

- **[pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark)** (MIT) liest das Markdown für mdv.
- **[alacritty](https://github.com/alacritty/alacritty)** – rterm2 nutzt `alacritty_terminal` (Apache-2.0) für Escape-Sequenzen, Grid, Scrollback, Markierung, vi-Modus und Suche.
- **[iTerm2](https://github.com/gnachman/iTerm2)** – Vorbild für Bedienung, Tastenkürzel, das `.itermcolors`-Format und die Erkennung des laufenden Programms. Es wurde kein Code übernommen.
- Die eingebauten Farbschemas (Solarized, Dracula, Gruvbox, Nord, One Dark, Tokyo Night, Catppuccin) stammen von ihren jeweiligen Autoren.
- **Fasttracker II** von Triton (Fredrik Huss und Magnus Högdahl) – Nibbles mit Regeln, Leveln, Logo, Highscore-Tabelle und Cheats stammt von ihnen. Die 30 Level und das Logo sind Pixel für Pixel aus **[ft2-clone](https://github.com/8bitbubsy/ft2-clone)** von Olav Sørensen (8bitbubsy) übernommen, dessen `ft2_nibbles.c` auch die Vorlage für die Spiellogik war. ft2-clone steht unter der BSD-3-Clause-Lizenz, siehe [LICENSE.ft2-clone](LICENSE.ft2-clone).

## Lizenz

Siehe [LICENSE](LICENSE); die Nibbles-Level und das Logo in `src/nibbles/stages.rs` stehen unter [LICENSE.ft2-clone](LICENSE.ft2-clone).
