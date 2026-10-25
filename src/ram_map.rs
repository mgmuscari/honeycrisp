//! The ROM's RAM map, checked (2026-10-19): every region of RAM the
//! Palimpsest/Threadsnake ROM owns, with its bounds taken from the ROM's
//! own symbols, and a lint that no two of them overlap unless the pair is
//! on the allow-list below with its reason.
//!
//! Why: sony.s's sector buffers (T7a U3) and graphics' region
//! ($03:2000-$29FF) were laid out on separate branches over the same
//! bytes, each asserting only against its own neighbours. Harmless while
//! graphics' state there lived for one call; iigs.clip (merge 33c06af)
//! put lasting state in it, and every 3.5" read overwrote the clip: the
//! deck demo drew no text and its pointer left a trail (fixed in d2b0213).
//! Run against that layout (428c533), this lint names the pair
//! ("iigs.clip's state" and "sony.s: a sector read").
//!
//! Completeness: a symbol of the ROM's in banks $01-$DF is an address
//! (the ROM's constants there are addresses too), and each must fall in
//! some region here (its end included: an END marker), so new state
//! can't go unlisted. Bank $00's symbols can't be told from small
//! constants, so bank $00's regions are listed by hand and not checked
//! for completeness.

#[cfg(test)]
mod tests {
    use crate::asm::assemble;
    use crate::rom::{ROM_BASE, ROM_SIZE, SOURCE};
    use std::collections::HashMap;

    type Syms = HashMap<String, u32>;

    fn syms() -> &'static Syms {
        static S: std::sync::OnceLock<Syms> = std::sync::OnceLock::new();
        S.get_or_init(|| assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap().symbols)
    }

    /// A region: its name, and [start, end) from the symbols.
    struct Region {
        name: &'static str,
        start: u32,
        end: u32,
    }

    /// Every RAM region the ROM owns, in `s`'s layout.
    fn regions(s: &Syms) -> Vec<Region> {
        let g = |n: &str| *s.get(n).unwrap_or_else(|| panic!("no symbol {n}"));
        let r = |name: &'static str, start: u32, end: u32| Region { name, start, end };
        let b3 = 0x03_0000;
        vec![
            // ---- bank $00 (palimpsest-python.md's map) ----
            r("zero page (Palimpsest)", 0x0000, 0x0100),
            r("the emulation-mode stack (the bridge)", 0x0100, 0x0200),
            r("inbuf (GETLN)", g("inbuf"), g("inbuf") + 0x100),
            r("the key queue (palimpsest.s kq*)", g("kqhead"), g("kq_rewait") + 1),
            r("text page 1", 0x0400, 0x0800),
            r("the VM's direct page", g("ts_dp"), g("ts_dp") + 0x100),
            r("the VM's native stack", 0x0900, g("ts_stack") + 1),
            r("hi-res pages 1 and 2", 0x2000, 0x6000),
            r("the REPL's line history (rh_*)", g("rh_ring"), g("rh_ag") + 2),
            r("the 5.25\" reader's state (bridge.s pd_*)", g("pd_ht"), g("pd_mt") + 2),
            r("the SCSI card's call (bridge.s sp_*, scsi U8)", g("sp_slot"), g("sp_res") + 1),
            r("the volume names seen (prodos.s vt_seen, moved for scsi U8)", g("vt_seen"), g("vt_t2") + 2),
            r("the 5.25\" reader's two-bit groups (pd_aux)", g("pd_aux"), g("pd_aux") + 86),
            r("the block buffer (PD_BUF)", g("PD_BUF"), g("PD_BUF") + 512),
            r("the 5.25\" writer's nibbles (pd_wn, pd_wm)", g("pd_wn"), g("pd_wm") + 256),
            r("the track buffer and its state (track.s)", g("TC_BUF"), g("TC_END")),
            r("blit's key tables (bl_keep, bl_vk, their tag)", g("bl_keep"), g("bl_km") + 2),
            // ---- bank $01 ----
            r("show3200's blank code", g("S3_G0"), g("S3_G0_END")),
            r("show3200's picture code", g("S3_G1"), g("S3_G1_END")),
            r("show3200's state", g("s3_p"), g("s3_save") + 2),
            // ---- bank $02 ----
            r("the program buffer", g("ts_program"), g("ts_program") + 0x1_0000),
            // ---- bank $03 ----
            r("the compiler's flags per unit", g("cp_cflags"), g("cp_cflags") + g("LN_UNITS") * 2),
            r("prodos.s, sony.s and the volume table's state", g("pd_dkey"), g("vt_own") + 4 * g("VT_UNITS")),
            r("the import parser's state", g("cp_imn"), g("cp_imt") + g("CP_IM_MAX") * 2),
            r("a sapling's index block (pd_index)", g("pd_index"), g("pd_index") + 512),
            r("the constants' hash (cp_kh)", g("cp_kh"), g("cp_kh") + g("CP_KH_N") * 2),
            r("the indentation at tab size 1", g("lx_alt"), g("lx_altinds") + g("LX_MAX_INDENT") * 2),
            r("the modules', iigs' and attribute cache's state", g("md_mods"), g("AC_END")),
            r("the name lines (gll)", g("gll"), g("gll") + g("GLL_N") * g("GLL_SIZE")),
            r("bytearray's state", g("ba_stub"), g("BA_END")),
            r("blit's per-call state", g("bl_key"), g("BL_END")),
            r("text_at's and grab's state", g("tx_av"), g("TX_END")),
            r("fill's ends (fe_tab)", g("fe_tab"), g("fe_tab") + 2 * g("FE_640")),
            r("the sprites' state", g("sp_cx"), g("SP_END")),
            r("sony.s: a sector read", g("sn_raw"), g("sn_xk") + 1),
            r("sony.s: a sector write", g("pd_wsav"), g("sn_ws") + g("SN_WLEN")),
            r("Tier 1's state", g("lx_tok0"), g("TS_STATE_END")),
            r("iigs.clip's state", g("cl_x0"), g("XR_END")),
            r("the modem port's read buffer and state (serial.s)", g("sr_buf"), g("SR_END")),
            r("pdwrite.s's state", g("pw_pyl"), g("pw_mst") + 512),
            r("the name heads", g("nm_heads"), g("nm_heads") + (g("NM_HASH") + 1) * 2),
            r("a directory's name map (pd_map)", g("pd_map"), g("pd_map") + g("PD_MAP_MAX")),
            r("the REPL's source", g("rp_src"), b3 | g("RP_SRC_END")),
            r("the indentation stack", g("lx_indents"), g("lx_indents") + (g("LX_MAX_INDENT") + 1) * 2),
            r("T5's moved state (ss_st .. rp_skip)", g("ss_st"), g("rp_skip") + 2),
            r("the saved compile units", g("cp_units"), b3 | g("CP_UNITS_END")),
            r("the collector's, dunders' and format's state", g("gc_save"), g("fm_lim") + 2),
            r("the mark worklist", g("gc_work"), b3 | g("GC_WORK_END")),
            r("the compiler's fixups", g("cp_fixups"), b3 | g("CP_FIXUPS_END")),
            r("the compiler's locals", g("cp_locals"), b3 | g("CP_LOCALS_END")),
            r("the compiler's globals", g("cp_globs"), b3 | g("CP_GLOBS_END")),
            r("the line index", g("li_tab"), g("li_tab") + g("LI_MAX") * 6),
            r("the line index's heads", g("li_head"), g("li_dmax") + 2),
            r("the parameter names being read", g("cp_pnames"), b3 | g("CP_PN_END")),
            r("C3's heads", g("c3_head"), g("c3_head") + (g("C3_MAX") + 1) * 2),
            r("the calls being compiled (ca_stk)", g("ca_stk"), b3 | g("CA_END")),
            r("a unit's free names", g("cp_fnames"), g("cp_fnames") + 256),
            r("a unit's cells' slots", g("cp_fcells"), g("cp_fcells") + 256),
            // ---- bank $04 ----
            r("the bytecode being compiled", g("cp_code"), (g("cp_code") & 0xFF_0000) | g("CP_CODE_END")),
            r("the constants being compiled", g("cp_consts"), (g("cp_consts") & 0xFF_0000) + 0x1_0000),
            r("a capture's buffer (cap_buf)", g("cap_buf"), (g("cap_buf") & 0xFF_0000) | g("CAP_END")),
            r("an error's text (ex_buf)", g("ex_buf"), (g("ex_buf") & 0xFF_0000) | g("EX_BUF_END")),
            r("the verifier's and the cache's work area (TV_W)", g("TV_W"), g("TV_W") + 0x1_0000),
            // ---- banks $05, $06 ----
            r("the names' entries", g("nm_ent"), g("nm_next")),
            r("the names' chains", g("nm_next"), g("nm_text") & 0xFF_0000),
            r("the names' text", g("nm_text"), g("nm_text") + 0x1_0000),
        ]
    }

    /// Overlaps that are by design: (one, the other, why it is safe).
    const ALLOWED: &[(&str, &str, &str)] = &[
        // graphics' region ($03:2000-$29FF) and the 3.5" driver's buffers
        ("bytearray's state", "sony.s: a sector read",
         "transient both: a move's stub and counters, set at each move; sony's only inside one block read (prodos.s pd_blk's loop polls input, draws nothing)"),
        ("blit's per-call state", "sony.s: a sector read",
         "transient both: set at each blit; sony's only inside one block read"),
        ("text_at's and grab's state", "sony.s: a sector read",
         "transient both: set at each text_at or grab; sony's only inside one block read"),
        ("fill's ends (fe_tab)", "sony.s: a sector read",
         "transient both: fill clears FE_OK at each call and remakes the shapes; sony's only inside one block read"),
        ("the sprites' state", "sony.s: a sector read",
         "transient both: set at each sprite() or draw(); sony's only inside one block read"),
        // bank $03, the ROM's own sharing
        ("the parameter names being read", "C3's heads",
         "defs.s: no compile uses cp_pnames while a class is made (<mkclass> never compiles)"),
        // bank $04, by phase (defs.s)
        ("the bytecode being compiled", "a capture's buffer (cap_buf)",
         "defs.s: a program runs after its compile; nothing compiles during a capture"),
        ("the bytecode being compiled", "an error's text (ex_buf)",
         "defs.s: an error prints after the compile that raised it is done"),
        ("a capture's buffer (cap_buf)", "an error's text (ex_buf)",
         "defs.s: no capture runs while an error's message is printed"),
        ("the bytecode being compiled", "the verifier's and the cache's work area (TV_W)",
         "verify.s/cache.s: the work area is bank 4, used between compiles (a load is verified before anything compiles again)"),
        ("the constants being compiled", "the verifier's and the cache's work area (TV_W)",
         "the same: bank 4 by phase"),
        ("a capture's buffer (cap_buf)", "the verifier's and the cache's work area (TV_W)",
         "the same: bank 4 by phase"),
        ("an error's text (ex_buf)", "the verifier's and the cache's work area (TV_W)",
         "the same: bank 4 by phase"),
        ("the constants being compiled", "a capture's buffer (cap_buf)",
         "defs.s: nothing compiles during a capture"),
        ("the constants being compiled", "an error's text (ex_buf)",
         "defs.s: an error prints after the compile that raised it is done"),
    ];

    /// The overlaps not allowed, and allow-list entries that match no
    /// overlap (stale), described.
    fn ram_map_problems(s: &Syms) -> Vec<String> {
        let rs = regions(s);
        let mut bad = Vec::new();
        let mut used = vec![false; ALLOWED.len()];
        for (i, a) in rs.iter().enumerate() {
            if a.end <= a.start {
                bad.push(format!("{}: empty or reversed ({:06X}..{:06X})", a.name, a.start, a.end));
            }
            for b in &rs[i + 1..] {
                if a.start < b.end && b.start < a.end {
                    let k = ALLOWED.iter().position(|&(x, y, _)| (x == a.name && y == b.name) || (x == b.name && y == a.name));
                    match k {
                        Some(k) => used[k] = true,
                        None => bad.push(format!("{} ({:06X}..{:06X}) overlaps {} ({:06X}..{:06X})", a.name, a.start, a.end, b.name, b.start, b.end)),
                    }
                }
            }
        }
        for (k, &(x, y, _)) in ALLOWED.iter().enumerate() {
            if !used[k] {
                bad.push(format!("allowed but no longer overlapping (remove it): {x} / {y}"));
            }
        }
        let mut loose: Vec<(u32, &String)> = s.iter()
            .filter(|(_, v)| (0x01_0000..0xE0_0000).contains(*v))
            .filter(|(_, v)| !rs.iter().any(|r| r.start <= **v && **v <= r.end))
            .map(|(k, v)| (*v, k))
            .collect();
        loose.sort();
        for (v, k) in loose {
            bad.push(format!("{k} ({v:06X}) is in no region: add it to src/ram_map.rs"));
        }
        bad
    }

    #[test]
    fn ram_lint_no_two_regions_overlap_unless_allowed() {
        let bad = ram_map_problems(syms());
        assert!(bad.is_empty(), "the ROM's RAM map:\n{}", bad.join("\n"));
    }

    /// The lint sees through the layout: it names an overlap made by
    /// moving one region onto another (iigs.clip's state back onto
    /// sony's read buffer, where 428c533 had it).
    #[test]
    fn ram_lint_names_the_clip_on_the_sector_buffer() {
        let mut s = syms().clone();
        let d = s["cl_x0"] - 0x03_238E;
        for k in ["cl_x0", "XR_END"] {
            *s.get_mut(k).unwrap() -= d;
        }
        let bad = ram_map_problems(&s);
        assert!(bad.iter().any(|b| b.starts_with("iigs.clip's state (03238E..0323C6) overlaps") || b.contains("overlaps iigs.clip's state (03238E..0323C6)")), "{bad:#?}");
        assert!(bad.iter().any(|b| b.contains("sony.s: a sector read") && b.contains("iigs.clip")), "{bad:#?}");
    }
}
