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

; ---- bank $FC: free ------------------------------------------------------------

        .org $FC0000
        .ascii "PALIMPSEST homebrew IIgs ROM -- no Apple code inside"
        .byte 0

; ---- bank $FD: the compiler ----------------------------------------------------

CP_BANK    = $FD
        .org $FD0000
        .ascii "PALIMPSEST: Threadsnake's lexer and compiler"
        .byte 0
        .org $FD0100

; cp_compile for $FE's callers (the REPL, run()).
; Entry A16 I16; exit A16 I16; as cp_compile.
cp_compile_l:
        phb
        phk
        plb
        jsr cp_compile
        plb
        rtl
