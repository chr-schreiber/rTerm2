#!/usr/bin/env python3
"""Erzeugt die Vorschaubilder der Retro-Mauszeiger und -Textcursor für die README.

    pip install pillow
    python3 docs/previews.py [Pfad/zu/DejaVuSansMono.ttf]

- docs/pointers.png:     alle Mauszeiger-Stile, direkt aus den ASCII-Zeichnungen in src/pointer.rs
                         (`dos` ist ein Block in Zellgröße bzw. die invertierte Zelle)
- docs/text-cursors.gif: alle Textcursor-Stile, blinkend im Originaltakt (`cursor_blink = "auto"`)

Die Textcursor sind wie in `renderer::draw_cursor` gezeichnet, die Takte stammen aus
`CursorStyle::native_blink` in src/config.rs – bei Änderungen dort bitte hier nachziehen.
"""

import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"

# Farbschema „iTerm2 Default“ (src/theme.rs)
FG = (0xC7, 0xC7, 0xC7)
BG = (0x00, 0x00, 0x00)
CURSOR = (0xC7, 0xC7, 0xC7)
CURSOR_TEXT = (0x00, 0x00, 0x00)
PANEL = (0x1C, 0x1C, 0x1C)
DIM = (0x8A, 0x8A, 0x8A)
# Neutraler Schreibtisch, damit schwarze und weiße Ränder sichtbar sind
DESKTOP = (0x6E, 0x6E, 0x6E)
# Wie auf einem Bildschirm mit Skalierung 2
SCALE = 2


def font(size):
    candidates = sys.argv[1:] + [
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/Library/Fonts/DejaVuSansMono.ttf",
    ]
    for path in candidates:
        if Path(path).exists():
            return ImageFont.truetype(path, size)
    sys.exit("DejaVuSansMono.ttf nicht gefunden – Pfad als Argument angeben")


# ─── Mauszeiger aus src/pointer.rs ──────────────────────────────────────────

def parse_pointer_rs():
    src = (ROOT / "src" / "pointer.rs").read_text()
    colors = {"BLACK": (0, 0, 0, 255), "WHITE": (255, 255, 255, 255)}

    def color(expr):
        expr = expr.strip()
        if expr in colors:
            return colors[expr]
        return tuple(int(v, 16) for v in re.findall(r"0x([0-9a-fA-F]+)", expr))

    def palette(expr):
        return {k: color(v) for k, v in re.findall(r"\(b'(.)',\s*(\[[^\]]*\]|[A-Z]+)\)", expr)}

    def rows(expr):
        return re.findall(r'"([^"]*)"', expr)

    row_consts = {
        name: rows(body)
        for name, body in re.findall(r"const (\w+): &\[&str\] = &\[(.*?)\];", src, re.S)
    }
    palettes = {
        name: palette(body)
        for name, body in re.findall(r"const (\w+): Palette = &\[(.*?)\];", src, re.S)
    }
    arts = {}
    for name, body in re.findall(r"const (\w+): Art = Art \{(.*?)\n\};", src, re.S):
        r = re.search(r"rows: (&\[.*?\]|\w+),\n", body, re.S).group(1)
        p = re.search(r"palette: (&\[.*?\]|\w+),\n", body, re.S).group(1)
        hx, hy = re.search(r"hotspot: \((\d+), (\d+)\)", body).groups()
        halo = re.search(r"halo: (None|Some\((\w+)\))", body).group(2)
        arts[name] = {
            "rows": row_consts[r] if r in row_consts else rows(r),
            "palette": palettes[p] if p in palettes else palette(p),
            "hotspot": (int(hx), int(hy)),
            "halo": colors[halo] if halo else None,
        }
    styles = []
    for style, a, t, h, px in re.findall(
        r"PointerStyle::(\w+) => (?:Set \{\s*cell: true,\s*\.\.)?s\(&(\w+), &(\w+), &(\w+), ([\d.]+)\)",
        src,
    ):
        arts_of_style = []
        for n in (a, t, h):
            if n not in arts_of_style:
                arts_of_style.append(n)
        styles.append((style, [arts[n] for n in arts_of_style], float(px)))
    return styles


def sprite(art):
    pad = 1 if art["halo"] else 0
    w = max(len(r) for r in art["rows"]) + 2 * pad
    h = len(art["rows"]) + 2 * pad
    grid = [[None] * w for _ in range(h)]
    for y, row in enumerate(art["rows"]):
        for x, c in enumerate(row):
            if c in art["palette"]:
                grid[y + pad][x + pad] = art["palette"][c]
    if art["halo"]:
        filled = [[c is not None for c in row] for row in grid]
        for y in range(h):
            for x in range(w):
                if not filled[y][x] and any(
                    filled[ny][nx]
                    for ny in range(max(0, y - 1), min(h, y + 2))
                    for nx in range(max(0, x - 1), min(w, x + 2))
                ):
                    grid[y][x] = art["halo"]
    return grid


LABELS = {
    "C64": ("Commodore 64", "c64"),
    "Dos": ("MS-DOS", "dos"),
    "Amiga": ("Amiga Workbench 1.3", "amiga"),
    "Amiga3": ("Amiga Workbench 3.1", "amiga3"),
    "Atari": ("Atari ST (GEM)", "atari"),
    "Mac": ("Classic Mac OS", "mac"),
    "Os2": ("OS/2 Warp", "os2"),
}


def pointers_png():
    styles = parse_pointer_rs()
    # `dos` hat keine Zeichnung: Block in Zellgröße (DOS_BLOCK), über Text die invertierte Zelle
    styles.insert(1, ("Dos", None, 1.0))
    f = font(14 * SCALE)
    small = font(11 * SCALE)
    row_h = 46 * SCALE
    label_w = 300 * SCALE
    width = label_w + 220 * SCALE
    img = Image.new("RGB", (width, row_h * len(styles) + 16 * SCALE), DESKTOP)
    d = ImageDraw.Draw(img)
    for i, (style, arts, pixel) in enumerate(styles):
        y0 = 8 * SCALE + i * row_h
        label, key = LABELS.get(style, (style, style.lower()))
        d.text((14 * SCALE, y0 + 6 * SCALE), label, font=f, fill=(255, 255, 255))
        d.text((14 * SCALE, y0 + 24 * SCALE), f'pointer = "{key}"', font=small, fill=(0x20, 0x20, 0x20))
        x = label_w
        if arts is None:
            cw = round(f.getlength("M"))
            bbox = f.getbbox("M")
            ch = round((bbox[3] - bbox[1]) * 1.6)
            sy = y0 + (row_h - ch) // 2
            # Durchscheinender Block (0xaaaaaa, Deckkraft 0xb0) über dem Schreibtisch
            a = 0xB0 / 255
            block = tuple(round(DESKTOP[k] * (1 - a) + 0xAA * a) for k in range(3))
            d.rectangle([x, sy, x + cw - 1, sy + ch - 1], fill=block)
            # Über Text: „ls“ im Terminal, die Zelle unter der Maus invertiert
            tx = x + cw + 18 * SCALE
            d.rectangle([tx - 4 * SCALE, sy - 3 * SCALE, tx + 3 * cw + 4 * SCALE, sy + ch + 3 * SCALE], fill=BG)
            d.text((tx, sy), "ls", font=f, fill=FG)
            d.rectangle([tx + cw, sy, tx + 2 * cw - 1, sy + ch - 1], fill=FG)
            d.text((tx + cw, sy), "s", font=f, fill=BG)
            continue
        px = round(pixel * SCALE)
        for art in arts:
            grid = sprite(art)
            sh = len(grid) * px
            sy = y0 + max(0, (row_h - sh) // 2)
            for gy, row in enumerate(grid):
                for gx, c in enumerate(row):
                    if c:
                        d.rectangle(
                            [x + gx * px, sy + gy * px, x + (gx + 1) * px - 1, sy + (gy + 1) * px - 1],
                            fill=c[:3],
                        )
            x += len(grid[0]) * px + 18 * SCALE
    out = DOCS / "pointers.png"
    img.save(out, optimize=True)
    print(out)


# ─── Textcursor wie renderer::draw_cursor ──────────────────────────────────

# (Stil, Beschriftung, halbe Blinkperiode in ms oder None = ruhig) – wie CursorStyle in config.rs
CURSORS = [
    ("block", "Block", None),
    ("beam", "Balken |", None),
    ("underline", "Unterstrich _", None),
    ("c64", "Commodore 64", 333),
    ("dos", "MS-DOS", 229),
    ("amiga", "AmigaShell 1.3", None),
    ("atari", "Atari ST (TOS)", 400),
    ("mac", "Classic Mac OS", 533),
    ("apple2", "Apple IIe", 266),
    ("spectrum", "ZX Spectrum", 320),
]
AMIGA_CURSOR = (0xFF, 0x88, 0x00)


def draw_cursor(d, f, style, x, y, cw, ch, on):
    """Cursor auf einer leeren Zelle (wie am Prompt), `on` = helle Blinkphase."""
    if style == "spectrum":
        if on:
            d.rectangle([x, y, x + cw - 1, y + ch - 1], fill=FG)
        d.text((x, y), "L", font=f, fill=BG if on else FG)
        return
    if not on:
        return
    if style in ("block",):
        d.rectangle([x, y, x + cw - 1, y + ch - 1], fill=CURSOR)
    elif style == "beam":
        d.rectangle([x, y, x + 2 * SCALE - 1, y + ch - 1], fill=CURSOR)
    elif style == "underline":
        d.rectangle([x, y + ch - 2 * SCALE, x + cw - 1, y + ch - 1], fill=CURSOR)
    elif style in ("c64", "atari"):
        d.rectangle([x, y, x + cw - 1, y + ch - 1], fill=FG)
    elif style == "dos":
        h = max(2, ch // 8)
        d.rectangle([x, y + ch - h, x + cw - 1, y + ch - 1], fill=FG)
    elif style == "amiga":
        d.rectangle([x, y, x + cw - 1, y + ch - 1], fill=AMIGA_CURSOR)
    elif style == "mac":
        w = max(1, ch // 16)
        d.rectangle([x, y, x + w - 1, y + ch - 1], fill=FG)
    elif style == "apple2":
        s = max(1, ch // 8)
        for j in range(0, ch, s):
            for i in range(0, cw, s):
                if ((i // s) + (j // s)) % 2 == 0:
                    d.rectangle([x + i, y + j, x + min(i + s, cw) - 1, y + min(j + s, ch) - 1], fill=FG)


def text_cursors_gif():
    f = font(14 * SCALE)
    small = font(11 * SCALE)
    left, top = 14 * SCALE, 10 * SCALE
    bbox = f.getbbox("M")
    cw = round(f.getlength("M"))
    ch = round((bbox[3] - bbox[1]) * 1.6)
    row_h = ch + 10 * SCALE
    label_w = 240 * SCALE
    prompt = "~ $ ls"
    width = label_w + (len(prompt) + 4) * cw + 20 * SCALE
    height = top * 2 + row_h * len(CURSORS)

    # Zeitpunkte, an denen irgendein Cursor umschaltet (3 s, auf GIF-Hundertstel gerundet)
    total = 3000
    events = {0, total}
    for _, _, half in CURSORS:
        if half:
            events.update(range(0, total, half))
    events = sorted(events)

    frames, durations = [], []
    for t0, t1 in zip(events, events[1:]):
        img = Image.new("RGB", (width, height), PANEL)
        d = ImageDraw.Draw(img)
        for i, (style, label, half) in enumerate(CURSORS):
            y = top + i * row_h
            d.text((left, y + 2 * SCALE), label, font=f, fill=FG)
            d.text((left + 150 * SCALE, y + 4 * SCALE), style, font=small, fill=DIM)
            tx = label_w
            d.rectangle([tx - 6 * SCALE, y - 3 * SCALE, width - 10 * SCALE, y + ch + 3 * SCALE], fill=BG)
            d.text((tx, y), prompt, font=f, fill=FG)
            on = half is None or (t0 // half) % 2 == 0
            draw_cursor(d, f, style, tx + (len(prompt) + 1) * cw, y, cw, ch, on)
        frames.append(img)
        durations.append(max(20, round((t1 - t0) / 10) * 10))
    out = DOCS / "text-cursors.gif"
    frames[0].save(out, save_all=True, append_images=frames[1:], duration=durations, loop=0, optimize=True)
    print(out, f"({len(frames)} Bilder)")


if __name__ == "__main__":
    pointers_png()
    text_cursors_gif()
