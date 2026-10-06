//! Applesoft program memory → listing text, so the agent knows what program
//! is in memory instead of reconstructing it from what it typed.
//!
//! NOT-FROM-SCHEMATIC [GK]: the Applesoft line format (link, line number,
//! tokens, 0; a zero link ends the program), the token table $80-$EA, and
//! the zero-page pointers TXTTAB $67 / VARTAB $69.

/// Zero-page pointer to the program's first line.
pub const TXTTAB: u32 = 0x67;
/// Zero-page pointer just past the program (start of variables).
pub const VARTAB: u32 = 0x69;

const TOKENS: [&str; 107] = [
    "END", "FOR", "NEXT", "DATA", "INPUT", "DEL", "DIM", "READ", "GR", "TEXT", "PR#", "IN#",
    "CALL", "PLOT", "HLIN", "VLIN", "HGR2", "HGR", "HCOLOR=", "HPLOT", "DRAW", "XDRAW", "HTAB",
    "HOME", "ROT=", "SCALE=", "SHLOAD", "TRACE", "NOTRACE", "NORMAL", "INVERSE", "FLASH",
    "COLOR=", "POP", "VTAB", "HIMEM:", "LOMEM:", "ONERR", "RESUME", "RECALL", "STORE", "SPEED=",
    "LET", "GOTO", "RUN", "IF", "RESTORE", "&", "GOSUB", "RETURN", "REM", "STOP", "ON", "WAIT",
    "LOAD", "SAVE", "DEF", "POKE", "PRINT", "CONT", "LIST", "CLEAR", "GET", "NEW", "TAB(", "TO",
    "FN", "SPC(", "THEN", "AT", "NOT", "STEP", "+", "-", "*", "/", "^", "AND", "OR", ">", "=",
    "<", "SGN", "INT", "ABS", "USR", "FRE", "SCRN(", "PDL", "POS", "SQR", "RND", "LOG", "EXP",
    "COS", "SIN", "TAN", "ATN", "PEEK", "LEN", "STR$", "VAL", "ASC", "CHR$", "LEFT$", "RIGHT$",
    "MID$",
];

/// List the program in `mem`, which holds the bytes from address `start`
/// (TXTTAB). Stops at the end link, at the end of `mem`, or on a link that
/// doesn't move forward (garbage), so any bytes are safe to hand it.
pub fn list(mem: &[u8], start: u16) -> String {
    let mut out = String::new();
    let mut at = 0usize;
    while at + 4 <= mem.len() {
        let link = u16::from_le_bytes([mem[at], mem[at + 1]]);
        if link == 0 || link <= start.wrapping_add(at as u16) || (link - start) as usize > mem.len() { break; }
        let line = u16::from_le_bytes([mem[at + 2], mem[at + 3]]);
        out.push_str(&format!("{line} "));
        let mut quoted = false;
        for &b in mem[at + 4..].iter().take_while(|&&b| b != 0) {
            match b {
                b'"' => { quoted = !quoted; out.push('"') }
                0x80..=0xEA if !quoted => {
                    let t = TOKENS[(b - 0x80) as usize];
                    // Applesoft LIST spaces keywords; keep it readable.
                    if t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                        if !out.ends_with(' ') { out.push(' '); }
                        out.push_str(t);
                        out.push(' ');
                    } else {
                        out.push_str(t);
                    }
                }
                c if c >= 0x20 && c < 0x7F => out.push(c as char),
                _ => out.push('?'),
            }
        }
        out = out.trim_end().to_string();
        out.push('\n');
        at = (link - start) as usize;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_table_ends_at_mid() {
        assert_eq!(TOKENS[0xEA - 0x80], "MID$");
        assert_eq!(TOKENS[0xBA - 0x80], "PRINT");
        assert_eq!(TOKENS[0x92 - 0x80], "HCOLOR=");
    }

    #[test]
    fn lists_a_tokenized_program() {
        // 10 HGR
        // 20 PRINT "HI TO":GOTO 10
        let mut p = vec![0x07, 0x08, 10, 0, 0x91, 0];
        p.extend([0x18, 0x08, 20, 0, 0xBA, b'"', b'H', b'I', b' ', b'T', b'O', b'"', b':', 0xAB, b'1', b'0', 0]);
        p.extend([0, 0]);
        assert_eq!(list(&p, 0x0801), "10 HGR\n20 PRINT \"HI TO\": GOTO 10\n");
    }

    #[test]
    fn garbage_ends_the_listing_instead_of_looping() {
        assert_eq!(list(&[0x01, 0x08, 10, 0, 0x91, 0], 0x0801), "");
        assert_eq!(list(&[0xFF; 8], 0x0801), "");
    }
}
