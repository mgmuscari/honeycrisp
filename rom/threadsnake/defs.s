; =====================================================================
; THREADSNAKE -- a Python-flavoured language for Palimpsest.
; docs/design/palimpsest-python.md
;
; Shared definitions. This file comes first among the Threadsnake
; sources: a direct-page symbol used before it is defined is sized
; absolute by the assembler, so every direct-page name lives here.
;
; Conventions, everywhere in Threadsnake's code banks ($FE: the VM and
; everything a program runs; $FD: the lexer and compiler; seam.s joins
; them):
;   * native mode, D = ts_dp ($0800), DBR = the code's own bank (so its
;     tables can be read with absolute addressing), S in $0900-$1FFF.
;   * M and X are 16-bit unless a routine's comment says otherwise. Each
;     routine's comment states its widths on entry and exit; `.a16/.i16`
;     follow every `rep`/`sep` (the macros below keep them together).
;   * bank 0 above the direct page is reached only with long (f:)
;     addressing, because DBR is a ROM bank.
;   * Palimpsest's I/O is called only through the bridge (bridge.s).
;   * a heap object never crosses a bank boundary, so arithmetic on the
;     low 16 bits of a pointer into one object never needs a carry.
; =====================================================================

; ---- memory map ----
ts_dp      = $0800          ; the interpreter's direct page (bank 0)
ts_stack   = $1FFF          ; native stack top; it grows down to $0900
TS_STACK_LOW = $0B00        ; recursive routines stop with an error below this
ts_program = $020000        ; program buffer: zero-terminated source
; banks $05, $06: the names (T6a U1): 16,384, or 64 KB of their text
nm_ent     = $050000        ; per name: where its text is in nm_text's bank
nm_next    = $058000        ; per name: the next name index + 1 in its bucket
nm_text    = $060000        ; per name: its length (a byte), its characters
NM_MAX     = 16384          ; (an index fits a name cell's 14 bits: 4n + 2)
        .assert nm_ent + NM_MAX*2 <= nm_next && nm_next + NM_MAX*2 <= $060000, "the names' bank"
; bank $03: compiler tables, the REPL's source, the modules' state
cp_cflags  = $030000        ; compiler.s: per unit (cp_lvl), its CF_* flags
VT_UNITS   = 8              ; prodos.s's units: 0, slot 6 drive 1; 1, 2,
                            ; the 3.5" drives; 3-7, the SCSI card's
                            ; SmartPort units 1-5 (scsi U8; here, before
                            ; bridge.s's and pdwrite.s's uses)
SC_FIRST   = 3              ; the first hard-disk unit
SC_UNITS   = VT_UNITS - SC_FIRST
cp_imn     = $030300        ; compiler.s cp_import: a dotted name's parts
cp_imb     = cp_imn + 2     ; (bytes) and their name indices (CP_IM_MAX);
cp_imc     = cp_imb + CP_IM_MAX*2 ; `from`'s names to bind (bytes),
cp_imt     = cp_imc + 2     ; and the names (CP_IM_MAX)
CP_IM_MAX  = 60
        .assert cp_cflags + LN_UNITS*2 <= cp_imn && cp_imt + CP_IM_MAX*2 <= $030400, "the import parser's state"
; $031000-$031FFF: the modules (T6a U2; nm_globals was here), each a
; root of the collector (gc.s):
cp_kh      = $030600        ; compiler.s cp_add_const: by an immediate's hash,
CP_KH_N    = 1024           ; where it was last put in cp_consts (offset in
                            ; bank 4): trusted only inside this unit's
                            ; constants, holding the same cell (T6a U9)
        .assert pd_index + 512 <= cp_kh && cp_kh + CP_KH_N*2 <= lx_alt, "the constants' hash table in bank $03"
lx_alt     = $030E00        ; lexer.s lx_indent: the line's indentation at
lx_altind  = $030E02        ; tab size 1, the level's, and the levels'
lx_altinds = $030E04        ; (TabError, T6a U10)
        .assert lx_altinds + LX_MAX_INDENT*2 <= $031000, "the indentation at tab size 1"
md_mods    = $031000        ; sys.modules: a dict (0 until boot makes it)
md_main    = md_mods + 4    ; __main__'s dict, the REPL's and run()'s
md_pre     = md_main + 4    ; the prelude's own dict (<prelude>: never in
                            ; sys.modules, #5.1d)
md_py      = md_pre + 4     ; Pythia's driver's own dict (0: not loaded)
cp_gd      = md_py + 4      ; cp_compile_l's argument: the dict the code
                            ; binds (CO_GLOBALS; 0 between compiles)
md_path    = cp_gd + 4      ; sys.path: a list the importer reads (U6)
md_bi      = md_path + 4    ; __builtins__: the module 'builtins', made at
                            ; boot (modules.s md_bimod; 0 until then)
MD_END     = md_bi + 4
gl_epoch   = MD_END         ; the global sites' epoch (modules.s): bumped
                            ; by a module dict's change of keys or their
                            ; places (never 0)
cp_gsn     = gl_epoch + 2   ; compiler.s cp_finish: the unit's global sites
cp_gsb     = cp_gsn + 2     ; and where their slots start in its code object
gl_kp      = cp_gsb + 2     ; modules.s gl_key: the name sought, its text
gl_kn      = gl_kp + 4      ; (a long pointer) and length: hash.s ht_streq
                            ; compares a key's bytes with it (HTN_STR, U3c)
gl_nob     = gl_kn + 2      ; 1: the key a module's dict is gaining is no
                            ; builtin's name (its slots stay: ht_modnew)
ig_v       = gl_nob + 2     ; the iigs natives (T6b): a call's arguments, checked,
IG_V       = 8              ; by position (modules.s ig_args; iigs.s reads them)
ig_spec    = ig_v + IG_V*2  ; ig_args: the spec, the parameter, the one
ig_pr      = ig_spec + 2    ; being read
ig_i       = ig_pr + 2
ig_c       = ig_i + 2       ; a cell a native is looking at (4)
ig_vh      = ig_c + 4       ; ig_args: a raw parameter's high word, by position
                            ; ($FFFF: not given)
ig_kwl     = ig_vh + IG_V*2       ; ig_args: the native's keyword list ($FE, for kw_only)
ig_hg      = ig_kwl + 2     ; iigs.s ig_bres: 1 HGR's dots (hline), 0 SHR's
ig_mon     = ig_hg + 2      ; the mouse (U5): 1 once iigs is imported (vm_poll's
                            ; ig_tick drains it; 0 at ts_init)
ig_mx      = ig_mon + 2     ; the pointer, in the mode's pixels of its line
ig_my      = ig_mx + 2
ig_mb      = ig_my + 2      ; the button: 1 down
fr_n       = ig_mb + 2      ; the frame count: VBLs the Mega II latched ($C046
                            ; bit 3), counted by iigs.s fr_latch (accelerators U9)
ig_mdx     = fr_n + 2       ; a report's X delta, waiting for its Y
ig_mw      = ig_mdx + 2     ; the pointer's line's width - 1
tn_on      = ig_mw + 2      ; tone (U6): 1 while its oscillator sounds (repl.s
                            ; ts_clear_native halts it: Ctrl-C, KILL, an error)
tn_left    = tn_on + 2      ; frames still to wait
tn_vbl     = tn_left + 2    ; $C019 bit 7 as tone last saw it
; the frame routine and the voices (U6a, mailbox #37-#44): iigs.s ig_frame
IGM_MOUSE  = $0001          ; ig_mon's bits: the mouse is read,
IGM_MUSIC  = $0002          ; the voices are ticked
fr_hold    = tn_vbl + 2     ; 1 while a disk read yields (vm.s vm_poll_io): the frame's
                            ; work waits, its frames counted (accelerators U10, U11)
ig_fc      = fr_hold + 2    ; and the frames counted (the voices' clock)
ig_wload   = ig_fc + 2      ; 1: the built-in waves are in DOC RAM (ts_init: 0)
ig_tk      = ig_wload + 2   ; ig_bres: steps until its next tick
IG_VOICES  = 8              ; voices 0-7: oscillators 2-9 (#42)
vc_f       = ig_tk + 2      ; per voice (a word each, by v * 2): its F,
vc_vol     = vc_f + IG_VOICES*2       ; volume,
vc_pg      = vc_vol + IG_VOICES*2     ; wave page,
vc_dl      = vc_pg + IG_VOICES*2      ; deadline (in ig_fc),
vc_on      = vc_dl + IG_VOICES*2      ; and 1 while it sounds
vc_res     = vc_on + IG_VOICES*2      ; its F's resolution (iigs.s ig_hzf)
ig_wn      = vc_res + IG_VOICES*2     ; the custom waves: name index + 1 (0: free)
IG_WAVES   = 8
; play()'s tracks (U6b, mailbox #44, #48, #49): per voice, its buffer (a
; str of 4 bytes a note: F, then frames | resolution << 12) through a GC
; root (gc.s gc_roots marks every vt_buf), its length and place, loop
vt_buf     = ig_wn + IG_WAVES*2       ; the root (4 each; 0: none). The frame
                                      ; routine may clear one, never set one,
                                      ; and never reads a buffer after clearing it
vt_len     = vt_buf + IG_VOICES*4     ; notes in it
vt_pos     = vt_len + IG_VOICES*2     ; the next one
vt_loop    = vt_pos + IG_VOICES*2     ; 1: from the start again at its end
vt_on      = vt_loop + IG_VOICES*2    ; 1: the track plays
ig_busy    = vt_on + IG_VOICES*2      ; 1 while ig_frame runs (a nested call returns)
ig_bon     = ig_busy + 2              ; Threadsnake's bell (#61): 1 while it rings,
ig_bdl     = ig_bon + 2               ; until this frame (ig_fc)
IG_TRACK   = 4096                     ; notes a track holds at most
gc_rend    = ig_bdl + 2       ; gc.s sweep, rescan: where the bank being walked ends
                                      ; (t3 stops at the next tick line short of it)
gc_gtk     = gc_rend + 2      ; gc_drain's ticking loop: pops until its next tick
gc_cend    = gc_gtk + 2       ; gc_cells: where the cells end
gc_tstep   = gc_cend + 2      ; gc_tline: the walk's tick spacing
ig_gvl     = gc_tstep + 2     ; the frame clock: fr_n as it last saw it (iigs.s ig_gcross)
FV_LINE    = $E0              ; $C02E at line 192, the blank's first (show3200's raster)
ig_tp      = ig_gvl + 2       ; ig_vstep: the note being read (4)
ig_tb      = ig_tp + 4        ; play(): the new buffer (4), its notes, the pass,
ig_tn      = ig_tb + 4        ; the note, its frames and F
ig_tw      = ig_tn + 2
ig_ti      = ig_tw + 2
ig_tf      = ig_ti + 2        ; (4)
GC_TOBJ    = 8                ; and every 8 objects drained or rescanned (#81: a
                              ; gap's worst stays near a third of a frame)
IG_GCSWEEP = $0400            ; the collector's ticks (#47): every 1 KB of the sweep,
IG_GCRESCAN = $0400           ; and of a rescan, 64 cells, 16 objects marked (each
                              ; well under a frame apart: ig_gtick's test needs it)
ig_t0      = ig_tf + 4        ; play(): ig_fc at its entry, its track's start (#76)
ig_fch     = ig_t0 + 2        ; ig_fc's high word: ticks() (threadsnake-graphics U6)
ig_gcq     = ig_fch + 2       ; 1 while a counter region samples the clock (C5b):
                              ; a frame counts, the voices tick, the mouse waits
; iigs.events (events.s, ts-deck #L4): the input captured once a frame, a
; ring of EV_N events, each a kind (EV_DOWN, EV_UP, EV_KEY) and two words
; (x and y, or the key's code and $C025's modifiers), slot s at 2 * s
ev_on      = ig_gcq + 2       ; 1 while capturing (>>> and a reset: 0)
ev_mb      = ev_on + 2       ; the button (ig_mb) at the last edge queued
ev_n       = ev_mb + 2        ; events queued
ev_t       = ev_n + 2         ; the next one's slot (2 * s)
ev_drop    = ev_t + 2         ; dropped (the ring full) since the last report
EV_N       = 32
ev_k       = ev_drop + 2      ; per slot: the kind,
ev_a       = ev_k + EV_N*2    ; x or the code,
ev_b       = ev_a + EV_N*2    ; y or the modifiers
EV_DOWN    = 1
EV_UP      = 2
EV_KEY     = 3
IG_END     = ev_b + EV_N*2
; The strs' hash memo (hash.s str_hash, ts-attrhash): HM_N slots of a
; str's address (4: its cell) and its hash (4: an int cell), good while
; no collection has run since they were made (hm_epoch = gc_count): an
; object is freed only by a collection and a str never changes, so
; between two an address is one str. hp_init sets hm_epoch past any
; count, so the first lookup empties it.
HM_N       = 32
hm_epoch   = IG_END           ; (4) gc_count the slots belong to
hm_ptr     = hm_epoch + 4     ; per slot: the str (4; high word 0: empty)
hm_val     = hm_ptr + HM_N*4  ; and its hash (4)
HM_END     = hm_val + HM_N*4
; The classes' attribute cache (classes.s cl_findk, ts-attrhash (1), as
; CPython's type method cache): CA_N slots of (class, name) -> what its
; MRO walk found (a value, or none), good while no class's namespace has
; been written or a class made (ca_ok: cl_bumpk and bi_mkclass clear it)
; and no collection has run (ca_gc = gc_count: a class's address can be
; another's after one).
CA_N       = 32
ca_ok      = HM_END           ; 1: the slots hold; 0: empty them first
ca_gc      = ca_ok + 2        ; (4) gc_count they were filled under
ca_cls     = ca_gc + 4        ; per slot (4 bytes each): the class (high word 0: empty),
ca_nm      = ca_cls + CA_N*4  ; the name ($8000 set: found; a word and a pad),
ca_val     = ca_nm + CA_N*4   ; what was found
AC_END     = ca_val + CA_N*4
; The name lines (modules.s, U3c): a site's miss asks them before the
; dict, so a name another site found costs no hash and no probe. GLL_N
; lines of GLL_SIZE bytes, keyed by (name, dict): the name ($FFFF: none),
; the dict (4), the epoch it was found in, where the value is (4: an
; entry's value cell, or this line's GL_CELL, holding a builtin), that
; builtin (4).
gll        = $031800
GLL_N      = 128
GLL_SIZE   = 16
GL_NAME    = 0
GL_DICT    = 2
GL_EPOCH   = 6
GL_LOC     = 8
GL_CELL    = 12
        .assert AC_END <= gll && gll + GLL_N*GLL_SIZE <= $032000, "the modules' state and the name lines"
nm_heads   = $034000        ; NM_HASH+1 buckets: name index + 1 (0 = empty)
NM_HASH    = $0FFF          ; a name's hash (objects.s ts_intern, classes.s
                            ; nm_find: one rule, h = h * 9 + c, 12 bits)
        .assert nm_heads + (NM_HASH+1)*2 <= rp_src, "the name heads run into the REPL's source"
rp_src     = $038000        ; the REPL's source lines, to $039FFF
RP_SRC_END = $A000
lx_indents = $03A000        ; indentation stack: 2 bytes per level
LX_MAX_INDENT = 99         ; (CPython 3.13's most; 100 is IndentationError: #68)
cp_units   = $03A100        ; saved outer compile units (cu_size each)
CP_UNITS_END = $A800
cp_fixups  = $03B000        ; name references in functions: code offset, name
                            ; (offset $FFFF: a nested function's free name)
CP_FIXUPS_END = $C000
cp_locals  = $03C000        ; names of locals, 2 bytes each
CP_LOCALS_END = $C800
cp_globs   = $03C800        ; names declared `global`, 2 bytes each
CP_GLOBS_END = $D000
gc_save    = $03A800        ; the collector saves t0-m_sign here
gc_free    = $03A840        ; free heap bytes after the last collection (4)
gc_count   = $03A844        ; collections so far (4)
dec_buf    = $03A848        ; decimal digits (12 bytes)
gc_wn      = $03A854        ; entries on the mark worklist, in bytes
gc_ovf     = $03A856        ; nonzero: the worklist overflowed (rescan)
cp_freew   = $03A858        ; cp_finish: where the free names it passes up end
gc_work    = $03A900        ; the mark worklist: objects whose contents
GC_WORK_END = $B000         ; still need marking, 4 bytes each
li_tab     = $03D000        ; compiler.s: the line index, 6 bytes per entry:
LI_MAX     = 1024           ; token start, bracket depth, kind (an `if` or a
                            ; stop), the next entry at its depth ($FFFF: none)
LI_DEPTHS  = 202            ; (the lexer allows 200 brackets open)
li_head    = $03E800        ; per depth: its first entry, its last, and where
li_tail    = li_head + LI_DEPTHS*2 ; the last lookup at it stopped
li_cur     = li_tail + LI_DEPTHS*2
li_lo      = li_cur + LI_DEPTHS*2   ; the source it covers: li_lo .. li_hi
li_hi      = li_lo + 2
li_n       = li_hi + 2      ; entries, in bytes
li_ovf     = li_n + 2       ; nonzero: it overflowed (cp_find_if scans instead)
li_dmax    = li_ovf + 2     ; the deepest depth with entries (cleared from it)
        .assert li_tab + LI_MAX*6 <= li_head, "the line index runs into its heads"
        .assert li_dmax + 2 <= $03EE00, "the line index runs past its space"
cp_pnames  = $03EE00        ; cp_params: parameter names being read, 2 bytes
CP_PN_END  = $F200          ; each (kind << 14 | name; nested lambdas' after)
ca_stk     = $03F200        ; cp_args: per call being compiled, where its
CA_END     = $FD00          ; arguments start (CA_SIZE bytes, nested ones after)
cp_fnames  = $03FD00        ; cp_finish: a unit's free names (2 bytes each)
cp_fcells  = $03FF00        ; and its cells' slots (2 bytes each, 128)
; bank $03, $2A00-$33FF: Tier 1's interpreter state (the direct page is
; full), reached with long addressing
lx_tok0    = $032A00        ; where the current token starts (lx_mark),
lx_tokl    = $032A02        ; its line,
lx_tokp    = $032A04        ; and the brackets open before it
gc_tmpn    = $032A06        ; cells in gc_tmp, in bytes
bin_inpl   = $032A08        ; nonzero: ts_binary is doing an augmented op
rp_head    = $032A0A        ; the innermost container being printed (seq_print)
gc_tmp     = $032A10        ; GC_TMP_N cells: roots for objects being built
GC_TMP_N   = 16
; The restart record (containers.s rs_set): the restartable operation
; running, so that T4 can abandon it for a Python frame and run it again
; on a slow path. rs_op 0: none (a classify-at-entry one, or nothing).
rs_op      = $032A50        ; opcode + 1, or RS_CALL + builtin index
rs_ip      = $032A52        ; the opcode's offset in the code object
rs_sp      = $032A54        ; the frame's stack top then (offset in the frame)
RS_CALL    = $0100
RS_METH    = $0200            ; + J_*: a method called by name (T4 U12)
RS_SMETH   = $0400            ; + J_*: a set's many-key ones (U14b: set.update
                                ; and dict.update are two records)
RS_FMT     = $0500            ; str % args (T5 U5): <pmod>
RS_HMETH   = $0300            ; + J_*: a dict's or set's (U14: list.remove
                                ; and set.remove are two records)
cp_subat   = $032A56        ; where the compiler emitted its last SUBSCR
cp_nmark   = $032A58        ; an assignment's '=' signs, in bytes of cp_marks
it_msg     = $032A5A        ; ts_iter_m: the message when it can't iterate
cp_marks   = $032A60        ; where the targets after each '=' start: lx_mark's
CP_MARKS_END = $032B20      ; A, X, Y (6 bytes each, 32 of them)
sl_len     = $032B20        ; sl_indices: the length sliced (4),
sl_start   = $032B24        ; the slice's first index (4, signed),
sl_stop    = $032B28        ; its end (4, signed),
sl_step    = $032B2C        ; its step (4, signed, not 0),
sl_n       = $032B30        ; and how many items it takes (4)
; a comprehension being compiled (cp_comp; each one saves its outer's)
cp_elt     = $032B34        ; where its element starts (lx_mark: 6 bytes)
cp_cend    = $032B3A        ; where its clauses end (6 bytes)
cp_ckind   = $032B40        ; CK_*
cp_ncl     = $032B42        ; its for clauses
cp_cbase   = $032B44        ; its names' first entry in cp_cmap (bytes)
cp_cbind   = $032B46        ; nonzero: a target store binds a hidden name
cp_cmapn   = $032B48        ; entries in cp_cmap, in bytes
cp_cmap    = $032B4C        ; comprehension names: name, hidden slot | the
                            ; unit's level (cp_lvl) << 8 | bit 15 once a
                            ; function inside uses it (then it is a cell:
                            ; closures.s cp_freeup, cp_comp_cells)
CP_CMAP_END = $032C4C       ; (64 of them)
ht_hbase   = $032C4C        ; hash.s: the gc_tmp slot a builder's holds start at
bi_kwc     = $032C4E        ; a call's keyword arguments (after the positional)
bi_kwt     = $032C50        ; and the tuple of their names (4)
srt_a      = $032C54        ; list.sort: the cells being sorted (4),
srt_b      = $032C58        ; the other run buffer (4),
srt_n      = $032C5C        ; how many, the width merged,
srt_w      = $032C5E
srt_i      = $032C60        ; and where each merge is (6 words)
MR_ROWS    = 9              ; methods.s: types with methods (MR_*)
MT_NAMES   = 90             ; and the names they use (objects.s mt_names)
mt_grid    = $032C70        ; methods.s: per type row, per method name: entry + 1
cp_kwtop   = mt_grid + MR_ROWS*MT_NAMES ; cp_args: keyword names in cp_kwn (nested calls'
cp_kwn     = cp_kwtop + 2   ; after their caller's), 2 bytes each
CP_KWN_MAX = 48
pr_sep     = cp_kwn + CP_KWN_MAX*2  ; print's sep= and end= (cells; None:
pr_end     = pr_sep + 4             ; the default)
hd_src     = pr_end + 4             ; hash.s hd_merge: its source argument (bytes)
nm_xname   = hd_src + 2             ; the name index of "__name__"
cp_attrat  = nm_xname + 2           ; where the compiler emitted its last LOAD_ATTR
tc_fn      = cp_attrat + 2          ; vm.s: a builtin's tail call: the function
                                    ; vm_done calls instead of pushing r0 (0: none)
PL_N       = 56                      ; the prelude's functions (prelude.s),
pl_tab     = tc_fn + 4              ; registered at boot, and pythia.s's
                                    ; roots after them (all: gc.s)
                                    ; (the sort's state, cp_kr0 .. ca_top:
                                    ; below gc_work, U13, U14)
vb_fr      = pl_tab + PL_N*4        ; vm.s vm_bind: the frame (4),
vb_n       = vb_fr + 4              ; its positional parameters,
vb_tot     = vb_n + 2               ; with the keyword-only ones,
vb_fl      = vb_tot + 2             ; the code's CF_* flags,
vb_i       = vb_fl + 2              ; and a count; for its messages:
vb_m       = vb_i + 2               ; how many,
vb_s       = vb_m + 2               ; the first local,
vb_e       = vb_s + 2               ; the end,
vb_k       = vb_e + 2               ; and how many so far
vb_cx      = vb_k + 2               ; calls.s op_call_ex: the callee (4)
cp_lvl     = vb_cx + 4              ; compiler.s: units saved (cp_units)
cp_nf      = cp_lvl + 2             ; cp_finish: free names (cp_fnames)
cp_nc      = cp_nf + 2              ; and cells (cp_fcells) so far, in bytes
cp_cmk     = cp_nc + 2              ; comprehensions.s: its MAKE_CELLS' operand
cp_posonly = cp_cmk + 2             ; cp_finish: the unit's positional-only
                                    ; parameters (cp_def keeps it meanwhile)
cp_pyflag  = cp_posonly + 2         ; cp_compile: CU_PYDONE was given
py_live    = cp_pyflag + 2          ; pythia.s: a session is attached (vm_poll
                                    ; watches the card's KILLED)
py_inexec    = py_live + 2            ; an agent's EXEC/EVAL's code runs (its
                                    ; capture, its 30 s; an error leaving it
                                    ; ends it: unwind.s ex_leftexec)
py_seq     = py_inexec + 2            ; that proposal's seq
py_errat   = py_seq + 2             ; where the error's line starts in the capture
py_c2d     = py_errat + 2           ; $C02D as the session found it
py_mseq    = py_c2d + 2             ; the driver's own request seq
py_crc     = py_mseq + 2            ; pythia.s: a request's CRC so far,
py_len     = py_crc + 2             ; and its payload so far
py_attreq  = py_len + 2             ; bridge.s br_attkey: the card asked for
                                    ; its driver while ts_repl waited (byte)
py_ticks   = py_attreq + 2          ; vm_poll: an EXEC/EVAL's frames so far
py_vbl     = py_ticks + 2           ; and fr_n as vm_vbl last saw it (accelerators U9)
py_brep    = py_vbl + 2             ; calls.s ts_brepr: a full capture is its stop
py_brs     = py_brep + 2            ; and its S, gc_tmpn and rp_head to go
py_brg     = py_brs + 2             ; back to
py_brh     = py_brg + 2
py_dr      = py_brh + 2             ; a driven EXEC has run (docs/design/agent-
                                    ; live-keys.md): the next to run is one, and
                                    ; the queue goes when it's over (py_undrive)
vm_gens    = py_dr + 2             ; gens.s: the running generators, the
                                    ; innermost first (linked by their b cell)
gn_mode    = vm_gens + 4            ; gens.s: how a builtin's resume ends (GM_*)
gn_orig    = gn_mode + 2            ; gens.s: a redirected call's callee (a
                                    ; builtin or method cell), for <orig>()
nm_genexpr = gn_orig + 4            ; the name index of "<genexpr>"
cp_gi      = nm_genexpr + 2         ; comprehensions.s cp_genexp: where its first
                                    ; iterable ends (lx_mark: 6 bytes)
ex_first   = cp_gi + 6              ; exc.s: the name index of the first
                                    ; exception class (the rest follow)
ex_anames  = ex_first + 2           ; and of each EA_* attribute name
ex_n       = ex_anames + EA_N*2     ; ex_buf: the message's characters so far
ex_making  = ex_n + 2               ; nonzero: ts_err_end is making one (a
                                    ; raise meanwhile is a MemoryError)
ex_roots   = ex_making + 2          ; exc.s's roots (gc.s), EXR_N cells:
ex_mem     = ex_roots               ; the MemoryError made at boot, raised
                                    ; when there's no room to make one;
ex_arg     = ex_mem + 4             ; an error's args[0] when it isn't the
                                    ; message's text (KeyError's key,
                                    ; StopIteration's value; 0: none);
vm_exc     = ex_arg + 4             ; unwind.s: the exception being handled
                                    ; (None: none), CPython's exc_info;
ex_cur     = vm_exc + 4             ; and the one being raised, while the
                                    ; unwinder looks for its handler
st_exc     = ex_cur + 4             ; pause.s: a steer's token, the paused
                                    ; exception itself (P6c), while it runs;
st_val     = st_exc + 4             ; and its value (return N v: v; raise N
                                    ; e: e)
EXR_N      = 6
ln_top     = ex_roots + EXR_N*4     ; compiler.s cp_line: the line marks, a
                                    ; stack down from CP_CODE_END in bank 4
                                    ; (code offset, line: 4 bytes each), the
                                    ; code below them; where they end,
ln_base    = ln_top + 2             ; and per unit (cp_lvl) where its start
LN_UNITS   = 53                     ; (the module and 52 nested units)
ln_n       = ln_base + LN_UNITS*2   ; cp_finish: the line table's size
fb_top     = ln_n + 2               ; trys.s: the unit's blocks a return,
                                    ; break or continue leaves (FB_SIZE bytes
                                    ; each, in fb_stk), in bytes; and per
fb_base    = fb_top + 2             ; unit (cp_lvl) how many bytes of its
                                    ; parent's wait on the line marks' stack
fb_stk     = fb_base + LN_UNITS*2
FB_MAX     = 21                     ; (CPython 3.13's "statically nested blocks":
                                    ; 21 compile, 22 don't)
FB_SIZE    = 14
; Pythia's pauses (P6, pause.s): the paused chain's context (px_old) and,
; while a steer runs it, the driver's (px_new): CX_* each
py_drv     = fb_stk + FB_MAX*FB_SIZE ; the frame that called <py>(EXEC): the
                                    ; EXEC code frame's caller (pythia.s)
py_kind    = py_drv + 4             ; and the code's kind (CU_MODULE, CU_EVAL)
pz_open    = py_kind + 2            ; a pause is open: its trigger + 1
pz_mode    = pz_open + 2            ; PZM_*: what leaving the paused EXEC does
pz_bnd     = pz_mode + 2            ; the paused EXEC's code frame (its last)
px_old     = pz_bnd + 4
px_new     = px_old + CX_SIZE
CX_FP      = 0                      ; its top frame (FR_IP, FR_SP saved there)
CX_GENS    = 4                      ; vm_gens
CX_EXC     = 8                      ; the exception it paused at
CX_VMEXC   = 12                     ; vm_exc
CX_DRV     = 16                     ; py_drv
CX_CELLS   = 20                     ; (the cells above: roots, gc.s)
CX_DEPTH   = 20                     ; vm_depth
CX_LIMIT   = 22                     ; vm_limit
CX_INEXEC  = 24                     ; py_inexec
CX_FLAGS   = 26                     ; TSF_PYCAP
CX_ERRAT   = 28                     ; py_errat
CX_SEQ     = 30                     ; py_seq
CX_BASE    = 32                     ; px_new: the <py> call's slot (offset)
CX_KIND    = 34                     ; py_kind
CX_SIZE    = 36
py_tfr     = px_new + CX_SIZE       ; an EXEC's or EVAL's pause frame (P6)
cp_frame   = py_tfr + 4             ; compiler: that frame's code (0: none),
cp_fspan   = cp_frame + 4           ; and the region FRAME_OUT covers (2 words)
PZM_RET    = 1                      ; a steer runs: back to px_new with its end
PZM_QUIET  = 2                      ; the session ended: then >>>
PZM_END    = 3                      ; the session ends (done()): as PZM_RET,
                                    ; but nothing pauses again (as PZM_QUIET)
        .assert PZM_RET < PZM_QUIET && PZM_QUIET < PZM_END, "pz_mode's order (bcs tests)"
cp_scan    = cp_fspan + 4           ; trys.s cp_bound_now: per unit (cp_lvl),
                                    ; the last instruction it scanned to
                                    ; ($FFFF: none yet)
ex_mkf     = cp_scan + LN_UNITS*2   ; repl.s ts_err_end: the next exception
                                    ; made gets these EXF_* flags (vm_poll's
                                    ; hard stops), and with EXM_CAUSE ex_cur
                                    ; as its cause (gens.s, PEP 479)
py_stop    = ex_mkf + 2             ; vm_poll: the user's Ctrl-C stopped an
                                    ; agent's code: frames since + 1; a hard
                                    ; stop at every poll from PY_STOPG on,
                                    ; until >>> (#37)
ex_then    = py_stop + 2            ; a silent exit's end (EXF_SILENT):
EXT_REPL   = 0                      ; >>> (monitor()'s Y),
EXT_RUN    = 2                      ; or run()'s program (repl.s ts_rerun)
ts_inmon   = ex_then + 2            ; monitor() left a program for the
                                    ; monitor (its Y unwinds it: ts_enter)
py_cmask   = ts_inmon + 2           ; pause.s: the CATCH filter, a bit per
                                    ; exception class (EX_*; 0: none)
pz_back    = py_cmask + 4           ; the session ended by py_detach: a pause
                                    ; outside one waits again (py_atprompt)
st_act     = pz_back + 2            ; pause.s: a steer in flight (P6c): its
                                    ; STEER_* (0: none); its frame N;
st_frame   = st_act + 2
st_flags   = st_frame + 4           ; the token's own EX_FLAGS, given back
                                    ; when the flight ends; and whether a
st_cncl    = st_flags + 2           ; finally swallowed it (RESULT b1);
st_arm     = st_cncl + 2            ; and whether it's armed (it flies)
cn_first   = st_arm + 2             ; objects.s: the name index of the first
                                    ; of the names classes use (CN_*)
ts_mbank   = cn_first + 2           ; repl.s ts_raise: the bank its message
                                    ; is in ($FE; $FC through ts_raise_fc_l)
fr_knext   = ts_mbank + 2           ; vm_push: the kind (FRK_*) its caller
                                    ; waits with, written once the push has
                                    ; succeeded (#14.1; 0: none)
cp_docix   = fr_knext + 2           ; compiler.s: per unit, a function's
                                    ; docstring's constant + 1 (0: none), for
                                    ; its __doc__
; (T5 U5: moved to the gap past the indentation stack, $03A0D0 on, for
; the prelude's new functions: ss_*, cp_docat, cp_doclv, cl_epoch)
ss_st      = $03A0D0                ; strings.s: a search's start,
ss_en      = ss_st + 2              ; its end,
ss_n       = ss_en + 2              ; and a count
ss_pc      = ss_n + 2               ; ss_poll's countdown
cp_docat   = ss_pc + 2              ; compiler.s: where the docstring of the
                                    ; def or class body begun last would start
cp_doclv   = cp_docat + 2           ; and its unit (cp_lvl; $FFFF: none)
cl_epoch   = cp_doclv + 2           ; classes.s: bumped by every write to a
                                    ; class's namespace (#15.2; never 0)
fm_pm      = cl_epoch + 2           ; format.s (U5): str % args's pass: 0 the
                                    ; str, 1 collect what needs str()/repr()
                                    ; (fm_pl: a list), 2 take those strs
                                    ; (fm_pl, from fm_pk); str.format's: 3
                                    ; split its fields (<fsplit>: fm_pl)
fm_pl      = fm_pm + 2              ; (4)
fm_pk      = fm_pl + 4
fm_lit     = fm_pk + 2              ; <fsplit>: where the literal starts
lx_pfx     = fm_lit + 2             ; lexer.s (U5b): the literal being read's
LXP_F      = $01                    ; prefix and quotes: f, r, triple
LXP_R      = $02
LXP_T      = $04
cd_end     = lx_pfx + 2             ; compiler.s cp_cleandoc: a docstring's
cd_ind     = cd_end + 2             ; end, and its lines' common indent
rp_dep     = cd_ind + 2             ; repl.s rp_scan (U5d), across a
rp_tq      = rp_dep + 2             ; statement's lines: brackets open, an
rp_tr      = rp_tq + 2              ; open triple's quote (0: none), it raw,
rp_qn      = rp_tr + 2              ; its closing quotes so far, and
rp_skip    = rp_qn + 2              ; characters still to pass over
        .assert lx_indents + (LX_MAX_INDENT+1)*2 <= ss_st && rp_skip + 2 <= cp_units, "the moved state and the indentation stack"
dn_skip    = $03A860                ; (T4's dunder state: in the gap below
                                    ; gc_work, the state block above being
                                    ; full) dunders.s: BINARY runs natively once
                                    ; (its dunders declined: T4 U7)
nm_cache   = dn_skip + 2            ; dicts.s nm_str: a tuple of NM_CLINES
                                    ; lines [a name's str, 2n + 1] (a root;
NM_CLINES  = 64                     ; 0: none yet)
pr_flush   = nm_cache + 4           ; builtins.s print: a full capture is
                                    ; written out, no longer restartable (U9)
pr_nofr    = pr_flush + 2           ; exc.s: an exception's text is printed:
                                    ; an instance natively, never a frame
pr_mark    = pr_nofr + 2            ; print: where in the capture the
                                    ; argument being printed starts (a raise
                                    ; writes out what was before it)
dn_opq     = pr_mark + 2            ; BINARY's native re-run: its two
                                    ; operands, opaque to eq_other (#41;
                                    ; +2 0: none)
srt_kp     = dn_opq + 8             ; <keysort>: the keys' first cell (0: none)
srt_key    = srt_kp + 4             ; srt_kw, mm_go: the key= given,
bi_keyf    = srt_key + 4            ; and 1 when there is one (not None)
srt_fast   = bi_keyf + 2            ; methods.s ms_lt: 1 all ints, 2 all strs
srt_pv     = srt_fast + 2           ; ms_small: binary insertion's pivot (4)
bo_args    = srt_pv + 4             ; dicts.s dict_or: the operands as arguments (8)
                                    ; (moved here from after pl_tab when
                                    ; U13's prelude functions filled Tier 1's
                                    ; block)
ht_noeq    = bo_args + 8            ; hash.s ht_find: 1 when a hash-equal key
                                    ; that isn't the same object counts as
                                    ; different (<ht>'s put and delete: the
                                    ; prelude has compared, U14)
HTN_STR    = 2                      ; (ht_noeq 2: a str key compared by its
                                    ; bytes, anything else different: T6a U2)
dn_hop     = ht_noeq + 2            ; dunders.s dn_redirect: the HOP_* the
                                    ; redirect's record names (<ht>(9), U14)
mc_null    = dn_hop + 2             ; methods.s mc_self: this CALL_METHOD's self
                                    ; was NULL (the values moved over it: no
                                    ; method's record runs it again, #51.2)
cp_kr0     = mc_null + 2            ; compiler.s cp_fold: a run of int LOAD_CONSTs
cp_kr1     = cp_kr0 + 2             ; from cp_kr0 to cp_kr1 ($FFFF: none)
fo_s       = cp_kr1 + 2             ; seam.s ts_fold_l: S while folding (0: not)
bi_base    = fo_s + 2               ; vm.s: a call's callee slot on the VM stack
                                    ; (its arguments: bi_args, there or in a tuple)
nm_lambda  = bi_base + 4            ; the name index of "<lambda>"
cp_pntop   = nm_lambda + 2          ; compiler.s cp_params: cp_pnames in use (bytes)
ca_top     = cp_pntop + 2           ; compiler.s cp_args: ca_stk in use (bytes)
                                    ; (moved here from after pl_tab when
                                    ; U14's prelude functions filled Tier 1's
                                    ; block)
c3_n       = ca_top + 2             ; classes.s cl_c3 (a class's MRO, C3):
c3_k       = c3_n + 2               ; the bases, the MRO's items so far, a
c3_i       = c3_k + 2               ; sequence and an item being looked at,
c3_j       = c3_i + 2               ; a candidate (4), and per sequence its
c3_c       = c3_j + 2               ; head (C3_MAX + 1 words)
c3_h       = c3_c + 4               ; (where its holds start in gc_tmp)
                                    ; (moved here from after fr_knext when
                                    ; U15b's prelude function filled Tier 1's
                                    ; block)
C3_MAX     = 63                     ; (bases at most: a deviation)
c3_head    = cp_pnames              ; (the heads: in the compiler's cp_pnames,
                                    ; which no compile uses while a class is
                                    ; made: <mkclass> never compiles)
        .assert c3_head + (C3_MAX+1)*2 <= CP_PN_END | $030000, "C3's heads overrun cp_pnames"
nm_dkeys   = c3_h + 2               ; dicts.s nm_str: the strs of the names
                                    ; classes and dunders use (cn_first on,
                                    ; CN_N + DN_N), made at boot (a root; 0:
                                    ; not yet), #58.2
        .assert nm_dkeys + 4 <= gc_work, "T4's dunder state runs into gc_work"
fm_s       = nm_dkeys + 4           ; format.s (T5): the format str (4),
fm_i       = fm_s + 4               ; the next character's index,
fm_args    = fm_i + 2               ; %'s arguments: a tuple, or the one
fm_argn    = fm_args + 4            ; value (4); how many ($FFFF: the one
fm_argi    = fm_argn + 2            ; value), the next ($FFFE: the one
                                    ; value, not yet taken; $FFFF: taken),
fm_dict    = fm_argi + 2            ; the mapping for %(key) (4; 0: none),
fm_fl      = fm_dict + 4            ; a conversion's FM_* flags,
fm_wid     = fm_fl + 2              ; its width,
fm_prec    = fm_wid + 2             ; its precision ($FFFF: none),
fm_mark    = fm_prec + 2            ; where its piece starts in the capture,
fm_ch      = fm_mark + 2            ; and its conversion character
fm_fill    = fm_ch + 2              ; a spec's (U2): its fill character,
fm_align   = fm_fill + 2            ; its align (< > ^ =; 0: none given),
fm_grp     = fm_align + 2           ; its grouping (, or _; 0: none),
fm_sp      = fm_grp + 2             ; its text (4: a long pointer)
fm_sn      = fm_sp + 4              ; and length;
fm_gw      = fm_sn + 2              ; fm_digits: digits a group (3 or 4),
fm_gn      = fm_gw + 2              ; and how many more before a separator;
fm_dst     = fm_gn + 2              ; fm_int: where the digits start
fm_e       = fm_dst + 2             ; str.format (U3): where the text being
                                    ; rendered ends (fm_i: its next),
fm_depth   = fm_e + 2               ; how deep specs may still nest,
fm_mode    = fm_depth + 2           ; fields numbered: 0 not yet, 1 by
                                    ; {}, 2 by {n},
fm_auto    = fm_mode + 2            ; {}'s next number,
fm_kwt     = fm_auto + 2            ; the keyword names' tuple (4),
fm_kwc     = fm_kwt + 4             ; how many, and where their values
fm_kwb     = fm_kwc + 2             ; start in fm_args (cells);
fm_nlo     = fm_kwb + 2             ; a field's name (fm_nlo .. fm_nhi; then
fm_nhi     = fm_nlo + 2             ; fm_nlo walks its .attributes),
fm_cv      = fm_nhi + 2             ; its conversion (0: none),
fm_slo     = fm_cv + 2              ; its spec (fm_slo .. fm_shi; bit 15:
fm_shi     = fm_slo + 2             ; it holds a field; 0: none);
fm_lim     = fm_shi + 2             ; fm_ch1, fm_dec: where [p1] ends
        .assert fm_lim + 2 <= gc_work, "format.s's state runs into gc_work"
FM_LEFT    = $01                    ; - (fm_fl)
FM_PLUS    = $02                    ; +
FM_SPACE   = $04                    ; space
FM_ALT     = $08                    ; #
FM_ZERO    = $10                    ; 0
FM_MINUS   = $20                    ; a spec's - (an int's default; a str's error)
FM_Z       = $40                    ; z
FM_FILLS   = $80                    ; a fill was given (then 0 is the width's)
TS_STATE_END = cp_docix + LN_UNITS*2
        .assert mt_grid + MR_ROWS*MT_NAMES <= cp_kwtop, "the method grid runs into cp_kwn"
        .assert TS_STATE_END <= nm_heads, "Tier 1's state runs into the name heads"
        .assert cp_cflags + LN_UNITS*2 <= md_mods && $032000 <= lx_tok0, "the compiler's flags and the modules' state"
; bank $00, $6000-$6A08: the REPL's line history (bridge.s getlnh, T4 U1):
; a fixed ring outside the heap, which nothing else in the ROM uses, and
; which no shadowing copies ($6000-$9FFF shadows only odd banks). Cleared
; at ts_init (a reset), kept across errors and Ctrl-C. Palimpsest's code
; reads it in emulation mode with DBR = 0; Threadsnake's, long.
rh_ring    = $6000          ; RH_N slots of 256 bytes: a length, the line
RH_N       = 10             ; (high bits set, as GETLN keeps it)
rh_magic   = $6A00          ; RH_MAGIC once ts_init has set it up
RH_MAGIC   = $4852
rh_head    = $6A02          ; the slot the next line goes in
rh_count   = $6A03          ; lines kept (to RH_N)
rh_cur     = $6A04          ; while a line is read: how far back it is (0:
                            ; the new line)
rh_col     = $6A05          ; and the column it started at
rh_t       = $6A06          ; scratch
rh_r       = $6A07
rh_t2      = $6A08
rh_cc      = $6A09          ; nonzero: Ctrl-C cancelled the line (repl.s, T5 U6b)
rh_ag      = $6A0A          ; nonzero: the agent's keys are in the statement
                            ; being typed (bridge.s br_attkey; ts_repl clears
                            ; it at each >>>: T5 U6d, mailbox #30)
rh_noh     = $6A0C          ; nonzero while input() reads its line: no ATTACH,
                            ; and not kept (input.s il_getline; ts_repl clears
                            ; it at each >>>: RAM is anything after a reset).
                            ; 1: no session; 2: a session's; 3: and its line
                            ; is to be given up (input.s il_frame)
        .assert rh_ring + RH_N*256 <= rh_magic && rh_noh + 2 <= $6A10, "the history ring's span"
; bank $04: bytecode being compiled, and its constants
cp_code    = $040000        ; bytecode, to $04BFFF
CP_CODE_END = $C000
cp_consts  = $04C000        ; constants, 4 bytes each, to $04FFFF
; ...and while a program runs (the compiler is done with bank 4, and
; nothing compiles during a capture): captured output, str() and repr()
; built whole, up to the longest str there can be
cap_buf    = $040000
CAP_END    = HEAP_BANK_END - 16   ; = STR_MAX (objects.s)
; ...and while an error's message is printed (exc.s), its text, up to
; the longest str there can be (no capture runs then: int()'s ValueError
; keeps the part of a repr it shows on the native stack meanwhile)
ex_buf     = cap_buf
EX_BUF_END = CAP_END
HEAP_BANK  = $07            ; the heap: bank $07 up to the top of RAM (T6a
                            ; U1: the names have $05 and $06)
HEAP_BANK_END = $FFFC       ; objects end at or below this in every bank

; ---- direct page ($0800-$08F7; the bridge owns $08F8-$08FF) ----
ts_flags   = $00            ; TSF_* bits
TSF_SERIAL = $01            ; copy output to SCC channel B
TSF_CAPTURE = $02           ; output goes to cap_buf instead (str(), repr())
TSF_COMPILING = $04         ; the compiler's constants are roots (gc.s)
TSF_TORTURE = $08           ; collect at every allocation, poison what is freed
TSF_PRELUDE = $10           ; compiling prelude.s: <name> is a name
TSF_PYCAP  = $20            ; a Pythia EXEC/EVAL runs: output is copied to
                            ; its capture (pythia.s)
TSF_ERRMSG = $40            ; an error's message is being printed: it goes
                            ; to ex_buf, from which ts_err_end makes the
                            ; exception (exc.s)
TSF_DRIVER = $80            ; compiling Pythia's driver: its code is CF_DRIVER
TSF_VERIFY = $0100          ; (a test's, T7b U10a) every compile's code goes
                            ; through the verifier (verify.s): a reject is
                            ; SystemError: bad bytecode
TSF_ROUNDTRIP = $0200       ; (a test's, T7b U10b) every compile's code is
                            ; saved as a cache and loaded back (cache.s)
; the VM's registers (24-bit pointers in 4 bytes, top byte 0)
vm_ip      = $04            ; next bytecode
vm_sp      = $08            ; next free cell of the value stack
vm_fp      = $0C            ; current frame (0 = none)
vm_co      = $10            ; current code object
vm_bc      = $14            ; its first bytecode
vm_k       = $18            ; its first constant
vm_depth   = $1C            ; Python frames running
vm_s0      = $1E            ; native S when the VM was entered
; scratch: 32-bit values and 24-bit pointers
t0         = $20
t1         = $24
t2         = $28
t3         = $2C
p0         = $30
p1         = $34
p2         = $38
; heap
hp_ptr     = $3C            ; next free byte (bump allocation)
hp_end     = $40            ; first bank past the top of RAM
hp_sz      = $42            ; ts_alloc's size
hp_ty      = $44            ; and type
; integer arithmetic
m0         = $46
m1         = $4A
mp         = $4E            ; 8 bytes: 64-bit product
m_sign     = $56
; lexer
lx_pos     = $58            ; next source character
lx_bol     = $5C            ; nonzero: at the start of a line
lx_paren   = $5E            ; open brackets
lx_isp     = $60            ; indentation stack depth, in bytes
lx_ind     = $62            ; current indentation
lx_pend    = $64            ; DEDENTs still to deliver
lx_lastnl  = $66            ; nonzero: the last token was NEWLINE
tk         = $68            ; current token type
tk_val     = $6A            ; and value (4 bytes)
; the compile unit being compiled (saved whole for a nested def)
cu_first   = $6E
cu_code0   = $6E            ; its bytecode starts here (offset in bank 4)
cu_code    = $70            ; next byte goes here
cu_k0      = $72            ; its constants start here (offset in bank 4)
cu_nk      = $74            ; constant count
cu_fix0    = $76            ; its name fixups (offset in bank 3)
cu_fix     = $78            ; end of them
cu_loc0    = $7A            ; its local names (offset in bank 3)
cu_nloc    = $7C            ; local count
cu_nargs   = $7E            ; positional parameters | keyword-only ones << 8
cu_depth   = $80            ; value stack depth here
cu_max     = $82            ; deepest it gets
cu_brk     = $84            ; chain of break jumps to patch ($FFFF: none)
cu_cont    = $86            ; continue target ($FFFF: not in a loop)
cu_kind    = $88            ; CU_* below
cu_name    = $8A            ; function's name index (its CF_*: cp_cflags)
cu_glob0   = $8C            ; its `global` names (offset in bank 3)
cu_nglob   = $8E            ; how many
cu_size    = $90 - cu_first
CU_MODULE  = 0
CU_SINGLE  = 1              ; a REPL line: expression statements echo
CU_FUNC    = 2
CU_EVAL    = 3              ; one expression, returned (eval())
CU_CLASS   = 4              ; a class body (T4): its names are its
                            ; namespace's (LOAD_NAME ...), local 0 that
                            ; dict; the functions in it don't see them
CU_PYDONE  = $8000          ; cp_compile: end the code with PYDONE (pythia.s)
CU_PYVAL   = $4000          ; (with CU_PYDONE and CU_EVAL) its value, not its
                            ; repr: a steer's <expr> (pythia.s PY_EVALV)
cp_us      = $90            ; next free byte of cp_units
cp_bare    = $92            ; name index of an expression that was a bare name
cp_bare_at = $94            ; where its load was emitted
cp_bare_end = $96           ; and where it ended
cp_star    = $98            ; cp_has_comma: the starred target's index + 1
; hash.s's probing (saved around the equality it calls)
ht_pert    = $9A            ; the hash, 64 bits, shifted 5 at each step
ht_i       = $A2            ; where this run of probes starts
ht_n       = $A4            ; probes left in it
ht_free    = $A6            ; the slot to insert at ($FFFF: none yet)
ht_slot    = $A8            ; the slot looked at
; names
nm_count   = $AA
nm_tp      = $AC            ; next free byte of name text (bank 3 offset)
nm_len     = $AE
nm_h       = $B0
nm_i       = $B2
nm_c       = $B4
; builtins
bi_argc    = $B6
bi_args    = $B8            ; pointer to the first argument
r0         = $BC            ; a builtin's result
; errors
err_name   = $C0            ; a name index for the message
err_a      = $C2            ; cells for the message (4 bytes each)
err_b      = $C6
err_op     = $CA            ; an operator token
; decimal conversion
dec_n      = $CC            ; length
lx_line    = $CE            ; the source line being read (from 1)
cp_sk      = $D0            ; the statement whose suite is next (CP_SK_*)
cp_sl      = $D2            ; and its line
rp_len     = $D4            ; the REPL's source so far, in bytes
rp_block   = $D6            ; nonzero: reading a block's lines
rp_q       = $D8            ; quote state while scanning a line
ts_magic   = $DA            ; TS_MAGIC once names and heap are set up
TS_MAGIC   = $5354
cp_n       = $DC            ; byte counts, compiler scratch
cp_t       = $DE
lx_c       = $E0            ; the character being matched
vm_limit   = $E2            ; frames allowed (CPython's recursion limit)
cp_cn      = $E4            ; ts_copy's count
lx_st      = $E6            ; lx_strscan: nonzero = store the characters
lx_n       = $E8            ; lx_strscan: characters so far
lx_e       = $EA            ; lx_strscan: the escaped character
cap_n      = $EC            ; characters in cap_buf
err_n      = $EE            ; a number for the message
gc_head    = $F0            ; the free list: first free block (0 = none)
gc_root    = $F4            ; a code object about to get its first frame
        .assert gc_root + 4 <= $F8, "the direct page runs into the bridge's"

; ---- values: 32-bit cells ----
; ...1  small int (value << 1 | 1)   ...10 name (index << 2 | 2)
; ...00 heap pointer, or an immediate below $10000:
C_NONE     = $04
C_FALSE    = $08
C_TRUE     = $0C
C_NOTIMPL  = $10            ; NotImplemented (T4 U7: dunders.s)
C_BUILTIN  = $40            ; builtin k is C_BUILTIN + 4k
C_METHOD   = $300           ; method k (methods.s mt_tab) is C_METHOD + 4k
        .assert C_BUILTIN + 4*BI_END <= C_METHOD, "a builtin's cell among the methods' (#5)"
INT_MAX    = $3FFFFFFF

; heap object header: type, mark, 16-bit size in bytes (header included)
TY_FREE    = 0              ; +4 the next free block (when 8 bytes or more)
TY_STR     = 1              ; +4 length (2), +6 characters
TY_CODE    = 2              ; see compiler.s cp_finish
TY_FUNC    = 3              ; FN_* below
TY_FRAME   = 4              ; see vm.s
TY_RANGE   = 5              ; +4 start, +8 stop, +12 step (int cells)
TY_ITER    = 6              ; +4 kind (IT_*), +8 a, +12 b, +16 c, +20 d (cells)
TY_LIST    = 7              ; +4 length (2), +8 its TY_CELLS (0: none yet)
TY_CELLS   = 8              ; a list's cells: +4 on (the list marks them)
TY_TUPLE   = 9              ; +4 length (2), +8 the cells
TY_SLICE   = 10             ; +4 start, +8 stop, +12 step (cells, None if not given)
TY_DICT    = 11             ; hash.s: +4 used (2), +6 fill (2), +8 the table
TY_SET     = 12             ; (TY_HTAB, 0: none yet), +12 the entries (TY_CELLS)
TY_FROZENSET = 13
TY_HTAB    = 14             ; +4 mask, +6 the fill to resize at, +8 the slots
TY_BOUND   = 15             ; +4 a method cell or (T4) a Python function,
                            ; +8 its self: [].append, x.f
TY_VIEW    = 16             ; +4 kind (int: 0 keys, 1 values, 2 items), +8 the dict
TY_CELL    = 17             ; +4 a closure's variable (0: unbound)
TY_GEN     = 18             ; gens.s: laid out as TY_ITER, kind IT_GEN
TY_EXC     = 19             ; exc.s: an exception (EX_* below)
TY_CLASS   = 20             ; classes.s: a class (CL_* below)
TY_INST    = 21             ; classes.s: an instance (IN_* below)
TY_SUPER   = 22             ; classes.s: super(C, x): +4 C, +8 x
TY_DESCR   = 23             ; classes.s: staticmethod, classmethod,
                            ; property (DS_* below)
TY_MODULE  = 24             ; modules.s (T6a U2): MO_* below
TY_BYTES   = 25             ; bytearray.s (graphics U2): +4 length (2), +8 its
                            ; data: a TY_STR whose length is the room (0: none)
TY_SPRITE  = 26             ; sprite.s (graphics U8): SP_* there; raw, never scanned
TY_N       = 27
; code object fields
CO_VERSION = 4              ; bytecode format version (byte)
CO_NARGS   = 5
CO_NLOCALS = 6
CO_STACK   = 7
CO_NAME    = 8              ; name cell, 0 for module code
CO_NCONSTS = 12
CO_BC      = 14             ; offset of the bytecode
CO_KWONLY  = 16             ; keyword-only parameters (after the CO_NARGS)
CO_FLAGS   = 17             ; CF_*
CO_NCELL   = 18             ; locals that are cells (a nested function's
                            ; free variables): their slots, 2 bytes each
CO_NFREE   = 19             ; free variables: per one, its name and the
                            ; slot of the enclosing frame its cell comes
                            ; from ($FFFF: none, a global), 4 bytes; their
                            ; cells follow the locals in a frame
CO_NQUAL   = 20             ; the enclosing functions' names (2 bytes
                            ; each): its __qualname__
CO_POSONLY = 21             ; positional-only parameters (the first ones)
CO_BCLEN   = 22             ; the bytecode's length
CO_LINES   = 24             ; where its line table is (after the bytecode):
                            ; its entries (2), the first line (2), then per
                            ; entry the bytecode offset's step (u8) and the
                            ; line's (s8): from there on, that line
CO_EXTAB   = 26             ; where its exception table is (after the line
                            ; table): its entries (2), then 10 bytes each:
                            ; start, end, handler, depth | kind << 8,
                            ; parent (T3 U2; none before)
CO_GSL     = 28             ; where its global sites' slots are (T6a U3b:
                            ; GS_SIZE bytes each, after the exception
                            ; table; 2 bytes, then 2 of 0)
CO_GLOBALS = 32             ; the dict of the module it belongs to (a
                            ; cell the collector marks; T6a U2)
CO_CONSTS  = 36             ; then: the constants (4 bytes each), the
                            ; local names (2), the qualname's (2), the free
                            ; variables (4), the cells (2), the bytecode,
                            ; the line table, the exception table
TS_BC_VERSION = 9
; a LOAD_GLOBAL's or STORE_GLOBAL's slot (T6a U3b): its operand is the
; slot's offset in the code object (modules.s, compiler.s cp_gslots)
GS_EPOCH   = 0              ; gl_epoch when it was filled (0: never)
GS_LOC     = 2              ; where the value is (4: an entry's value cell,
                            ; or this slot's GS_CELL, holding a builtin)
GS_NAME    = 6              ; the name
GS_CELL    = 8              ; a builtin's cell
GS_SIZE    = 12
CO_SPARE   = 2              ; cells a frame's stack has past its deepest
                            ; (cp_finish): a callee shifted under its
                            ; arguments (mt_call_bound, gens.s gen_opcall)
CF_VARARGS = $01            ; a *args parameter (local CO_NARGS + CO_KWONLY)
CF_VARKW   = $02            ; a **kwargs parameter (the local after it)
CF_GEN     = $04            ; a generator function (it yields): a call
                            ; makes a generator (gens.s)
CF_DRIVER  = $08            ; Pythia's driver (pythia.s, TSF_DRIVER): hidden
                            ; from pauses (pause.s px_hidden, mailbox #43)
; module object fields (TY_MODULE, modules.s)
MO_DICT    = 4              ; its namespace: a dict with __name__ in it
MO_NAME    = 8              ; its name (a str) and file (a str, or None:
MO_FILE    = 12             ; a built-in module), kept for its repr
MO_INIT    = 16             ; an int cell: 1 while its code first runs
                            ; (the importer's: a circular import, U6)
MO_SIZE    = 20
; function object fields
FN_CODE    = 4
FN_ATTRS   = 8              ; a dict of attributes (0: none)
FN_DEFAULTS = 12            ; a tuple: the last positional parameters' (0: none)
FN_KWDEFAULTS = 16          ; a tuple: per keyword-only parameter, its default
                            ; or 0 (0: none at all)
FN_CLOSURE = 20             ; a tuple of the cells of its free variables
                            ; (0 for one that is a global), or 0: none
FN_SIZE    = 24
; frame fields
FR_CODE    = 4
FR_PREV    = 8
FR_IP      = 12             ; saved: offset of the next bytecode in the code object
FR_SP      = 14             ; saved: offset of the free stack cell in the frame
FR_KIND    = 16             ; T4: how a return into this frame is delivered,
                            ; while it waits in a call (FRK_*; 0: as any;
                            ; op_return, classes.s dn_ret); 2 bytes spare
FR_LOCALS  = 20
FRK_INIT   = 1              ; it called a class: the instance waits in the
                            ; callee's slot; __init__'s return must be None
FRK_PROPM  = 2              ; LOAD_METHOD met a property: its getter's
                            ; value, then a NULL self (U6)
FRK_DROPA  = 3              ; STORE_ATTR, DELETE_ATTR met a property: its
                            ; setter's or deleter's value goes
; Each kind comes from opcodes of ONE length (#9, #16.6): dn_ret finds the
; op's start as vm_ip less it. FRK_INIT: CALL, CALL_KW, CALL_METHOD,
; CALL_METHOD_KW and CALL_EX, every one OPL_CALL long (closures.s op_len
; takes their lengths from it).
OPL_CALL   = 2
OPL_ATTR   = 3              ; LOAD_METHOD, STORE_ATTR, DELETE_ATTR's length
                            ; (FRK_PROPM's, FRK_DROPA's)
FRK_BINI   = 4              ; BINARY met an instance (T4 U7, dunders.s):
FRK_BINF   = 5              ; its __iadd__, its __add__ (a's), its
FRK_BINR   = 6              ; __radd__ (b's: a copy of a above [a b])
FRK_CMPF   = 7              ; a's __lt__ ... (U8)
FRK_CMPR   = 8              ; b's reflected one (a copy of a above [a b])
FRK_CMPFN  = 9              ; a's __eq__ for !=, its answer inverted
FRK_CMPRN  = 10             ; b's __eq__ for !=, inverted (a's copy above)
FRK_CONT   = 11             ; b's __contains__ for in, not in (a's copy)
FRK_STR    = 12             ; str(x)'s __str__ (or its __repr__): a str (U9;
FRK_REPR   = 13             ; repr(x)'s __repr__: a call, OPL_CALL long)
FRK_ITER   = 14             ; GET_ITER's __iter__: an iterator (U10), an
                            ; instance's wrapped (IT_INST)
FRK_ITERC  = 15             ; iter(x)'s __iter__: an iterator (a call)
FRK_NEXT   = 16             ; FOR_ITER's __next__ (its StopIteration ends the
                            ; loop: unwind.s)
FRK_SENDN  = 17             ; SEND's (yield from's) __next__ (its
                            ; StopIteration's value ends it)
FRK_REDO1  = 18             ; gens.s gen_opcall's (#9, #42): the op runs
FRK_REDO2  = 19             ; again on what the prelude gave, its length
FRK_REDO3  = 20             ; 1, 2 or 3 back from the caller's FR_IP: the
                            ; echo (PRINT_EXPR); +=, STAR_EXTEND; the unpacks
FRK_TRB1   = 21             ; NOT's truth from __bool__, from __len__ (U11)
FRK_TRL1   = 22
FRK_TRB3   = 23             ; the conditional jumps' (POP_JUMP_IF_FALSE,
FRK_TRL3   = 24             ; JUMP_IF_FALSE_OR_POP, JUMP_IF_TRUE_OR_POP)
FRK_LEN    = 25             ; len(x)'s __len__ (a call)
FRK_GETI   = 26             ; SUBSCR's __getitem__, STORE_SUBSCR's
FRK_SETI   = 27             ; __setitem__ and DELETE_SUBSCR's __delitem__
FRK_DELI   = 28             ; (each 1 long)
FRK_WEXIT  = 30             ; WITH_EXIT's __exit__ (U16: dunders.s dn_wexit)
FRK_CVS    = 31             ; T5 U5 (format.s fm_kret): CONVERT's __str__,
FRK_CVR    = 32             ; its __repr__, and !a's (escaped after);
FRK_CVA    = 33
FRK_FMT    = 34             ; FORMAT's __format__, and its __str__ for
FRK_FMTS   = 35             ; object's with an empty spec (each 2 long);
FRK_FMTC   = 36             ; format()'s __format__, ascii()'s __repr__
FRK_ASCC   = 37             ; (a call, OPL_CALL long)
FRK_POP    = 29             ; gen_opcall's: the op is done, what came
                            ; back is dropped (STORE_SUBSCR, DELETE_SUBSCR
                            ; on a dict, U14)
OPL_BIN    = 2              ; BINARY's length (FRK_BIN*'s, FRK_REDO2's)
OPL_PRINT  = 1              ; PRINT_EXPR's (FRK_REDO1's: the echo)
OPL_STAREXT = 2             ; STAR_EXTEND's (FRK_REDO2's)
OPL_UNPACK = 3              ; UNPACK_SEQUENCE's, UNPACK_EX's (FRK_REDO3's)
OPL_SUBSCR = 1              ; SUBSCR's, STORE_SUBSCR's, DELETE_SUBSCR's
OPL_BUILD  = 3              ; BUILD_MAP's, BUILD_SET's (u16 n), and
OPL_ADDC   = 2              ; SET_ADD's, MAP_ADD's (u8 d): U14b's <hmap>
                            ; (dunders.s dn_redirect's <hop>, U14)
OPL_NOT    = 1              ; NOT's (FRK_TRB1's, FRK_TRL1's, #47.2)
OPL_JUMP   = 3              ; the conditional jumps' (FRK_TRB3's, FRK_TRL3's)
OPL_WITH   = 1              ; WITH_EXIT's (FRK_WEXIT's), BEFORE_WITH's

; ---- tokens ----
T_EOF      = 0
T_NEWLINE  = 1
T_INDENT   = 2
T_DEDENT   = 3
T_NAME     = 4
T_INT      = 5
T_STR      = 6
T_LPAR     = 7
T_RPAR     = 8
T_COMMA    = 9
T_COLON    = 10
T_SEMI     = 11
T_ASSIGN   = 12
T_PLUS     = 13             ; T_PLUS..T_GE in BINARY operand order
T_MINUS    = 14
T_STAR     = 15
T_DSLASH   = 16
T_PERCENT  = 17
T_EQ       = 18
T_NE       = 19
T_LT       = 20
T_LE       = 21
T_GT       = 22
T_GE       = 23
T_PLUSEQ   = 24             ; T_PLUSEQ..T_PERCENTEQ: augmented, same order
T_MINUSEQ  = 25
T_STAREQ   = 26
T_DSLASHEQ = 27
T_PERCENTEQ = 28
T_OTHER    = 29             ; a character the language does not use
T_LBRACK   = 30
T_RBRACK   = 31
T_LBRACE   = 32
T_RBRACE   = 33
T_DOT      = 34
T_DSTAR    = 35             ; T_DSTAR..T_PIPE: B_POW..B_OR (tk - T_BOP0)
T_LSHIFT   = 36
T_RSHIFT   = 37
T_AMP      = 38
T_CARET    = 39
T_PIPE     = 40
T_DSTAREQ  = 41             ; T_DSTAREQ..T_PIPEEQ: augmented, same order
T_LSHIFTEQ = 42
T_RSHIFTEQ = 43
T_AMPEQ    = 44
T_CARETEQ  = 45
T_PIPEEQ   = 46
T_TILDE    = 47
T_SLASH    = 48             ; a lone '/': positional-only parameters before it
T_AT       = 49             ; '@': a decorator (the operator comes with T4)
T_BANG     = 50             ; a lone '!': an f-string field's conversion (T5 U4)
T_FSTR     = 51             ; an f-string: tk_val = where its text starts
                            ; (after the quote), tk_val+2 = its bank, and the
                            ; quote above it (lexer.s lx_fstring)
T_BOP0     = T_DSTAR - B_POW
T_KW       = 64             ; keyword k (name index k) is T_KW + k
; keywords: the first names interned (objects.s kw_names)
KW_FALSE   = 0
KW_NONE    = 1
KW_TRUE    = 2
KW_AND     = 3
KW_BREAK   = 4
KW_CONTINUE = 5
KW_DEF     = 6
KW_ELIF    = 7
KW_ELSE    = 8
KW_IF      = 9
KW_NOT     = 10
KW_OR      = 11
KW_PASS    = 12
KW_RETURN  = 13
KW_WHILE   = 14
KW_GLOBAL  = 15
KW_FOR     = 16
KW_IN      = 17
KW_IS      = 18
KW_LAMBDA  = 19
KW_CLASS   = 20
KW_IMPORT  = 21
KW_FROM    = 22
KW_TRY     = 23
KW_EXCEPT  = 24
KW_FINALLY = 25
KW_RAISE   = 26
KW_WITH    = 27
KW_AS      = 28
KW_ASSERT  = 29
KW_DEL     = 30
KW_YIELD   = 31
KW_NONLOCAL = 32
KW_N       = 35             ; every Python keyword is reserved
BI_N       = 112            ; builtins, named after the keywords (bi_names)
IG_N       = 37             ; then the iigs module's natives (T6b, mailbox #8,
                            ; #10): builtins BI_N .. BI_END-1, named <text> in
                            ; ig_names, so no program reaches one by name; iigs's
                            ; dict binds each under its public name, the same
                            ; without the brackets (what ts_putname prints and
                            ; __name__ gives)
BI_END     = BI_N + IG_N    ; every builtin: the cells, and the tables by k
BI_TEXT    = BI_N           ; (ig_names' order)
BI_SHR     = BI_N + 1
BI_PALETTE = BI_N + 2
BI_SCB     = BI_N + 3
BI_CLEAR   = BI_N + 4
BI_PLOT    = BI_N + 5
BI_PIXEL   = BI_N + 6
BI_LINE    = BI_N + 7
BI_RECT    = BI_N + 8
BI_FILL    = BI_N + 9
BI_HGR     = BI_N + 10
BI_HPLOT   = BI_N + 11
BI_HLINE   = BI_N + 12
BI_MOUSE   = BI_N + 13
BI_TONE    = BI_N + 14
BI_NOTE    = BI_N + 15
BI_INSTR   = BI_N + 16
BI_WAVETAB = BI_N + 17
BI_STOP    = BI_N + 18
BI_PLAY    = BI_N + 19
BI_PLAYING = BI_N + 20
BI_VBL     = BI_N + 21    ; (threadsnake-graphics U6)
BI_TICKS   = BI_N + 22
BI_BLIT    = BI_N + 23      ; (graphics U5: blit.s)
BI_COPY    = BI_N + 24      ; (graphics U6: blit.s)
BI_SPRITE  = BI_N + 25      ; (graphics U8: sprite.s)
BI_DRAW    = BI_N + 26
BI_SHOW3200 = BI_N + 27     ; (graphics U9: show3200.s)
BI_LISTDIR = BI_N + 28      ; (the os module's: modules.s)
BI_TEXT_AT = BI_N + 29      ; (iigs.text_at, font, grab: text.s)
BI_FONT    = BI_N + 30
BI_GRAB    = BI_N + 31
BI_EVENTS  = BI_N + 32      ; (iigs.events: events.s, ts-deck #L4)
BI_WAIT    = BI_N + 33      ; (iigs.wait: events.s)
BI_CLIP    = BI_N + 34      ; (iigs.clip: text.s)
BI_SERIAL  = BI_N + 35      ; (iigs.serial: serial.s, the modem port)
BI_KEY     = BI_N + 36      ; (iigs.key: input.s)
        .assert BI_END < 256, "rs_op is RS_CALL + a builtin's number (#9)"
; builtins that are also types (isinstance, <class '...'>)
BI_PRINT   = 0              ; (U9: its restart record)
BI_STR     = 2
BI_RANGE   = 7
BI_LIST    = 8
BI_TUPLE   = 9
BI_SLICE   = 10
BI_DICT    = 11
BI_SET     = 12
BI_FROZENSET = 13
BI_SORTED  = 15             ; (the restart record names these)
BI_MIN     = 19
BI_MAX     = 20
BI_SUM     = 21
BI_KEYSORT = 32             ; (<keysort>: U13's record)
BI_HASH    = 14             ; (hash(): U14's)
BI_ANY     = 22
BI_ALL     = 23
BI_REVERSED = 16
BI_ENUMERATE = 17
BI_ZIP     = 18
BI_REPR    = 26
BI_INT     = 30
BI_BOOL    = 31
BI_TYPE    = 38
BI_FROMKEYS = 39
BI_OBJECT  = 52
BI_MKCLASS = 53             ; <mkclass>(name, bases, ns, code): a class
BI_ISSUBCLASS = 54
BI_GETATTR = 55             ; (getattr, hasattr, setattr, delattr: U4b)
BI_SUPER   = 59             ; (U5)
BI_OBJINIT = 60             ; <objinit>: object.__init__
BI_STATICM = 61             ; staticmethod, classmethod, property (U6):
BI_CLASSM  = 62             ; BI_STATICM + a descriptor's kind (DS_KIND)
BI_PROPERTY = 63
BI_PGETTER = 64             ; <pgetter>, <psetter>, <pdeleter>: a
BI_PSETTER = 65             ; property's getter(), setter(), deleter()
BI_PDELETER = 66
BI_VARS    = 67             ; vars() (U6d)
BI_OBJEQ   = 68             ; object's __eq__, __ne__, __repr__, __str__,
BI_OBJNE   = 69             ; through super() and object.X (U9, #40.2)
BI_OBJREPR = 70
BI_OBJSTR  = 71
BI_RSET    = 72             ; <rset>(): the objects being repr'd (U9b)
BI_CALLABLE = 73            ; callable() (U12, #48)
BI_HT      = 74             ; <ht>(op, ...): the prelude's hash-table
                            ; primitives (U14)
BI_OBJHASH = 75             ; object.__hash__ (U14, #36.3)
BI_EXCINIT = 76             ; <excinit>, <excstr>: BaseException's __init__
BI_EXCSTR  = 77             ; and __str__, through super() (U15: exc.s)
BI_KEYSTR  = 78             ; <keystr>: KeyError's own __str__ (T5 U1)
BI_FORMAT  = 79             ; format() (T5 U2: format.s)
BI_ASCII   = 80             ; ascii() (T5 U4)
BI_OBJFMT  = 81             ; <objfmt>: object.__format__ (T5 U5)
BI_ASC     = 82             ; <asc>(s): s with bytes past $7F as \xNN
BI_PMM     = 83             ; <pmm>(mode, f, v, strs): str % v's native
                            ; passes for <pmod> (format.s fm_mod)
BI_FSPLIT  = 84             ; <fsplit>(s): str.format's fields, parsed,
                            ; for <pformat>
BI_GLOBALS = 85             ; globals() (T6a U2: modules.s)
BI_OPEN    = 86             ; open(), <fread>, <filecode> (T6a U5: modules.s,
BI_FREAD   = 87             ; prodos.s)
BI_FSRC    = 88
BI_IMP     = 89             ; import's (T6a U6, modules.s): <imp>, <impstar>,
BI_IMPSTAR = 90             ; and the prelude's <import>'s natives
BI_SYSMODS = 91
BI_SYSPATH = 92
BI_TRYREAD = 93
BI_NEWMOD  = 94
BI_COMPMOD = 95
BI_MODREADY = 96
BI_INITING = 97
BI_BISRC   = 98             ; (U8: a built-in module's source)
BI_FINDSRC = 99             ; (U8b: the importer's two tries, one session)
BI_FW      = 100            ; <fw>: open()'s writing natives (T7b U8)
BI_SAVE    = 101            ; save(name) (T7b U9)
BI_DIR     = 102            ; dir(), help(), locals() and <sig> (the agent's
BI_HELP    = 103            ; helpers: pause.s)
BI_LOCALS  = 104
BI_SIG     = 105
BI_HEX     = 106            ; hex(), bin(), oct() (graphics U0: numfmt.s)
BI_BIN     = 107
BI_OCT     = 108
BI_BYTEARRAY = 109          ; bytearray() (graphics U2: bytearray.s)
C_TYPEX    = $0800          ; any other type (NoneType, function, an
                            ; iterator's...) is C_TYPEX + 4 * its TX_* code
C_EXC      = $0A00          ; exception class k (exc.s EX_*) is C_EXC + 4k
; the exception classes (exc.s ex_cnames, ex_parent: the hierarchy)
EX_BASE    = 0              ; BaseException
EX_EXCEPTION = 1
EX_ARITH   = 2              ; ArithmeticError
EX_ZERODIV = 3
EX_OVERFLOW = 4
EX_LOOKUP  = 5
EX_INDEX   = 6
EX_KEY     = 7
EX_VALUE   = 8
EX_TYPE    = 9
EX_NAME    = 10
EX_UNBOUND = 11             ; UnboundLocalError
EX_ATTR    = 12
EX_RUNTIME = 13
EX_RECURSION = 14
EX_NOTIMPL = 15
EX_STOP    = 16             ; StopIteration
EX_ASSERT  = 17
EX_MEMORY  = 18
EX_KBINT   = 19             ; KeyboardInterrupt
EX_SYNTAX  = 20
EX_INDENT  = 21
EX_EOF     = 22
EX_OS      = 23             ; OSError (TimeoutError's base)
EX_TIMEOUT = 24
EX_SYSTEM  = 25             ; SystemError
EX_GENEXIT = 26             ; GeneratorExit
EX_FNF     = 27             ; FileNotFoundError (T6a U5)
EX_IMPORT  = 28             ; ImportError, ModuleNotFoundError (T6a U6)
EX_MODNF   = 29
EX_TAB     = 30             ; TabError (T6a U10)
EX_N       = 31
; an exception's fields
EX_CLASS   = 4              ; its class: C_EXC + 4k, or (U15) a TY_CLASS
EX_DICT    = 8              ; its attributes (a dict; 0: none yet)
EX_ARGS    = 12             ; a tuple
EX_CONTEXT = 16             ; __context__ (None: none)
EX_CAUSE   = 20             ; __cause__
EX_TB      = 24             ; its traceback (None: none yet)
EX_FLAGS   = 28             ; EXF_* (not a cell)
EX_SIZE    = 32             ; (a heap object's size is a multiple of 4)
EXF_SUPPRESS = $0001        ; __suppress_context__
EXF_NOPAUSE = $0002         ; let go from a pause: it never pauses again
EXM_CAUSE  = $8000          ; (ex_mkf only: the cause is ex_cur)
EXF_FIRED  = $0010          ; a CATCH filter paused at its raise (once)
EXF_SILENT = $0008          ; a silent exit (run(), monitor()'s Y): hard,
                            ; never printed; then what ex_then says
EXF_HARD   = $0004          ; a hard stop: no except clause catches it (a
                            ; finally runs): KILL, the user's Ctrl-C in an
                            ; agent's code, an EXEC still running 1 s past
                            ; its TimeoutError
; a class's fields (TY_CLASS, classes.s)
CL_NAME    = 4              ; its __name__ (a str)
CL_QUAL    = 8              ; its __qualname__ (a str)
CL_BASES   = 12             ; a tuple
CL_MRO     = 16             ; a tuple: itself first, object last
CL_DICT    = 20             ; its namespace (a dict)
CL_MODULE  = 24             ; its __module__ (its namespace's, kept here
                            ; for printing it, which allocates nothing)
CL_EPOCH   = 28             ; (not cells:) cl_epoch when CL_HASP and
CL_HASP    = 30             ; CL_DMASK were worked out (classes.s
CL_DMASK   = 32             ; cl_fresh): its MRO's property names; a bit
CL_SIZE    = 36             ; per dunder family it has (dunders.s dn_kbit)
DM_RAWKEY  = $8000          ; (CL_DMASK+2:) a key along the MRO no name spells
; an instance's fields (TY_INST, classes.s)
IN_CLASS   = 4              ; its class (a TY_CLASS, or object's cell)
IN_DICT    = 8              ; its attributes (a dict; 0: none yet)
IN_SIZE    = 12
        .assert EX_CLASS = IN_CLASS && EX_DICT = IN_DICT, "an exception's class and dict where an instance's are (U15: classes.s reads both alike)"
; a descriptor's fields (TY_DESCR, classes.s)
DS_KIND    = 4              ; an int cell: 0 static, 1 class, 2 property
DS_STATIC  = 0
DS_CLASS   = 1
DS_PROP    = 2
DS_FUNC    = 8              ; its function; a property's getter
DS_FSET    = 12             ; a property's setter, deleter and doc (None:
DS_FDEL    = 16             ; none)
DS_DOC     = 20
DS_NAME    = 24             ; its name, 2n + 1 for name n (None: none; #33.1)
DS_SIZE    = 28
; the names classes use (dunders.s cn_strs: name cn_first + CN_*)
CN_NS      = 0              ; "<ns>": a class body's local 0
CN_MODULE  = 1
CN_QUAL    = 2
CN_BASES   = 3
CN_MRO     = 4
CN_DOC     = 5
CN_MAIN    = 6              ; "__main__": its module's name
CN_INIT    = 7
CN_CLASS   = 8              ; "__class__"
CN_DICT    = 9              ; "__dict__"
CN_SELF    = 10             ; "__self__" (a bound method's)
CN_FUNC    = 11             ; "__func__"
CN_MROF    = 12             ; "mro" (a class's method: prelude.s <mro>)
CN_CELL    = 13             ; "__classcell__" (U5: the __class__ cell)
CN_FGET    = 14             ; a property's fget, fset, fdel (U6)
CN_FSET    = 15
CN_FDEL    = 16
CN_GETTER  = 17             ; and its getter, setter, deleter
CN_SETTER  = 18
CN_DELETER = 19
CN_DOCKW   = 20             ; "doc": property()'s keyword (#29.2)
CN_ENTER   = 21             ; "__enter__", "__exit__" (U16: with)
CN_EXIT    = 22
CN_GLOBALS = 23             ; "__globals__": a function's module dict (T6a U2)
CN_BUILTINS = 24            ; "__builtins__": the builtins module (md_bi)
CN_N       = 25
; ...then the dunders' (dunders.s cn_strs, in $FC: T4 U7), from
; cn_first + CN_N: NotImplemented's name, the binary op families' (DF_*)
; __f__, then their __rf__, their __if__, then the unary ones.
DF_N       = 11             ; the binary op families: B_ADD..B_MOD, then
                            ; B_POW..B_OR (B_* - 10)
DN_NOTIMPL = CN_N
DN_FWD     = CN_N + 1       ; + DF_*: __add__ ...
DN_REFL    = DN_FWD + DF_N  ; + DF_*: __radd__ ...
DN_INPL    = DN_REFL + DF_N ; + DF_*: __iadd__ ...
DN_UNARY   = DN_INPL + DF_N ; + 0, 1, 2: __neg__, __pos__, __invert__
DN_CMP     = DN_UNARY + 3   ; + B_* - B_EQ: __eq__, __ne__, __lt__, __le__,
                            ; __gt__, __ge__ (U8)
DN_CONTAINS = DN_CMP + 6    ; __contains__ (U8)
DN_STR     = DN_CONTAINS + 1 ; __str__, __repr__ (U9)
DN_REPR    = DN_STR + 1
DN_ITER    = DN_REPR + 1    ; __iter__, __next__ (U10)
DN_NEXT    = DN_ITER + 1
DN_LEN     = DN_NEXT + 1    ; __len__, __bool__, __getitem__, __setitem__,
DN_BOOL    = DN_LEN + 1     ; __delitem__, __call__ (U11)
DN_GETITEM = DN_BOOL + 1
DN_SETITEM = DN_GETITEM + 1
DN_DELITEM = DN_SETITEM + 1
DN_CALL    = DN_DELITEM + 1
DN_REVERSED = DN_CALL + 1   ; __reversed__ (#45.2)
DN_HASH    = DN_REVERSED + 1 ; __hash__ (U14)
DN_FORMAT  = DN_HASH + 1    ; __format__ (T5 U5)
DN_N       = DN_FORMAT + 1 - CN_N ; (NotImplemented's name included)
; the attribute names exceptions have (ex_anames)
EA_ARGS    = 0
EA_VALUE   = 1
EA_CONTEXT = 2
EA_CAUSE   = 3
EA_TB      = 4
EA_SUPPRESS = 5
EA_N       = 6
; binary operations (OP_BINARY's operand)
B_ADD      = 0
B_SUB      = 1
B_MUL      = 2
B_FLOORDIV = 3
B_MOD      = 4
B_EQ       = 5
B_NE       = 6
B_LT       = 7
B_LE       = 8
B_GT       = 9
B_GE       = 10
B_IS       = 11             ; B_IS..B_NOTIN: their own handlers (int_ops)
B_ISNOT    = 12
B_IN       = 13
B_NOTIN    = 14
B_POW      = 15             ; B_POW..B_OR: ** << >> & ^ |
B_LSHIFT   = 16
B_RSHIFT   = 17
B_AND      = 18
B_XOR      = 19
B_OR       = 20
B_INPLACE  = 32             ; + B_ADD..B_MOD, B_POW..B_OR: augmented (+= ...)
FO_NEG     = B_OR + 1       ; seam.s ts_fold_l's unary operations: - + ~
FO_POS     = B_OR + 2
FO_INV     = B_OR + 3

; ---- bytecode ----
OP_LOAD_CONST = 0           ; u16 constant index
OP_LOAD_GLOBAL = 1          ; u16 name index
OP_STORE_GLOBAL = 2         ; u16 name index
OP_LOAD_FAST = 3            ; u16 local slot
OP_STORE_FAST = 4           ; u16 local slot
OP_POP_TOP = 5
OP_DUP_TOP = 6
OP_ROT_TWO = 7
OP_ROT_THREE = 8
OP_BINARY  = 9              ; u8 B_*
OP_NEG     = 10
OP_POS     = 11
OP_NOT     = 12
OP_JUMP    = 13             ; u16 bytecode offset, forward (U10a-0b: never polls)
OP_POP_JUMP_IF_FALSE = 14   ; u16
OP_JUMP_IF_FALSE_OR_POP = 15 ; u16
OP_JUMP_IF_TRUE_OR_POP = 16 ; u16
OP_CALL    = 17             ; u8 argument count
OP_RETURN  = 18
OP_PRINT_EXPR = 19
OP_MAKE_FUNCTION = 20       ; u16 constant index of a code object
OP_GET_ITER = 21
OP_FOR_ITER = 22            ; u16: where to go when the iterator is done
OP_BUILD_LIST = 23          ; u16 item count
OP_BUILD_TUPLE = 24         ; u16 item count
OP_SUBSCR  = 25             ; [x i] -> [x[i]]
OP_STORE_SUBSCR = 26        ; [v x i] -> [], x[i] = v
OP_DELETE_GLOBAL = 27       ; u16 name index (DELETE_FAST is it + 2, as
OP_DELETE_SUBSCR = 28       ; [x i] -> [], del x[i]     LOAD_FAST is)
OP_DELETE_FAST = 29         ; u16 local slot
OP_UNPACK_SEQUENCE = 30     ; u16 n: [x] -> [x[n-1] ... x[0]]
OP_DUP_TOP_TWO = 31         ; [a b] -> [a b a b]
OP_BUILD_SLICE = 32         ; u8 2 or 3: [a b (c)] -> [slice(a, b, c)]
OP_UNPACK_EX = 33           ; u16 before | after << 8: [x] -> [rest... list first...]
OP_BUILD_MAP = 34           ; u16 n: [k1 v1 ... kn vn] -> [{k1: v1, ...}]
OP_BUILD_SET = 35           ; u16 n: [a ... n] -> [{a, ... n}]
OP_LIST_APPEND = 36         ; u8 d: [list (d cells) v] -> [list (d cells)]
OP_SET_ADD = 37             ; u8 d: the same, for a set
OP_MAP_ADD = 38             ; u8 d: [dict (d cells) k v] -> [dict (d cells)]
OP_LOAD_ATTR = 39           ; u16 name: [x] -> [x.name]
OP_LOAD_METHOD = 40         ; u16 name: [x] -> [method x], or [x.name 0]
OP_CALL_KW = 41             ; u8 n: [f a.. kv.. names] -> [f(a.., k=v..)]
OP_CALL_METHOD = 42         ; u8 n: [m self a..] -> [m(self, a..)] (self 0: [m a..])
OP_CALL_METHOD_KW = 43      ; u8 n: the same, with names on top
OP_STORE_ATTR = 44          ; u16 name: [v x] -> [], x.name = v
OP_DELETE_ATTR = 45         ; u16 name: [x] -> [], del x.name
OP_INVERT  = 46             ; [x] -> [~x]
OP_LIST_TO_TUPLE = 47       ; [list] -> [tuple] (a big tuple display)
OP_SET_CONSTS = 48          ; [tuple] -> [set] (a big constant set display)
OP_CALL_EX = 49             ; u8 CX_*: [f list (dict)] -> [f(*list, **dict)]
OP_STAR_EXTEND = 50         ; u8 CX_METHOD: [f list x] -> [f list], list += x
OP_DICT_MERGE = 51          ; u8 CX_*: [f list dict x] -> [f list dict], the
                            ; mapping x into dict; CX_PAIR: [.. dict k v]
OP_LOAD_DEREF = 52          ; u16 slot: [] -> [the cell's value]
OP_STORE_DEREF = 53         ; u16 slot: [v] -> [], into the cell
OP_DELETE_DEREF = 54        ; u16 slot
OP_MAKE_CELLS = 55          ; u16: a tuple constant's slots get new cells
                            ; ($FFFF: none)
OP_PYDONE  = 56             ; the code a Pythia EXEC/EVAL ran is done
                            ; (pythia.s): its capture and 30 s end
OP_YIELD_VALUE = 57         ; [v] -> (suspended); resumed: [the sent value]
OP_GENRET  = 58             ; [v] -> a generator's return (cp_finish
                            ; makes its RETURNs these): it is finished
OP_SEND    = 59             ; u16: [it v] -> [it it.send(v)], or [the
                            ; value it returned] and a jump (yield from)
; T3 (unwind.s): try/except/finally on exception tables (CO_EXTAB)
OP_RAISE   = 60             ; u8 n: raise (0), raise x (1), raise x from y (2)
OP_RERAISE = 61             ; [e] -> e raised again, as it was
OP_PUSH_EXC = 62            ; [e] -> [prev e]: e is being handled (vm_exc)
OP_POP_EXCEPT = 63          ; u8 k: the prev k cells under the top goes
                            ; back to vm_exc, out of the stack
OP_EXC_MATCH = 64           ; [e E] -> [bool]: an except clause's test
OP_FINALLY = 65             ; u8 FW_*, u16 a stub: into a finally block
                            ; with [prev X W] (W: how it was entered)
OP_END_FINALLY = 66         ; [prev X W] -> on as W says
OP_POP_FINALLY = 67         ; u8 k: [prev X W] k cells under the top go,
                            ; prev back to vm_exc (a return out of one)
OP_FRAME_IN = 68            ; P6 (pause.s): a pause's frame's locals into
OP_FRAME_OUT = 69           ; this one's / back (an EXEC or EVAL in it)
; T4 (classes.s): a class body's names, in its namespace (local 0)
OP_LOAD_NAME = 70           ; u16 name: the namespace's, else a global
OP_STORE_NAME = 71          ; u16 name
OP_DELETE_NAME = 72         ; u16 name
OP_LOAD_CLASSDEREF = 73     ; u16 free slot: the namespace's, else the
                            ; cell's (a class in a function: closures.s)
OP_BEFORE_WITH = 74         ; [m] -> [exit m enter(m)]: a with's start (U16)
OP_WITH_EXIT = 75           ; [exit m prev X W] -> the same, exit(m, ...) called
                            ; (W True: X swallowed when its answer is true)
OP_NOP     = 76             ; nothing: after each with op, so what the op's
                            ; own frame push raises is looked up at it (#58.1)
OP_CONVERT = 77             ; u8 's' 'r' 'a': [v] -> [str(v), repr(v) or
                            ; ascii(v)] (T5 U4: format.s)
OP_FORMAT  = 78             ; u8 0: [v] -> [format(v)]; 1: [v spec] ->
                            ; [format(v, spec)]
OP_BUILD_STRING = 79        ; u16 n: [s1 .. sn] -> [s1 + ... + sn] (strs)
OP_JUMP_BACKWARD = 80       ; u16 bytecode offset, at or before it: a loop's
                            ; back edge, which polls Ctrl-C where it lands
                            ; (T7b U10a-0b, #77; cp_finish makes a JUMP that
                            ; goes back one)
OP_COUNT   = 81
FW_NORMAL  = 0              ; OP_FINALLY: [] -> [prev None False]
FW_EXC     = 1              ; [e] -> [prev e True], e being handled
FW_RETURN  = 2              ; [v] -> [prev v stub]
FW_JUMP    = 3              ; [] -> [prev None stub] (break, continue)
CX_DICT    = $01            ; CALL_EX: keyword arguments in a dict
CX_METHOD  = $02            ; [m self list ...], as LOAD_METHOD leaves them
CX_PAIR    = $04            ; DICT_MERGE: one keyword k=v (k a str)
MF_DEFAULTS = $4000         ; MAKE_FUNCTION: [defaults (kwdefaults)] under it
MF_KWDEFAULTS = $2000
MF_INDEX   = $0FFF          ; (the code object's constant index)

; ---- hardware ----
PY_DEV     = $00C0C0        ; Pythia's registers, slot 4 (pythia.s)
PY_STATUS  = PY_DEV         ; (b0: KILLED)
PY_LIMIT   = 1800           ; an EXEC/EVAL's frames: 30 s (mailbox #61)
PY_GRACE   = 60             ; then 1 s for its handlers, then a hard stop
PY_STOPG   = 16             ; the user's Ctrl-C in its code: a quarter
                            ; second for its finallys (#37)
PY_MBOX    = $00C800        ; the mailbox window (slot 4 owns it after $C400)
PY_IOSEL   = $00C400
scc_bcmd   = $00C038        ; SCC channel B command (RR0 on read)
scc_bdata  = $00C03A        ; SCC channel B data
SCC_TXEMPTY = $04           ; RR0: transmit buffer empty

; ---- width macros: the directive always travels with the instruction ----
.macro MX16
        rep #$30
        .a16
        .i16
.endmacro
.macro M8
        sep #$20
        .a8
.endmacro
.macro M16
        rep #$20
        .a16
.endmacro

; ---- the seam's veneers (seam.s): one source for each shape (#85) ----
; LONG entry, routine: a long entry into the routine's bank, for code in
; another: DBR set to this bank, the caller's put back after (the plb
; changes N and Z: only C and the registers carry a result across).
; Entry A16 I16; exit A16 I16; as the routine.
.macro LONG entry, routine
entry:  phb
        phk
        plb
        jsr routine
        plb
        rtl
.endmacro
; THUNK thunk, entry: a routine in this bank that calls another bank's
; long entry: a dispatch table's target here, whose routine is there.
; Entry A16 I16; exit A16 I16; as the routine.
; NAMESTR n, "text": a str object in ROM (TY_STR; n <= 14 characters) in
; an NS_SIZE-byte slot: a class's and a dunder's names (dunders.s
; cn_strs), which dicts.s nm_str hands out without allocating (#58.2).
; Nothing sweeps one (it isn't in the heap), and a mark goes nowhere
; (ROM): the collector never needs to keep it.
NS_SIZE    = 20
.macro NAMESTR n, text
        .byte TY_STR, 0
        .word NS_SIZE
        .word n
        .byte text
        .res NS_SIZE - 6 - n, 0
.endmacro
.macro THUNK thunk, entry
thunk:  jsl entry
        rts
.endmacro

; ---- leaf routines that run in two banks (mailbox #33) ----
; $FC's code (strings.s) calls these in its inner loops, where a veneer
; would cost more than they do, so each bank has its own instance of one
; source: gc_hold and the rest in $FE, fc_hold and the rest in $FC
; (rom.rs checks that both assemble to the same bytes). Entry A16 I16;
; exit A16 I16; each as its $FE instance says.
.macro FRAME_EDGE skip, slow
; The frame clock's sample (iigs.s ig_sample, inline for vm_poll: the
; mouse, the voices, the watchdog, ticks()), once iigs is in use: ig_gcross
; (fr_latch, then the decision, ig_fwork) only when the Mega II's VBL latch
; is set or another sampler (vm_vbl) counted a frame since this clock's last
; (accelerators U9: one latch, so a blank is counted however far apart the
; samples, and no read of $C02E, a ZipGS counter-delay trigger). The lint
; refuses a hand-rolled one. A16 in; A and P clobbered (sites that keep
; them use FRAME_TICK); `skip` and `slow` are the site's own local labels.
        lda f:ig_mon
        beq skip
        sep #$20
        .a8
        lda f:$00C046           ; (8 bits: $C047 is the latch's clear)
        rep #$20
        .a16
        and #$0008
        bne slow
        lda f:fr_n
        cmp f:ig_gvl
        beq skip
slow:   jsl ig_gcross_l
skip:
.endmacro
.macro FRAME_GC skip
; The collector's tick (gc.s: its sweep, rescan, cells and drain): its
; samples can be far apart, so the frame is told by the vertical counter
; crossing the VBL line since the last one (iigs.s ig_gtick), not by the
; VBL bit's edge. A16 in; A and P clobbered. `skip`: the site's label.
        lda f:ig_mon            ; (whenever iigs is in use, C5b: the frames
        beq skip                ; count and the voices tick; the mouse waits
        jsl ig_gtick_q_l        ; out a collection in its queue, ig_gcq)
skip:
.endmacro
.macro FRAME_ENTER skip
; One clock since graphics C5 (iigs.s ig_sample): ig_gvl the frame count as of
; the last sample (fr_n, accelerators U9), whoever took it. A counter
; region (FRAME_GC's ticks, iigs.s's ig_dtick) still starts with a
; sample (ig_gsync) and still takes none through vm_poll inside: the
; lint (rom.rs) keeps both rules, now cheap habits rather than a
; correctness need. A16 in; A and P clobbered.
; `skip`: the site's label.
        lda f:ig_mon
        beq skip
        jsl ig_gsync_l
skip:
.endmacro
.macro FRAME_TICK skip, slow
; FRAME_EDGE, keeping A and P (php/pha ... pla/plp). A16 in.
        php
        pha
        FRAME_EDGE skip, slow
        pla
        plp
.endmacro
.macro LEAF_NM_HASH
; A = the hash of the A bytes at [p1]: names' one rule (T6a U1b, #11),
; h = h * 9 + c, NM_HASH's bits; nm_h = it, nm_len = the length. ts_intern
; ($FE nm_hash) and nm_find ($FC fc_nm_hash) are its instances.
; Entry A16 I16; exit A16 I16. Y, nm_c clobbered.
        sta nm_len
        stz nm_h
        ldy #$0000
        cpy nm_len              ; (none: 0)
        beq @x
@h:     lda [p1],y
        and #$00FF
        sta nm_c
        lda nm_h
        asl a
        asl a
        asl a
        clc
        adc nm_h
        adc nm_c
        and #NM_HASH
        sta nm_h
        iny
        cpy nm_len
        bne @h
@x:     lda nm_h
        rts
.endmacro
NM_LEN_MAX = 255            ; a name's characters (its length is a byte)
.macro LEAF_GC_HOLD
        lda f:gc_tmpn
        cmp #GC_TMP_N*4
        bcc @room
        ldx #ec_held & $FFFF     ; (a defect: holds nest too deep)
        jml ts_raise_fc_l
@room:  tax
        lda p0
        sta f:gc_tmp,x
        lda p0+2
        sta f:gc_tmp+2,x
        txa
        clc
        adc #4
        sta f:gc_tmpn
        rts
.endmacro
.macro LEAF_GC_DROP
        lda f:gc_tmpn
        sec
        sbc #4
        sta f:gc_tmpn
        rts
.endmacro
.macro LEAF_MT_ARG
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        rts
.endmacro
.macro LEAF_HD_T0
        asl a                   ; (X = hold A back's gc_tmp offset)
        asl a
        eor #$FFFF
        sec
        adc f:gc_tmpn
        sec
        sbc #4
        tax
        lda f:gc_tmp,x
        sta t0
        lda f:gc_tmp+2,x
        sta t0+2
        rts
.endmacro
.macro LEAF_HD_SET
        asl a
        asl a
        eor #$FFFF
        sec
        adc f:gc_tmpn
        sec
        sbc #4
        tax
        lda r0
        sta f:gc_tmp,x
        lda r0+2
        sta f:gc_tmp+2,x
        rts
.endmacro
.macro LEAF_P0_R0
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts
.endmacro
.macro LEAF_RET_BOOL
        lda #C_TRUE
        bcs @t
        lda #C_FALSE
@t:     sta r0
        stz r0+2
        rts
.endmacro
.macro LEAF_STR_TP2
        beq @no                 ; an int, a name or an immediate
        sta p2+2
        lda p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        cmp #TY_STR
        bne @no
        sec
        rts
@no:    clc
        rts
.endmacro
