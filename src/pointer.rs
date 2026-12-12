//! Mauszeiger im Retro-Stil, als ASCII-Art hinterlegt (jedes Zeichen ein Pixel des Originals,
//! Leerzeichen = durchsichtig; die Farben je Zeichen legt die Palette fest).
//!
//! - `c64`: Pfeil, Textcursor und Hand in Schwarz und C64-Hellblau
//! - `dos`: der Block-Zeiger des DOS-Textmodus, eine Zelle groß: über Text kein Zeiger, sondern
//!   die Zelle unter der Maus invertiert – springt Zelle für Zelle (`App::redraw`); außerhalb
//!   (Tab-Leiste, Rand) ein durchscheinender Block in Zellgröße
//! - `amiga`: der Zeiger der Workbench 1.3 (Rot, Schwarz, Pfirsich) – auch über Text und Links
//! - `amiga3`: derselbe Umriss in den Graustufen der Workbench 2.x/3.x
//! - `atari`: GEM-Mausformen des Atari ST (ARROW, TEXT_CRSR, POINT_HAND), 1 Bit
//! - `mac`: Classic Mac OS (QuickDraw-Pfeil und I-Beam, HyperCard-Hand), 1 Bit
//! - `os2`: OS/2 Warp (weißer Pfeil, I-Beam; über Links der Pfeil)
//!
//! Systeme mit niedriger Auflösung (C64, Amiga) bekommen grobe Pixel (2×),
//! die hochauflösenden (Atari ST mono, Mac, OS/2) feine (1×) – jeweils mal Skalierung.

use winit::event_loop::ActiveEventLoop;
use winit::window::{Cursor, CursorIcon, CustomCursor};

use crate::config::PointerStyle;

type Palette = &'static [(u8, [u8; 4])];

const BLACK: [u8; 4] = [0x00, 0x00, 0x00, 0xff];
const WHITE: [u8; 4] = [0xff, 0xff, 0xff, 0xff];

struct Art {
    rows: &'static [&'static str],
    palette: Palette,
    hotspot: (usize, usize),
    /// Rand um alle gesetzten Pixel (z. B. weiß um einen schwarzen I-Beam, damit er auch auf
    /// dunklem Hintergrund sichtbar ist – das Original hat dort invertiert)
    halo: Option<[u8; 4]>,
}

// ─── C64 ────────────────────────────────────────────────────────────────────

const C64_PALETTE: Palette = &[
    (b'X', BLACK),
    // Hellblau des C64 (Colodore-Palette)
    (b'.', [0x70, 0x6d, 0xeb, 0xff]),
];

const C64_ARROW: Art = Art {
    rows: &[
        "X",
        "XX",
        "X.X",
        "X..X",
        "X...X",
        "X....X",
        "X.....X",
        "X......X",
        "X.......X",
        "X....XXXX",
        "X..X..X",
        "X.X X..X",
        "XX  X..X",
        "     X..X",
        "     X..X",
        "      XX",
    ],
    palette: C64_PALETTE,
    hotspot: (0, 0),
    halo: None,
};

const C64_TEXT: Art = Art {
    rows: &[
        "XXX XXX",
        "X..X..X",
        "XXX.XXX",
        "  X.X",
        "  X.X",
        "  X.X",
        "  X.X",
        "  X.X",
        "  X.X",
        "  X.X",
        "  X.X",
        "XXX.XXX",
        "X..X..X",
        "XXX XXX",
    ],
    palette: C64_PALETTE,
    hotspot: (3, 7),
    halo: None,
};

const C64_HAND: Art = Art {
    rows: &[
        "    XX",
        "   X..X",
        "   X..X",
        "   X..X",
        "   X..XXX",
        "   X..X..XXX",
        "   X..X..X..XX",
        "XX X..X..X..X.X",
        "X..X..........X",
        "X.X...........X",
        "X.............X",
        " X............X",
        "  X..........X",
        "   X.........X",
        "    X.......X",
        "    XXXXXXXXX",
    ],
    palette: C64_PALETTE,
    hotspot: (4, 0),
    halo: None,
};

// ─── Atari ST, Mac: der klassische Pfeil ────────────────────────────────────

/// Klassischer Pfeil (wie der Grafikzeiger des MS-Maustreibers, INT 33h);
/// `X` = Maske (Rand), `.` = Zeiger
const CLASSIC_ARROW: &[&str] = &[
    "XX",
    "X.X",
    "X..X",
    "X...X",
    "X....X",
    "X.....X",
    "X......X",
    "X.......X",
    "X........X",
    "X.....XXXXX",
    "X..X..X",
    "X.X X..X",
    "XX  X..X",
    "     X..X",
    "     X..X",
    "      XX",
];

/// Block-Zeiger von `dos` außerhalb des Textes: Hellgrau des Textmodus, durchscheinend
/// (über Text wird stattdessen die Zelle invertiert gezeichnet)
const DOS_BLOCK: [u8; 4] = [0xaa, 0xaa, 0xaa, 0xb0];

/// GEM: schwarzer Pfeil mit weißer Maske
const ATARI_ARROW: Art = Art {
    rows: CLASSIC_ARROW,
    palette: &[(b'X', WHITE), (b'.', BLACK)],
    hotspot: (0, 0),
    halo: None,
};

/// GEM TEXT_CRSR: schmaler I-Balken mit geraden Querstrichen
const ATARI_TEXT: Art = Art {
    rows: &[
        "XXXXXXX",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "   X",
        "XXXXXXX",
    ],
    palette: &[(b'X', BLACK)],
    hotspot: (3, 7),
    halo: Some(WHITE),
};

/// Zeigende Hand (GEM POINT_HAND, Mac/HyperCard)
const HAND_ROWS: &[&str] = &[
    "     XX",
    "    X..X",
    "    X..X",
    "    X..X",
    "    X..XXX",
    "    X..X..XXX",
    "    X..X..X..XX",
    " XX X..X..X..X.X",
    "X..XX..........X",
    "X...X..........X",
    " X.............X",
    "  X............X",
    "  X...........X",
    "   X..........X",
    "    X........X",
    "    XXXXXXXXXX",
];

const ATARI_HAND: Art = Art {
    rows: HAND_ROWS,
    palette: &[(b'X', BLACK), (b'.', WHITE)],
    hotspot: (5, 0),
    halo: None,
};

/// QuickDraw `arrow`: Daten schwarz, Maske weiß (Hotspot 1,1)
const MAC_ARROW: Art = Art {
    rows: &[
        "WW",
        "WBW",
        "WBBW",
        "WBBBW",
        "WBBBBW",
        "WBBBBBW",
        "WBBBBBBW",
        "WBBBBBBBW",
        "WBBBBBBBBW",
        "WBBBBBWWWWW",
        "WBBWBBW",
        "WBW WBBW",
        "WW  WBBW",
        "W    WBBW",
        "     WBBW",
        "      WWW",
    ],
    palette: &[(b'W', WHITE), (b'B', BLACK)],
    hotspot: (1, 1),
    halo: None,
};

/// QuickDraw `iBeamCursor`
const MAC_TEXT: Art = Art {
    rows: &[
        "BB   BB",
        "  B B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "   B",
        "  B B",
        "BB   BB",
    ],
    palette: &[(b'B', BLACK)],
    hotspot: (3, 8),
    halo: Some(WHITE),
};

const MAC_HAND: Art = Art {
    rows: HAND_ROWS,
    palette: &[(b'X', BLACK), (b'.', WHITE)],
    hotspot: (5, 0),
    halo: None,
};

// ─── OS/2 Warp ──────────────────────────────────────────────────────────────

const OS2_ARROW: Art = Art {
    rows: &[
        "X",
        "XX",
        "X.X",
        "X..X",
        "X...X",
        "X....X",
        "X.....X",
        "X......X",
        "X.......X",
        "X........X",
        "X.........X",
        "X......XXXXX",
        "X...X..X",
        "X..XX..X",
        "X.X  X..X",
        "XX   X..X",
        "X     X..X",
        "      X..X",
        "       XX",
    ],
    palette: &[(b'X', BLACK), (b'.', WHITE)],
    hotspot: (0, 0),
    halo: None,
};

const OS2_TEXT: Art = Art {
    rows: &[
        "XX XX",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "  X",
        "XX XX",
    ],
    palette: &[(b'X', BLACK)],
    hotspot: (2, 8),
    halo: Some(WHITE),
};

// ─── Amiga ──────────────────────────────────────────────────────────────────

/// Umriss des Workbench-Zeigers (Sprite von Kickstart 1.3):
/// `R` = Farbe 17 (Körper), `B` = Farbe 18 (Schattenkante), `W` = Farbe 19 (Lichtkante)
const AMIGA_ROWS: &[&str] = &[
    "RW",
    "BRWW",
    " BRRWW",
    " BRRRRWW",
    "  BRRRRRWW",
    "  BRRRRRRR",
    "   BRRRW",
    "   BRRBRW",
    "    BR BRW",
    "    BR  BRW",
    "         BR",
];

/// Workbench 1.3: Rot, Schwarz, Pfirsich
const AMIGA_ARROW: Art = Art {
    rows: AMIGA_ROWS,
    palette: &[
        (b'R', [0xee, 0x44, 0x44, 0xff]),
        (b'B', BLACK),
        (b'W', [0xee, 0xee, 0xcc, 0xff]),
    ],
    hotspot: (0, 0),
    halo: None,
};

/// Workbench 2.x/3.x: Schwarz, Weiß, Grau
const AMIGA3_ARROW: Art = Art {
    rows: AMIGA_ROWS,
    palette: &[
        (b'R', BLACK),
        (b'B', WHITE),
        (b'W', [0xaa, 0xaa, 0xaa, 0xff]),
    ],
    hotspot: (0, 0),
    halo: None,
};

/// Gezeichnete Zeiger eines Stils (Pfeil, Text, Link) und Größe eines Originalpixels
/// (bei Skalierung 1).
struct Set {
    arrow: &'static Art,
    text: &'static Art,
    hand: &'static Art,
    pixel: f64,
}

/// `None` bei `system` und `dos` (Block in Zellgröße statt gezeichneter Zeiger).
fn set(style: PointerStyle) -> Option<Set> {
    let s = |arrow, text, hand, pixel| Set {
        arrow,
        text,
        hand,
        pixel,
    };
    Some(match style {
        PointerStyle::System | PointerStyle::Dos => return None,
        PointerStyle::C64 => s(&C64_ARROW, &C64_TEXT, &C64_HAND, 2.0),
        PointerStyle::Amiga => s(&AMIGA_ARROW, &AMIGA_ARROW, &AMIGA_ARROW, 2.0),
        PointerStyle::Amiga3 => s(&AMIGA3_ARROW, &AMIGA3_ARROW, &AMIGA3_ARROW, 2.0),
        PointerStyle::Atari => s(&ATARI_ARROW, &ATARI_TEXT, &ATARI_HAND, 1.0),
        PointerStyle::Mac => s(&MAC_ARROW, &MAC_TEXT, &MAC_HAND, 1.0),
        PointerStyle::Os2 => s(&OS2_ARROW, &OS2_TEXT, &OS2_ARROW, 1.0),
    })
}

/// Die eigenen Zeiger eines Fensters; was hier fehlt (Größe ändern), bleibt der des Systems.
pub struct Pointers {
    arrow: CustomCursor,
    text: CustomCursor,
    hand: CustomCursor,
    /// `dos`: über Text den Zeiger ausblenden und die Zelle darunter invertiert zeichnen
    pub cell: bool,
}

impl Pointers {
    /// `cell`: Zellgröße der Schrift in Pixeln (Block von `dos`).
    /// `None` bei `pointer = "system"` oder wenn ein Zeiger nicht erzeugt werden kann.
    pub fn new(
        event_loop: &ActiveEventLoop,
        style: PointerStyle,
        scale: f64,
        cell: (usize, usize),
    ) -> Option<Self> {
        if style == PointerStyle::Dos {
            let block = create(event_loop, block(cell))?;
            return Some(Self {
                arrow: block.clone(),
                text: block.clone(),
                hand: block,
                cell: true,
            });
        }
        let set = set(style)?;
        let px = ((set.pixel * scale).round() as usize).max(1);
        let make = |art: &Art| create(event_loop, rasterize(art, px));
        Some(Self {
            arrow: make(set.arrow)?,
            text: make(set.text)?,
            hand: make(set.hand)?,
            cell: false,
        })
    }

    /// Zeiger zu einem Symbol: Pfeil, Text und Link im Retro-Stil, sonst der des Systems.
    pub fn cursor(&self, icon: CursorIcon) -> Cursor {
        match icon {
            CursorIcon::Default => self.arrow.clone().into(),
            CursorIcon::Text => self.text.clone().into(),
            CursorIcon::Pointer => self.hand.clone().into(),
            other => other.into(),
        }
    }
}

/// Ein Zeiger als Pixelliste (Spalte, Zeile, RGBA) – für die Vorschau im Menü.
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<(usize, usize, [u8; 4])>,
}

/// Die verschiedenen Zeiger eines Stils für die Vorschau (bei `system` und `dos` keine –
/// den DOS-Block zeichnet die Vorschau als invertierte Zelle).
pub fn preview(style: PointerStyle) -> Vec<Sprite> {
    let Some(set) = set(style) else {
        return Vec::new();
    };
    let mut arts: Vec<&Art> = Vec::new();
    for art in [set.arrow, set.text, set.hand] {
        if !arts.iter().any(|a| std::ptr::eq(*a, art)) {
            arts.push(art);
        }
    }
    arts.into_iter().map(sprite).collect()
}

/// Pixel einer Zeichnung, samt Rand (`halo`); dann ist alles um ein Pixel verschoben.
fn sprite(art: &Art) -> Sprite {
    let pad = art.halo.is_some() as usize;
    let w = art.rows.iter().map(|r| r.len()).max().unwrap_or(0) + 2 * pad;
    let h = art.rows.len() + 2 * pad;
    let mut grid: Vec<Option<[u8; 4]>> = vec![None; w * h];
    for (y, row) in art.rows.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            if let Some(&(_, color)) = art.palette.iter().find(|(k, _)| *k == c) {
                grid[(y + pad) * w + x + pad] = Some(color);
            }
        }
    }
    if let Some(halo) = art.halo {
        let set: Vec<bool> = grid.iter().map(Option::is_some).collect();
        for y in 0..h {
            for x in 0..w {
                if set[y * w + x] {
                    continue;
                }
                let near = (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|ny| {
                    (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|nx| set[ny * w + nx])
                });
                if near {
                    grid[y * w + x] = Some(halo);
                }
            }
        }
    }
    let pixels = grid
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.map(|c| (i % w, i / w, c)))
        .collect();
    Sprite { w, h, pixels }
}

/// RGBA-Bild: Breite, Höhe, Hotspot, Pixel
struct Image {
    w: usize,
    h: usize,
    hotspot: (usize, usize),
    rgba: Vec<u8>,
}

/// Block in Zellgröße, Hotspot in der Mitte
fn block((w, h): (usize, usize)) -> Image {
    let (w, h) = (w.max(1), h.max(1));
    Image {
        w,
        h,
        hotspot: (w / 2, h / 2),
        rgba: DOS_BLOCK.repeat(w * h),
    }
}

fn rasterize(art: &Art, px: usize) -> Image {
    let s = sprite(art);
    let (w, h) = (s.w * px, s.h * px);
    let mut rgba = vec![0u8; w * h * 4];
    for (x, y, color) in s.pixels {
        for dy in 0..px {
            let start = ((y * px + dy) * w + x * px) * 4;
            for p in rgba[start..start + px * 4].chunks_exact_mut(4) {
                p.copy_from_slice(&color);
            }
        }
    }
    let pad = art.halo.is_some() as usize;
    let hot = |v: usize| (v + pad) * px + px / 2;
    Image {
        w,
        h,
        hotspot: (hot(art.hotspot.0), hot(art.hotspot.1)),
        rgba,
    }
}

fn create(event_loop: &ActiveEventLoop, img: Image) -> Option<CustomCursor> {
    let source = CustomCursor::from_rgba(
        img.rgba,
        img.w as u16,
        img.h as u16,
        img.hotspot.0 as u16,
        img.hotspot.1 as u16,
    )
    .map_err(|e| log::warn!("Mauszeiger: {e}"))
    .ok()?;
    Some(event_loop.create_custom_cursor(source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotspots_inside_and_on_a_pixel() {
        for style in PointerStyle::ALL {
            let Some(set) = set(style) else { continue };
            for art in [set.arrow, set.text, set.hand] {
                let (x, y) = art.hotspot;
                let row = art.rows[y].as_bytes();
                assert!(x < row.len() && row[x] != b' ', "{style:?}: Hotspot {x},{y}");
                assert!(
                    art.rows
                        .iter()
                        .flat_map(|r| r.bytes())
                        .all(|c| c == b' ' || art.palette.iter().any(|(k, _)| *k == c)),
                    "{style:?}: Zeichen ohne Farbe"
                );
            }
        }
    }

    #[test]
    fn halo_surrounds() {
        let s = sprite(&MAC_TEXT);
        assert_eq!((s.w, s.h), (9, 18));
        // Ecke links oben ist Rand, nicht durchsichtig
        assert!(s.pixels.iter().any(|&(x, y, c)| (x, y) == (0, 0) && c == WHITE));
    }
}
