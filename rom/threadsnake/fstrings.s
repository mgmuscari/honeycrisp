; =====================================================================
; f-strings (T5 U4), in bank $FD with the compiler: compiled to ops,
; never parsed at run time. The lexer has skipped the literal whole
; (lexer.s lx_fstring: T_FSTR, tk_val where its text starts); here the
; compiler walks it again with lx_pos as its cursor. A run of text is a
; str constant; a field's expression is lexed and compiled as any
; expression (one bracket open, so the } that ends it closes it); then
; CONVERT, the spec's pieces (text runs and fields of their own, joined
; by BUILD_STRING), and FORMAT. The pieces of the whole literal, and of
; the plain and f-string literals beside it, are joined by one
; BUILD_STRING: 'a' f'{x}' "b".
; =====================================================================

; Compile the run of str and f-string literals at tk, A pieces of it
; (a str's) already on the stack: one str.
; Entry A16 I16; exit A16 I16, past the run.
cp_fstring:
        pha                     ; 1,s: the pieces on the stack
@tok:   lda tk
        cmp #T_STR
        beq @str
        cmp #T_FSTR
        bne @done
        lda lx_pos+2            ; (where the lexer goes on after it)
        pha
        lda lx_pos
        pha
        lda tk_val
        sta lx_pos
        lda tk_val+2
        and #$00FF
        sta lx_pos+2
        lda tk_val+2
        xba
        and #$00FF
        jsr cp_fparts           ; to its quote
        clc
        adc 5,s
        sta 5,s
        pla
        sta lx_pos
        pla
        sta lx_pos+2
        bra @next
@str:   lda tk_val
        sta t0
        lda tk_val+2
        sta t0+2
        jsr cp_load_const
        lda 1,s
        inc a
        sta 1,s
@next:  jsr lx_next
        bra @tok
@done:  pla
        cmp #1
        beq @x
        bcs @join
        lda #0                  ; f'': ''
        jsl str_new_l
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jmp cp_load_const
@join:  jmp cp_bstring
@x:     rts

; Emit BUILD_STRING A (A pieces on the stack: one).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_bstring:
        pha
        tax
        lda #OP_BUILD_STRING
        jsr cp_emit_op16
        lda #1
        sec
        sbc 1,s
        jsr cp_stack
        pla
        rts

; Compile the text at lx_pos up to the character A (an f-string's quote,
; or a spec's }), taken: its runs and fields, as pieces on the stack.
; A = how many.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cp_fparts:
        pha                     ; 3,s: where it ends
        lda #0
        pha                     ; 1,s: the pieces
@run:   lda 3,s
        jsr cp_frun             ; a run of text: a constant
        bcc @nrun
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
@nrun:  jsr cp_fat              ; what stopped it: the end, a field, a }
        inc lx_pos
        cmp 3,s
        beq @end
        cmp #'{'
        bne @close
        jsr cp_ffield
        clc
        adc 1,s
        sta 1,s
        bra @run
@close: ldx #ec_fsingle & $FFFF ; (a } alone)
        jml ts_raise_fc_l
@end:   pla
        ply
        rts

; A = the character at lx_pos.
; Entry A16 I16; exit A16 I16.
cp_fat: lda [lx_pos]
        and #$00FF
        rts

; A run of text at lx_pos, up to a { (not {{), a } (not }} in the
; literal; a spec's ends at any }), or the end character A: a str
; constant loaded, carry set; carry clear when it is empty. Escapes as
; a str literal's. lx_pos is left at what stopped it.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cp_frun:
        sta lx_c
        stz lx_st               ; count, then (lx_st) store
        jsr @scan
        lda lx_n
        bne @some
        clc
        rts
@some:  jsl str_new_l
        inc lx_st
        jsr @scan
        tya
        clc
        adc lx_pos
        sta lx_pos
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cp_load_const
        sec
        rts
@scan:  stz lx_n                ; Y: past the run
        ldy #$0000
@l:     lda [lx_pos],y
        and #$00FF
        cmp lx_c
        beq @x
        cmp #'{'
        bne @nopen
        lda lx_c                ; (a spec's: a field)
        cmp #'}'
        beq @x
        iny                     ; {{: one {
        lda [lx_pos],y
        and #$00FF
        cmp #'{'
        bne @back
        bra @emit
@nopen: cmp #'}'
        bne @nclose
        iny                     ; }}: one }
        lda [lx_pos],y
        and #$00FF
        cmp #'}'
        bne @back
        bra @emit
@back:  dey
@x:     rts
@nclose:
        iny
        cmp #'\\'
        bne @put
        lda [lx_pos],y
        and #$00FF
        iny
        jsr cp_fesc
@put:   jsr @store
        bra @l
@emit:  iny
        jsr @store
        bra @l
@store: ldx lx_st               ; (count, or store at [p0]+6+lx_n)
        beq @count
        phy
        pha
        lda lx_n
        clc
        adc #6
        tay
        pla
        M8
        sta [p0],y
        M16
        ply
@count: inc lx_n
        rts

; The escape whose character is A (Y past it): A = the byte it is, Y
; past what it took; an unknown one is a backslash, and its character
; is read again (Y back), as a str literal keeps it.
; Entry A16 I16; exit A16 I16. X clobbered.
cp_fesc:
        cmp #'x'
        bne @oct
        jsr @hex
        asl a
        asl a
        asl a
        asl a
        sta lx_e
        jsr @hex
        ora lx_e
        rts
@oct:   cmp #'0'
        bcc @named
        cmp #'7'+1
        bcs @named
        and #$0007
        sta lx_e
        ldx #2
@od:    lda [lx_pos],y
        and #$00FF
        cmp #'0'
        bcc @oe
        cmp #'7'+1
        bcs @oe
        and #$0007
        asl lx_e
        asl lx_e
        asl lx_e
        ora lx_e
        sta lx_e
        iny
        dex
        bne @od
@oe:    lda lx_e
        rts
@named: sta lx_e
        ldx #$0000
@e:     lda lx_esc,x
        and #$00FF
        beq @unk
        cmp lx_e
        beq @known
        inx
        inx
        bra @e
@known: lda lx_esc+1,x
        and #$00FF
        rts
@unk:   dey
        lda #'\\'
        rts
@hex:   lda [lx_pos],y
        and #$00FF
        iny
        jsr lx_isdigit
        bcc @hl
        and #$000F
        rts
@hl:    ora #$0020
        cmp #'a'
        bcc @badx
        cmp #'f'+1
        bcs @badx
        sbc #'a'-10-1
        rts
@badx:  lda lx_line
        sta err_n
        ldx #ec_xescape & $FFFF
        jml ts_raise_fc_l

; A field, lx_pos past its {: its expression, then = (the text before
; it, and the value's repr unless told), !c, :spec, to its }. A = the
; pieces it leaves on the stack (1, or 2 with =).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cp_ffield:
        lda lx_pos
        pha                     ; 7,s: where its expression starts
        lda #1
        pha                     ; 5,s: the pieces
        lda #0
        pha                     ; 3,s: the conversion
        pha                     ; 1,s: = given
        inc lx_paren            ; (the { the } closes)
        lda f:li_ovf            ; (cp_find_if scans: the line's index has
        pha                     ; none of the field's tokens)
        lda #1
        sta f:li_ovf
        jsr lx_next
        jsr cp_exprlist
        pla
        sta f:li_ovf
        lda tk
        cmp #T_ASSIGN
        bne @conv
        jsr lx_next             ; x=: its text, under the value
        lda f:lx_tok0
        sec
        sbc 7,s
        jsr cp_ftext
        lda #OP_ROT_TWO
        jsr cp_emit
        lda #1
        sta 1,s
        inc a
        sta 5,s
@conv:  lda tk
        cmp #T_BANG
        bne @spec
        jsr cp_fat              ; !c: s, r or a
        cmp #'s'
        beq @c
        cmp #'r'
        beq @c
        cmp #'a'
        bne @bad
@c:     sta 3,s
        inc lx_pos
        jsr cp_fat
        inc lx_pos
        dec lx_paren
        cmp #'}'
        beq @fmt
        cmp #':'
        bne @bad
        bra @spec1
@spec:  cmp #T_COLON
        bne @rb
        dec lx_paren
@spec1: lda 3,s                 ; :spec, to its }
        jsr cp_fconv
        lda #'}'
        jsr cp_fparts
        cmp #0
        beq @plain
        cmp #1
        beq @one
        jsr cp_bstring
@one:   ldx #1
        lda #-1
        jsr cp_stack
        bra @op
@rb:    cmp #T_RBRACE
        bne @bad
@fmt:   lda 3,s                 ; (= alone: the repr)
        bne @cv
        lda 1,s
        beq @cv
        lda #'r'
@cv:    jsr cp_fconv
@plain: ldx #0
@op:    lda #OP_FORMAT
        jsr cp_emit_op8
        pla
        pla
        pla
        ply
        rts
@bad:   ldx #ec_fexpect & $FFFF
        jml ts_raise_fc_l

; Emit CONVERT A, unless A is 0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_fconv:
        cmp #0
        beq @x
        tax
        lda #OP_CONVERT
        jmp cp_emit_op8
@x:     rts

; Load the str of A characters of source at 7,s (of cp_ffield's
; caller frame: the field's expression's start, a long pointer's low
; word in lx_pos's bank), as written.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cp_ftext:
        pha
        jsl str_new_l
        lda 11,s                ; (cp_ffield's 7,s, under two returns... )
        sta p1
        lda lx_pos+2
        sta p1+2
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        pla
        jsl ts_copy_l
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jmp cp_load_const
