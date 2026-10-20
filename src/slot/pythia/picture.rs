//! A text picture of the super hi-res screen (Maddy's minesweeper run,
//! 2026-10-20: the model asked for 16 screenshots in a row and could
//! not tell its cells were black on black). Each cell of an 80 x 25 grid
//! (4 x 8 pixels at 320, 8 x 8 at 640) is its most common colour: a
//! colour role's letter when palette 0 holds one of deck's themes (its
//! code names roles, never numbers), else the palette entry's hex digit;
//! a legend gives each letter or digit its $RGB. So a model without
//! vision sees layout and contrast, and one with vision gets both.

/// The grid's size.
pub const COLS: usize = 80;
pub const ROWS: usize = 25;

/// The super hi-res region within bank $E1's $2000-$9FFF.
const SCBS: usize = 0x7D00;
const PALETTES: usize = 0x7E00;

/// QuickDraw II's standard 320 palette, which deck keeps past its roles
/// (deck/theme.py colors()).
const STANDARD_TAIL: [u16; 9] = [0xD00, 0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF, 0x78F, 0xCCC, 0xFFF];

/// deck's themes (libs/deck/theme.py THEMES; a test keeps them equal):
/// 320's roles desk bg fg accent dim warn ok, at entries 0-6; 640's
/// bg (and desk), dim, accent, fg at entries 0-3 of each column group.
const THEMES: [(&str, [u16; 7], [u16; 4]); 3] = [
    ("neon", [0x103, 0x000, 0x0FD, 0xF0A, 0x358, 0xFB0, 0x0F4], [0x000, 0x358, 0xF0A, 0x0FD]),
    ("amber", [0x100, 0x000, 0xFA0, 0xFD5, 0x640, 0xF30, 0xAD0], [0x000, 0x640, 0xFD5, 0xFA0]),
    ("ice", [0x013, 0x002, 0xDEF, 0x6CF, 0x358, 0xF66, 0x8F8], [0x002, 0x358, 0x6CF, 0xDEF]),
];

/// 320's role letters, entries 0-6, and their names.
const ROLES_320: [(char, &str); 7] = [('D', "DESK"), ('B', "BG"), ('F', "FG"), ('A', "ACCENT"), ('d', "DIM"), ('W', "WARN"), ('O', "OK")];
/// 640's, by entry mod 4.
const ROLES_640: [(char, &str); 4] = [('B', "BG and DESK"), ('d', "DIM"), ('A', "ACCENT"), ('F', "FG")];

fn word(shr: &[u8], at: usize) -> u16 {
    (shr[at] as u16 | (shr[at + 1] as u16) << 8) & 0x0FFF
}

/// Palette `p`'s 16 colours.
fn palette(shr: &[u8], p: usize) -> [u16; 16] {
    std::array::from_fn(|i| word(shr, PALETTES + p * 32 + i * 2))
}

/// Which of deck's themes palette 0 holds in `mode` (320 or 640), if any,
/// with every line on palette 0 in that mode.
fn deck_theme(shr: &[u8], mode640: bool) -> Option<&'static str> {
    if (0..200).any(|y| shr[SCBS + y] & 0x8F != if mode640 { 0x80 } else { 0 }) { return None; }
    let p = palette(shr, 0);
    THEMES.iter().find(|(_, r320, r640)| if mode640 {
        (0..16).all(|i| p[i] == r640[i % 4])
    } else {
        p[..7] == r320[..] && p[7..] == STANDARD_TAIL[..]
    }).map(|t| t.0)
}

/// The text picture of `shr` (bank $E1's $2000-$9FFF: pixels, SCBs,
/// palettes), with its heading, grid and legend.
pub fn text_picture(shr: &[u8]) -> String {
    assert_eq!(shr.len(), 0x8000, "bank $E1's $2000-$9FFF");
    // Each cell's colours, counted as (palette, entry).
    let mut cells = vec![[0u16; 256]; COLS * ROWS];
    let mut lines640 = 0;
    for y in 0..200 {
        let scb = shr[SCBS + y];
        let pal = (scb & 0x0F) as usize;
        let row = &shr[y * 160..y * 160 + 160];
        let cy = y * ROWS / 200;
        if scb & 0x80 != 0 {
            lines640 += 1;
            for x in 0..640 {
                let v = (row[x / 4] >> (6 - 2 * (x % 4))) & 3;
                let entry = [8, 12, 0, 4][x % 4] + v as usize;
                cells[cy * COLS + x * COLS / 640][pal * 16 + entry] += 1;
            }
        } else {
            let fill = scb & 0x20 != 0;
            let mut last = 0;
            for x in 0..320 {
                let b = row[x / 2];
                let n = if x % 2 == 0 { b >> 4 } else { b & 0x0F } as usize;
                let n = if fill && n == 0 { last } else { n };
                last = n;
                cells[cy * COLS + x * COLS / 320][pal * 16 + n] += 1;
            }
        }
    }
    let mode640 = lines640 > 100;
    let theme = deck_theme(shr, mode640);
    let dominant: Vec<usize> = cells.iter().map(|c| (0..256).max_by_key(|&k| (c[k], std::cmp::Reverse(k))).unwrap()).collect();
    let letter = |k: usize| -> char {
        let e = k % 16;
        match theme {
            Some(_) if mode640 => ROLES_640[e % 4].0,
            Some(_) if e < 7 => ROLES_320[e].0,
            _ => char::from_digit(e as u32, 16).unwrap().to_ascii_uppercase(),
        }
    };
    let mut out = format!("PICTURE (the super hi-res screen as text, {COLS} x {ROWS}: each cell {} pixels, shown as its most common colour; ",
        if mode640 { "8 x 8" } else { "4 x 8" });
    match theme {
        Some(t) => out.push_str(&format!("palette 0 holds deck's '{t}' theme, so a letter is a role):\n")),
        None => out.push_str("a digit is a palette entry):\n"),
    }
    let rule = format!("  +{}+\n", "-".repeat(COLS));
    out.push_str(&rule);
    for r in 0..ROWS {
        out.push_str("  |");
        out.extend(dominant[r * COLS..(r + 1) * COLS].iter().map(|&k| letter(k)));
        out.push_str("|\n");
    }
    out.push_str(&rule);
    // The legend: what's shown, from the palette most cells use.
    let mut used: Vec<usize> = dominant.clone();
    used.sort_unstable();
    used.dedup();
    let pals: Vec<usize> = { let mut p: Vec<usize> = used.iter().map(|k| k / 16).collect(); p.dedup(); p };
    let main_pal = (0..16).max_by_key(|&p| dominant.iter().filter(|&&k| k / 16 == p).count()).unwrap_or(0);
    let colours = palette(shr, main_pal);
    let mut legend: Vec<String> = vec![];
    for &k in used.iter().filter(|&&k| k / 16 == main_pal) {
        let e = k % 16;
        let name = match theme {
            Some(_) if mode640 => format!(" {}", ROLES_640[e % 4].1),
            Some(_) if e < 7 => format!(" {}", ROLES_320[e].1),
            _ => String::new(),
        };
        let s = format!("{}{name} ${:03X}", letter(k), colours[e]);
        if !legend.contains(&s) { legend.push(s); }
    }
    out.push_str(&format!("  legend: {}", legend.join(", ")));
    if pals.len() > 1 {
        out.push_str(&format!("; lines use palettes {} (colours given are palette {main_pal}'s)",
            pals.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blank 320 screen: palette 0 the standard one, every line on it.
    fn blank() -> Vec<u8> {
        let mut s = vec![0u8; 0x8000];
        let std320 = [0x000, 0x777, 0x841, 0x72C, 0x00F, 0x080, 0xF70, 0xD00, 0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF, 0x78F, 0xCCC, 0xFFF];
        set_palette(&mut s, 0, &std320);
        s
    }

    fn set_palette(s: &mut [u8], p: usize, c: &[u16]) {
        for (i, &v) in c.iter().enumerate() {
            s[PALETTES + p * 32 + i * 2] = v as u8;
            s[PALETTES + p * 32 + i * 2 + 1] = (v >> 8) as u8;
        }
    }

    /// Fill the 320 box (x, y, w, h) with colour n.
    fn fill(s: &mut [u8], x: usize, y: usize, w: usize, h: usize, n: u8) {
        for yy in y..y + h {
            for xx in x..x + w {
                let b = &mut s[yy * 160 + xx / 2];
                *b = if xx % 2 == 0 { (*b & 0x0F) | n << 4 } else { (*b & 0xF0) | n };
            }
        }
    }

    fn grid(p: &str) -> Vec<&str> {
        p.lines().filter_map(|l| l.strip_prefix("  |")).map(|l| l.strip_suffix('|').unwrap()).collect()
    }

    #[test]
    fn a_deck_screen_reads_as_roles_with_a_legend() {
        // amber, as deck.start(320, 'amber') leaves it: the desk, a window
        // (its body BG, its title bar ACCENT), and in it a 16 x 16 cell
        // drawn DIM: the minesweeper's hidden cell.
        let mut s = blank();
        let mut amber: Vec<u16> = THEMES[1].1.to_vec();
        amber.extend(STANDARD_TAIL);
        set_palette(&mut s, 0, &amber);
        fill(&mut s, 40, 40, 120, 80, 1);
        fill(&mut s, 40, 40, 120, 8, 3);
        fill(&mut s, 48, 56, 16, 16, 4);
        let p = text_picture(&s);
        assert!(p.starts_with("PICTURE (the super hi-res screen as text, 80 x 25: each cell 4 x 8 pixels"), "{p}");
        assert!(p.contains("palette 0 holds deck's 'amber' theme, so a letter is a role"), "{p}");
        let g = grid(&p);
        assert_eq!(g.len(), 25);
        assert!(g.iter().all(|l| l.len() == 80));
        let want_a = format!("{}{}{}", "D".repeat(10), "A".repeat(30), "D".repeat(40));
        let want_b = format!("{}{}{}", "D".repeat(10), "B".repeat(30), "D".repeat(40));
        let want7 = format!("{}{}{}{}", "D".repeat(10), "BB", "dddd", format!("{}{}", "B".repeat(24), "D".repeat(40)));
        assert_eq!((g[0], g[4], g[5], g[6], g[7], g[8], g[9]), ("D".repeat(80).as_str(), "D".repeat(80).as_str(), want_a.as_str(), want_b.as_str(), want7.as_str(), want7.as_str(), want_b.as_str()), "{p}");
        assert!(p.ends_with("  legend: D DESK $100, B BG $000, A ACCENT $FD5, d DIM $640"), "{p}");
    }

    #[test]
    fn without_a_deck_theme_cells_are_palette_entries_and_other_palettes_are_said() {
        let mut s = blank();
        fill(&mut s, 0, 0, 160, 200, 15);
        // Lines 192-199 on palette 2, whose entry 15 is red.
        for y in 192..200 { s[SCBS + y] = 2; }
        set_palette(&mut s, 2, &[0; 15].iter().copied().chain([0xF00]).collect::<Vec<u16>>());
        let p = text_picture(&s);
        assert!(p.contains("a digit is a palette entry"), "{p}");
        let g = grid(&p);
        assert_eq!(g[0], format!("{}{}", "F".repeat(40), "0".repeat(40)));
        assert_eq!(g[24], format!("{}{}", "F".repeat(40), "0".repeat(40)));
        assert!(p.ends_with("  legend: 0 $000, F $FFF; lines use palettes 0, 2 (colours given are palette 0's)"), "{p}");
    }

    #[test]
    fn a_640_deck_screen_maps_its_column_groups_to_roles() {
        let mut s = vec![0u8; 0x8000];
        let ice = THEMES[2].2;
        let pal: Vec<u16> = (0..16).map(|i| ice[i % 4]).collect();
        set_palette(&mut s, 0, &pal);
        for y in 0..200 { s[SCBS + y] = 0x80; }
        // The top half FG: every pixel value 3 (each column group's entry 3).
        for b in &mut s[..100 * 160] { *b = 0xFF; }
        let p = text_picture(&s);
        assert!(p.contains("each cell 8 x 8 pixels") && p.contains("deck's 'ice' theme"), "{p}");
        let g = grid(&p);
        assert_eq!((g[0], g[24]), ("F".repeat(80).as_str(), "B".repeat(80).as_str()), "{p}");
        assert!(p.ends_with("legend: B BG and DESK $002, F FG $DEF"), "{p}");
    }

    #[test]
    fn the_themes_are_decks() {
        // libs/deck/theme.py is the truth; these are copies.
        let src = include_str!("../../../libs/deck/theme.py");
        for (name, r320, r640) in THEMES {
            let at = src.find(&format!("'{name}': {{")).unwrap_or_else(|| panic!("{name}"));
            let body = &src[at..at + src[at..].find("    },").unwrap()];
            let hex = |s: &str| u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).unwrap();
            for (role, want) in ["desk", "bg", "fg", "accent", "dim", "warn", "ok"].iter().zip(r320) {
                let k = body.find(&format!("'{role}': ")).unwrap() + role.len() + 4;
                assert_eq!(hex(&body[k..k + 5]), want, "{name} {role}");
            }
            let t = &body[body.find("640: (").unwrap() + 6..];
            let got: Vec<u16> = t[..t.find(')').unwrap()].split(',').map(hex).collect();
            assert_eq!(got, r640, "{name} 640");
        }
        assert!(src.contains("0xD00,\n           0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF, 0x78F, 0xCCC, 0xFFF]"), "the standard tail");
    }
}
