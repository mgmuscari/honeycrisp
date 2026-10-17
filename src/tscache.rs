//! The compiled cache's image, the host's reference (Threadsnake T7b U10b,
//! mailbox #40, #89, #90): what the ROM's save (cache.s cc_save) writes,
//! byte for byte, from a code object in the emulator's memory, and a
//! structural reader for pins and /audit to craft images with. The ROM's
//! load (cc_load) keeps the same rules, then runs the verifier.
//!
//! ```text
//! header  "TSPC", format (1), TS_BC_VERSION (1), build ID (4),
//!         source length (2), source CRC-16 (2), body length (2),
//!         body CRC-16 (2)
//! body    names: count (2); each a length (1) and its characters
//!         codes: count (2); each, children before parents (the root
//!         last): its size (2) and bytes, every name field a cache name
//!         index, every constant slot 0, CO_GLOBALS 0, the GC mark 0,
//!         each global site's fill 0; then its constants, tagged
//!   0  a cell as it is (an int, an immediate): 4 bytes
//!   1  a str: length (2), characters
//!   2  a tuple: n (2), n tagged items (nested at most TUPLE_DEPTH)
//!   3  a name cell: a cache name index (2)
//!   4  a code object: an index into the codes before it (2)
//! ```

use crate::tsverify::{op, Mem, OpLen, CO_BC, CO_BCLEN, CO_CONSTS, CO_GSL, CO_NCONSTS, CO_NFREE, CO_NLOCALS, CO_NQUAL, GS_NAME, GS_SIZE, TY_CODE, TY_STR, TY_TUPLE};

pub const MAGIC: &[u8; 4] = b"TSPC";
/// defs.s TS_BC_VERSION (linted against the ROM's)
pub const TS_BC_VERSION: u8 = 9;
pub const FORMAT: u8 = 1;
pub const HEADER: usize = 18;
pub const CO_NAME: usize = 8;
pub const CO_GLOBALS: usize = 32;
/// tuples in a constant nest no deeper (a tuple inside a tuple ...)
pub const TUPLE_DEPTH: usize = 4;
pub const T_CELL: u8 = 0;
pub const T_STR: u8 = 1;
pub const T_TUPLE: u8 = 2;
pub const T_NAME: u8 = 3;
pub const T_CODE: u8 = 4;
/// The opcodes whose u16 operand is a name index.
pub const NAME_OPS: [u8; 8] = [op::DELETE_GLOBAL, op::LOAD_ATTR, op::LOAD_METHOD, op::STORE_ATTR, op::DELETE_ATTR, op::LOAD_NAME, op::STORE_NAME, op::DELETE_NAME];
/// The names a cache may hold besides identifiers (#90): the compiler's
/// own in user code. Any other `<...>` name would relink a hidden native.
pub const ALLOWED: [&str; 4] = ["<lambda>", "<genexpr>", "<mkclass>", "<ns>"];
/// comprehensions.s: .0, a comprehension's iterator: not a name
pub const DOT0: u16 = 0xFFFE;

/// CRC-16/CCITT-FALSE (poly $1021, from $FFFF, no reflection).
pub fn crc16(data: &[u8]) -> u16 {
    let mut c: u16 = 0xFFFF;
    for &b in data {
        c ^= (b as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 };
        }
    }
    c
}

/// CRC-32 (IEEE, reflected): the ROM's build ID.
pub fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// May a cache hold this name?
pub fn name_ok(s: &[u8]) -> bool {
    let ident = s.first().is_some_and(|&c| c == b'_' || c.is_ascii_alphabetic()) && s.iter().all(|&c| c == b'_' || c.is_ascii_alphanumeric());
    ident || ALLOWED.iter().any(|a| a.as_bytes() == s)
}

/// Name `i`'s text (objects.s: nm_ent, nm_text).
pub fn name_text<M: Mem>(m: &mut M, i: u16) -> Vec<u8> {
    let off = m.rd16(0x05_0000 + 2 * i as u32) as u32;
    let n = m.rd(0x06_0000 + off) as u32;
    (0..n).map(|k| m.rd(0x06_0000 + off + 1 + k)).collect()
}

/// Where a code object's name fields are, as (offset, mask): the bits the
/// name takes (the rest flags, kept). The layout's own counts; a code
/// object the compiler made, so in range.
pub fn name_fields(raw: &[u8], op_len: &OpLen) -> Vec<(usize, u16)> {
    let u8_ = |o: usize| raw.get(o).copied().unwrap_or(0) as usize;
    let u16_ = |o: usize| u8_(o) | u8_(o + 1) << 8;
    let mut f = Vec::new();
    let nk = u16_(CO_NCONSTS);
    let nl = u8_(CO_NLOCALS);
    let nq = u8_(CO_NQUAL);
    let names = CO_CONSTS + 4 * nk;
    for i in 0..nl + nq {
        f.push((names + 2 * i, 0x7FFF));
    }
    let frees = names + 2 * (nl + nq);
    for i in 0..u8_(CO_NFREE) {
        f.push((frees + 4 * i, 0x3FFF));
    }
    let bc = u16_(CO_BC);
    let len = u16_(CO_BCLEN);
    let mut pc = 0;
    while pc < len {
        let o = u8_(bc + pc) as u8;
        if NAME_OPS.contains(&o) {
            f.push((bc + pc + 1, 0xFFFF));
        }
        pc += op_len.get(o as usize).copied().unwrap_or(1).max(1) as usize;
    }
    let gsl = u16_(CO_GSL);
    let mut at = gsl;
    while at + GS_SIZE <= raw.len() {
        f.push((at + GS_NAME, 0xFFFF));
        at += GS_SIZE;
    }
    f
}

/// A code object's size as the compiler laid it out: to its last whole
/// global site. The allocator may give it a few bytes more (a free block's
/// rest too small to split, under 8), which no image carries.
pub fn layout_size<M: Mem>(m: &mut M, a: u32) -> usize {
    let size = m.rd16(a + 2) as usize;
    let gsl = m.rd16(a + CO_GSL as u32) as usize;
    if gsl > size { size } else { gsl + (size - gsl) / GS_SIZE * GS_SIZE }
}

/// The image of the code object at `root` (the compiler's, in `m`), for a
/// source of `src_len` bytes with CRC-16 `src_crc`, under ROM build `build`.
pub fn save<M: Mem>(m: &mut M, root: u32, op_len: &OpLen, build: u32, src_len: u16, src_crc: u16) -> Result<Vec<u8>, String> {
    // the codes, children first
    let mut codes: Vec<u32> = Vec::new();
    fn walk<M: Mem>(m: &mut M, a: u32, codes: &mut Vec<u32>, depth: usize) -> Result<(), String> {
        if codes.contains(&a) {
            return Ok(());
        }
        if depth >= 64 {
            return Err("code objects nested too deep".into());
        }
        let nk = m.rd16(a + CO_NCONSTS as u32) as u32;
        for i in 0..nk {
            let c = m.rd32(a + CO_CONSTS as u32 + 4 * i);
            if c & 3 == 0 && c >> 16 >= 7 && m.rd(c) == TY_CODE {
                walk(m, c, codes, depth + 1)?;
            }
        }
        codes.push(a);
        Ok(())
    }
    walk(m, root, &mut codes, 0)?;
    // the names, as first met: each code's name fields, then its
    // constants' name cells
    let mut names: Vec<u16> = Vec::new();
    let mut idx = |n: u16, names: &mut Vec<u16>| -> u16 {
        match names.iter().position(|&x| x == n) {
            Some(i) => i as u16,
            None => {
                names.push(n);
                (names.len() - 1) as u16
            }
        }
    };
    let mut body = Vec::new();
    let mut recs = Vec::new();
    for &a in &codes {
        let size = layout_size(m, a) as u32;
        let mut raw: Vec<u8> = (0..size).map(|i| m.rd(a + i)).collect();
        raw[1] = 0;
        raw[2..4].copy_from_slice(&(size as u16).to_le_bytes());
        let cn = u16::from_le_bytes([raw[CO_NAME], raw[CO_NAME + 1]]);
        if cn != 0 {
            let k = idx(cn >> 2, &mut names);
            raw[CO_NAME..CO_NAME + 2].copy_from_slice(&(k << 2 | 2).to_le_bytes());
        }
        for (o, mask) in name_fields(&raw, op_len) {
            let v = u16::from_le_bytes([raw[o], raw[o + 1]]);
            if mask == 0x7FFF && v == DOT0 {
                continue;
            }
            let k = idx(v & mask, &mut names);
            raw[o..o + 2].copy_from_slice(&(k | (v & !mask)).to_le_bytes());
        }
        raw[CO_GLOBALS..CO_GLOBALS + 4].fill(0);
        let nk = u16::from_le_bytes([raw[CO_NCONSTS], raw[CO_NCONSTS + 1]]) as usize;
        raw[CO_CONSTS..CO_CONSTS + 4 * nk].fill(0);
        let gsl = u16::from_le_bytes([raw[CO_GSL], raw[CO_GSL + 1]]) as usize;
        let mut at = gsl;
        while at + GS_SIZE <= raw.len() {
            raw[at..at + GS_NAME].fill(0);
            raw[at + GS_NAME + 2..at + GS_SIZE].fill(0);
            at += GS_SIZE;
        }
        let mut rec = Vec::new();
        rec.extend((raw.len() as u16).to_le_bytes());
        rec.extend(&raw);
        for i in 0..nk as u32 {
            let c = m.rd32(a + CO_CONSTS as u32 + 4 * i);
            konst(m, c, &codes, &mut names, &mut idx, &mut rec, 0)?;
        }
        recs.push(rec);
    }
    fn konst<M: Mem>(m: &mut M, c: u32, codes: &[u32], names: &mut Vec<u16>, idx: &mut dyn FnMut(u16, &mut Vec<u16>) -> u16, out: &mut Vec<u8>, depth: usize) -> Result<(), String> {
        if c & 3 == 2 && c >> 16 == 0 {
            out.push(T_NAME);
            out.extend(idx((c >> 2) as u16, names).to_le_bytes());
        } else if c & 3 == 0 && c >> 16 >= 7 {
            match m.rd(c) {
                TY_STR => {
                    let n = m.rd16(c + 4) as u32;
                    out.push(T_STR);
                    out.extend((n as u16).to_le_bytes());
                    out.extend((0..n).map(|i| m.rd(c + 6 + i)));
                }
                TY_TUPLE => {
                    if depth >= TUPLE_DEPTH {
                        return Err("a tuple constant nested too deep".into());
                    }
                    let n = m.rd16(c + 4) as u32;
                    out.push(T_TUPLE);
                    out.extend((n as u16).to_le_bytes());
                    for i in 0..n {
                        let e = m.rd32(c + 8 + 4 * i);
                        konst(m, e, codes, names, idx, out, depth + 1)?;
                    }
                }
                TY_CODE => {
                    let k = codes.iter().position(|&x| x == c).ok_or("a code constant not in the tree")?;
                    out.push(T_CODE);
                    out.extend((k as u16).to_le_bytes());
                }
                t => return Err(format!("a constant of type {t}")),
            }
        } else {
            out.push(T_CELL);
            out.extend(c.to_le_bytes());
        }
        Ok(())
    }
    body.extend((names.len() as u16).to_le_bytes());
    for &n in &names {
        let t = name_text(m, n);
        body.push(t.len() as u8);
        body.extend(&t);
    }
    body.extend((codes.len() as u16).to_le_bytes());
    for r in recs {
        body.extend(r);
    }
    if body.len() > 0xFFFF {
        return Err("the body is past 64K".into());
    }
    let mut img = Vec::with_capacity(HEADER + body.len());
    img.extend(MAGIC);
    img.push(FORMAT);
    img.push(TS_BC_VERSION);
    img.extend(build.to_le_bytes());
    img.extend(src_len.to_le_bytes());
    img.extend(src_crc.to_le_bytes());
    img.extend((body.len() as u16).to_le_bytes());
    img.extend(crc16(&body).to_le_bytes());
    img.extend(body);
    Ok(img)
}

/// An image's parts, as a reader finds them: for pins that change one.
#[derive(Debug, Clone)]
pub struct Parsed {
    /// each name's text, and where its length byte is
    pub names: Vec<(Vec<u8>, usize)>,
    /// each code record: where its bytes start, their size, and where
    /// its constants start and end
    pub codes: Vec<(usize, usize, usize, usize)>,
}

/// Read an image's structure (no interning, no verifier): every count and
/// length inside the body, every tag known, every name allowed. The ROM's
/// load keeps these rules before its own.
pub fn parse(img: &[u8]) -> Result<Parsed, String> {
    if img.len() < HEADER || &img[0..4] != MAGIC {
        return Err("magic".into());
    }
    let blen = u16::from_le_bytes([img[14], img[15]]) as usize;
    if HEADER + blen != img.len() {
        return Err("body length".into());
    }
    let body = &img[HEADER..];
    if crc16(body) != u16::from_le_bytes([img[16], img[17]]) {
        return Err("body CRC".into());
    }
    let mut at = 0usize;
    let take = |at: &mut usize, n: usize| -> Result<usize, String> {
        if *at + n > body.len() {
            return Err("past the body".into());
        }
        *at += n;
        Ok(*at - n)
    };
    let u16_ = |at: &mut usize| -> Result<usize, String> {
        let o = take(at, 2)?;
        Ok(u16::from_le_bytes([body[o], body[o + 1]]) as usize)
    };
    let nn = u16_(&mut at)?;
    let mut names = Vec::new();
    for _ in 0..nn {
        let o = take(&mut at, 1)?;
        let n = body[o] as usize;
        let t = take(&mut at, n)?;
        let s = body[t..t + n].to_vec();
        if !name_ok(&s) {
            return Err(format!("name {:?}", String::from_utf8_lossy(&s)));
        }
        names.push((s, HEADER + o));
    }
    let nc = u16_(&mut at)?;
    let mut codes = Vec::new();
    for k in 0..nc {
        let size = u16_(&mut at)?;
        let raw = take(&mut at, size)?;
        if size < CO_CONSTS || body[raw] != TY_CODE {
            return Err("a code record's header".into());
        }
        let nk = u16::from_le_bytes([body[raw + CO_NCONSTS], body[raw + CO_NCONSTS + 1]]) as usize;
        if CO_CONSTS + 4 * nk > size {
            return Err("constants past the code object".into());
        }
        let ks = at;
        fn item(body: &[u8], at: &mut usize, k: usize, nn: usize, depth: usize) -> Result<(), String> {
            let need = |at: &mut usize, n: usize| -> Result<usize, String> {
                if *at + n > body.len() {
                    return Err("past the body".into());
                }
                *at += n;
                Ok(*at - n)
            };
            let t = body[need(at, 1)?];
            match t {
                T_CELL => {
                    // (an int or an immediate, never a pointer: a collection
                    // would follow one before the verifier runs)
                    let o = need(at, 4)?;
                    let c = u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
                    if c & 1 == 0 && c >> 16 != 0 {
                        return Err("a cell that's a pointer".into());
                    }
                }
                T_STR => {
                    let o = need(at, 2)?;
                    let n = u16::from_le_bytes([body[o], body[o + 1]]) as usize;
                    need(at, n)?;
                }
                T_TUPLE => {
                    if depth >= TUPLE_DEPTH {
                        return Err("a tuple nested too deep".into());
                    }
                    let o = need(at, 2)?;
                    let n = u16::from_le_bytes([body[o], body[o + 1]]) as usize;
                    for _ in 0..n {
                        item(body, at, k, nn, depth + 1)?;
                    }
                }
                T_NAME | T_CODE => {
                    let o = need(at, 2)?;
                    let v = u16::from_le_bytes([body[o], body[o + 1]]) as usize;
                    if t == T_NAME && v >= nn || t == T_CODE && v >= k {
                        return Err(format!("tag {t} index {v}"));
                    }
                }
                t => return Err(format!("tag {t}")),
            }
            Ok(())
        }
        for _ in 0..nk {
            item(body, &mut at, k, nn, 0)?;
        }
        codes.push((HEADER + raw, size, HEADER + ks, HEADER + at));
    }
    if at != body.len() {
        return Err("bytes past the last code".into());
    }
    if nc == 0 {
        return Err("no code".into());
    }
    Ok(Parsed { names, codes })
}

/// After a pin changes the body: its length and CRC set again.
pub fn reseal(img: &mut Vec<u8>) {
    let blen = (img.len() - HEADER) as u16;
    img[14..16].copy_from_slice(&blen.to_le_bytes());
    let c = crc16(&img[HEADER..]);
    img[16..18].copy_from_slice(&c.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TSF_ROUNDTRIP: a line's code saved, loaded back, and run: the same
    /// output. The ROM's image is the host's, byte for byte, and what was
    /// loaded saves again to the same image.
    #[test]
    fn a_line_runs_after_its_round_trip() {
        use crate::cpu::Bus;
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        let at = (img.symbols["op_len"] - 0xFC_0000) as usize;
        let mut lens = [0u8; op::COUNT as usize];
        lens.copy_from_slice(&img.bytes[at..at + op::COUNT as usize]);
        let (saved, loaded) = (img.symbols["cp_rt_saved"], img.symbols["cp_rt_loaded"]);
        let id = crate::rom::build_id();
        let line = "print([i * 2 for i in range(3)], (lambda x: x + 'b')('a'), {'k': (1, ('t', None))}['k'])";
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.roundtrip_compiles();
        let mut bad = Vec::new();
        let (mut image, mut n) = (Vec::new(), 0);
        let mut hook = |m: &mut crate::machine::Machine| {
            let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
            if pc != saved && pc != loaded {
                return;
            }
            let rd32 = |m: &mut crate::machine::Machine, a: u32| (0..4).map(|i| (m.sys.read(a + i) as u32) << (8 * i)).sum::<u32>() & 0xFF_FFFF;
            let (p0, r0) = (rd32(m, 0x830), rd32(m, 0x8BC));
            let mut rd = |a: u32| m.sys.read(a);
            if pc == saved {
                let len = rd.rd16(r0 + 4) as u32;
                image = (0..len).map(|i| rd(r0 + 6 + i)).collect();
                n += 1;
                if save(&mut rd, p0, &lens, id, 0, 0).unwrap() != image {
                    bad.push("the ROM's image isn't the host's");
                }
            } else if save(&mut rd, r0, &lens, id, 0, 0).unwrap() != image {
                bad.push("what was loaded saves differently");
            }
        };
        let out = r.exec_hook(line, 300, crate::threadsnake::EVERY, &mut hook).unwrap();
        assert!(out.text.contains("[0, 2, 4] ab (1, ('t', None))"), "{:?}", out.text);
        assert!(n >= 1 && bad.is_empty(), "{n} {bad:?}");
    }

    /// The ROM's image of `line`'s code (its round trip's save).
    fn image_of(line: &str) -> Vec<u8> {
        use crate::cpu::Bus;
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        let saved = img.symbols["cp_rt_saved"];
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.roundtrip_compiles();
        let mut out = Vec::new();
        let mut hook = |m: &mut crate::machine::Machine| {
            if out.is_empty() {
                let r0 = (0..3).map(|i| (m.sys.read(0x8BC + i) as u32) << (8 * i)).sum::<u32>();
                let n = m.sys.read(r0 + 4) as u32 | (m.sys.read(r0 + 5) as u32) << 8;
                out = (0..n).map(|i| m.sys.read(r0 + 6 + i)).collect();
            }
        };
        r.exec_hook(line, 300, saved, &mut hook).unwrap();
        assert!(!out.is_empty());
        out
    }

    /// cc_load_l on `image` (a str in the top RAM bank), as a source of
    /// length 0 and CRC 0: None if loaded and verified, else the check.
    fn load(image: &[u8]) -> Option<u8> {
        use crate::cpu::Bus;
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let at = (r.m.sys.read(0x840) as u32 - 1) << 16;
        r.m.sys.write(at, TY_STR);
        for (i, b) in (image.len() as u16).to_le_bytes().iter().chain(image).enumerate() {
            r.m.sys.write(at + 4 + i as u32, *b);
        }
        for (i, b) in at.to_le_bytes().iter().enumerate() {
            r.m.sys.write(0x820 + i as u32, *b);
        }
        let v = 0x04_0000 + img.symbols["cc_v"];
        for o in 0..8 {
            r.m.sys.write(v + o, 0); // (cc_slen, cc_scrc 0)
        }
        for o in 42..46 {
            r.m.sys.write(v + o, 0); // (cc_glob: none)
        }
        let c = r.call(img.symbols["cc_load_l"], 0, 200_000_000).unwrap();
        (c.p & 1 == 1).then(|| r.m.sys.read(v + 30))
    }

    fn splice(img: &[u8], at: usize, cut: usize, put: &[u8]) -> Vec<u8> {
        let mut v = img[..at].to_vec();
        v.extend(put);
        v.extend(&img[at + cut..]);
        v
    }

    /// #89's planted images: each one refused by cc_load, for its reason;
    /// the image as saved loads.
    #[test]
    fn a_planted_image_is_refused() {
        let base = image_of("t = dict(a=1), 'a'; f = lambda q: q.real");
        assert_eq!(load(&base), None, "the image as saved");
        let p = parse(&base).unwrap();
        let sealed = |mut v: Vec<u8>| { reseal(&mut v); v };
        let at = |v: &Vec<u8>, pat: &[u8]| v.windows(pat.len()).position(|w| w == pat).unwrap();
        let mut cases: Vec<(&str, Vec<u8>, u8)> = Vec::new();
        let mut v = base.clone(); v[0] = b'X'; cases.push(("magic", v, 10));
        let mut v = base.clone(); v[4] = 2; cases.push(("format", v, 11));
        let mut v = base.clone(); v[5] ^= 1; cases.push(("TS_BC_VERSION", v, 11));
        let mut v = base.clone(); v[6] ^= 1; cases.push(("build ID", v, 12));
        let mut v = base.clone(); v[10] = 1; cases.push(("source length", v, 13));
        let mut v = base.clone(); v[12] = 1; cases.push(("source CRC", v, 13));
        let mut v = base.clone(); let n = v.len(); v[n - 1] ^= 1; cases.push(("a body byte, CRC unchanged", v, 14));
        let v = base[..base.len() - 3].to_vec(); cases.push(("truncated", sealed(v), 15));
        // (the names: `t` is name 0 or near, one character: swapped for others)
        let (ref t0, tat) = p.names[0];
        let swap = |name: &[u8]| sealed(splice(&base, tat, 1 + t0.len(), &[&[name.len() as u8][..], name].concat()));
        cases.push(("a name <fw>", swap(b"<fw>"), 17));
        cases.push(("a name <keysort>", swap(b"<keysort>"), 17));
        cases.push(("a name a-b", swap(b"a-b"), 17));
        // (the root, the last record: CO_STACK 1; a constant's tag 5; a
        // code reference forward; a cell that's a pointer; a tuple 5 deep)
        let (raw, _, ks, _) = p.codes[p.codes.len() - 1];
        let mut v = base.clone(); v[raw + 7] = 1; cases.push(("CO_STACK 1", sealed(v), 20));
        let tup = at(&base, &[T_TUPLE, 1, 0, T_NAME]);
        let mut v = base.clone(); v[tup] = 5; cases.push(("tag 5", sealed(v), 23));
        let v = splice(&base, tup + 3, 3, &[T_CELL, 0x00, 0x10, 0x07, 0x00]); cases.push(("a pointer cell", sealed(v), 23));
        let deep = splice(&base, tup, 0, &[T_TUPLE, 1, 0, T_TUPLE, 1, 0, T_TUPLE, 1, 0, T_TUPLE, 1, 0]);
        cases.push(("a tuple 5 deep", sealed(deep), 23));
        let code = (ks..base.len()).find(|&i| base[i] == T_CODE && base[i + 1] == 0 && base[i + 2] == 0).unwrap();
        let mut v = base.clone(); v[code + 1] = 1; cases.push(("a code reference forward", sealed(v), 23));
        // (a name operand past the names: the lambda's LOAD_ATTR)
        let (craw, csize, _, _) = p.codes[0];
        let la = (craw..craw + csize).find(|&i| base[i] == op::LOAD_ATTR).unwrap();
        let mut v = base.clone(); v[la + 1] = p.names.len() as u8; v[la + 2] = 0; cases.push(("a name operand past the names", sealed(v), 22));
        let mut bad = Vec::new();
        for (what, v, why) in cases {
            let got = load(&v);
            if got != Some(why) {
                bad.push(format!("{what}: {got:?}, wanted Some({why})"));
            }
            // (the host's reader refuses the structural ones too)
            if [10, 14, 15, 17, 23].contains(&why) && parse(&v).is_ok() {
                bad.push(format!("{what}: the host's parse takes it"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// The ROM's rules are these: its allow-list, its TS_BC_VERSION, its
    /// tuple depth; and each allowed name is one the ROM itself interns.
    #[test]
    fn the_roms_cache_rules_are_these() {
        let img = crate::asm::assemble(crate::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
        assert_eq!(img.symbols["TS_BC_VERSION"], TS_BC_VERSION as u32);
        assert_eq!(img.symbols["CC_TDEPTH"] as usize, TUPLE_DEPTH);
        assert_eq!(img.symbols["CC_FORMAT"], FORMAT as u32);
        let at = (img.symbols["cc_allow"] - 0xFC_0000) as usize;
        let mut rom = Vec::new();
        let mut i = at;
        while img.bytes[i] != 0 {
            let n = img.bytes[i] as usize;
            rom.push(String::from_utf8(img.bytes[i + 1..i + 1 + n].to_vec()).unwrap());
            i += 1 + n;
        }
        assert_eq!(rom, ALLOWED);
        for a in ALLOWED {
            assert!(crate::rom::SOURCE.contains(&format!("\"{a}\"")), "{a}: the ROM's own name");
        }
    }

    #[test]
    fn the_crcs_are_the_standard_ones() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn names_a_cache_may_hold() {
        for ok in ["x", "_a1", "__init__", "<lambda>", "<genexpr>", "<mkclass>", "<ns>"] {
            assert!(name_ok(ok.as_bytes()), "{ok}");
        }
        for bad in ["", "1a", "a-b", "<fw>", "<keysort>", "<detach>", "a b", "<lambda"] {
            assert!(!name_ok(bad.as_bytes()), "{bad}");
        }
    }
}
