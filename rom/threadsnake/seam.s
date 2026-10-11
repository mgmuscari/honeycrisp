; =====================================================================
; The seam between Threadsnake's two code banks (mailbox #22, #31).
;
; $FE holds the VM, the objects and everything that runs a program; $FD
; holds the lexer and the compiler, which run only to turn source into
; code objects. Each bank's code calls into the other only through the
; long veneers here (jsl/jml); a jsr, jmp, branch, absolute data operand
; or .word entry naming the other bank's label would land in its own bank
; instead (rom.rs threadsnake_never_names_another_banks_label_short).
;
; DBR is always the bank of the code running, so each bank's tables read
; with absolute addressing: a veneer into $FE sets DBR = $FE and puts the
; caller's back after; the one into $FD the same for $FD. The plb that
; restores DBR changes N and Z: across a veneer only C (and the
; registers) carry a result. ts_raise's messages are in $FE (the
; compiler's included); the pieces of an IndentationError the compiler
; prints from its own bank go through ts_puts_fd.
; =====================================================================

; ---- into $FE, for the compiler -----------------------------------------------

; Entry A16 I16; exit A16 I16; as the routine each calls.
ts_alloc_l:
        phb
        phk
        plb
        jsr ts_alloc
        plb
        rtl
tp_new_l:
        phb
        phk
        plb
        jsr tp_new
        plb
        rtl
ts_intern_l:
        phb
        phk
        plb
        jsr ts_intern
        plb
        rtl
ts_putdec_l:
        phb
        phk
        plb
        jsr ts_putdec
        plb
        rtl
ts_err_begin_l:
        phb
        phk
        plb
        jsr ts_err_begin
        plb
        rtl
ts_copy_l:
        phb
        phk
        plb
        jsr ts_copy
        plb
        rtl
nm_str_l:
        phb
        phk
        plb
        jsr nm_str
        plb
        rtl
; Fold an int operation for the compiler (compiler.s cp_fold): A = B_*
; (t0 op t1) or FO_NEG/FO_POS/FO_INV (op t0). r0 = the result, carry
; clear; or carry set when it would raise (a zero divisor, a negative
; shift or exponent, past 31 bits): ts_raise comes back here instead
; (fo_s), and the operation is left for run time, which raises as
; CPython does.
; Entry A16 I16; exit A16 I16. A, X, Y, t0-t3, m0-m_sign, err_a clobbered.
ts_fold_l:
        phb
        phk
        plb
        asl a
        tax
        tsc                     ; (ts_raise: S, then plb, rtl)
        sta f:fo_s
        jsr (fold_ops,x)
        lda #$0000
        sta f:fo_s
        plb
        clc
        rtl
fold_ops: .word int_add & $FFFF, int_sub & $FFFF, int_mul & $FFFF
        .word int_floordiv & $FFFF, int_mod & $FFFF
        .word 0, 0, 0, 0, 0, 0, 0, 0, 0, 0     ; (comparisons: never folded)
        .word int_pow & $FFFF, int_lshift & $FFFF, int_rshift & $FFFF
        .word int_and & $FFFF, int_xor & $FFFF, int_or & $FFFF
        .word ts_neg & $FFFF, ts_pos & $FFFF, ts_invert & $FFFF
        .assert * - fold_ops = (FO_INV+1) * 2, "a folded operation without a routine"
; Never return (ts_raise resets the stack, the long return with it; it
; and ts_repl set DBR themselves).
ts_raise_l:
        jmp ts_raise
ts_err_end_l:
        phk
        plb
        jmp ts_err_end

; Print the zero-terminated string at $FD:X (the compiler's own text).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ts_puts_fd:
        phb
        phk
        plb
@l:     lda CP_BANK<<16,x       ; (long, X: the compiler's bank)
        and #$00FF
        beq @x
        phx
        jsr ts_putc
        plx
        inx
        bra @l
@x:     plb
        rtl

; ---- into $FE, for strings.s (bank $FC) ------------------------------------

; Entry A16 I16; exit A16 I16; as the routine each calls (but N and Z:
; only C and the registers carry a result across).
bi_int_l:
        phb
        phk
        plb
        jsr bi_int
        plb
        rtl
cl_reverse_l:
        phb
        phk
        plb
        jsr cl_reverse
        plb
        rtl
int_tag_l:
        phb
        phk
        plb
        jsr int_tag
        plb
        rtl
int_untag0_l:
        phb
        phk
        plb
        jsr int_untag0
        plb
        rtl
kw_get_l:
        phb
        phk
        plb
        jsr kw_get
        plb
        rtl
kw_only_l:
        phb
        phk
        plb
        jsr kw_only
        plb
        rtl
ls_append_l:
        phb
        phk
        plb
        jsr ls_append
        plb
        rtl
ls_extend_l:
        phb
        phk
        plb
        jsr ls_extend
        plb
        rtl
ls_new_l:
        phb
        phk
        plb
        jsr ls_new
        plb
        rtl
mt_none_l:
        phb
        phk
        plb
        jsr mt_none
        plb
        rtl
mt_one_l:
        phb
        phk
        plb
        jsr mt_one
        plb
        rtl
mt_range_l:
        phb
        phk
        plb
        jsr mt_range
        plb
        rtl
sq_cells_l:
        phb
        phk
        plb
        jsr sq_cells
        plb
        rtl
ts_brepr_l:
        phb
        phk
        plb
        jsr ts_brepr
        plb
        rtl
str_new_l:
        phb
        phk
        plb
        jsr str_new
        plb
        rtl
str_put_l:
        phb
        phk
        plb
        jsr str_put
        plb
        rtl
ts_iter_m_l:
        phb
        phk
        plb
        jsr ts_iter_m
        plb
        rtl
ts_type_l:
        phb
        phk
        plb
        jsr ts_type
        plb
        rtl
umul32_l:
        phb
        phk
        plb
        jsr umul32
        plb
        rtl
vm_poll_l:
        phb
        phk
        plb
        jsr vm_poll
        plb
        rtl
; ts_truth's answer is Z: A = 0 and Z set when false, A = 1 when true.
ts_truth_l:
        phb
        phk
        plb
        jsr ts_truth
        beq @f
        plb
        lda #$0001
        rtl
@f:     plb
        lda #$0000
        rtl

; mt_tab's entries for the str methods in $FC (a dispatch table and its
; targets live in one bank): each a thunk to its long entry there.
; Entry A16 I16; exit A16 I16; as the method.
sxv_rsplit:
        jsl sx_rsplit_l
        rts
sxv_split:
        jsl sx_split_l
        rts
sxv_join:
        jsl sx_join_l
        rts
sxv_strip:
        jsl sx_strip_l
        rts
sxv_lstrip:
        jsl sx_lstrip_l
        rts
sxv_rstrip:
        jsl sx_rstrip_l
        rts
sxv_startswith:
        jsl sx_startswith_l
        rts
sxv_endswith:
        jsl sx_endswith_l
        rts
sxv_find:
        jsl sx_find_l
        rts
sxv_rfind:
        jsl sx_rfind_l
        rts
sxv_rindex:
        jsl sx_rindex_l
        rts
sxv_index:
        jsl sx_index_l
        rts
sxv_count:
        jsl sx_count_l
        rts
sxv_replace:
        jsl sx_replace_l
        rts
sxv_upper:
        jsl sx_upper_l
        rts
sxv_lower:
        jsl sx_lower_l
        rts
sxv_isdigit:
        jsl sx_isdigit_l
        rts
sxv_isalpha:
        jsl sx_isalpha_l
        rts
sxv_isspace:
        jsl sx_isspace_l
        rts
sxv_isalnum:
        jsl sx_isalnum_l
        rts
sxv_isupper:
        jsl sx_isupper_l
        rts
sxv_islower:
        jsl sx_islower_l
        rts
sxv_splitlines:
        jsl sx_splitlines_l
        rts
sxv_partition:
        jsl sx_partition_l
        rts
sxv_rpartition:
        jsl sx_rpartition_l
        rts
sxv_zfill:
        jsl sx_zfill_l
        rts
sxv_ljust:
        jsl sx_ljust_l
        rts
sxv_rjust:
        jsl sx_rjust_l
        rts
sxv_center:
        jsl sx_center_l
        rts
sxv_capitalize:
        jsl sx_capitalize_l
        rts
sxv_title:
        jsl sx_title_l
        rts

; bi_table's entries for pythia.s's builtins (in $FC): thunks to their
; long entries there. Entry A16 I16; exit A16 I16; as the builtin.
bxv_exec: jsl bi_exec_l
        rts
bxv_eval: jsl bi_eval_l
        rts
bxv_compile: jsl bi_compile_l
        rts
bxv_pythia: jsl bi_pythia_l
        rts
bxv_py: jsl bi_py_l
        rts

; ---- bank $FC: strings.s, the str methods ------------------------------------

        .org $FC0000
        .ascii "PALIMPSEST homebrew IIgs ROM -- no Apple code inside"
        .byte 0
        .org $FC0100

; Long entries into $FC: each sets DBR = $FC and puts the caller's back.
; Entry A16 I16; exit A16 I16; as the routine each calls.
sx_rsplit_l:
        phb
        phk
        plb
        jsr sx_rsplit
        plb
        rtl
sx_split_l:
        phb
        phk
        plb
        jsr sx_split
        plb
        rtl
sx_join_l:
        phb
        phk
        plb
        jsr sx_join
        plb
        rtl
sx_strip_l:
        phb
        phk
        plb
        jsr sx_strip
        plb
        rtl
sx_lstrip_l:
        phb
        phk
        plb
        jsr sx_lstrip
        plb
        rtl
sx_rstrip_l:
        phb
        phk
        plb
        jsr sx_rstrip
        plb
        rtl
sx_startswith_l:
        phb
        phk
        plb
        jsr sx_startswith
        plb
        rtl
sx_endswith_l:
        phb
        phk
        plb
        jsr sx_endswith
        plb
        rtl
sx_find_l:
        phb
        phk
        plb
        jsr sx_find
        plb
        rtl
sx_rfind_l:
        phb
        phk
        plb
        jsr sx_rfind
        plb
        rtl
sx_rindex_l:
        phb
        phk
        plb
        jsr sx_rindex
        plb
        rtl
sx_index_l:
        phb
        phk
        plb
        jsr sx_index
        plb
        rtl
sx_count_l:
        phb
        phk
        plb
        jsr sx_count
        plb
        rtl
sx_replace_l:
        phb
        phk
        plb
        jsr sx_replace
        plb
        rtl
sx_upper_l:
        phb
        phk
        plb
        jsr sx_upper
        plb
        rtl
sx_lower_l:
        phb
        phk
        plb
        jsr sx_lower
        plb
        rtl
sx_isdigit_l:
        phb
        phk
        plb
        jsr sx_isdigit
        plb
        rtl
sx_isalpha_l:
        phb
        phk
        plb
        jsr sx_isalpha
        plb
        rtl
sx_isspace_l:
        phb
        phk
        plb
        jsr sx_isspace
        plb
        rtl
sx_isalnum_l:
        phb
        phk
        plb
        jsr sx_isalnum
        plb
        rtl
sx_isupper_l:
        phb
        phk
        plb
        jsr sx_isupper
        plb
        rtl
sx_islower_l:
        phb
        phk
        plb
        jsr sx_islower
        plb
        rtl
sx_splitlines_l:
        phb
        phk
        plb
        jsr sx_splitlines
        plb
        rtl
sx_partition_l:
        phb
        phk
        plb
        jsr sx_partition
        plb
        rtl
sx_rpartition_l:
        phb
        phk
        plb
        jsr sx_rpartition
        plb
        rtl
sx_zfill_l:
        phb
        phk
        plb
        jsr sx_zfill
        plb
        rtl
sx_ljust_l:
        phb
        phk
        plb
        jsr sx_ljust
        plb
        rtl
sx_rjust_l:
        phb
        phk
        plb
        jsr sx_rjust
        plb
        rtl
sx_center_l:
        phb
        phk
        plb
        jsr sx_center
        plb
        rtl
sx_capitalize_l:
        phb
        phk
        plb
        jsr sx_capitalize
        plb
        rtl
sx_title_l:
        phb
        phk
        plb
        jsr sx_title
        plb
        rtl
ss_isspace_l:
        phb
        phk
        plb
        jsr ss_isspace
        plb
        rtl
bi_exec_l:
        phb
        phk
        plb
        jsr bi_exec
        plb
        rtl
bi_eval_l:
        phb
        phk
        plb
        jsr bi_eval
        plb
        rtl
bi_compile_l:
        phb
        phk
        plb
        jsr bi_compile
        plb
        rtl
bi_pythia_l:
        phb
        phk
        plb
        jsr bi_pythia
        plb
        rtl
bi_py_l:
        phb
        phk
        plb
        jsr bi_py
        plb
        rtl
