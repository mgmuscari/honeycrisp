; =====================================================================
; The compiled cache (T7b U10b; mailbox #40, #89, #90): a code object to
; an image (cc_save) and back (cc_load), after which the verifier
; (verify.s) judges what was loaded. The host's reference is
; src/tscache.rs; the format is described there. Bank $FF, after
; verify.s.
; =====================================================================

; The ROM's build ID: a CRC-32 over the image with these four bytes 0,
; written by rom.rs (image()) after assembly. A cache from another build
; is never loaded.
ts_build: .byte 0, 0, 0, 0

; ---- the work area: bank 4 (DBR = $04), as the verifier's ------------
cc_map   = $0000            ; save: per name index, its cache index + 1
cc_codes = $8000            ; the code objects, children first (4 each)
CC_NCODE = 1024
cc_nms   = $9000            ; save: per cache index, its name index;
                            ; load: per cache index, the name it interned
CC_NNAME = 6144
cc_stk   = $C000            ; save: the tree's walk (6 bytes a level)
CC_DEPTH = 64
cc_v     = $F700            ; variables (past the verifier's area, which
                            ; load's last step uses):
cc_slen  = cc_v             ; the source's length and CRC-16 (the
cc_scrc  = cc_v + 2         ; caller's)
cc_s     = cc_v + 4         ; native S inside the entry (cc_rej's)
cc_nc    = cc_v + 6         ; codes so far, in bytes of cc_codes
cc_nn    = cc_v + 8         ; names so far
cc_pass  = cc_v + 10        ; 0 measure (names assigned), 1 write
cc_pos   = cc_v + 12        ; the image's next byte
cc_sp    = cc_v + 14        ; the walk's stack, in bytes
cc_i     = cc_v + 16        ; scratch
cc_j     = cc_v + 18
cc_k     = cc_v + 20
cc_t     = cc_v + 22
cc_sz    = cc_v + 24        ; the code object being written: its size,
cc_rec   = cc_v + 26        ; and where its bytes start in the image
cc_dep   = cc_v + 28        ; tuples nested so far
cc_why   = cc_v + 30        ; the check a save or load refused at
cc_msk   = cc_v + 32        ; cc_field: the name's bits,
cc_val   = cc_v + 34        ; the field's value,
cc_idx   = cc_v + 36        ; and the name's cache index
cc_k0    = cc_v + 38        ; load: the image's end (its bytes' offset)
cc_hold  = cc_v + 40        ; gc_tmpn at the entry (a refusal drops the
                            ; holds taken since)
cc_glob  = cc_v + 42        ; load: CO_GLOBALS for every code (4: the
                            ; caller's)
cc_nk    = cc_v + 46        ; load: the code's constants
cc_cell  = cc_v + 48        ; load: a constant's cell (4)
cc_hl    = cc_v + 52        ; load: the holder (4)
; (the caller's inputs, long: the caller's DBR isn't $04)
cc_slen_l = TV_W + cc_slen
cc_scrc_l = TV_W + cc_scrc
cc_glob_l = TV_W + cc_glob
cc_why_l = TV_W + cc_why
cc_dps   = $F780            ; DP t0-p2 as they were
CC_VLO   = cc_codes         ; the work area's named part, read absolute with
CC_VHI   = cc_dps + 64      ; DBR = $04 (rom.rs's operand lint allows these)
        .assert hp_ptr = p2 + 4 && hp_ptr - t0 <= 64, "cache.s keeps t0-p2, never the heap's state"
        .assert TV_VHI <= cc_v && cc_v + 56 <= cc_dps && cc_dps + 64 <= CAP_END, "the cache's state in bank 4, past the verifier's"
HEADER_CC = 18              ; (src/tscache.rs's format)
CC_FORMAT = 1
CC_TDEPTH = 4
CC_T_CELL = 0
CC_T_STR  = 1
CC_T_TUPLE = 2
CC_T_NAME = 3
CC_T_CODE = 4

; (a long entry with DBR = $04)
cc_save_l:
        phb
        pea $0404
        plb
        plb
        jsr cc_enter
        jsr cc_save
        jmp cc_ok

; DP $20-$3B (t0-p2) kept, the caller's scratch; never past it: the
; heap's own state follows (hp_ptr), which an allocation here moves. S
; noted for cc_rj.
cc_enter:
        ldx #hp_ptr-t0-2
@sv:    lda t0,x
        sta cc_dps,x
        dex
        dex
        bpl @sv
        tsc
        inc a                   ; (as it will be once this returns)
        inc a
        sta cc_s
        stz cc_why
        lda f:gc_tmpn
        sta cc_hold
        rts
; Out: carry clear, then the caller's DP back (r0 is past it), DBR.
cc_ok:  clc
cc_out: ldx #hp_ptr-t0-2         ; (carry kept)
@rs:    lda cc_dps,x
        sta t0,x
        dex
        dex
        bpl @rs
        lda cc_why
        plb
        rtl
; Refused at check A (cc_rj: the byte after its jsr).
cc_rj:  plx
        lda f:$FF0001,x
        and #$00FF
        sta cc_why
        lda cc_hold             ; (what it held, let go)
        sta f:gc_tmpn
        lda cc_s
        tcs
        sec
        bra cc_out

; ---- save ------------------------------------------------------------

; cc_save_l: the image of the code object p0 (and the code objects under
; it), for a source of cc_slen bytes with CRC-16 cc_scrc: r0 = a str
; holding it, carry clear. Carry set: none (A, cc_why: why), the heap as
; it was. The caller holds p0. Mirrors src/tscache.rs save, byte for byte.
; Entry A16 I16; exit A16 I16. Bank 4 clobbered; DP t0-p2 kept.
cc_save:
        jsr cc_tree             ; the codes, children first
        ldx #cc_map             ; no names yet
@z:     stz a:0,x
        inx
        inx
        cpx #cc_map + 2*NM_MAX
        bcc @z
        stz cc_nn
        stz cc_pass             ; measure: the names, the codes' size
        lda #HEADER_CC+2
        sta cc_pos
        jsr cc_records
        stz cc_i                ; + the names' text
@nl:    lda cc_i
        cmp cc_nn
        bcs @alloc
        jsr cc_nmtext           ; (p1 = it, A its length)
        sec
        adc cc_pos
        bcs @big
        sta cc_pos
        inc cc_i
        bra @nl
@big:   jsr cc_rj
        .byte 1                 ; (past 64K)
@alloc: lda cc_pos              ; the image, a str
        cmp #STR_MAX+1
        bcs @big
        jsl str_new_l
        lda p0                  ; (p2 its bytes; r0 it)
        sta r0
        clc
        adc #6
        sta p2
        lda p0+2
        sta r0+2
        sta p2+2
        lda cc_dps+(p0-t0)      ; (p0 the root again; DBR $04, as saved)
        sta p0
        lda cc_dps+(p0-t0)+2
        sta p0+2
        ldy #0                  ; the header
        lda #'T'|'S'<<8
        sta [p2],y
        ldy #2
        lda #'P'|'C'<<8
        sta [p2],y
        ldy #4
        lda #CC_FORMAT|TS_BC_VERSION<<8
        sta [p2],y
        ldy #6
        lda f:ts_build
        sta [p2],y
        ldy #8
        lda f:ts_build+2
        sta [p2],y
        ldy #10
        lda cc_slen
        sta [p2],y
        ldy #12
        lda cc_scrc
        sta [p2],y
        lda cc_pos
        sec
        sbc #HEADER_CC
        ldy #14
        sta [p2],y
        ldy #HEADER_CC          ; the names
        lda cc_nn
        sta [p2],y
        lda #HEADER_CC+2
        sta cc_pos
        stz cc_i
@nw:    lda cc_i
        cmp cc_nn
        bcs @codes
        jsr cc_nmtext
        sta cc_t
        ldy cc_pos
        M8
        sta [p2],y
        M16
        iny
        sty cc_pos
        ldx #0
@ch:    cpx cc_t
        bcs @nx
        phy
        txy
        lda [p1],y
        ply
        M8
        sta [p2],y
        M16
        iny
        inx
        bra @ch
@nx:    sty cc_pos
        inc cc_i
        bra @nw
@codes: inc cc_pass             ; the codes
        jsr cc_records
        lda #HEADER_CC          ; the body's CRC-16
        sta cc_i
        jsr cc_crc
        ldy #16
        sta [p2],y
        clc
        rts

; Name cache index cc_i's text: p1 at its first character, A its length.
cc_nmtext:
        lda cc_i
        asl a
        tax
        lda cc_nms,x
        asl a
        tax
        lda f:nm_ent,x
        sta p1
        lda #^nm_text
        sta p1+2
        lda [p1]
        and #$00FF
        inc p1
        rts

; CRC-16/CCITT-FALSE of the image's bytes from cc_i to cc_pos: A.
cc_crc: lda #$FFFF
        sta cc_t
        ldy cc_i
@b:     cpy cc_pos
        bcs @x
        lda [p2],y
        and #$00FF
        xba
        eor cc_t
        ldx #8
@bit:   asl a
        bcc @n
        eor #$1021
@n:     dex
        bne @bit
        sta cc_t
        iny
        bra @b
@x:     lda cc_t
        rts

; The code objects under p0 and it, children first, into cc_codes (each
; once). A walk past CC_DEPTH, or past CC_NCODE codes: refused.
cc_tree:
        stz cc_nc
        stz cc_sp
        lda p0
        ldx p0+2
        jsr @push
@top:   lda cc_sp
        bne @at
        rts
@at:    tax                     ; the top: its next constant
        lda cc_stk-6,x
        sta p1
        lda cc_stk-4,x
        sta p1+2
        lda cc_stk-2,x
        ldy #CO_NCONSTS
        cmp [p1],y
        bcs @done
        inc a
        sta cc_stk-2,x
        dec a
        asl a
        asl a
        adc #CO_CONSTS
        tay
        lda [p1],y              ; a code object, not listed yet?
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        lda t0
        and #3
        bne @top
        lda t0+2
        cmp #HEAP_BANK
        bcc @top
        lda [t0]
        and #$00FF
        cmp #TY_CODE
        bne @top
        jsr cc_find
        bcc @top
        lda t0
        ldx t0+2
        jsr @push
        bra @top
@done:  lda cc_sp               ; listed, popped
        sec
        sbc #6
        sta cc_sp
        lda p1
        sta t0
        lda p1+2
        sta t0+2
        ldx cc_nc
        cpx #CC_NCODE*4
        bcs @many
        sta cc_codes+2,x
        lda t0
        sta cc_codes,x
        inx
        inx
        inx
        inx
        stx cc_nc
        jmp @top
@push:  pha                     ; (A, X: the code; its constants from 0)
        lda cc_sp
        cmp #CC_DEPTH*6
        bcs @deep
        tay
        pla
        sta cc_stk,y
        txa
        sta cc_stk+2,y
        lda #0
        sta cc_stk+4,y
        tya
        clc
        adc #6
        sta cc_sp
        rts
@deep:  jsr cc_rj
        .byte 2                 ; (nested too deep)
@many:  jsr cc_rj
        .byte 3                 ; (too many code objects)

; Is the code object t0 listed? Carry clear: yes, X its index (bytes).
cc_find:
        ldx #0
@l:     cpx cc_nc
        bcs @no
        lda cc_codes,x
        cmp t0
        bne @n
        lda cc_codes+2,x
        cmp t0+2
        beq @yes
@n:     inx
        inx
        inx
        inx
        bra @l
@no:    sec
        rts
@yes:   clc
        rts

; Every code's record, in cc_codes's order: measured (pass 0: names
; assigned, cc_pos grown) or written at cc_pos (pass 1). The count first.
cc_records:
        lda cc_pass
        beq @m
        ldy cc_pos
        lda cc_nc
        lsr a
        lsr a
        sta [p2],y
@m:     lda cc_pos
        clc
        adc #2
        sta cc_pos
        stz cc_k
@l:     lda cc_k
        cmp cc_nc
        bcc @one
        rts
@one:   tax
        lda cc_codes,x
        sta p1
        lda cc_codes+2,x
        sta p1+2
        jsr cc_lsize            ; its size, then its bytes
        lda cc_pass
        beq @mz
        ldy cc_pos
        lda cc_sz
        sta [p2],y
        iny
        iny
        sty cc_rec
        jsr cc_copy
        bra @fl
@mz:    lda cc_pos
        clc
        adc #2
        sta cc_rec
@fl:    lda cc_rec
        clc
        adc cc_sz
        bcs @big
        sta cc_pos
        jsr cc_fields           ; its names (and in pass 1, its zeros)
        stz cc_i                ; its constants
@kl:    lda cc_i
        ldy #CO_NCONSTS
        cmp [p1],y
        bcs @nx
        asl a
        asl a
        adc #CO_CONSTS
        tay
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        stz cc_dep
        lda cc_i
        pha
        jsr cc_konst
        pla
        inc a
        sta cc_i
        bra @kl
@nx:    lda cc_k
        clc
        adc #4
        sta cc_k
        jmp @l
@big:   jsr cc_rj
        .byte 1

; cc_sz = the code p1's size as the compiler laid it out: to its last
; whole global site (tscache.rs layout_size; the allocator may have given
; it a few bytes more, a free block's rest too small to split).
cc_lsize:
        ldy #2
        lda [p1],y
        sta cc_sz
        ldy #CO_GSL
        lda [p1],y
        cmp cc_sz
        beq @x
        bcs @x
        sta cc_t                ; gsl + whole sites
@s:     clc
        adc #GS_SIZE
        bcs @d
        cmp cc_sz
        beq @s1
        bcs @d
@s1:    sta cc_t
        bra @s
@d:     lda cc_t
        sta cc_sz
@x:     rts

; Pass 1: the code p1's cc_sz bytes into the image at cc_rec, then its
; GC mark, CO_GLOBALS and constant slots 0.
cc_copy:
        lda cc_rec
        sta t1
        ldy #0
@c:     cpy cc_sz
        bcs @z
        lda [p1],y
        phy
        ldy t1
        M8
        sta [p2],y
        M16
        iny
        sty t1
        ply
        iny
        bra @c
@z:     ldy cc_rec              ; (its size: the layout's)
        iny
        iny
        lda cc_sz
        sta [p2],y
        dey
        lda #0
        M8                      ; (the mark)
        sta [p2],y
        M16
        tya
        clc
        adc #CO_GLOBALS-1
        tay
        lda #0
        sta [p2],y
        iny
        iny
        sta [p2],y
        ldy #CO_NCONSTS
        lda [p1],y
        asl a
        asl a
        clc
        adc cc_rec
        adc #CO_CONSTS
        sta t1
        lda cc_rec
        clc
        adc #CO_CONSTS
        tay
@k:     cpy t1
        bcs @x
        lda #0
        sta [p2],y
        iny
        iny
        bra @k
@x:     rts

; The code p1's name fields, in src/tscache.rs's order: CO_NAME, the
; locals' and qualname's, the frees', the name operands', the global
; sites' (whose fill, in pass 1, goes to 0).
cc_fields:
        ldy #CO_NAME            ; (a name cell, or 0)
        lda [p1],y
        beq @loc
        lsr a
        lsr a
        jsr cc_name
        lda cc_pass
        beq @loc
        lda cc_idx
        asl a
        asl a
        ora #2
        ldx #CO_NAME
        jsr cc_put
@loc:   ldy #CO_NCONSTS         ; the locals and qualname: $7FFF, .0 kept
        lda [p1],y
        asl a
        asl a
        adc #CO_CONSTS
        sta cc_j
        ldy #CO_NLOCALS
        lda [p1],y
        and #$00FF
        sta cc_i
        ldy #CO_NQUAL
        lda [p1],y
        and #$00FF
        clc
        adc cc_i
        sta cc_i
@lq:    lda cc_i
        beq @fr
        ldy cc_j
        lda [p1],y
        cmp #NAME_DOT0
        beq @lq1
        ldx #$7FFF
        jsr cc_field
@lq1:   inc cc_j
        inc cc_j
        dec cc_i
        bra @lq
@fr:    ldy #CO_NFREE           ; the frees: $3FFF
        lda [p1],y
        and #$00FF
        sta cc_i
@fl:    lda cc_i
        beq @bc
        ldy cc_j
        lda [p1],y
        ldx #$3FFF
        jsr cc_field
        lda cc_j
        clc
        adc #4
        sta cc_j
        dec cc_i
        bra @fl
@bc:    ldy #CO_BC              ; the name operands
        lda [p1],y
        sta cc_j
        ldy #CO_BCLEN
        clc
        adc [p1],y
        sta cc_i                ; (the bytecode's end)
@op:    lda cc_j
        cmp cc_i
        bcs @gs
        tay
        lda [p1],y
        and #$00FF
        tax
        jsr cc_isnameop
        bcs @onx
        phx
        inc cc_j
        ldy cc_j
        lda [p1],y
        ldx #$FFFF
        jsr cc_field
        dec cc_j
        plx
@onx:   lda f:op_len,x
        and #$00FF
        clc
        adc cc_j
        sta cc_j
        bra @op
@gs:    ldy #CO_GSL             ; the global sites
        lda [p1],y
        sta cc_j
@g:     lda cc_j
        clc
        adc #GS_SIZE
        bcs @x
        cmp cc_sz
        beq @g1
        bcs @x
@g1:    lda cc_j
        clc
        adc #GS_NAME
        sta cc_j
        tay
        lda [p1],y
        ldx #$FFFF
        jsr cc_field
        lda cc_pass
        beq @g2
        lda cc_j                ; (its fill 0: GS_EPOCH, GS_LOC, GS_CELL)
        sec
        sbc #GS_NAME
        clc
        adc cc_rec
        tay
        lda #0
        sta [p2],y
        iny
        iny
        sta [p2],y
        iny
        iny
        sta [p2],y
        iny
        iny
        iny
        iny
        sta [p2],y
        iny
        iny
        sta [p2],y
@g2:    lda cc_j
        sec
        sbc #GS_NAME
        clc
        adc #GS_SIZE
        sta cc_j
        bra @g
@x:     rts

; X = an opcode: carry clear if its u16 operand is a name (tscache.rs
; NAME_OPS). X kept.
cc_isnameop:
        cpx #OP_DELETE_GLOBAL
        beq @y
        cpx #OP_LOAD_ATTR
        beq @y
        cpx #OP_LOAD_METHOD
        beq @y
        cpx #OP_STORE_ATTR
        beq @y
        cpx #OP_DELETE_ATTR
        beq @y
        cpx #OP_LOAD_NAME
        beq @y
        cpx #OP_STORE_NAME
        beq @y
        cpx #OP_DELETE_NAME
        beq @y
        sec
        rts
@y:     clc
        rts

; A name field: A its value, X the name's bits, at offset cc_j of the
; code. Pass 0: the name assigned; pass 1: written as its cache index,
; the flags kept.
cc_field:
        stx cc_msk
        sta cc_val
        and cc_msk
        jsr cc_name
        lda cc_pass
        beq @x
        lda cc_msk              ; (the flags: the bits outside the name's)
        eor #$FFFF
        and cc_val
        ora cc_idx
        ldx cc_j
        jmp cc_put
@x:     rts

; Name A (an index): its cache index, cc_idx. Pass 0 gives a new one the
; next (cc_nms keeps the name); pass 1 finds it.
cc_name:
        asl a
        tax
        lda a:cc_map,x
        bne @have
        txa                     ; (X/2: the name)
        lsr a
        ldy cc_nn
        cpy #CC_NNAME
        bcs @many
        pha
        tya
        asl a
        tay
        pla
        sta cc_nms,y
        inc cc_nn
        lda cc_nn
        sta a:cc_map,x
@have:  dec a
        sta cc_idx
        rts
@many:  jsr cc_rj
        .byte 4                 ; (too many names)

; Pass 1: the word A into the code's record at its offset X.
cc_put: pha
        txa
        clc
        adc cc_rec
        tay
        pla
        sta [p2],y
        rts

; A byte, a word, a cell (A, cc_val) into the image at cc_pos (pass 1), and
; cc_pos past it (both passes).
cc_b:   ldx #1
        bra cc_emit
cc_w:   ldx #2
cc_emit:
        pha
        lda cc_pass
        beq @n
        pla
        pha
        ldy cc_pos
        cpx #1
        bne @w
        M8
        sta [p2],y
        M16
        bra @n
@w:     sta [p2],y
@n:     pla
        txa
        clc
        adc cc_pos
        bcs @big
        sta cc_pos
        rts
@big:   jsr cc_rj
        .byte 1

; The constant t0 (a cell), tagged into the image (src/tscache.rs konst):
; a name cell, a str, a tuple (its items in turn, cc_dep deep at most
; TUPLE_DEPTH), a code object (its index), or a cell as it is. Any other
; object: refused.
cc_konst:
        lda t0+2
        bne @obj
        lda t0
        and #3
        cmp #2
        bne @cell
        lda #CC_T_NAME          ; a name cell
        jsr cc_b
        lda t0
        lsr a
        lsr a
        jsr cc_name
        lda cc_idx
        jmp cc_w
@obj:   lda t0
        and #3
        bne @cell
        lda t0+2
        cmp #HEAP_BANK
        bcc @cell
        lda [t0]
        and #$00FF
        cmp #TY_STR
        beq @str
        cmp #TY_TUPLE
        beq @tup
        cmp #TY_CODE
        beq @code
        jsr cc_rj
        .byte 5                 ; (a constant a cache can't hold)
@cell:  lda #CC_T_CELL
        jsr cc_b
        lda t0
        jsr cc_w
        lda t0+2
        jmp cc_w
@code:  jsr cc_find
        phx                     ; (cc_b takes X)
        lda #CC_T_CODE
        jsr cc_b
        pla
        lsr a
        lsr a
        jmp cc_w
@str:   lda #CC_T_STR
        jsr cc_b
        ldy #4
        lda [t0],y
        sta cc_t
        jsr cc_w
        ldy #6
@sc:    tya
        sec
        sbc #6
        cmp cc_t
        bcs @sx
        lda [t0],y
        phy
        jsr cc_b
        ply
        iny
        bra @sc
@sx:    rts
@tup:   lda cc_dep
        cmp #CC_TDEPTH
        bcc @t1
        jsr cc_rj
        .byte 6                 ; (a tuple nested too deep)
@t1:    inc cc_dep
        lda #CC_T_TUPLE
        jsr cc_b
        ldy #4
        lda [t0],y
        jsr cc_w
        ldy #4
        lda [t0],y
        sta cc_t
        lda t0                  ; (each item, t0 kept on the stack)
        pha
        lda t0+2
        pha
        lda #0
@ti:    cmp cc_t
        bcs @tx
        pha
        lda cc_t
        pha
        lda 7,s                 ; (the tuple)
        sta t1
        lda 5,s
        sta t1+2
        lda 3,s                 ; (the index)
        asl a
        asl a
        adc #8
        tay
        lda [t1],y
        sta t0
        iny
        iny
        lda [t1],y
        sta t0+2
        jsr cc_konst
        pla
        sta cc_t
        pla
        inc a
        bra @ti
@tx:    pla
        sta t0+2
        pla
        sta t0
        dec cc_dep
        rts

; ---- load ------------------------------------------------------------

; (a long entry with DBR = $04)
cc_load_l:
        phb
        pea $0404
        plb
        plb
        jsr cc_enter
        jsr cc_load
        jmp cc_ok

; cc_load_l: the image in the str t0 (the caller holds it) to code
; objects: r0 = its root, verified (carry clear), every code's CO_GLOBALS
; cc_glob. The
; source it stood for: cc_slen bytes, CRC-16 cc_scrc. Carry set: refused
; (A, cc_why: the check), nothing it made held or reachable. In order: the
; header; every name checked, then each interned; each code allocated,
; copied, relinked, its constants built; then tv_module_l on the root.
; Entry A16 I16; exit A16 I16. Bank 4 clobbered; DP t0-p2 kept.
cc_load:
        lda t0                  ; p2: the image's bytes; cc_k0 its length
        clc
        adc #6
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [t0],y
        sta cc_k0
        cmp #HEADER_CC
        bcs *+6
        jsr cc_rj
        .byte 10
        ldy #0                  ; the header
        lda [p2],y
        cmp #'T'|'S'<<8
        beq *+6
        jsr cc_rj
        .byte 10
        ldy #2
        lda [p2],y
        cmp #'P'|'C'<<8
        beq *+6
        jsr cc_rj
        .byte 10
        ldy #4
        lda [p2],y
        cmp #CC_FORMAT|TS_BC_VERSION<<8
        beq *+6
        jsr cc_rj
        .byte 11
        ldy #6
        lda [p2],y
        cmp f:ts_build
        beq *+6
        jsr cc_rj
        .byte 12
        ldy #8
        lda [p2],y
        cmp f:ts_build+2
        bne @r12
        ldy #10
        lda [p2],y
        cmp cc_slen
        bne @r13
        ldy #12
        lda [p2],y
        cmp cc_scrc
        bne @r13
        ldy #14                 ; the body: its length, its CRC
        lda [p2],y
        clc
        adc #HEADER_CC
        bcs @r14
        cmp cc_k0
        bne @r14
        sta cc_pos
        lda #HEADER_CC
        sta cc_i
        jsr cc_crc
        ldy #16
        cmp [p2],y
        bne @r14
        lda #HEADER_CC
        sta cc_pos
        jsr cc_lnames
        jsr cc_lcodes
        lda cc_k                ; the root, the last code
        sec
        sbc #4
        tax
        lda cc_codes,x
        sta p0
        lda cc_codes+2,x
        sta p0+2
        lda #1                  ; the verifier (bank 4 is its now)
        jsl tv_module_l
        bcs @rv
        lda p0                  ; r0: the root
        sta r0
        lda p0+2
        sta r0+2
        lda cc_hold             ; let go
        sta f:gc_tmpn
        clc
        rts
@rv:    jsr cc_rj
        .byte 20                ; (the verifier's: tv_why)
@r10:   jsr cc_rj
        .byte 10                ; (magic, length)
@r11:   jsr cc_rj
        .byte 11                ; (format, TS_BC_VERSION)
@r12:   jsr cc_rj
        .byte 12                ; (another build)
@r13:   jsr cc_rj
        .byte 13                ; (another source)
@r14:   jsr cc_rj
        .byte 14                ; (the body: its length, its CRC)

; The next A bytes of the image (A < $8000): Y their offset, cc_pos past
; them. Past the image's end: refused.
cc_take:
        clc
        adc cc_pos
        bcs @r
        cmp cc_k0
        beq @ok
        bcs @r
@ok:    ldy cc_pos
        sta cc_pos
        rts
@r:     jsr cc_rj
        .byte 15                ; (past the image)
; The next word: A.
cc_tw:  lda #2
        jsr cc_take
        lda [p2],y
        rts

; The names: every one checked first (an identifier, or one of cc_allow),
; then each interned into cc_nms. None interned if any is refused.
cc_lnames:
        jsr cc_tw
        sta cc_nn
        cmp #CC_NNAME+1
        bcs @r
        lda cc_pos
        pha
        stz cc_i                ; checked
@c:     lda cc_i
        cmp cc_nn
        bcs @in
        lda #1
        jsr cc_take
        lda [p2],y
        and #$00FF
        sta cc_t
        jsr cc_take
        sty cc_j
        jsr cc_nameok
        inc cc_i
        bra @c
@in:    pla                     ; interned
        sta cc_pos
        stz cc_i
@n:     lda cc_i
        cmp cc_nn
        bcs @x
        lda #1
        jsr cc_take
        lda [p2],y
        and #$00FF
        sta cc_t
        jsr cc_take
        tya                     ; (p1 at its characters)
        clc
        adc p2
        sta p1
        lda p2+2
        adc #0
        sta p1+2
        lda p2                  ; (ts_intern takes p2)
        pha
        lda p2+2
        pha
        lda cc_t
        jsl ts_intern_l
        ply
        sty p2+2
        ply
        sty p2
        pha
        lda cc_i
        asl a
        tax
        pla
        sta cc_nms,x
        inc cc_i
        bra @n
@x:     rts
@r:     jsr cc_rj
        .byte 16                ; (too many names)

; The name of cc_t characters at the image's cc_j: an identifier, or
; exactly one of cc_allow. Else refused.
cc_nameok:
        lda cc_t
        beq @allow
        ldy cc_j                ; [A-Za-z_][A-Za-z0-9_]*
        ldx #0
@ch:    cpx cc_t
        bcs @ok
        lda [p2],y
        and #$00FF
        cmp #'_'
        beq @nx
        pha
        ora #$20                ; (a letter, either case)
        cmp #'a'
        bcc @nl
        cmp #'z'+1
        bcs @nl
        pla
        bra @nx
@nl:    pla
        cpx #0                  ; (a digit, not first)
        beq @allow
        cmp #'0'
        bcc @allow
        cmp #'9'+1
        bcs @allow
@nx:    iny
        inx
        bra @ch
@ok:    rts
@allow: ldx #0                  ; one of the list, exactly
@a:     lda f:cc_allow,x
        and #$00FF
        beq @r
        cmp cc_t
        bne @an
        phx
        ldy cc_j
@ac:    inx
        lda f:cc_allow,x
        M8
        cmp [p2],y
        M16
        bne @ad
        iny
        txa
        sec
        sbc 1,s
        cmp cc_t
        bcc @ac
        plx
        rts
@ad:    plx
@an:    txa                     ; (the next: past this one's text)
        sec
        adc f:cc_allow,x
        and #$00FF
        tax
        bra @a
@r:     jsr cc_rj
        .byte 17                ; (a name a cache may not hold: #90)
; The names a cache may hold besides identifiers: the compiler's own in
; user code (#90; src/tscache.rs ALLOWED, linted).
cc_allow:
        .byte 8, "<lambda>", 9, "<genexpr>", 9, "<mkclass>", 4, "<ns>", 0

; The codes: a tuple holds each as it's made (cc_codes keeps them too),
; each allocated at its size, its bytes copied, its CO_GLOBALS cc_glob,
; its names relinked, its constants built.
cc_lcodes:
        jsr cc_tw
        sta cc_nc
        cmp #0
        beq @r
        cmp #CC_NCODE+1
        bcs @r
        jsl tp_new_l            ; (p0: the holder, its cells 0 first)
        lda p0
        sta cc_hl
        lda p0+2
        sta cc_hl+2
        ldy #8
        lda cc_nc
        asl a
        asl a
        adc #8
        sta cc_t
        lda #0
@z:     cpy cc_t
        bcs @h
        sta [p0],y
        iny
        iny
        bra @z
@h:     jsr cc_hold0
        stz cc_k
@l:     lda cc_k
        lsr a
        lsr a
        cmp cc_nc
        bcc @one
        rts
@one:   jsr cc_lcode
        lda cc_k
        clc
        adc #4
        sta cc_k
        bra @l
@r:     jsr cc_rj
        .byte 18                ; (no code, or too many)

; gc_hold p0 (defs.s LEAF_GC_HOLD's, inline in this bank).
cc_hold0:
        LEAF_GC_HOLD

; Code cc_k/4 of the image: allocated, copied, relinked, its constants.
cc_lcode:
        jsr cc_tw               ; its size: a code object's, whole cells
        sta cc_sz
        cmp #CO_CONSTS
        bcs *+6
        jsr cc_rj
        .byte 19
        and #3
        beq *+6
        jsr cc_rj
        .byte 19
        lda cc_sz
        jsr cc_take
        sty cc_rec
        lda [p2],y              ; a code object, its constants inside it
        and #$00FF
        cmp #TY_CODE
        beq *+6
        jsr cc_rj
        .byte 19
        tya
        clc
        adc #CO_NCONSTS
        tay
        lda [p2],y
        sta cc_nk
        cmp #$3FF0
        bcc *+6
        jsr cc_rj
        .byte 19
        asl a
        asl a
        adc #CO_CONSTS
        cmp cc_sz
        beq @a
        bcc *+6
        jsr cc_rj
        .byte 19
@a:     lda cc_sz               ; allocated (a collection may run: the
        ldx #TY_CODE            ; holder holds the ones before)
        jsl ts_alloc_l
        jsr cc_keep             ; held before anything else allocates
        ldy #2                  ; (any bytes the allocator gave it past
        lda [p0],y              ; cc_sz, 0: the image never has them)
        tax
        lda #0
        ldy cc_sz
@sl:    sty cc_t
        cpx cc_t
        beq @cp
        bcc @cp
        M8
        sta [p0],y
        M16
        iny
        bra @sl
@cp:    ldy #4                  ; its bytes past the header (its constants
@c:     cpy cc_sz               ; 0 in the image), CO_GLOBALS
        bcs @g
        phy
        tya
        clc
        adc cc_rec
        tay
        lda [p2],y
        ply
        M8
        sta [p0],y
        M16
        iny
        bra @c
@g:     ldy #CO_GLOBALS
        lda cc_glob
        sta [p0],y
        iny
        iny
        lda cc_glob+2
        sta [p0],y
        jsr cc_relink
        stz cc_i                ; its constants, each into its slot
@k:     lda cc_i
        cmp cc_nk
        bcs @x
        jsr cc_cur              ; (t3: the slot)
        lda cc_i
        asl a
        asl a
        adc #CO_CONSTS
        clc
        adc p0
        sta t3
        lda p0+2
        sta t3+2
        stz cc_dep
        lda cc_i
        pha
        jsr cc_item
        pla
        inc a
        sta cc_i
        bra @k
@x:     rts
@r:     jsr cc_rj
        .byte 19                ; (a code record that can't be one)

; The code just allocated (p0) into the holder's cell cc_k and cc_codes.
cc_keep:
        ldx cc_k
        lda p0
        sta cc_codes,x
        lda p0+2
        sta cc_codes+2,x
        lda cc_hl
        sta p1
        lda cc_hl+2
        sta p1+2
        txa
        clc
        adc #8
        tay
        lda p0
        sta [p1],y
        iny
        iny
        lda p0+2
        sta [p1],y
        rts

; The new code p0's name fields (cc_fields's, in the same order) from
; cache indexes to the names interned, the flags kept. Each field inside
; the object (cc_sz), each index under cc_nn: else refused. The bytecode
; walk bounded by the object and op_len.
cc_relink:
        ldy #CO_NAME            ; (a name cell; anything else the
        lda [p0],y              ; verifier's to refuse)
        beq @loc
        tax
        and #3
        cmp #2
        bne @loc
        txa
        lsr a
        lsr a
        ldx #$3FFF
        jsr cc_rname
        asl a
        asl a
        ora #2
        ldy #CO_NAME
        sta [p0],y
@loc:   ldy #CO_NCONSTS
        lda [p0],y
        asl a
        asl a
        adc #CO_CONSTS
        sta cc_j
        sta cc_cell             ; (the constants' end: every field past it,
        ldy #CO_BC              ; never the header or a constant slot,
        lda [p0],y              ; which a collection reads)
        cmp cc_cell
        bcs *+6
        jsr cc_rj
        .byte 21
        ldy #CO_GSL
        lda [p0],y
        cmp cc_cell
        bcs *+6
        jsr cc_rj
        .byte 21
        ldy #CO_NLOCALS
        lda [p0],y
        and #$00FF
        sta cc_i
        ldy #CO_NQUAL
        lda [p0],y
        and #$00FF
        clc
        adc cc_i
        sta cc_i
@lq:    lda cc_i
        beq @fr
        ldy cc_j
        jsr cc_in2
        lda [p0],y
        cmp #NAME_DOT0
        beq @lq1
        ldx #$7FFF
        jsr cc_rfield
@lq1:   inc cc_j
        inc cc_j
        dec cc_i
        bra @lq
@fr:    ldy #CO_NFREE
        lda [p0],y
        and #$00FF
        sta cc_i
@fl:    lda cc_i
        beq @bc
        ldy cc_j
        jsr cc_in2
        lda [p0],y
        ldx #$3FFF
        jsr cc_rfield
        lda cc_j
        clc
        adc #4
        sta cc_j
        dec cc_i
        bra @fl
@bc:    ldy #CO_BC              ; the name operands
        lda [p0],y
        sta cc_j
        ldy #CO_BCLEN
        clc
        adc [p0],y
        bcc *+6
        jsr cc_rj
        .byte 21
        cmp cc_sz
        beq @b1
        bcs @r
@b1:    sta cc_i
@op:    lda cc_j
        cmp cc_i
        bcs @gs
        tay
        lda [p0],y
        and #$00FF
        cmp #OP_COUNT
        bcs @r
        tax
        jsr cc_isnameop
        bcs @onx
        phx
        inc cc_j
        ldy cc_j
        jsr cc_in2
        lda [p0],y
        ldx #$FFFF
        jsr cc_rfield
        dec cc_j
        plx
@onx:   lda f:op_len,x
        and #$00FF
        clc
        adc cc_j
        sta cc_j
        bra @op
@gs:    ldy #CO_GSL             ; the global sites' names
        lda [p0],y
        sta cc_j
@g:     lda cc_j
        clc
        adc #GS_SIZE
        bcs @x
        cmp cc_sz
        beq @g1
        bcs @x
@g1:    lda cc_j
        clc
        adc #GS_NAME
        tay
        lda [p0],y
        ldx #$FFFF
        phy
        jsr cc_rname
        ply
        sta [p0],y
        lda cc_j
        clc
        adc #GS_SIZE
        sta cc_j
        bra @g
@x:     rts
@r:     jsr cc_rj
        .byte 21                ; (a field outside the object)

; Y + 2 inside the object (cc_sz)? Else refused. Y kept.
cc_in2: tya
        clc
        adc #2
        bcs @r
        cmp cc_sz
        beq @x
        bcs @r
@x:     rts
@r:     jsr cc_rj
        .byte 21

; The field at cc_j of p0, value A, name bits X: relinked in place.
cc_rfield:
        stx cc_msk
        sta cc_val
        and cc_msk
        ldx cc_msk
        jsr cc_rname
        sta cc_idx
        lda cc_msk
        eor #$FFFF
        and cc_val
        ora cc_idx
        ldy cc_j
        sta [p0],y
        rts

; Cache name A (under X's bits): the name it interned, A. Past the
; cache's names: refused.
cc_rname:
        cmp cc_nn
        bcs @r
        asl a
        tax
        lda cc_nms,x
        rts
@r:     jsr cc_rj
        .byte 22                ; (a name index past the cache's)

; A constant from the image into the cell at [t3] (the slot or item it
; goes in, already reachable): a cell (an int, or an immediate: never a
; pointer, which a collection would follow before the verifier runs), a
; str, a tuple (into its slot before its items are built), a name cell,
; or a code made before this one.
cc_item:
        lda #1
        jsr cc_take
        lda [p2],y
        and #$00FF
        cmp #CC_T_TUPLE+1+2
        bcs @r
        asl a
        tax
        jmp (@t,x)
@t:     .word @cell, @str, @tup, @name, @code
@cell:  lda #4
        jsr cc_take
        lda [p2],y
        sta cc_cell
        iny
        iny
        lda [p2],y
        sta cc_cell+2
        beq @put                ; (an immediate)
        lda cc_cell
        lsr a
        bcs @put                ; (an int)
@r:     jsr cc_rj
        .byte 23                ; (a constant that can't be one)
@put:   lda cc_cell
        sta [t3]
        ldy #2
        lda cc_cell+2
        sta [t3],y
        rts
@name:  jsr cc_tw
        jsr cc_rname
        asl a
        asl a
        ora #2
        sta cc_cell
        stz cc_cell+2
        bra @put
@code:  jsr cc_tw
        asl a
        asl a
        cmp cc_k
        bcs @r
        tax
        lda cc_codes,x
        sta cc_cell
        lda cc_codes+2,x
        sta cc_cell+2
        bra @put
@str:   jsr cc_tw
        sta cc_t
        jsr cc_take             ; (Y: its characters)
        phy
        lda cc_t
        jsl str_new_l
        ply
        ldx #6
@sc:    txa
        sec
        sbc #6
        cmp cc_t
        bcs @sp
        lda [p2],y
        phy
        txy
        M8
        sta [p0],y
        M16
        ply
        iny
        inx
        bra @sc
@sp:    lda p0
        sta cc_cell
        lda p0+2
        sta cc_cell+2
        bra @put
@tup:   lda cc_dep
        cmp #CC_TDEPTH
        bcs @r
        inc cc_dep
        jsr cc_tw
        sta cc_t
        jsl tp_new_l            ; (its cells 0, then into its slot)
        ldy #8
        lda cc_t
        asl a
        asl a
        adc #8
        tax
        lda #0
@tz:    sty cc_cell
        cpx cc_cell
        beq @tp
        sta [p0],y
        iny
        iny
        bra @tz
@tp:    lda p0
        sta [t3]
        ldy #2
        lda p0+2
        sta [t3],y
        lda t3                  ; (each item: the tuple's cell i)
        pha
        lda t3+2
        pha
        lda p0
        pha
        lda p0+2
        pha
        lda cc_t
        pha
        lda #0
@ti:    cmp 1,s
        bcs @tx
        pha
        asl a
        asl a
        adc #8
        clc
        adc 7,s
        sta t3
        lda 5,s
        adc #0
        sta t3+2
        jsr cc_item
        pla
        inc a
        bra @ti
@tx:    pla
        pla
        pla
        pla
        sta t3+2
        pla
        sta t3
        dec cc_dep
        rts

; p0 = the code being loaded (cc_codes's cc_k).
cc_cur: ldx cc_k
        lda cc_codes,x
        sta p0
        lda cc_codes+2,x
        sta p0+2
        rts

cc_end:
        .assert * <= $FFC100, "bank $FF's Threadsnake runs into the slots' firmware space ($FF:C100)"
