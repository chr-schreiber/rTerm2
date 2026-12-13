# rTerm2

**English** · [Deutsch](README.de.md)

iTerm2-inspired terminal emulator for Linux (X11 and Wayland) and macOS, written in Rust: tabs, split panes, iTerm2 color schemes and GPU rendering – fully keyboard-driven. The terminal core (VT100/xterm) is provided by [`alacritty_terminal`](https://github.com/alacritty/alacritty).

![rterm2 with three split panes (vim, bash, cmatrix), two tabs and the prefpane open](docs/screenshot.png)

## Features

- **Windows, tabs and split panes** via keyboard shortcuts, modeled after iTerm2
- **Keyboard pane navigation** (Ctrl+Shift+H/J/K/L), pane zoom, resizable dividers
- **Prefpane** (Ctrl+Shift+P) with live preview: color scheme, mouse pointer, text cursor and screensaver
- **Color schemes:** 12 built-in, any `.itermcolors` file
- **Retro mouse pointers:** C64, MS-DOS, Amiga Workbench 1.3/3.1, Atari ST, Classic Mac OS, OS/2 Warp
- **Text cursors:** block, beam, underline or retro (C64, MS-DOS, AmigaShell, Atari ST, Classic Mac, Apple IIe, ZX Spectrum) – steady, blinking, smoothly pulsing or blinking at the original rate
- **GPU rendering** with wgpu (Vulkan/OpenGL on Linux, Metal on macOS), CPU renderer as fallback
- **Scrollback search** and a vim-style **copy mode** – select and copy text without a mouse
- **CRT filter** (Ctrl+Shift+R): curved glass, scanlines, glow – like an old tube monitor, switched on and off like an old TV
- **Typing effects** (Ctrl+Shift+X) inspired by [TEXTREME](https://github.com/cis-ash/TEXTREME): screen shake, color flash, sparks, laser on Enter, deleted characters fly away – switching on sends a stadium wave through the text
- **Screensaver** (Ctrl+Shift+S or after 10 minutes without input): the text crumbles and piles up at the bottom, Matrix rain or a starfield
- **Clickable links** like in iTerm2: URLs, file paths and OSC 8 hyperlinks – Ctrl+click or from copy mode
- **Markdown viewer `mdv`:** Ctrl+click on a `.md` file shows it rendered in a new pane – or run `mdv README.md` in any terminal
- **OSC 52 clipboard:** copying in tmux, vim or over SSH lands in the local clipboard (Linux and macOS)
- **Custom keybindings** in `config.toml`
- **Tab titles** show the program running in the active pane (`zsh`, `nvim`, `htop` …)
- Mouse is optional: selection, PRIMARY selection, mouse reporting for mc/htop/vim, draggable dividers
- … and if you know the right code, the prefpane hides a little game from an old tracker

## Debian package

Ready-made packages for **amd64** and **arm64** are available under [Releases](../../releases) (built on Debian 12, they also run on Debian 13 and current Ubuntu releases):

```sh
sudo apt install ./rterm2_*_amd64.deb      # arm64: ./rterm2_*_arm64.deb
```

Build it yourself: `cargo install cargo-deb`, then `make deb` → `target/debian/`.

## macOS

[Releases](../../releases) contain `rTerm2-<version>-macos-arm64.zip` (Apple Silicon, macOS 11 or later). Unzip it and move `rTerm2.app` to *Applications*.

The app is not notarized by Apple, so Gatekeeper blocks the first launch. Either right-click the app → *Open* → *Open*, or remove the quarantine flag once:

```sh
xattr -dr com.apple.quarantine /Applications/rTerm2.app
```

Build it yourself: `make bundle` → `target/rTerm2.app`, or `make install-app` → `~/Applications`.

Differences from Linux:
- **Same keyboard shortcuts** as on Linux (Ctrl+Shift+…, not ⌘). Option + a character key types its special character like on any Mac (`~ | [ ] { } ≠ …`). That is why Alt+1 … Alt+9 don't switch tabs on a Mac – use Ctrl+Tab / Ctrl+Shift+Tab, or bind e.g. `select_tab_1 = "ctrl+1"` in the config. Option + arrow keys still move between panes. Dead keys work as usual (Option+N, then Space → `~`).
- **Quit** by closing the last pane or window (Ctrl+Shift+W, `exit`, red button); ⌘Q does nothing.
- **No PRIMARY selection:** selecting does not copy automatically; middle-click pastes the clipboard.
- **Config** lives in `~/.config/rterm2/config.toml` as on Linux. Default font: Menlo.

## Build & install with make

```sh
make              # release build
make install      # rterm2 + mdv to ~/.local/bin, menu entry (system-wide: sudo make install PREFIX=/usr/local)
make config       # copy the config template to ~/.config/rterm2/config.toml (never overwrites)
make uninstall    # remove again, your own config stays
make help         # all targets: run, test, check, fmt, clippy, deb, bundle, clean …
```

`~/.local/bin` must be in `PATH` for the application menu to find rterm2 – `make install` tells you if it isn't. For packaging: `make install DESTDIR=/tmp/pkg PREFIX=/usr`.

## Build & run with cargo

```sh
cargo run --release
RUST_LOG=info cargo run           # with log output
RUST_LOG=rterm2=debug cargo run   # logs every key with its modifiers
```

Requires: current stable Rust (via [rustup](https://rustup.rs)). On Linux `fc-match` (fontconfig) finds the font; on macOS Menlo is used. Alternatively set `[font] path`.

Installing without make:

```sh
cargo install --path .                                                     # binary to ~/.cargo/bin/rterm2
cargo install --path mdv                                                   # Markdown viewer ~/.cargo/bin/mdv
install -Dm644 rterm2.desktop ~/.local/share/applications/rterm2.desktop   # application menu entry
```

## Configuration

`config.example.toml` is a complete template with every setting and its default value:

```sh
mkdir -p ~/.config/rterm2 && cp config.example.toml ~/.config/rterm2/config.toml
```

Short version of `~/.config/rterm2/config.toml`:

```toml
theme = "Dracula"   # name (built-in or from ~/.config/rterm2/themes/) or path to an .itermcolors file
shell = "/usr/bin/zsh -l"
padding = 6
renderer = "auto"   # "auto" (GPU, else CPU), "gpu" or "cpu"
decorations = "full" # "minimal": slim title bar and frame in theme colors; "none": neither
pointer = "c64"     # retro mouse pointer: "c64", "dos", "amiga" (WB 1.3), "amiga3", "atari", "mac", "os2" or "system"
cursor_style = "block" # text cursor: "block", "beam", "underline" or retro: "c64", "dos", "amiga", "atari", "mac", "apple2", "spectrum"
cursor_blink = "auto"  # "auto" (like the original), "off", "blink" (on/off) or "fade" (smooth pulse)

[font]
path = "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf"
size = 14.0
```

**Minimal title bar:** `decorations = "minimal"` replaces the window manager's title bar and frame with rterm2's own: a 1 px frame and a slim title bar in the colors of the current theme. With two or more tabs, the tab bar is the title bar. Drag it to move the window, double-click to maximize, right-click for the window menu (where the platform supports it); drag the edges to resize. Minimize, maximize and close buttons sit on the right.

**Without a title bar:** `decorations = "none"` removes the title bar and window frame (X11, Wayland and macOS; takes effect for new windows after a restart). Move and resize the window through the window manager – in GNOME: Super + drag moves, Super + middle-drag or Alt+F8 resizes, Super+↑ maximizes, Super+←/→ tiles.

## Keyboard shortcuts

| Action | rterm2 | iTerm2 |
|---|---|---|
| New window | Ctrl+Shift+N | ⌘N |
| New tab | Ctrl+Shift+T | ⌘T |
| Next / previous tab | Ctrl+PageDown / Ctrl+PageUp, Ctrl+Tab / Ctrl+Shift+Tab | ⌘⇧] / ⌘⇧[ |
| Select tab 1–9 | Alt+1 … Alt+9 or click the tab | ⌘1 … ⌘9 |
| Close tab | middle-click the tab | |
| Split vertically (new pane to the right) | Ctrl+Shift+D | ⌘D |
| Split horizontally (new pane below) | Ctrl+Shift+E | ⇧⌘D |
| Close pane (closing the last pane closes the tab or window) | Ctrl+Shift+W | ⌘W |
| Switch pane | Ctrl+Shift+H/J/K/L (left/down/up/right), Alt+arrows, Ctrl+Alt+arrows (AltGr works too) or click | ⌥⌘ arrows |
| Move divider | Ctrl+Shift+arrows | ⌃⌘ arrows |
| Zoom pane / restore | Ctrl+Shift+Enter | ⇧⌘↩ |
| Scroll back | Shift+PageUp/PageDown, mouse wheel | |
| Copy / paste | Ctrl+Shift+C / Ctrl+Shift+V | ⌘C / ⌘V |
| Prefpane: color scheme, mouse pointer, text cursor, screensaver | Ctrl+Shift+P | ⌘, |
| CRT filter on / off | Ctrl+Shift+R | |
| Typing effects on / off | Ctrl+Shift+X | |
| Screensaver | Ctrl+Shift+S | |
| Search scrollback | Ctrl+Shift+F | ⌘F |
| Copy mode | Ctrl+Shift+Space | ⇧⌘C |
| Open link | Ctrl+click (macOS: ⌘+click too), in copy mode **o** | ⌘+click |
| Font larger / smaller / reset | Ctrl++ (or Ctrl+=) / Ctrl+- / Ctrl+0 | ⌘+ / ⌘- / ⌘0 |

## Keyboard search and copy (copy mode)

**Ctrl+Shift+F** searches the scrollback (upwards), **Ctrl+Shift+Space** enters copy mode without a search. A status line with the most important keys appears at the bottom of the pane – or at the top while the cursor is down there.

| Key | Effect |
|---|---|
| h j k l / arrows | move cursor |
| w b e (W B E) | next word / previous word / end of word (whitespace-separated WORDS) |
| 0 ^ $ | start of line / first character / end of line |
| gg / G | top / bottom |
| H M L | top / middle / bottom of the visible area |
| Ctrl+U / Ctrl+D, Ctrl+B / Ctrl+F, PageUp / PageDown | half / full page |
| { } / % | paragraph up / down, matching bracket |
| v / V / Ctrl+V | select: characters / lines / block (press again to cancel) |
| y or Enter | copy selection (clipboard + PRIMARY) and exit |
| / or ? | search down or up – literal text; all-lowercase input = case-insensitive |
| Enter / Esc (while searching) | accept match / jump back to start position |
| n / N | next / previous match |
| Tab / Shift+Tab | jump to the next / previous link on screen |
| o, or Enter without a selection | open the link under the cursor and exit |
| Esc | clear selection, exit on second press (also q, Ctrl+C) |

All visible matches are highlighted in yellow, the current one in orange. A mouse click exits copy mode.

## Custom keybindings

In `config.toml`, an entry under `[keybindings]` replaces **all** default shortcuts of that action. To keep a default shortcut, include it in the list:

```toml
[keybindings]
split_right = ["ctrl+shift+d", "super+d"]     # keep the default + add a shortcut
focus_left  = ["ctrl+shift+h", "alt+left"]    # several shortcuts
close_pane  = "none"                          # disable the action
```

Modifiers: `ctrl`, `shift`, `alt`, `altgr`, `super`. Keys: letters/digits/characters, `plus`, `minus`, `equal`, `enter`, `tab`, `space`, `escape`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, `left`, `right`, `up`, `down`, `f1`–`f12`. If a shortcut is already bound to another action, the config entry wins. Errors (unknown action or key) are reported at startup.

Actions: `new_window`, `new_tab`, `next_tab`, `prev_tab`, `select_tab_1` … `select_tab_9`, `split_right`, `split_down`, `close_pane`, `toggle_zoom`, `focus_left/right/up/down`, `resize_left/right/up/down`, `scroll_page_up`, `scroll_page_down`, `copy`, `paste`, `font_bigger`, `font_smaller`, `font_reset`, `theme_picker`, `toggle_crt`, `toggle_effects`, `screensaver`, `search`, `copy_mode`.

To see how rterm2 interprets a key: `RUST_LOG=rterm2=debug rterm2`.

## Prefpane

**Ctrl+Shift+P** opens the prefpane – fully keyboard-driven, every change is applied **live** right away. It has four tabs:

| Tab | What | Saved as |
|---|---|---|
| **Farbschema** | color scheme, with color swatches | `theme = "…"` |
| **Mauszeiger** | [mouse pointer](#mouse-pointers), with a preview of each pointer | `pointer = "…"` |
| **Textcursor** | [text cursor](#text-cursor), with a sample prompt | `cursor_style = "…"`, `cursor_blink = "…"` |
| **Bildschirmschoner** | [screensaver](#screensaver) type and idle time | `[screensaver] style = "…"`, `timeout = …` |

- **Tab** / **Shift+Tab** (or →/←): next / previous tab
- ↑/↓ (or Ctrl+J/K, Ctrl+N/P), PageUp/PageDown, Home/End: select
- color schemes: type to filter (fuzzy: "tn" finds "Tokyo Night"), Backspace deletes
- text cursor: **Space** cycles the blinking (shown top right): like the original → steady → blinking → pulsing. Choosing another cursor resets it to "like the original".
- screensaver: **+** / **−** changes the idle time (shown top right): off, 1, 2, 3, 5, 10, 15, 20, 30, 45, 60, 90, 120 minutes. **Space** previews the selected screensaver – any key ends the preview, the prefpane stays open.
- **Enter** keeps everything and saves the changes to `config.toml` (comments and everything else are preserved)
- **Esc** reverts all tabs to how they were when the prefpane was opened

The marker ● shows the current setting when the prefpane was opened.

## Color schemes

Choose one in the [prefpane](#prefpane) (Ctrl+Shift+P) or set `theme = "…"` in `config.toml`.

Built in: iTerm2 Default, iTerm2 Light, Solarized Dark/Light, Dracula, Gruvbox Dark, Nord, One Dark, Tokyo Night, Catppuccin Mocha, and for the CRT filter the monochrome Green Phosphor and Amber Phosphor.

Your own schemes: every `.itermcolors` file in `~/.config/rterm2/themes/` shows up in the list under its file name (the same name replaces a built-in scheme). More than 450 ready-made schemes are available at https://iterm2colorschemes.com (folder `schemes/`):

```sh
mkdir -p ~/.config/rterm2/themes
git clone --depth 1 https://github.com/mbadolato/iTerm2-Color-Schemes /tmp/itcs
cp /tmp/itcs/schemes/*.itermcolors ~/.config/rterm2/themes/
```

Supported entries: Ansi 0–15, Foreground, Background, Cursor, Cursor Text, Selection, Selected Text.

## Mouse pointers

rterm2 replaces the mouse pointer with one of classic systems – drawn pixel by pixel from the originals, with a hand for links and an I-beam over text where the original had them. Choose one in the [prefpane](#prefpane) or in `config.toml`:

```toml
pointer = "c64"   # "c64", "dos", "amiga", "amiga3", "atari", "mac", "os2" or "system"
```

![The retro mouse pointers: arrow, I-beam and hand for each system](docs/pointers.png)

| `pointer` | System | Notes |
|---|---|---|
| `c64` (default) | Commodore 64 | black and C64 light blue: arrow, I-beam, hand |
| `dos` | MS-DOS | the block of DOS text mode, one cell in size: over text the cell under the mouse is shown inverted and jumps from character to character and line to line |
| `amiga` | Amiga Workbench 1.3 | the red Kickstart 1.3 pointer, everywhere |
| `amiga3` | Amiga Workbench 2.x/3.x | the same pointer in black, white and grey |
| `atari` | Atari ST | GEM mouse forms: arrow, I-beam, pointing hand |
| `mac` | Classic Mac OS | QuickDraw arrow and I-beam, HyperCard hand |
| `os2` | OS/2 Warp | white arrow and I-beam |
| `system` | – | the normal pointers of the desktop |

C64 and Amiga use coarse pixels like their low-resolution originals; Atari ST, Mac and OS/2 use fine ones. Black I-beams get a thin white outline so they stay visible on dark backgrounds (the originals inverted the screen). Window edges and dividers always show the system's resize pointers.

## Text cursor

The text cursor comes in the basic shapes or in the style of classic systems – each retro cursor blinks at the rate of its original. Choose it in the [prefpane](#prefpane) or in `config.toml`:

```toml
cursor_style = "block"  # "block", "beam", "underline", "c64", "dos", "amiga", "atari", "mac", "apple2", "spectrum"
cursor_blink = "auto"   # "auto" (like the original), "off", "blink" or "fade"
```

![All text cursors, blinking at their original rates](docs/text-cursors.gif)

| `cursor_style` | Looks like | Blinks (`auto`) |
|---|---|---|
| `block` (default), `beam`, `underline` | block, bar `\|`, underline `_` in the scheme's cursor color | steady |
| `c64` | inverse block in the text color | every 333 ms |
| `dos` | thick underline (VGA text mode) | every 229 ms |
| `amiga` | orange block of the AmigaShell 1.3 | steady |
| `atari` | inverse block (TOS/VT52) | every 400 ms |
| `mac` | thin 1-pixel caret | every 533 ms |
| `apple2` | Apple IIe checkerboard | every 266 ms |
| `spectrum` | flashing inverse "L" on an empty cell, otherwise the character flashes | every 320 ms |

`cursor_blink`: `auto` (default) blinks like the original – the basic shapes and the AmigaShell cursor stay steady; `off` never blinks; `blink` blinks on/off (retro cursors at their original rate, otherwise every 530 ms like iTerm2); `fade` pulses smoothly. While typing the cursor stays visible; it only blinks in the active pane of the focused window. Programs like vim or zsh in vi mode can still switch the shape (e.g. a bar in insert mode) – then the basic shape they ask for is drawn.

## CRT filter

**Ctrl+Shift+R** turns the window into an old tube monitor: curved glass, scanlines, a soft glow around bright text, color fringes towards the edges and darker corners. Mouse clicks still hit the cell you see under the pointer. It goes well with the built-in schemes *Green Phosphor* and *Amber Phosphor*.

Switching it on and off looks like an old TV set: when switching on, a dot of light stretches into a bright line that opens up into the picture, and the white glow fades; when switching off, the picture brightens, collapses into a line and then into a dot, which slowly glows out – then the normal picture fades in from black, without a hard switch.

```toml
[crt]
enabled = false     # on at startup
curvature = 0.06    # 0 = flat, 0.15 = strong
scanlines = 0.35    # 0 … 1
glow = 0.3          # 0 … 1
```

The filter needs the GPU renderer; with `renderer = "cpu"` it has no effect.

## Typing effects

**Ctrl+Shift+X** makes typing feel meaty, like the editor [TEXTREME](https://github.com/cis-ash/TEXTREME): the content shakes, the pane background flashes, sparks fly from the cursor (explosion for `.`, streaks for `-`, fountain for `!`, ring for `?`, confetti on paste), Enter fires an orange laser across the line and Backspace flings the deleted character away. Switching on sends a stadium wave through all characters of the window – each one jumps up in turn while sparks spray along the wave front; switching off lets the characters sag, bounce back once and settle while a little grey dust falls. Purely visual – nothing different is sent to the program. Works with the GPU and the CPU renderer, also combined with the CRT filter.

```toml
[effects]
enabled = false     # on at startup
shake = 1.0         # 0 = off, 1 = normal, up to 3
flash = 0.5         # background flash
particles = 1.0     # sparks, explosions, laser
letters = true      # Backspace flings the character away
```

## Screensaver

After 10 minutes without keyboard or mouse input – output from programs doesn't count, so it also starts while a build is running – or right away with **Ctrl+Shift+S**, a screensaver covers all rTerm2 windows:

- **Melt** (`melt`): the text crumbles character by character and piles up at the bottom of the window; once everything has landed, the pile erupts: the characters leap across the window in high arcs and stack up into a new pile – over and over. On wake-up everything flies back into place.
- **Matrix** (`matrix`): falling columns of glyphs in the green of the color scheme (half-width katakana if the font has them).
- **Starfield** (`starfield`): flying through space like the old DOS/Windows screensaver – fine dots, no trails.

Any key, click, the mouse wheel or a clear mouse movement ends it – that key is not sent to the program. Works with the GPU and the CPU renderer, also combined with the CRT filter.

```toml
[screensaver]
timeout = 10        # minutes without input, 0 = only via Ctrl+Shift+S
style = "random"    # "random" (a different one each time), "melt", "matrix", "starfield"
```

Both can also be chosen in the [prefpane](#prefpane) (tab "Bildschirmschoner"), with a preview.

## Clipboard from programs (OSC 52)

Programs inside the terminal can write to the clipboard with the escape sequence OSC 52 – also over SSH and inside tmux. Yanking in neovim on a remote server, for example, ends up in your local clipboard. Works on Linux (X11 and Wayland) and macOS.

```toml
osc52 = "copy"   # "copy" (default), "paste", "copy-paste" or "off"
```

- **copy:** programs may write to the clipboard, but not read it.
- **paste / copy-paste:** programs may also read the clipboard. Only enable this if you trust everything you run in the terminal – including remote hosts.
- `c` targets the clipboard; `p`/`s` target the PRIMARY selection on Linux and the clipboard on macOS.
- **tmux:** `set -g set-clipboard on` in `~/.tmux.conf`. **neovim** ≥ 0.10 uses OSC 52 automatically over SSH; otherwise `vim.g.clipboard = 'osc52'`.
- Test: `printf '\e]52;c;%s\a' "$(printf hello | base64)"`, then paste.

## Tab and window titles

Each tab shows the program currently running in the foreground of its active pane – `zsh`, `nvim`, `htop` … (like iTerm2). Like iTerm2, rterm2 asks the PTY for its foreground process group (`tcgetpgrp`, name from `/proc` on Linux, `proc_name` on macOS) – only when something happens: new output, after Enter/Ctrl+C/Ctrl+Z (with short follow-up checks), and on tab or pane switches. At most every 0.5 s while an rterm2 window has focus, otherwise every 5 s. An idle terminal never wakes up. The window title shows a title set by the program itself (OSC 0/2, e.g. `user@host: ~/code` from many shell prompts), otherwise the program name as well.

## Mouse

- **Select:** drag; double-click selects a word, triple-click a line. On Linux the selection goes straight to the PRIMARY selection and **middle-click** pastes it (macOS: middle-click pastes the clipboard).
- **Programs with mouse support** (mc, htop, vim with `mouse=a`) receive clicks, drags and the mouse wheel. Hold **Shift** to select text anyway.
- **Links:** Ctrl+click opens URLs and files (see [Links](#links)).
- **Dividers** between panes can be dragged with the mouse.
- **Mouse wheel** in `less`/`man` (alternate screen without mouse mode) scrolls the content instead of the scrollback.
- **Pointer:** retro pointers of classic systems, see [Mouse pointers](#mouse-pointers).

## Links

URLs (`https://`, `http://`, `ftp://`, `mailto:`), file paths and OSC 8 hyperlinks (`ls --hyperlink`, gcc, systemd …) are clickable. The link under the mouse is underlined.

- **Ctrl+click** opens it (on macOS ⌘+click works too) – also inside mc, htop and vim.
- **Without a mouse:** in copy mode, Tab / Shift+Tab jumps between links on screen, **o** (or Enter without a selection) opens the one under the cursor.
- **Markdown files** (`.md`, `.markdown`) open rendered in a new pane to the right (see [Markdown viewer](#markdown-viewer-mdv)).
- **URLs** open in the web browser, **files and folders** in the file manager (the file is selected: Finder on macOS, Nautilus/Dolphin/Nemo … on Linux).
- **Files** are recognized when they exist: absolute, `~/…`, or relative to the working directory of the program in the foreground. `src/app.rs:12:5` (compiler or grep output) works too.
- **Linux** opens links with `xdg-open` (package `xdg-utils`); files are selected via the `org.freedesktop.FileManager1` interface, otherwise the folder opens.

## Markdown viewer (mdv)

`mdv` renders Markdown for the terminal – a separate small program without graphics dependencies, so it also works over SSH and in any other terminal:

```sh
mdv README.md               # print rendered
mdv README.md | less -R     # page through it
curl -s https://…/README.md | mdv
```

- Headings, *emphasis*, lists and task lists (☐/☑), quotes and GitHub alerts (`> [!NOTE]`), code blocks in a frame (no syntax highlighting), tables with borders, footnotes. Front matter and HTML comments are skipped.
- Colors are the 16 ANSI colors, so the active color scheme applies.
- **Links** become OSC 8 hyperlinks – clickable in rterm2. Relative links (`./docs/setup.md`) point to the file next to the document, so you can click from one Markdown file to the next.
- **In rterm2:** Ctrl+click on a `.md` file (or **o** in copy mode) opens `mdv FILE | less -R` in a new pane to the right; **q** closes it. Turn it off with `[links] markdown_viewer = false` (then the file is selected in the file manager as before).
- Escape sequences inside the file are removed – a Markdown file cannot send its own control sequences to the terminal.
- Options: `-w N` width (default: terminal width), `--max-width N` limit for running text (default 100, `0` = none), `--color always|never|auto`, `--no-links` (URL in parentheses instead of OSC 8; for old `less` versions before 566), `NO_COLOR`. `mdv --help` lists everything.
- The text is wrapped once at startup; after resizing the pane, open it again.
- Build only the viewer (e.g. on a server): `cargo build --release -p mdv` → `target/release/mdv`.

## Rendering

By default rterm2 renders on the **GPU** (wgpu: Vulkan, otherwise OpenGL ES on Linux; Metal on macOS). Each glyph is rasterized once and stored in a texture on the GPU; per frame only rectangles (backgrounds, cursor, glyphs) are sent to the GPU – in a single draw call.

- `renderer = "auto"` (default): GPU, automatic CPU fallback on problems
- `renderer = "gpu"`: GPU only, fail at startup instead of falling back
- `renderer = "cpu"`: always CPU (softbuffer)
- Which GPU is used: `RUST_LOG=rterm2=info rterm2` → line `GPU: …`
- Force a backend (wgpu): `WGPU_BACKEND=gl rterm2` or `WGPU_BACKEND=vulkan rterm2`
- With the [CRT filter](#crt-filter) on, the frame is first drawn into a texture and then post-processed by a second shader.

rterm2 prefers the low-power (integrated) GPU.

## Code structure

Files in `src/` unless noted otherwise.

| File | Purpose |
|---|---|
| `main.rs` | startup, load config & theme, winit event loop |
| `app.rs` | windows, event dispatch, redraw |
| `tabbar.rs` | draw the tab bar, hit testing |
| `procname.rs` | foreground program of a pane and its working directory (`tcgetpgrp` + `/proc` or `proc_name`/`proc_pidinfo`) – unit-tested |
| `clipboard.rs` | clipboard; PRIMARY selection on Linux only; OSC 52 setting |
| `poll.rs` | when to check: triggers, rate limit, follow-ups – unit-tested |
| `tab.rs` | panes of a tab, focus, zoom |
| `layout.rs` | split tree, layout into rectangles, neighbor lookup – unit-tested |
| `pane.rs` | PTY + `Term` + event proxy (one pane = one terminal) |
| `gpu.rs` + `shader.wgsl` | GPU renderer: glyph atlas, instances, one draw call |
| `crt.rs` + `crt.wgsl` | CRT filter: post-processing pass, curvature for the mouse, tube on/off animation – unit-tested |
| `effects.rs` | typing effects: shake, flash, particles, flying letters, stadium wave on toggle – unit-tested |
| `quad.rs` | clipping, atlas packer, sRGB – unit-tested |
| `renderer.rs` | `Canvas` interface, CPU framebuffer, terminal drawing |
| `font.rs` | font loading, cell size, glyph cache |
| `keymap.rs` | actions, default shortcuts, `[keybindings]` – unit-tested |
| `copymode.rs` | copy mode and search (built on alacritty_terminal's vi mode) |
| `links.rs` + `links/text.rs` | find links (URLs, files, OSC 8) and open them – unit-tested |
| `mouse.rs` | pixel → cell, mouse escape sequences (SGR/X10), paste preparation |
| `input.rs` | winit key → name/modifiers, keys → escape sequences, Option key on macOS |
| `theme.rs` | color schemes, built-in schemes, scheme library, `.itermcolors` import, 256-color palette |
| `picker.rs` | state of the prefpane (tabs, filter, selection) – unit-tested |
| `screensaver.rs` | screensaver: melt, Matrix, starfield – unit-tested |
| `nibbles.rs` + `nibbles/stages.rs` | a hidden game, levels and logo from Fasttracker II – unit-tested |
| `overlay.rs` | draws the prefpane (color schemes, mouse pointers, text cursors) |
| `pointer.rs` | retro mouse pointers (C64, MS-DOS, Amiga, Atari ST, Mac, OS/2) as ASCII art |
| `docs/previews.py` | generates `docs/pointers.png` and `docs/text-cursors.gif` from the pointer drawings (`pip install pillow`) |
| `cursor.rs` | blinking of the text cursor (original rates, on/off, smooth pulse) – unit-tested |
| `persist.rs` | writes `theme = …` back to config.toml – unit-tested |
| `config.rs` | TOML configuration |
| `markdown.rs` | open `.md` links in mdv: find `mdv`, viewer command – unit-tested |
| `mdv/src/render.rs` | Markdown viewer: pulldown-cmark events → lines with prefixes (quotes, lists), code blocks, links – unit-tested |
| `mdv/src/wrap.rs`, `table.rs`, `style.rs` | wrapping by display width, tables, SGR/OSC 8 output and sanitizing – unit-tested |
| `mdv/src/main.rs` | mdv command line, terminal width, input/output |

## Acknowledgements

- **[pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark)** (MIT) parses Markdown for mdv.
- **[alacritty](https://github.com/alacritty/alacritty)** – rterm2 uses `alacritty_terminal` (Apache-2.0) for escape sequences, grid, scrollback, selection, vi mode and search.
- **[iTerm2](https://github.com/gnachman/iTerm2)** – the model for interaction, keyboard shortcuts, the `.itermcolors` format and foreground program detection. No code was copied.
- The built-in color schemes (Solarized, Dracula, Gruvbox, Nord, One Dark, Tokyo Night, Catppuccin) are the work of their respective authors.
- **Fasttracker II** by Triton (Fredrik Huss and Magnus Högdahl) – Nibbles, its rules, levels, logo, highscore table and cheat codes are theirs. The 30 levels and the logo were taken pixel by pixel from **[ft2-clone](https://github.com/8bitbubsy/ft2-clone)** by Olav Sørensen (8bitbubsy), whose `ft2_nibbles.c` also served as the reference for the game logic. ft2-clone is BSD-3-Clause licensed, see [LICENSE.ft2-clone](LICENSE.ft2-clone).

## License

See [LICENSE](LICENSE); the Nibbles levels and logo in `src/nibbles/stages.rs` are under [LICENSE.ft2-clone](LICENSE.ft2-clone).
