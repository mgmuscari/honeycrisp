//! 65C816 assembler: a ca65-flavoured subset, enough for a boot ROM and for
//! tests that want to assemble small programs.
//!
//! Model: the source is expanded (macros) into a flat list of lines, then
//! assembled in repeated passes. Each pass sees the previous pass's symbol
//! values for forward references. Every operand-size decision is stored per
//! line and only ever grows (dp -> abs -> long), so layout converges; the first
//! pass (>= 2) whose symbols equal the previous pass's and that grew nothing is
//! final, and its bytes and errors are the result.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Image {
    pub base: u32,
    pub bytes: Vec<u8>,
    pub symbols: HashMap<String, u32>,
    /// Which bytes the source emitted (the layout's truth: the fill can't
    /// tell an unused byte from a data byte of the same value).
    pub emitted: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsmError {
    /// 1-based source line (0: not tied to a line).
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for AsmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.msg)
    }
}

impl std::error::Error for AsmError {}

const MAX_PASSES: usize = 64;
const MAX_MACRO_DEPTH: usize = 32;

/// Assemble `src` into an image covering [base, base+size), unused bytes = fill.
pub fn assemble(src: &str, base: u32, size: usize, fill: u8) -> Result<Image, Vec<AsmError>> {
    let flat = expand_macros(src)?;
    let mut prev: HashMap<String, i64> = HashMap::new();
    let mut sizes = vec![0u8; flat.len()];
    for pass in 1..=MAX_PASSES {
        let mut p = Pass::new(&prev, &mut sizes, base, size, fill);
        p.run(&flat);
        let Pass { cur, out, mut errors, grew, written, .. } = p;
        if pass > 1 && !grew && cur == prev {
            if errors.is_empty() {
                let symbols = cur.iter().map(|(k, &v)| (k.clone(), v as u32)).collect();
                return Ok(Image { base, bytes: out, symbols, emitted: written });
            }
            errors.sort_by_key(|e| e.line);
            errors.dedup();
            return Err(errors);
        }
        prev = cur;
    }
    Err(vec![AsmError { line: 0, msg: format!("layout did not converge in {MAX_PASSES} passes") }])
}

// ---------------------------------------------------------------------------
// Lexing

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(i64),
    Id(String),
    Str(Vec<u8>),
    Op(&'static str),
    LP,
    RP,
    LB,
    RB,
    Comma,
    Hash,
    Colon,
}

const OPS2: [&str; 9] = ["<<", ">>", "<=", ">=", "<>", "==", "!=", "&&", "||"];
const OPS1: [&str; 13] = ["+", "-", "*", "/", "%", "&", "|", "^", "~", "<", ">", "=", "!"];

fn is_id_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}
fn is_id(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// One escape sequence after a backslash; `cs` is positioned after the `\`.
fn escape(cs: &[char], i: &mut usize) -> Result<u8, String> {
    let c = *cs.get(*i).ok_or("unterminated escape")?;
    *i += 1;
    Ok(match c {
        'n' => b'\n',
        'r' => b'\r',
        't' => b'\t',
        '0' => 0,
        '"' => b'"',
        '\'' => b'\'',
        '\\' => b'\\',
        'x' | 'X' => {
            let h: String = cs.get(*i..*i + 2).ok_or("bad \\x escape")?.iter().collect();
            *i += 2;
            u8::from_str_radix(&h, 16).map_err(|_| format!("bad \\x escape `\\x{h}`"))?
        }
        _ => return Err(format!("unknown escape `\\{c}`")),
    })
}

fn char_byte(c: char) -> Result<u8, String> {
    if c.is_ascii() { Ok(c as u8) } else { Err(format!("non-ASCII character `{c}`")) }
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let cs: Vec<char> = s.chars().collect();
    let mut t = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        let after_operand = matches!(t.last(), Some(Tok::Num(_) | Tok::Id(_) | Tok::Str(_) | Tok::RP | Tok::RB));
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() {
            let st = i;
            while i < cs.len() && is_id(cs[i]) {
                i += 1;
            }
            let w: String = cs[st..i].iter().collect();
            t.push(Tok::Num(w.parse().map_err(|_| format!("bad number `{w}`"))?));
        } else if c == '$' || (c == '%' && !after_operand && matches!(cs.get(i + 1), Some('0' | '1'))) {
            i += 1;
            let st = i;
            while i < cs.len() && is_id(cs[i]) {
                i += 1;
            }
            let w: String = cs[st..i].iter().collect();
            let radix = if c == '$' { 16 } else { 2 };
            t.push(Tok::Num(i64::from_str_radix(&w, radix).map_err(|_| format!("bad number `{c}{w}`"))?));
        } else if is_id_start(c) || (c == '@' && cs.get(i + 1).is_some_and(|&c| is_id_start(c))) {
            let st = i;
            i += 1;
            while i < cs.len() && is_id(cs[i]) {
                i += 1;
            }
            t.push(Tok::Id(cs[st..i].iter().collect()));
        } else if c == '\'' {
            i += 1;
            let b = match cs.get(i) {
                Some('\\') => {
                    i += 1;
                    escape(&cs, &mut i)?
                }
                Some(&c) => {
                    i += 1;
                    char_byte(c)?
                }
                None => return Err("unterminated character literal".into()),
            };
            if cs.get(i) != Some(&'\'') {
                return Err("unterminated character literal".into());
            }
            i += 1;
            t.push(Tok::Num(b as i64));
        } else if c == '"' {
            i += 1;
            let mut v = Vec::new();
            loop {
                match cs.get(i) {
                    None => return Err("unterminated string".into()),
                    Some('"') => {
                        i += 1;
                        break;
                    }
                    Some('\\') => {
                        i += 1;
                        v.push(escape(&cs, &mut i)?);
                    }
                    Some(&c) => {
                        i += 1;
                        v.push(char_byte(c)?);
                    }
                }
            }
            t.push(Tok::Str(v));
        } else {
            let tok = match c {
                '(' => Some(Tok::LP),
                ')' => Some(Tok::RP),
                '[' => Some(Tok::LB),
                ']' => Some(Tok::RB),
                ',' => Some(Tok::Comma),
                '#' => Some(Tok::Hash),
                ':' => Some(Tok::Colon),
                _ => None,
            };
            if let Some(tok) = tok {
                t.push(tok);
                i += 1;
                continue;
            }
            let two: String = cs[i..(i + 2).min(cs.len())].iter().collect();
            if let Some(op) = OPS2.iter().find(|&&o| o == two) {
                t.push(Tok::Op(op));
                i += 2;
            } else if let Some(op) = OPS1.iter().find(|&&o| o.starts_with(c)) {
                t.push(Tok::Op(op));
                i += 1;
            } else {
                return Err(format!("unexpected character `{c}`"));
            }
        }
    }
    Ok(t)
}

/// Remove a trailing `;` comment, respecting strings and character literals.
fn strip_comment(s: &str) -> &str {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b';' => return &s[..i],
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'\'' => {
                // 'c' or '\e...'
                if b.get(i + 1) == Some(&b'\\') {
                    i += 2;
                    while i < b.len() && b[i] != b'\'' {
                        i += 1;
                    }
                } else if b.get(i + 2) == Some(&b'\'') {
                    i += 2;
                }
            }
            _ => {}
        }
        i += 1;
    }
    s
}

/// Split at top-level commas (outside () and []).
fn split_commas(t: &[Tok]) -> Vec<&[Tok]> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut st = 0;
    for (i, tok) in t.iter().enumerate() {
        match tok {
            Tok::LP | Tok::LB => depth += 1,
            Tok::RP | Tok::RB => depth -= 1,
            Tok::Comma if depth == 0 => {
                parts.push(&t[st..i]);
                st = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&t[st..]);
    parts
}

/// Index of the bracket matching the opener at t[0].
fn matching(t: &[Tok]) -> Option<usize> {
    let mut depth = 0;
    for (i, tok) in t.iter().enumerate() {
        match tok {
            Tok::LP | Tok::LB => depth += 1,
            Tok::RP | Tok::RB => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn is_reg(t: &[Tok], r: &str) -> bool {
    matches!(t, [Tok::Id(s)] if s.eq_ignore_ascii_case(r))
}

// ---------------------------------------------------------------------------
// Expressions

#[derive(Clone, Debug, Default)]
struct Val {
    v: i64,
    /// Symbols this value needed but that are not defined (anywhere yet).
    undef: Vec<String>,
}

impl Val {
    fn known(&self) -> bool {
        self.undef.is_empty()
    }
}

fn prec(op: &str) -> Option<u8> {
    Some(match op {
        "||" => 1,
        "&&" => 2,
        "|" => 3,
        "^" => 4,
        "&" => 5,
        "=" | "==" | "!=" | "<>" => 6,
        "<" | ">" | "<=" | ">=" => 7,
        "<<" | ">>" => 8,
        "+" | "-" => 9,
        "*" | "/" | "%" => 10,
        _ => return None,
    })
}

struct Ev<'a> {
    t: &'a [Tok],
    i: usize,
    pc: i64,
    look: &'a dyn Fn(&str) -> Option<i64>,
    undef: Vec<String>,
}

impl Ev<'_> {
    fn binary(&mut self, min: u8) -> Result<i64, String> {
        let mut l = self.unary()?;
        while let Some(Tok::Op(op)) = self.t.get(self.i) {
            let Some(p) = prec(op).filter(|&p| p >= min) else { break };
            self.i += 1;
            let r = self.binary(p + 1)?;
            let b = |c: bool| c as i64;
            l = match *op {
                "||" => b(l != 0 || r != 0),
                "&&" => b(l != 0 && r != 0),
                "|" => l | r,
                "^" => l ^ r,
                "&" => l & r,
                "=" | "==" => b(l == r),
                "!=" | "<>" => b(l != r),
                "<" => b(l < r),
                ">" => b(l > r),
                "<=" => b(l <= r),
                ">=" => b(l >= r),
                "<<" => l.wrapping_shl(r as u32),
                ">>" => l.wrapping_shr(r as u32),
                "+" => l.wrapping_add(r),
                "-" => l.wrapping_sub(r),
                "*" => l.wrapping_mul(r),
                "/" | "%" if r == 0 => {
                    if self.undef.is_empty() {
                        return Err("division by zero".into());
                    }
                    0
                }
                "/" => l / r,
                "%" => l % r,
                _ => unreachable!(),
            };
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<i64, String> {
        let tok = self.t.get(self.i).cloned();
        self.i += 1;
        Ok(match tok {
            Some(Tok::Op("-")) => self.unary()?.wrapping_neg(),
            Some(Tok::Op("+")) => self.unary()?,
            Some(Tok::Op("~")) => !self.unary()?,
            Some(Tok::Op("!")) => (self.unary()? == 0) as i64,
            Some(Tok::Op("<")) => self.unary()? & 0xFF,
            Some(Tok::Op(">")) => (self.unary()? >> 8) & 0xFF,
            Some(Tok::Op("^")) => (self.unary()? >> 16) & 0xFF,
            Some(Tok::Op("*")) => self.pc,
            Some(Tok::Num(n)) => n,
            Some(Tok::Id(name)) => match (self.look)(&name) {
                Some(v) => v,
                None => {
                    self.undef.push(name);
                    0
                }
            },
            Some(Tok::LP) => {
                let v = self.binary(0)?;
                if self.t.get(self.i) != Some(&Tok::RP) {
                    return Err("missing `)`".into());
                }
                self.i += 1;
                v
            }
            Some(Tok::Str(_)) => return Err("string not allowed in expression".into()),
            Some(t) => return Err(format!("unexpected {t:?} in expression")),
            None => return Err("missing expression".into()),
        })
    }
}

// ---------------------------------------------------------------------------
// Opcode table

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Imp,
    Acc,
    Imm,
    Dp,
    DpX,
    DpY,
    Abs,
    AbsX,
    AbsY,
    Long,
    LongX,
    DpInd,
    DpIndX,
    DpIndY,
    DpIndL,
    DpIndLY,
    Sr,
    SrIndY,
    AbsInd,
    AbsIndX,
    AbsIndL,
    Rel8,
    Rel16,
    Move,
}
use Mode::*;

fn table() -> &'static [(&'static str, Mode, u8)] {
    static T: OnceLock<Vec<(&'static str, Mode, u8)>> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Vec::new();
        for (mn, base) in [("ora", 0x00), ("and", 0x20), ("eor", 0x40), ("adc", 0x60), ("sta", 0x80), ("lda", 0xA0), ("cmp", 0xC0), ("sbc", 0xE0)] {
            for (m, off) in [
                (DpIndX, 0x01), (Sr, 0x03), (Dp, 0x05), (DpIndL, 0x07), (Imm, 0x09), (Abs, 0x0D), (Long, 0x0F),
                (DpIndY, 0x11), (DpInd, 0x12), (SrIndY, 0x13), (DpX, 0x15), (DpIndLY, 0x17), (AbsY, 0x19),
                (AbsX, 0x1D), (LongX, 0x1F),
            ] {
                if !(mn == "sta" && m == Imm) {
                    t.push((mn, m, base + off));
                }
            }
        }
        for (mn, base) in [("asl", 0x00), ("rol", 0x20), ("lsr", 0x40), ("ror", 0x60)] {
            for (m, off) in [(Dp, 0x06), (Acc, 0x0A), (Abs, 0x0E), (DpX, 0x16), (AbsX, 0x1E)] {
                t.push((mn, m, base + off));
            }
        }
        #[rustfmt::skip]
        let rest: &[(&'static str, Mode, u8)] = &[
            ("inc", Acc, 0x1A), ("inc", Dp, 0xE6), ("inc", Abs, 0xEE), ("inc", DpX, 0xF6), ("inc", AbsX, 0xFE),
            ("dec", Acc, 0x3A), ("dec", Dp, 0xC6), ("dec", Abs, 0xCE), ("dec", DpX, 0xD6), ("dec", AbsX, 0xDE),
            ("tsb", Dp, 0x04), ("tsb", Abs, 0x0C), ("trb", Dp, 0x14), ("trb", Abs, 0x1C),
            ("bit", Dp, 0x24), ("bit", Abs, 0x2C), ("bit", DpX, 0x34), ("bit", AbsX, 0x3C), ("bit", Imm, 0x89),
            ("ldx", Imm, 0xA2), ("ldx", Dp, 0xA6), ("ldx", Abs, 0xAE), ("ldx", DpY, 0xB6), ("ldx", AbsY, 0xBE),
            ("ldy", Imm, 0xA0), ("ldy", Dp, 0xA4), ("ldy", Abs, 0xAC), ("ldy", DpX, 0xB4), ("ldy", AbsX, 0xBC),
            ("stx", Dp, 0x86), ("stx", Abs, 0x8E), ("stx", DpY, 0x96),
            ("sty", Dp, 0x84), ("sty", Abs, 0x8C), ("sty", DpX, 0x94),
            ("stz", Dp, 0x64), ("stz", DpX, 0x74), ("stz", Abs, 0x9C), ("stz", AbsX, 0x9E),
            ("cpx", Imm, 0xE0), ("cpx", Dp, 0xE4), ("cpx", Abs, 0xEC),
            ("cpy", Imm, 0xC0), ("cpy", Dp, 0xC4), ("cpy", Abs, 0xCC),
            ("jmp", Abs, 0x4C), ("jmp", Long, 0x5C), ("jmp", AbsInd, 0x6C), ("jmp", AbsIndX, 0x7C), ("jmp", AbsIndL, 0xDC),
            ("jml", Long, 0x5C), ("jml", AbsIndL, 0xDC),
            ("jsr", Abs, 0x20), ("jsr", AbsIndX, 0xFC), ("jsl", Long, 0x22),
            ("bpl", Rel8, 0x10), ("bmi", Rel8, 0x30), ("bvc", Rel8, 0x50), ("bvs", Rel8, 0x70),
            ("bra", Rel8, 0x80), ("bcc", Rel8, 0x90), ("bcs", Rel8, 0xB0), ("bne", Rel8, 0xD0), ("beq", Rel8, 0xF0),
            ("brl", Rel16, 0x82), ("per", Rel16, 0x62),
            ("pea", Imm, 0xF4), ("pei", DpInd, 0xD4),
            ("mvp", Move, 0x44), ("mvn", Move, 0x54),
            ("rep", Imm, 0xC2), ("sep", Imm, 0xE2),
            ("brk", Imm, 0x00), ("cop", Imm, 0x02), ("wdm", Imm, 0x42),
            ("php", Imp, 0x08), ("phd", Imp, 0x0B), ("clc", Imp, 0x18), ("tcs", Imp, 0x1B),
            ("plp", Imp, 0x28), ("pld", Imp, 0x2B), ("sec", Imp, 0x38), ("tsc", Imp, 0x3B),
            ("rti", Imp, 0x40), ("pha", Imp, 0x48), ("phk", Imp, 0x4B), ("cli", Imp, 0x58),
            ("phy", Imp, 0x5A), ("tcd", Imp, 0x5B), ("rts", Imp, 0x60), ("pla", Imp, 0x68),
            ("rtl", Imp, 0x6B), ("sei", Imp, 0x78), ("ply", Imp, 0x7A), ("tdc", Imp, 0x7B),
            ("dey", Imp, 0x88), ("txa", Imp, 0x8A), ("phb", Imp, 0x8B), ("tya", Imp, 0x98),
            ("txs", Imp, 0x9A), ("txy", Imp, 0x9B), ("tay", Imp, 0xA8), ("tax", Imp, 0xAA),
            ("plb", Imp, 0xAB), ("clv", Imp, 0xB8), ("tsx", Imp, 0xBA), ("tyx", Imp, 0xBB),
            ("iny", Imp, 0xC8), ("dex", Imp, 0xCA), ("wai", Imp, 0xCB), ("cld", Imp, 0xD8),
            ("phx", Imp, 0xDA), ("stp", Imp, 0xDB), ("inx", Imp, 0xE8), ("nop", Imp, 0xEA),
            ("xba", Imp, 0xEB), ("sed", Imp, 0xF8), ("plx", Imp, 0xFA), ("xce", Imp, 0xFB),
        ];
        t.extend_from_slice(rest);
        t
    })
}

fn opcode(mn: &str, m: Mode) -> Option<u8> {
    table().iter().find(|e| e.0 == mn && e.1 == m).map(|e| e.2)
}

fn is_mnemonic(mn: &str) -> bool {
    table().iter().any(|e| e.0 == mn)
}

fn alias(mn: &str) -> &str {
    match mn {
        "blt" => "bcc",
        "bge" => "bcs",
        "ina" => "inc",
        "dea" => "dec",
        _ => mn,
    }
}

/// Operand-size class for the auto-sized modes; stored per line and only grown.
const SZ_DP: u8 = 1;
const SZ_ABS: u8 = 2;
const SZ_LONG: u8 = 3;

// ---------------------------------------------------------------------------
// Operand syntax

#[derive(Clone, Copy)]
enum Ind {
    Plain,
    X,
    Y,
    SY,
}

#[derive(Clone, Copy)]
enum Operand<'t> {
    None,
    Acc,
    Imm(&'t [Tok]),
    Dir { force: Option<u8>, e: &'t [Tok], idx: Option<char> },
    Ind { force: Option<u8>, e: &'t [Tok], kind: Ind },
    IndL { force: Option<u8>, e: &'t [Tok], y: bool },
}

/// Strip a ca65 size prefix `z:` / `a:` / `f:`.
fn size_prefix(t: &[Tok]) -> (Option<u8>, &[Tok]) {
    if let [Tok::Id(s), Tok::Colon, rest @ ..] = t {
        let f = match s.to_ascii_lowercase().as_str() {
            "z" => Some(SZ_DP),
            "a" => Some(SZ_ABS),
            "f" => Some(SZ_LONG),
            _ => None,
        };
        if f.is_some() {
            return (f, rest);
        }
    }
    (None, t)
}

fn parse_operand(t: &[Tok]) -> Result<Operand<'_>, String> {
    if t.is_empty() {
        return Ok(Operand::None);
    }
    if is_reg(t, "a") {
        return Ok(Operand::Acc);
    }
    if t[0] == Tok::Hash {
        return Ok(Operand::Imm(&t[1..]));
    }
    let last = t.len() - 1;
    let tail_y = |m: usize| m + 2 == last && t[m + 1] == Tok::Comma && is_reg(&t[m + 2..], "y");
    if t[0] == Tok::LB {
        let m = matching(t).ok_or("missing `]`")?;
        if m == last || tail_y(m) {
            let (force, e) = size_prefix(&t[1..m]);
            return Ok(Operand::IndL { force, e, y: m != last });
        }
        return Err("bad `[...]` operand".into());
    }
    if t[0] == Tok::LP {
        let m = matching(t).ok_or("missing `)`")?;
        if m == last || tail_y(m) {
            let inner = split_commas(&t[1..m]);
            let kind = match (inner.len(), m == last) {
                (1, true) => Ind::Plain,
                (1, false) => Ind::Y,
                (2, true) if is_reg(inner[1], "x") => Ind::X,
                (2, false) if is_reg(inner[1], "s") => Ind::SY,
                _ => return Err("bad indirect operand".into()),
            };
            let (force, e) = size_prefix(inner[0]);
            return Ok(Operand::Ind { force, e, kind });
        }
    }
    let parts = split_commas(t);
    let idx = match parts.len() {
        1 => None,
        2 => Some(match parts[1] {
            p if is_reg(p, "x") => 'x',
            p if is_reg(p, "y") => 'y',
            p if is_reg(p, "s") => 's',
            _ => return Err("bad index register".into()),
        }),
        _ => return Err("too many operands".into()),
    };
    let (force, e) = size_prefix(parts[0]);
    Ok(Operand::Dir { force, e, idx })
}

// ---------------------------------------------------------------------------
// Macros (expanded once, before the passes)

struct Macro {
    params: Vec<String>,
    body: Vec<String>,
}

fn first_word(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    (&s[..end], s[end..].trim())
}

/// `name:` at the start of a line -> (name, rest).
fn leading_label(s: &str) -> Option<(&str, &str)> {
    let b = s.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'@'));
    if !b.get(i).is_some_and(|&c| is_id_start(c as char)) {
        return None;
    }
    while b.get(i).is_some_and(|&c| is_id(c as char)) {
        i += 1;
    }
    (b.get(i) == Some(&b':')).then(|| (&s[..i], s[i + 1..].trim()))
}

/// Whole-word replacement of macro parameters, outside strings/char literals.
fn substitute(line: &str, map: &HashMap<&str, &str>) -> String {
    let cs: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let word = |c: char| is_id(c) || matches!(c, '.' | '@' | '$');
    while i < cs.len() {
        let c = cs[i];
        if c == '"' {
            let st = i;
            i += 1;
            while i < cs.len() && cs[i] != '"' {
                i += if cs[i] == '\\' { 2 } else { 1 };
            }
            i = (i + 1).min(cs.len());
            out.extend(&cs[st..i]);
        } else if c == ';' {
            out.extend(&cs[i..]);
            break;
        } else if word(c) {
            let st = i;
            while i < cs.len() && word(cs[i]) {
                i += 1;
            }
            let w: String = cs[st..i].iter().collect();
            out.push_str(map.get(w.as_str()).copied().unwrap_or(&w));
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Split raw argument text at top-level commas (outside quotes and brackets).
fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0;
    let mut cs = s.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '"' => {
                cur.push(c);
                while let Some(d) = cs.next() {
                    cur.push(d);
                    if d == '\\' {
                        if let Some(e) = cs.next() {
                            cur.push(e);
                        }
                    } else if d == '"' {
                        break;
                    }
                }
            }
            '\'' => {
                cur.push(c);
                for d in cs.by_ref() {
                    cur.push(d);
                    if d == '\'' && cur.len() > 2 {
                        break;
                    }
                }
            }
            '(' | '[' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => out.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

fn expand_macros(src: &str) -> Result<Vec<(usize, String)>, Vec<AsmError>> {
    let mut macros: HashMap<String, Macro> = HashMap::new();
    let mut plain = Vec::new();
    let mut errors = Vec::new();
    let mut open: Option<(usize, String, Macro)> = None;
    for (n, raw) in src.lines().enumerate() {
        let line = n + 1;
        let code = strip_comment(raw).trim();
        let (w, rest) = first_word(code);
        let w = w.to_ascii_lowercase();
        if let Some((_, _, m)) = open.as_mut() {
            if w == ".endmacro" || w == ".endmac" {
                let (_, name, m) = open.take().unwrap();
                macros.insert(name, m);
            } else if w == ".macro" {
                errors.push(AsmError { line, msg: "nested .macro definition".into() });
            } else {
                m.body.push(raw.to_string());
            }
        } else if w == ".macro" {
            let (name, params) = first_word(rest);
            if name.is_empty() {
                errors.push(AsmError { line, msg: ".macro needs a name".into() });
            }
            let params = split_args(params);
            open = Some((line, name.to_string(), Macro { params, body: Vec::new() }));
        } else if w == ".endmacro" || w == ".endmac" {
            errors.push(AsmError { line, msg: ".endmacro without .macro".into() });
        } else {
            plain.push((line, raw.to_string()));
        }
    }
    if let Some((line, name, _)) = open {
        errors.push(AsmError { line, msg: format!("macro `{name}` missing .endmacro") });
    }
    let mut flat = Vec::new();
    for (line, text) in plain {
        expand_line(&macros, line, &text, 0, &mut flat, &mut errors);
    }
    if errors.is_empty() { Ok(flat) } else { Err(errors) }
}

fn expand_line(
    macros: &HashMap<String, Macro>,
    line: usize,
    text: &str,
    depth: usize,
    flat: &mut Vec<(usize, String)>,
    errors: &mut Vec<AsmError>,
) {
    let code = strip_comment(text).trim();
    let (label, stmt) = match leading_label(code) {
        Some((l, rest)) => (Some(l), rest),
        None => (None, code),
    };
    let (w, args) = first_word(stmt);
    let Some(m) = macros.get(w) else {
        flat.push((line, text.to_string()));
        return;
    };
    if depth >= MAX_MACRO_DEPTH {
        errors.push(AsmError { line, msg: format!("macro `{w}` nested too deeply") });
        return;
    }
    let args = split_args(args);
    if args.len() > m.params.len() {
        errors.push(AsmError { line, msg: format!("macro `{w}` takes {} arguments, got {}", m.params.len(), args.len()) });
        return;
    }
    if let Some(l) = label {
        flat.push((line, format!("{l}:")));
    }
    let map: HashMap<&str, &str> =
        m.params.iter().enumerate().map(|(i, p)| (p.as_str(), args.get(i).map_or("", |a| a.as_str()))).collect();
    for body in &m.body {
        expand_line(macros, line, &substitute(body, &map), depth + 1, flat, errors);
    }
}

// ---------------------------------------------------------------------------
// One pass

struct Cond {
    line: usize,
    active: bool,
    parent: bool,
    seen_else: bool,
}

struct Pass<'p> {
    prev: &'p HashMap<String, i64>,
    cur: HashMap<String, i64>,
    defined: HashSet<String>,
    sizes: &'p mut [u8],
    grew: bool,
    scope: String,
    pc: i64,
    a16: bool,
    i16: bool,
    base: i64,
    out: Vec<u8>,
    oob: Option<i64>,
    /// Bytes emitted so far, and the bank the current .org started in:
    /// a byte emitted twice (two sections overlapping) or a section
    /// running into the next bank is an error, not a silent overwrite
    /// (modem U7: bank $FD ran 4 bytes onto $FE's signature).
    written: Vec<bool>,
    org_bank: Option<i64>,
    clash: Option<String>,
    conds: Vec<Cond>,
    errors: Vec<AsmError>,
    line: usize,
}

type R<T = ()> = Result<T, String>;

impl<'p> Pass<'p> {
    fn new(prev: &'p HashMap<String, i64>, sizes: &'p mut [u8], base: u32, size: usize, fill: u8) -> Self {
        Pass {
            prev,
            cur: HashMap::new(),
            defined: HashSet::new(),
            sizes,
            grew: false,
            scope: String::new(),
            pc: 0,
            a16: false,
            i16: false,
            base: base as i64,
            out: vec![fill; size],
            oob: None,
            written: vec![false; size],
            org_bank: None,
            clash: None,
            conds: Vec::new(),
            errors: Vec::new(),
            line: 0,
        }
    }

    fn err(&mut self, msg: impl Into<String>) {
        self.errors.push(AsmError { line: self.line, msg: msg.into() });
    }

    fn run(&mut self, flat: &[(usize, String)]) {
        for (idx, (line, text)) in flat.iter().enumerate() {
            self.line = *line;
            self.oob = None;
            self.clash = None;
            if let Err(e) = self.statement(idx, strip_comment(text).trim()) {
                self.err(e);
            }
            if let Some(c) = self.clash.take() {
                self.err(c);
            }
            if let Some(a) = self.oob {
                let end = self.base + self.out.len() as i64;
                self.err(format!("address ${a:06X} outside image ${:06X}-${:06X}", self.base, end - 1));
            }
        }
        while let Some(c) = self.conds.pop() {
            self.errors.push(AsmError { line: c.line, msg: ".if without .endif".into() });
        }
    }

    // --- symbols ---

    fn qualify(&self, name: &str) -> String {
        if name.starts_with('@') { format!("{}{}", self.scope, name) } else { name.to_string() }
    }

    fn lookup(&self, name: &str, strict: bool) -> Option<i64> {
        let q = self.qualify(name);
        self.cur.get(&q).or(if strict { None } else { self.prev.get(&q) }).copied()
    }

    fn define(&mut self, name: &str, v: &Val) -> R {
        let q = self.qualify(name);
        if !self.defined.insert(q.clone()) {
            return Err(format!("`{q}` already defined"));
        }
        if v.known() {
            self.cur.insert(q, v.v);
        }
        Ok(())
    }

    fn eval_with(&self, t: &[Tok], strict: bool) -> R<Val> {
        let look = |n: &str| self.lookup(n, strict);
        let mut ev = Ev { t, i: 0, pc: self.pc, look: &look, undef: Vec::new() };
        let v = ev.binary(0)?;
        if ev.i != t.len() {
            return Err(format!("unexpected {:?} in expression", t[ev.i]));
        }
        Ok(Val { v, undef: ev.undef })
    }

    /// Evaluate; undefined symbols are reported (only the final pass's errors
    /// survive) and read as 0, so layout never depends on definedness.
    fn eval(&mut self, t: &[Tok]) -> R<Val> {
        let v = self.eval_with(t, false)?;
        for u in &v.undef {
            self.err(format!("undefined symbol `{u}`"));
        }
        Ok(v)
    }

    // --- output ---

    fn emit(&mut self, b: u8) {
        let off = self.pc - self.base;
        if off >= 0 && (off as usize) < self.out.len() {
            let i = off as usize;
            if self.written[i] && self.clash.is_none() {
                self.clash = Some(format!("${:06X} emitted twice: this section overlaps an earlier one", self.pc));
            }
            if let Some(bank) = self.org_bank {
                if self.pc >> 16 != bank && self.clash.is_none() {
                    self.clash = Some(format!("${:06X}: this section runs past the end of bank ${bank:02X}", self.pc));
                }
            }
            self.written[i] = true;
            self.out[i] = b;
        } else if self.oob.is_none() {
            self.oob = Some(self.pc);
        }
        // Not masked: after the last byte of bank $FF, `*` reads $1000000
        // (anything emitted there is outside every image anyway).
        self.pc += 1;
    }

    fn emit_n(&mut self, v: i64, n: usize) {
        for i in 0..n {
            self.emit((v >> (8 * i)) as u8);
        }
    }

    // --- statements ---

    fn statement(&mut self, idx: usize, s: &str) -> R {
        let (w, rest) = first_word(s);
        let wl = w.to_ascii_lowercase();
        match wl.as_str() {
            ".if" => return self.cond_if(rest),
            ".else" => {
                let c = self.conds.last_mut().ok_or(".else without .if")?;
                if c.seen_else {
                    return Err("duplicate .else".into());
                }
                c.seen_else = true;
                c.active = c.parent && !c.active;
                return Ok(());
            }
            ".endif" => return self.conds.pop().map(|_| ()).ok_or_else(|| ".endif without .if".into()),
            _ => {}
        }
        if self.conds.last().is_some_and(|c| !c.active) || s.is_empty() {
            return Ok(());
        }
        let mut s = s;
        if let Some((label, rest)) = leading_label(s) {
            let pc = Val { v: self.pc, undef: vec![] };
            if !label.starts_with('@') {
                self.scope = label.to_string();
            }
            self.define(label, &pc)?;
            s = rest;
            if s.is_empty() {
                return Ok(());
            }
        }
        if let Some(eq) = constant_def(s) {
            let t = lex(&s[eq + 1..])?;
            let v = self.eval(&t)?;
            return self.define(s[..eq].trim(), &v);
        }
        let (w, rest) = first_word(s);
        let wl = w.to_ascii_lowercase();
        let t = lex(rest)?;
        if wl.starts_with('.') {
            self.directive(&wl, &t)
        } else {
            self.instruction(idx, alias(&wl), &t)
        }
    }

    fn cond_if(&mut self, rest: &str) -> R {
        let parent = self.conds.last().is_none_or(|c| c.active);
        let mut active = false;
        let res = if parent {
            (|| {
                let v = self.eval_with(&lex(rest)?, true)?;
                if !v.known() {
                    return Err(format!(".if needs values known in pass 1 (undefined: {})", v.undef.join(", ")));
                }
                active = v.v != 0;
                Ok(())
            })()
        } else {
            Ok(())
        };
        self.conds.push(Cond { line: self.line, active, parent, seen_else: false });
        res
    }

    fn directive(&mut self, d: &str, t: &[Tok]) -> R {
        let args = if t.is_empty() { Vec::new() } else { split_commas(t) };
        let nargs = |lo: usize, hi: usize| {
            if args.len() < lo || args.len() > hi { Err(format!("{d}: wrong number of arguments")) } else { Ok(()) }
        };
        match d {
            ".org" => {
                nargs(1, 1)?;
                self.pc = self.eval(args[0])?.v & 0xFF_FFFF;
                self.org_bank = Some(self.pc >> 16);
            }
            ".byte" | ".ascii" | ".asciiz" | ".hibytes" => {
                nargs(1, usize::MAX)?;
                let hi = if d == ".hibytes" { 0x80 } else { 0 };
                for a in &args {
                    if let [Tok::Str(s)] = a {
                        for &c in s {
                            self.emit(c | hi);
                        }
                    } else {
                        let v = self.eval(a)?.v;
                        check_range(v, 1)?;
                        self.emit(v as u8 | hi);
                    }
                }
                if d == ".asciiz" {
                    self.emit(0);
                }
            }
            ".word" | ".long" | ".dword" => {
                nargs(1, usize::MAX)?;
                let n = match d {
                    ".word" => 2,
                    ".long" => 3,
                    _ => 4,
                };
                for a in &args {
                    let v = self.eval(a)?.v;
                    // .word, like absolute operands, ignores bank bits.
                    if n == 2 { check_abs(v)? } else { check_range(v, n)? }
                    self.emit_n(v, n);
                }
            }
            ".res" | ".align" => {
                nargs(1, 2)?;
                let n = self.eval(args[0])?.v;
                let fill = match args.get(1) {
                    Some(f) => {
                        let v = self.eval(f)?.v;
                        check_range(v, 1)?;
                        Some(v as u8)
                    }
                    None => None,
                };
                let count = if d == ".res" {
                    if n < 0 {
                        return Err(".res count is negative".into());
                    }
                    n
                } else {
                    if n <= 0 {
                        return Err(".align needs a positive boundary".into());
                    }
                    (n - self.pc % n) % n
                };
                match fill {
                    Some(f) => (0..count).for_each(|_| self.emit(f)),
                    None => self.pc = (self.pc + count) & 0xFF_FFFF,
                }
            }
            ".a8" | ".a16" | ".i8" | ".i16" => {
                nargs(0, 0)?;
                match d {
                    ".a8" => self.a16 = false,
                    ".a16" => self.a16 = true,
                    ".i8" => self.i16 = false,
                    _ => self.i16 = true,
                }
            }
            ".assert" => {
                nargs(1, 2)?;
                let v = self.eval(args[0])?;
                if v.known() && v.v == 0 {
                    let msg = match args.get(1) {
                        Some([Tok::Str(s)]) => String::from_utf8_lossy(s).into_owned(),
                        Some(_) => return Err(".assert message must be a string".into()),
                        None => String::new(),
                    };
                    return Err(format!("assertion failed: {msg}"));
                }
            }
            _ => return Err(format!("unknown directive `{d}`")),
        }
        Ok(())
    }

    fn instruction(&mut self, idx: usize, mn: &str, t: &[Tok]) -> R {
        if !is_mnemonic(mn) {
            return Err(format!("unknown mnemonic `{mn}`"));
        }
        let no_mode = || format!("addressing mode not available for `{mn}`");
        // Block moves: `mvn src,dst`; object code is opcode, dst, src.
        if let Some(op) = opcode(mn, Move) {
            let args = split_commas(t);
            if args.len() != 2 {
                return Err(format!("{mn} needs two bank operands: src,dst"));
            }
            let mut banks = [0i64; 2];
            for (b, a) in banks.iter_mut().zip(&args) {
                let a = a.strip_prefix(&[Tok::Hash]).unwrap_or(a);
                let v = self.eval(a)?.v;
                *b = if v > 0xFF { (v >> 16) & 0xFF } else { v };
                check_range(*b, 1)?;
            }
            self.emit(op);
            self.emit(banks[1] as u8);
            self.emit(banks[0] as u8);
            return Ok(());
        }
        let operand = parse_operand(t)?;
        // Relative branches.
        for (m, n) in [(Rel8, 2), (Rel16, 3)] {
            if let Some(op) = opcode(mn, m) {
                let Operand::Dir { force: None, e, idx: None } = operand else { return Err(no_mode()) };
                let v = self.eval(e)?;
                let next = (self.pc + n) & 0xFFFF;
                let off = ((v.v & 0xFFFF) - next) as u16 as i16 as i64;
                if v.known() {
                    if v.v > 0xFFFF && v.v >> 16 != self.pc >> 16 {
                        self.err(format!("branch target ${:06X} is not in bank ${:02X}", v.v, self.pc >> 16));
                    } else if n == 2 && !(-128..=127).contains(&off) {
                        self.err(format!("branch out of range ({off} bytes)"));
                    }
                }
                self.emit(op);
                self.emit_n(off, (n - 1) as usize);
                return Ok(());
            }
        }
        // Single-mode immediates: signatures, PEA.
        if matches!(mn, "brk" | "cop" | "wdm" | "pea") {
            let op = opcode(mn, Imm).unwrap();
            let e = match operand {
                Operand::None if mn != "pea" => None,
                Operand::Imm(e) | Operand::Dir { force: None, e, idx: None } => Some(e),
                _ => return Err(no_mode()),
            };
            let v = match e {
                Some(e) => self.eval(e)?.v,
                None => 0,
            };
            self.emit(op);
            if mn == "pea" {
                check_abs(v)?;
                self.emit_n(v, 2);
            } else {
                check_range(v, 1)?;
                self.emit(v as u8);
            }
            return Ok(());
        }
        match operand {
            Operand::None => {
                let op = opcode(mn, Imp).or_else(|| opcode(mn, Acc)).ok_or_else(|| format!("`{mn}` needs an operand"))?;
                self.emit(op);
            }
            Operand::Acc => self.emit(opcode(mn, Acc).ok_or_else(no_mode)?),
            Operand::Imm(e) => {
                let op = opcode(mn, Imm).ok_or_else(no_mode)?;
                let w = match mn {
                    "adc" | "and" | "bit" | "cmp" | "eor" | "lda" | "ora" | "sbc" => 1 + self.a16 as usize,
                    "cpx" | "cpy" | "ldx" | "ldy" => 1 + self.i16 as usize,
                    _ => 1,
                };
                let v = self.eval(e)?.v;
                check_range(v, w)?;
                self.emit(op);
                self.emit_n(v, w);
            }
            Operand::Ind { force, e, kind } => {
                let (abs, dp) = match kind {
                    Ind::Plain => (Some(AbsInd), DpInd),
                    Ind::X => (Some(AbsIndX), DpIndX),
                    Ind::Y => (None, DpIndY),
                    Ind::SY => (None, SrIndY),
                };
                self.single_mode(mn, abs, dp, force, e)?;
            }
            Operand::IndL { force, e, y } => {
                let abs = if y { None } else { Some(AbsIndL) };
                self.single_mode(mn, abs, if y { DpIndLY } else { DpIndL }, force, e)?;
            }
            Operand::Dir { force, e, idx: Some('s') } => self.single_mode(mn, None, Sr, force, e)?,
            Operand::Dir { force, e, idx: ix } => {
                let modes = match ix {
                    None => [Some(Dp), Some(Abs), Some(Long)],
                    Some('x') => [Some(DpX), Some(AbsX), Some(LongX)],
                    _ => [Some(DpY), Some(AbsY), None],
                };
                let mut avail = [None; 3];
                for (k, m) in modes.iter().enumerate() {
                    avail[k] = m.and_then(|m| opcode(mn, m));
                }
                // JMP picks long only when forced (f:); JML/JSL are the long forms.
                let auto_avail = if mn == "jmp" { [avail[0], avail[1], None] } else { avail };
                let v = self.eval(e)?;
                let sz = match force {
                    Some(f) => {
                        if avail[f as usize - 1].is_none() {
                            return Err(no_mode());
                        }
                        f
                    }
                    None => self.auto_size(idx, &auto_avail, &v)?,
                };
                let op = avail[sz as usize - 1].unwrap();
                self.emit(op);
                self.emit_n(v.v, sz as usize);
            }
        }
        Ok(())
    }

    /// Modes with one operand size: dp-class (value must fit unless `z:`) or,
    /// where the mnemonic has it, the absolute variant (JMP/JSR/JML indirect).
    fn single_mode(&mut self, mn: &str, abs: Option<Mode>, dp: Mode, force: Option<u8>, e: &[Tok]) -> R {
        let v = self.eval(e)?;
        if let Some(op) = abs.and_then(|m| opcode(mn, m)) {
            if force.is_some_and(|f| f != SZ_ABS) {
                return Err(format!("addressing mode not available for `{mn}`"));
            }
            check_abs(v.v)?;
            self.emit(op);
            self.emit_n(v.v, 2);
            return Ok(());
        }
        let op = opcode(mn, dp).ok_or_else(|| format!("addressing mode not available for `{mn}`"))?;
        match force {
            Some(SZ_DP) => {}
            Some(_) => return Err(format!("only a direct-page operand is possible for `{mn}` here")),
            None if !(0..=0xFF).contains(&v.v) => {
                return Err(format!("direct-page operand ${:X} out of range", v.v));
            }
            None => {}
        }
        self.emit(op);
        self.emit(v.v as u8);
        Ok(())
    }

    /// Pick dp/abs/long for an auto-sized operand; never smaller than the
    /// size this line had in an earlier pass.
    fn auto_size(&mut self, idx: usize, avail: &[Option<u8>; 3], v: &Val) -> R<u8> {
        let has = |sz: u8| avail[sz as usize - 1].is_some();
        let sizes: Vec<u8> = (SZ_DP..=SZ_LONG).filter(|&s| has(s)).collect();
        if sizes.is_empty() {
            return Err("addressing mode not available".into());
        }
        let limit = |sz: u8| match sz {
            SZ_DP => 0xFF,
            SZ_ABS => 0xFFFF,
            _ => 0xFF_FFFF,
        };
        let needed = if v.known() {
            match sizes.iter().find(|&&s| (0..=limit(s)).contains(&v.v)) {
                Some(&s) => s,
                None if has(SZ_ABS) && (0..=0xFF_FFFF).contains(&v.v) => SZ_ABS, // bank bits ignored
                None => {
                    self.err(format!("operand ${:X} out of range for this addressing mode", v.v));
                    *sizes.last().unwrap()
                }
            }
        } else if has(SZ_ABS) {
            SZ_ABS
        } else {
            sizes[0]
        };
        let want = needed.max(self.sizes[idx]);
        let sz = sizes.iter().copied().find(|&s| s >= want).unwrap_or(*sizes.last().unwrap());
        if sz > self.sizes[idx] {
            self.sizes[idx] = sz;
            self.grew = true;
        }
        Ok(sz)
    }
}

/// `name = expr` (but not `==`) -> index of the `=`.
fn constant_def(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'@'));
    if !b.get(i).is_some_and(|&c| is_id_start(c as char)) {
        return None;
    }
    while b.get(i).is_some_and(|&c| is_id(c as char)) {
        i += 1;
    }
    while b.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
        i += 1;
    }
    (b.get(i) == Some(&b'=') && b.get(i + 1) != Some(&b'=')).then_some(i)
}

/// An n-byte field accepts signed or unsigned n-byte values.
fn check_range(v: i64, n: usize) -> R {
    let bits = 8 * n as u32;
    if v < -(1i64 << (bits - 1)) || v > (1i64 << bits) - 1 {
        return Err(format!("value ${v:X} does not fit in {n} byte(s)"));
    }
    Ok(())
}

/// A 16-bit address field: bank bits are ignored (ROM code in bank $FF names
/// its own labels), so anything up to 24 bits is accepted.
fn check_abs(v: i64) -> R {
    if !(-(1i64 << 15)..=0xFF_FFFF).contains(&v) {
        return Err(format!("address ${v:X} out of range"));
    }
    Ok(())
}

#[cfg(test)]
mod layout_tests {
    use super::assemble;

    /// Two sections over the same bytes: an error naming the address.
    #[test]
    fn lint_overlapping_sections_are_an_error() {
        let e = assemble("        .org $FE0000\n        .byte 1, 2, 3\n        .org $FE0001\n        .byte 9\n", 0xFE0000, 0x2_0000, 0xFF).unwrap_err();
        assert!(e.iter().any(|e| e.msg.contains("$FE0001 emitted twice") && e.line == 4), "{e:?}");
    }

    /// A section running past its bank's end: an error at the first byte
    /// over, even when nothing else is there (the next bank's bytes may
    /// come later in the source, as $FE's signature does).
    #[test]
    fn lint_a_section_crossing_into_the_next_bank_is_an_error() {
        let e = assemble("        .org $FDFFFE\n        .byte 1, 2, 3\n", 0xFD0000, 0x3_0000, 0xFF).unwrap_err();
        assert!(e.iter().any(|e| e.msg.contains("$FE0000: this section runs past the end of bank $FD")), "{e:?}");
        let e = assemble("        .org $FE0000\n        .byte 'S'\n        .org $FDFFFF\n        .byte 1, 2\n", 0xFD0000, 0x3_0000, 0xFF).unwrap_err();
        assert!(e.iter().any(|e| e.msg.contains("$FE0000")), "{e:?}");
    }

    /// The emitted map is the layout: a data byte equal to the fill is
    /// still used, and a gap is unused.
    #[test]
    fn the_image_records_what_was_emitted() {
        let img = assemble("        .org $FE0000\n        .byte $FF, 1\n        .org $FE0010\n        .byte 2\n", 0xFE0000, 0x100, 0xFF).unwrap();
        assert_eq!(&img.emitted[..3], &[true, true, false]);
        assert!(img.emitted[0x10] && !img.emitted[0x11]);
    }
}
