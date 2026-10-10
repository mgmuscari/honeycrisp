; =====================================================================
; Comprehensions, compiled inline as CPython 3.12+ does (PEP 709):
;
;   [ELT for T1 in I1 if C1 for T2 in I2 ...]
;
;       <I1> GET_ITER BUILD_LIST 0 ROT_TWO      [list it1]
;   L1: FOR_ITER E1  <store T1>  <C1> POP_JUMP_IF_FALSE L1
;       <I2> GET_ITER                            [list it1 it2]
;   L2: FOR_ITER E2  <store T2>
;       <ELT> LIST_APPEND 2  JUMP L2
;   E2: JUMP L1
;   E1:                                          [list]
;
; The element comes first in the source but runs innermost, so it is
; read again (lx_mark / lx_seek) once the clauses are compiled. The
; targets are hidden locals of the unit (cp_cmap: name, slot; a hidden
; local's name has bit 15 set, so no other name finds it), so they
; never touch a variable of the same name outside; the first iterable
; is compiled before any of them is bound, so it sees the outer one.
; =====================================================================

CK_LIST    = 0
CK_SET     = 1
CK_DICT    = 2

; Carry set when the display whose first token is tk is a comprehension:
; a `for` at this bracket depth before a ',' or the closing bracket. A = 1
; when a ':' came before it (a dict comprehension). Reads ahead, then
; goes back.
; Entry A16 I16; exit A16 I16. X, Y, p1, p2 clobbered.
cp_is_comp:
        jsr lx_mark
        pha
        phx
        phy
        lda f:lx_tokp
        pha                     ; 3,s: the depth
        lda #$0000
        pha                     ; 1,s: bit 0: a ':', bit 1: a `for`
@l:     lda f:lx_tokp
        cmp 3,s
        bne @next
        lda tk
        cmp #T_COMMA
        beq @end
        cmp #T_RPAR
        beq @end
        cmp #T_RBRACK
        beq @end
        cmp #T_RBRACE
        beq @end
        cmp #T_COLON
        bne @nc
        lda 1,s
        ora #$0001
        sta 1,s
        bra @next
@nc:    cmp #T_KW+KW_FOR
        bne @next
        lda 1,s
        ora #$0002
        sta 1,s
        bra @end
@next:  lda tk
        cmp #T_EOF
        beq @end
        cmp #T_NEWLINE
        beq @end
        jsr lx_next
        bra @l
@end:   pla
        sta cp_n
        pla
        ply
        plx
        pla
        jsr lx_seek
        lda cp_n
        lsr a                   ; carry: the ':'
        lda #$0000
        rol a
        tax
        lda cp_n
        and #$0002
        cmp #$0002              ; carry: the `for`
        txa
        rts

; Compile a comprehension of kind A (CK_*) whose element starts at tk;
; it leaves the new list, set or dict on the stack, and tk at the
; closing bracket.
; Entry A16 I16; exit A16 I16.
cp_comp:
        pha
        ldx #$0010              ; keep the outer comprehension's state
@sv:    lda f:cp_elt,x          ; (cp_elt .. cp_cbase, 9 words)
        pha
        dex
        dex
        bpl @sv
        lda 19,s                ; (the kind, under them)
        sta f:cp_ckind
        lda #$0000
        sta f:cp_ncl
        lda f:cp_cmapn          ; this one's names start here
        sta f:cp_cbase
        jsr lx_mark             ; the element, for later
        sta f:cp_elt
        txa
        sta f:cp_elt+2
        tya
        sta f:cp_elt+4
        lda #T_KW+KW_FOR
        jsr lx_skip
        lda #$FFFF
        pha                     ; the end of the loops' records
@clause:
        jsr lx_next             ; past the `for`: the target, for later
        jsr lx_mark
        pha
        phx
        phy
        lda #T_KW+KW_IN
        jsr lx_skip
        bcs @in
        jmp cp_syntax
@in:    jsr lx_next             ; the iterable
        lda #BP_OR
        jsr cp_expr
        lda #OP_GET_ITER
        jsr cp_emit
        lda f:cp_ncl            ; the first: the new container, under it
        bne @loop
        lda f:cp_ckind
        ldx #OP_BUILD_LIST
        cmp #CK_LIST
        beq @b
        ldx #OP_BUILD_SET
        cmp #CK_SET
        beq @b
        ldx #OP_BUILD_MAP
@b:     txa
        ldx #$0000
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
        lda #OP_ROT_TWO
        jsr cp_emit
@loop:  lda f:cp_ncl
        inc a
        sta f:cp_ncl
        lda cu_code             ; L: FOR_ITER E
        pha
        lda #OP_FOR_ITER
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 1,s: E's jump, 3,s: L; 5-9,s: the target
        lda #1
        jsr cp_stack
        jsr lx_mark             ; store the target, binding hidden names
        pha
        phx
        phy
        lda 11,s
        tay
        lda 13,s
        tax
        lda 15,s
        jsr lx_seek
        lda #$0001
        sta f:cp_cbind
        lda #T_KW+KW_IN
        ldx #$0000
        jsr cp_target_list
        lda #$0000
        sta f:cp_cbind
        lda tk
        cmp #T_KW+KW_IN
        beq @back
        jmp cp_syntax
@back:  ply                     ; and on from after the iterable
        plx
        pla
        jsr lx_seek
        pla                     ; the loop's record: L, E's jump, on top
        plx
        ply                     ; (the target's place goes)
        ply
        ply
        phx
        pha
@if:    lda tk                  ; if C: back to L when false
        cmp #T_KW+KW_IF
        bne @nif
        jsr lx_next
        lda #BP_OR
        jsr cp_expr
        lda 3,s
        sec
        sbc cu_code0
        tax
        lda #OP_POP_JUMP_IF_FALSE
        jsr cp_emit_op16
        lda #-1
        jsr cp_stack
        bra @if
@nif:   cmp #T_KW+KW_FOR
        bne @elt
        jmp @clause
@elt:   jsr lx_mark             ; the end, to come back to
        sta f:cp_cend
        txa
        sta f:cp_cend+2
        tya
        sta f:cp_cend+4
        lda f:cp_elt+4          ; the element, innermost
        tay
        lda f:cp_elt+2
        tax
        lda f:cp_elt
        jsr lx_seek
        lda #0
        jsr cp_expr
        lda f:cp_ckind
        cmp #CK_DICT
        bne @one
        lda #T_COLON            ; a dict's value
        jsr cp_expect
        lda #0
        jsr cp_expr
@one:   lda f:cp_ckind          ; ..._ADD under the iterators
        tax
        lda cp_adds,x
        jsr cp_emit
        lda f:cp_ncl
        jsr cp_emit
        lda #-1
        jsr cp_stack
        lda f:cp_ckind
        cmp #CK_DICT
        bne @close
        lda #-1
        jsr cp_stack
@close: pla                     ; each loop, innermost first: JUMP L, E:
        cmp #$FFFF
        beq @done
        tay                     ; (E's jump)
        pla
        phy
        jsr cp_jump_back
        pla
        jsr cp_patch_here
        lda #-1                 ; (FOR_ITER dropped the iterator)
        jsr cp_stack
        bra @close
@done:  lda f:cp_cend+4         ; on from the end
        tay
        lda f:cp_cend+2
        tax
        lda f:cp_cend
        jsr lx_seek
        lda f:cp_cbase          ; this one's names go
        sta f:cp_cmapn
        ldx #$0000
@rs:    pla
        sta f:cp_elt,x
        inx
        inx
        cpx #$0012
        bne @rs
        pla
        rts
cp_adds: .byte OP_LIST_APPEND, OP_SET_ADD, OP_MAP_ADD

; Carry set when name A is a comprehension's hidden local being
; compiled (the innermost first): X = its slot. A kept.
; Entry A16 I16; exit A16 I16. Y clobbered.
cp_cmap_find:
        pha
        lda f:cp_cmapn
        tax
@l:     txa
        beq @no
        dex
        dex
        dex
        dex
        lda f:cp_cmap,x
        cmp 1,s
        bne @l
        lda f:cp_cmap+2,x
        tax
        pla
        sec
        rts
@no:    pla
        clc
        rts

; X = the hidden local for name A in the comprehension being compiled
; (cp_cbase on): the one it has, or a new one.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
cp_cmap_bind:
        pha
        lda f:cp_cmapn
        tax
@l:     txa
        cmp f:cp_cbase
        beq @new
        dex
        dex
        dex
        dex
        lda f:cp_cmap,x
        cmp 1,s
        bne @l
        lda f:cp_cmap+2,x
        tax
        pla
        rts
@new:   lda f:cp_cmapn
        cmp #CP_CMAP_END-cp_cmap
        bcc @room
        jmp cp_toolong
@room:  tax
        lda 1,s
        sta f:cp_cmap,x
        lda cu_nloc             ; a new local, its name hidden
        sta f:cp_cmap+2,x
        txa
        clc
        adc #4
        sta f:cp_cmapn
        pla
        ora #$8000
        jsr cp_add_local
        lda cu_nloc
        dec a
        tax
        rts

; [list (d cells) v] -> [list (d cells)]: append v (u8 d).
op_list_append:
        jsr cm_target
        jsr t0_p1
        jsr ls_append
        bra cm_done
; [set (d cells) v] -> [set (d cells)]: add v.
op_set_add:
        jsr cm_target
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ht_add
        bra cm_done
; [dict (d cells) k v] -> [dict (d cells)]: d[k] = v.
op_map_add:
        lda vm_sp               ; t0 = k, t1 = v
        sec
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        iny
        iny
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        ldy #1                  ; t3 = the dict, d cells under them
        lda [vm_ip],y
        and #$00FF
        inc a
        inc a
        jsr cm_cell
        sta t3
        stx t3+2
        jsr ht_add
        jsr vm_drop
cm_done:
        jsr vm_drop             ; (the value: a root until here)
        jmp vm_next2

; t0 = the container d cells under the top, t1 = the top (left there).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cm_target:
        jsr vm_peek_t0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        ldy #1
        lda [vm_ip],y
        and #$00FF
        inc a
        jsr cm_cell
        sta t0
        stx t0+2
        rts

; A, X = the cell A + 1 cells below the top of the VM stack (low, high).
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
cm_cell:
        inc a
        asl a
        asl a
        eor #$FFFF
        sec
        adc vm_sp
        sta p2
        lda vm_sp+2
        sta p2+2
        ldy #2
        lda [p2],y
        tax
        lda [p2]
        rts
