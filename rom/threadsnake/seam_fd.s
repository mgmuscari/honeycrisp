; =====================================================================
; The seam's $FD side (seam.s has the $FE and $FC sides): the start of
; the compiler's bank, and its long entry for $FE's callers.
; =====================================================================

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
