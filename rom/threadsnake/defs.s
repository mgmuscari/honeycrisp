; =====================================================================
; THREADSNAKE -- a Python-flavoured language for Palimpsest.
; docs/design/palimpsest-python.md
;
; Shared definitions. This file comes first among the Threadsnake
; sources: a direct-page symbol used before it is defined is sized
; absolute by the assembler, so every direct-page name lives here.
;
; Conventions, everywhere in bank $FE:
;   * native mode, D = ts_dp ($0800), DBR = $FE (so tables in this bank
;     can be read with absolute addressing), S in $0900-$1FFF.
;   * M and X are 16-bit unless a routine's comment says otherwise. Each
;     routine's comment states its widths on entry and exit; `.a16/.i16`
;     follow every `rep`/`sep`.
;   * bank 0 above the direct page is reached only with long (f:)
;     addressing, because DBR is $FE.
;   * Palimpsest's I/O is called only through the bridge (bridge.s).
; =====================================================================

; ---- memory map ----
ts_dp      = $0800          ; the interpreter's direct page (bank 0)
ts_stack   = $1FFF          ; native stack top; it grows down to $0900
ts_program = $020000        ; program buffer: zero-terminated source

; ---- direct page ($0800-$08F7; the bridge owns $08F8-$08FF) ----
ts_flags   = $00            ; TSF_* bits
TSF_SERIAL = $01            ; copy output to SCC channel B

; ---- hardware ----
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
