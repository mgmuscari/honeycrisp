; =====================================================================
; Objects: the heap, names, integers, and how values print.
; =====================================================================

; ---- the heap -----------------------------------------------------------

; Set up an empty heap from bank HEAP_BANK to the top of RAM (A = the
; number of RAM banks, from Palimpsest's ramsize).
; Entry A16 I16; exit A16 I16. A clobbered.
hp_init:
        sta hp_end
        stz hp_ptr
        lda #HEAP_BANK
        sta hp_ptr+2
        rts

; Allocate an object of A bytes (a multiple of 4, header included, at
; most HEAP_BANK_END) and type X. Returns p0 = its address, with type,
; mark 0 and size in the header; the rest is not cleared.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ts_alloc:
        sta hp_sz
        stx hp_ty
        lda hp_ptr
        clc
        adc hp_sz
        bcs @bank
        cmp #HEAP_BANK_END+1
        bcs @bank
@fit:   ldx hp_ptr              ; A = the new end
        stx p0
        sta hp_ptr
        lda hp_ptr+2
        sta p0+2
        lda hp_ty               ; type, and mark 0
        sta [p0]
        ldy #2
        lda hp_sz
        sta [p0],y
        rts
@bank:  lda hp_ptr+2            ; on to the next bank
        inc a
        cmp hp_end
        bcs @full
        sta hp_ptr+2
        stz hp_ptr
        lda hp_sz
        bra @fit
@full:  ldx #e_memory & $FFFF
        jmp ts_raise

; ---- names --------------------------------------------------------------

; Forget every name, then intern the keywords and builtins (so keyword k
; has index k) and bind the builtins as globals.
; Entry A16 I16; exit A16 I16. A, X, Y, p1 clobbered.
nm_init:
        ldx #$01FE
@clr:   lda #$0000
        sta f:nm_heads,x
        dex
        dex
        bpl @clr
        stz nm_count
        lda #nm_text & $FFFF
        sta nm_tp
        lda #kw_names & $FFFF
        sta p1
        lda #^kw_names
        sta p1+2
@next:  lda [p1]                ; length byte, 0 ends the list
        and #$00FF
        beq nm_bind_builtins
        inc p1
        jsr ts_intern
        dec p1
        lda [p1]
        and #$00FF
        sec                     ; + 1 for the length byte
        adc p1
        sta p1
        bra @next
; Bind builtin k to the global named KW_N + k.
; Entry A16 I16; exit A16 I16. A, X clobbered.
nm_bind_builtins:
        ldx #KW_N*4
        lda #C_BUILTIN
@b:     sta f:nm_globals,x
        pha
        lda #$0000
        sta f:nm_globals+2,x
        pla
        clc
        adc #4
        inx
        inx
        inx
        inx
        cpx #(KW_N+BI_N)*4
        bne @b
        rts

; Clear every global, then bind the builtins again (run() starts afresh).
; Entry A16 I16; exit A16 I16. A, X, Y, p1 clobbered.
nm_reset_globals:
        ldx #NM_MAX*4-2
@c:     lda #$0000
        sta f:nm_globals,x
        dex
        dex
        bpl @c
        bra nm_bind_builtins

; The name of A bytes at [p1] -> A = its index, interned if new.
; Entry A16 I16; exit A16 I16. X, Y, p2 clobbered.
ts_intern:
        sta nm_len
        stz nm_h                ; hash: h = h*9 + c, 8 bits
        ldy #$0000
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
        and #$00FF
        sta nm_h
        iny
        cpy nm_len
        bne @h
        lda #^nm_text
        sta p2+2
        lda nm_h
        asl a
        tax
        lda f:nm_heads,x
@chain: beq @new                ; index + 1, 0 = the end
        dec a
        sta nm_i
        asl a
        asl a
        tax
        lda f:nm_entries+2,x
        cmp nm_len
        bne @nextc
        lda f:nm_entries,x
        sta p2
        ldy #$0000
        M8
@cmp:   lda [p1],y
        cmp [p2],y
        bne @ne
        iny
        cpy nm_len
        bne @cmp
        M16
        lda nm_i
        rts
@ne:    M16
@nextc: lda nm_i
        asl a
        tax
        lda f:nm_next,x
        bra @chain
@new:   lda nm_count
        cmp #NM_MAX
        bcs @full
        lda nm_tp
        clc
        adc nm_len
        bcs @full
        cmp #NM_TEXT_END
        bcs @full
        lda nm_count
        sta nm_i
        asl a
        asl a
        tax
        lda nm_tp
        sta f:nm_entries,x
        sta p2
        lda nm_len
        sta f:nm_entries+2,x
        lda #$0000
        sta f:nm_globals,x
        sta f:nm_globals+2,x
        lda nm_h                ; link in at the head of the bucket
        asl a
        tax
        lda f:nm_heads,x
        pha
        lda nm_i
        inc a
        sta f:nm_heads,x
        asl a
        tax
        pla
        sta f:nm_next-2,x
        ldy #$0000
        M8
@cp:    lda [p1],y
        sta [p2],y
        iny
        cpy nm_len
        bne @cp
        M16
        lda nm_tp
        clc
        adc nm_len
        sta nm_tp
        inc nm_count
        lda nm_i
        rts
@full:  ldx #e_memory & $FFFF
        jmp ts_raise

; Print the name with index A.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ts_putname:
        asl a
        asl a
        tax
        lda f:nm_entries,x
        sta p2
        lda #^nm_text
        sta p2+2
        lda f:nm_entries+2,x
        tax
        ldy #$0000
@l:     cpx #$0000
        beq @x
        lda [p2],y
        jsr ts_putc
        iny
        dex
        bra @l
@x:     rts

; Keywords, then builtins: length-prefixed, a 0 ends the list.
kw_names:
        .byte 5,"False", 4,"None", 4,"True", 3,"and", 5,"break"
        .byte 8,"continue", 3,"def", 4,"elif", 4,"else", 2,"if", 3,"not"
        .byte 2,"or", 4,"pass", 6,"return", 5,"while", 6,"global"
        .byte 3,"for", 2,"in", 2,"is", 6,"lambda", 5,"class", 6,"import"
        .byte 4,"from", 3,"try", 6,"except", 7,"finally", 5,"raise"
        .byte 4,"with", 2,"as", 6,"assert", 3,"del", 5,"yield"
        .byte 8,"nonlocal", 5,"async", 5,"await"
bi_names:
        .byte 5,"print", 3,"len", 3,"str", 4,"peek", 4,"poke", 3,"run"
        .byte 7,"monitor"
        .byte 0

; ---- integers -------------------------------------------------------------

; m0 = the int cell in t0, untagged (arithmetic shift right).
; Entry A16 I16; exit A16 I16. A clobbered.
int_untag0:
        lda t0
        sta m0
        lda t0+2
        cmp #$8000              ; carry = sign
        ror a
        sta m0+2
        ror m0
        rts

; m1 = the int cell in t1, untagged.
; Entry A16 I16; exit A16 I16. A clobbered.
int_untag1:
        lda t1
        sta m1
        lda t1+2
        cmp #$8000
        ror a
        sta m1+2
        ror m1
        rts

; r0 = m0 as an int cell; OverflowError past 31 bits.
; Entry A16 I16; exit A16 I16. A clobbered.
int_tag:
        lda m0+2                ; must be -2^30 .. 2^30-1: bits 31 and 30 agree
        asl a
        eor m0+2
        bmi @ovf
        lda m0
        sec
        rol a
        sta r0
        lda m0+2
        rol a
        sta r0+2
        rts
@ovf:   ldx #e_overflow & $FFFF
        jmp ts_raise

; m0 = -m0 (32 bits).
; Entry A16 I16; exit A16 I16. A clobbered.
int_neg:
        lda #$0000
        sec
        sbc m0
        sta m0
        lda #$0000
        sbc m0+2
        sta m0+2
        rts

; m0 = |m0|, m1 = |m1|; m_sign = 1 when exactly one of them was
; negative, X = 1 when m1 was (modulo takes the divisor's sign).
; Entry A16 I16; exit A16 I16. A clobbered.
int_abs2:
        stz m_sign
        ldx #$0000
        lda m1+2
        bpl @a
        inx
        inc m_sign
        lda #$0000
        sec
        sbc m1
        sta m1
        lda #$0000
        sbc m1+2
        sta m1+2
@a:     lda m0+2
        bpl @x
        lda m_sign
        eor #$0001
        sta m_sign
        jsr int_neg
@x:     rts

; mp (64 bits) = m0 * m1, unsigned.
; Entry A16 I16; exit A16 I16. A, X clobbered.
umul32:
        stz mp+4
        stz mp+6
        lda m1
        sta mp
        lda m1+2
        sta mp+2
        ldx #32
@l:     lda mp
        lsr a
        bcc @sh                 ; carry clear: nothing to add
        lda mp+4
        clc
        adc m0
        sta mp+4
        lda mp+6
        adc m0+2
        sta mp+6
@sh:    ror mp+6
        ror mp+4
        ror mp+2
        ror mp
        dex
        bne @l
        rts

; m0 = m0 / m1, mp = m0 % m1 (32 bits), unsigned.
; m1 must not be 0.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
udiv32:
        stz mp
        stz mp+2
        ldx #32
@b:     asl m0
        rol m0+2
        rol mp
        rol mp+2
        lda mp
        sec
        sbc m1
        tay
        lda mp+2
        sbc m1+2
        bcc @n
        sta mp+2
        sty mp
        inc m0
@n:     dex
        bne @b
        rts

; dec_buf/dec_n = the decimal digits of the int cell t0, with a '-'.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, mp, m_sign clobbered.
int_dec:
        jsr int_untag0
        ldy #$0000              ; Y = characters written
        lda m0+2
        bpl @pos
        jsr int_neg
        lda #'-'
        jsr @put
@pos:   ldx #$0000              ; X = power of ten (byte offset)
        stz m_sign              ; nonzero once a digit is written
@pow:   lda #'0'
        sta mp                  ; this digit
@sub:   lda m0
        sec
        sbc pow10,x
        sta mp+2
        lda m0+2
        sbc pow10+2,x
        bcc @digit
        sta m0+2
        lda mp+2
        sta m0
        inc mp
        bra @sub
@digit: lda mp
        cmp #'0'
        bne @emit
        lda m_sign
        beq @skip
@emit:  inc m_sign
        lda mp
        jsr @put
@skip:  inx
        inx
        inx
        inx
        cpx #9*4
        bne @pow
        lda m0                  ; the units
        clc
        adc #'0'
        jsr @put
        sty dec_n
        rts
@put:   phx                     ; (no direct-page,Y store)
        tyx
        M8
        sta dec_buf,x
        M16
        plx
        iny
        rts

pow10:  .dword 1000000000, 100000000, 10000000, 1000000, 100000
        .dword 10000, 1000, 100, 10

; Print the int cell t0 in decimal.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
int_print:
        jsr int_dec
        ldx #$0000
@l:     lda dec_buf,x
        and #$00FF
        jsr ts_putc
        inx
        cpx dec_n
        bne @l
        rts

; ---- operators --------------------------------------------------------------

; r0 = t0 <operation A> t1, A = B_*. Raises TypeError, ZeroDivisionError
; or OverflowError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_binary:
        sta err_op
        lda t0                  ; the operands as given, for messages
        sta err_a
        lda t0+2
        sta err_a+2
        lda t1
        sta err_b
        lda t1+2
        sta err_b+2
        jsr ts_bool2int
        lda t0
        and t1
        lsr a
        bcc @notints
        lda err_op
        asl a
        tax
        jmp (int_ops,x)
@notints:
        lda err_op
        cmp #B_EQ
        beq @eq
        cmp #B_NE
        beq @ne
        cmp #B_LT
        bcs @cmperr
        ldx #e_binop & $FFFF
        jmp ts_raise
@cmperr:
        ldx #e_compare & $FFFF
        jmp ts_raise
@eq:    jsr ts_equal
        jmp ret_bool
@ne:    jsr ts_equal
        jmp ret_notbool

int_ops: .word int_add & $FFFF, int_sub & $FFFF, int_mul & $FFFF
        .word int_floordiv & $FFFF, int_mod & $FFFF, int_eq & $FFFF
        .word int_ne & $FFFF, int_lt & $FFFF, int_le & $FFFF
        .word int_gt & $FFFF, int_ge & $FFFF

; True/False in t0 and t1 become the ints 1/0 (bool is an int subclass).
; Entry A16 I16; exit A16 I16. A clobbered.
ts_bool2int:
        lda t1+2
        bne @t0
        lda t1
        cmp #C_TRUE
        bne @f1
        lda #$0003
        sta t1
        bra @t0
@f1:    cmp #C_FALSE
        bne @t0
        lda #$0001
        sta t1
@t0:    lda t0+2
        bne @x
        lda t0
        cmp #C_TRUE
        bne @f0
        lda #$0003
        sta t0
        rts
@f0:    cmp #C_FALSE
        bne @x
        lda #$0001
        sta t0
@x:     rts

; Carry set when t0 == t1 (values, after ts_bool2int).
; Entry A16 I16; exit A16 I16. A clobbered.
ts_equal:
        lda t0
        cmp t1
        bne @no
        lda t0+2
        cmp t1+2
        bne @no
        sec
        rts
@no:    clc
        rts

; r0 = True when carry is set, else False.
; Entry A16 I16; exit A16 I16. A clobbered.
ret_bool:
        lda #C_TRUE
        bcs ret_a
        lda #C_FALSE
ret_a:  sta r0
        stz r0+2
        rts
; r0 = False when carry is set, else True.
ret_notbool:
        lda #C_FALSE
        bcs ret_a
        lda #C_TRUE
        bra ret_a

int_add:
        lda t1
        and #$FFFE
        clc
        adc t0
        sta r0
        lda t1+2
        adc t0+2
        bvs int_ovf
        sta r0+2
        rts
int_ovf:
        ldx #e_overflow & $FFFF
        jmp ts_raise

int_sub:
        lda t1
        and #$FFFE
        sta m0
        lda t0
        sec
        sbc m0
        sta r0
        lda t0+2
        sbc t1+2
        bvs int_ovf
        sta r0+2
        rts

int_mul:
        jsr int_untag0
        jsr int_untag1
        jsr int_abs2
        jsr umul32
        lda mp+4
        ora mp+6
        bne int_ovf
        lda mp+2
        bmi int_ovf
        sta m0+2
        lda mp
        sta m0
        lda m_sign
        beq @pos
        jsr int_neg
@pos:   jmp int_tag

int_floordiv:
        ldx #e_zdiv & $FFFF
        jsr int_divmod
        jmp int_tag

int_mod:
        ldx #e_zmod & $FFFF
        jsr int_divmod
        lda mp
        sta m0
        lda mp+2
        sta m0+2
        jmp int_tag

; Python's // and % of t0 by t1: m0 = the quotient (floored), mp = the
; remainder (with the divisor's sign). X = the message if t1 is 0.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
int_divmod:
        lda t1+2
        bne @nz
        lda t1
        cmp #$0001
        bne @nz
        jmp ts_raise
@nz:    jsr int_untag0
        jsr int_untag1
        jsr int_abs2
        phx                     ; 1 when the divisor is negative
        jsr udiv32
        lda m_sign
        beq @signs
        jsr int_neg             ; signs differ: -q, and floor
        lda mp
        ora mp+2
        beq @signs
        lda m0
        sec
        sbc #1
        sta m0
        lda m0+2
        sbc #0
        sta m0+2
        lda m1
        sec
        sbc mp
        sta mp
        lda m1+2
        sbc mp+2
        sta mp+2
@signs: pla
        beq @x
        lda #$0000              ; a negative divisor: so is the remainder
        sec
        sbc mp
        sta mp
        lda #$0000
        sbc mp+2
        sta mp+2
@x:     rts

; A = how t0 compares with t1 (ints): 0 greater, 1 less, 2 equal.
; Entry A16 I16; exit A16 I16.
int_cmp:
        lda t0+2
        cmp t1+2
        bne @hi
        lda t0
        cmp t1
        beq @eq
        bcc @lt
@gt:    lda #$0000
        rts
@hi:    sec
        sbc t1+2
        bvc @nv
        eor #$8000
@nv:    bpl @gt
@lt:    lda #$0001
        rts
@eq:    lda #$0002
        rts

int_eq: jsr int_cmp
        cmp #2
        beq ret_true
        bra ret_false
int_ne: jsr int_cmp
        cmp #2
        bne ret_true
        bra ret_false
int_lt: jsr int_cmp
        cmp #1
        beq ret_true
        bra ret_false
int_le: jsr int_cmp
        cmp #0
        bne ret_true
        bra ret_false
int_gt: jsr int_cmp
        cmp #0
        beq ret_true
        bra ret_false
int_ge: jsr int_cmp
        cmp #1
        bne ret_true
ret_false:
        clc
        jmp ret_bool
ret_true:
        sec
        jmp ret_bool

; r0 = -t0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ts_neg:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr ts_bool2int
        lda t0
        lsr a
        bcc @err
        lda #$0002              ; -(2a+1) + 2 = 2(-a)+1
        sec
        sbc t0
        sta r0
        lda #$0000
        sbc t0+2
        bvc @ok
        jmp int_ovf
@ok:
        sta r0+2
        rts
@err:   ldx #e_neg & $FFFF
        jmp ts_raise

; r0 = +t0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ts_pos:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr ts_bool2int
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda t0
        lsr a
        bcs @x
        ldx #e_pos & $FFFF
        jmp ts_raise
@x:     rts

; ---- values ---------------------------------------------------------------

; Python truthiness of the cell in t0: Z clear (bne) when true.
; Entry A16 I16; exit A16 I16, flags as said. A, Y clobbered.
ts_truth:
        lda t0
        lsr a
        bcc @notint
        lda t0+2                ; an int: false only for 0 (cell $00000001)
        bne @true
        lda t0
        cmp #$0001
        rts                     ; Z set iff 0
@notint:
        lda t0+2
        bne @obj
        lda t0                  ; immediates: None, False -> false
        cmp #C_NONE
        beq @false
        cmp #C_FALSE
        beq @false
@true:  lda #$0001
        rts
@false: lda #$0000
        rts
@obj:   lda t0                  ; heap object: a str is false when empty
        sta p2
        lda t0+2
        sta p2+2
        lda [p2]
        and #$00FF
        cmp #TY_STR
        bne @true
        ldy #4
        lda [p2],y
        rts

; X = the address (bank $FE) of the type name of the cell in t0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ts_typename:
        lda t0
        lsr a
        bcc @notint
        ldx #ty_int & $FFFF
        rts
@notint:
        lda t0+2
        bne @obj
        lda t0
        ldx #ty_none & $FFFF
        cmp #C_NONE
        beq @x
        ldx #ty_bool & $FFFF
        cmp #C_FALSE
        beq @x
        cmp #C_TRUE
        beq @x
        ldx #ty_builtin & $FFFF
@x:     rts
@obj:   lda t0
        sta p2
        lda t0+2
        sta p2+2
        lda [p2]
        and #$00FF
        asl a
        tax
        lda ty_heap,x
        tax
        rts

ty_heap: .word ty_free & $FFFF, ty_str & $FFFF, ty_code & $FFFF
        .word ty_function & $FFFF, ty_frame & $FFFF
ty_int:  .byte "int",0
ty_none: .byte "NoneType",0
ty_bool: .byte "bool",0
ty_builtin: .byte "builtin_function_or_method",0
ty_free: .byte "free",0
ty_str:  .byte "str",0
ty_code: .byte "code",0
ty_function: .byte "function",0
ty_frame: .byte "frame",0

; Print str(v) for the cell in t0.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ts_print_value:
        lda t0
        lsr a
        bcc @notint
        jmp int_print
@notint:
        lda t0+2
        bne @obj
        lda t0
        ldx #s_none & $FFFF
        cmp #C_NONE
        beq @puts
        ldx #s_false & $FFFF
        cmp #C_FALSE
        beq @puts
        ldx #s_true & $FFFF
        cmp #C_TRUE
        beq @puts
        ldx #s_builtin & $FFFF  ; <built-in function NAME>
        jsr ts_puts
        lda t0
        sec
        sbc #C_BUILTIN
        lsr a
        lsr a
        clc
        adc #KW_N
        jsr ts_putname
        lda #'>'
        jmp ts_putc
@puts:  jmp ts_puts
@obj:   lda t0
        sta p2
        lda t0+2
        sta p2+2
        lda [p2]
        and #$00FF
        cmp #TY_STR
        bne @other
        ldy #4                  ; the characters
        lda [p2],y
        tax
        ldy #6
@c:     cpx #$0000
        beq @x
        lda [p2],y
        jsr ts_putc
        iny
        dex
        bra @c
@x:     rts
@other: cmp #TY_FUNC
        bne @gen
        ldx #s_function & $FFFF ; <function NAME>
        jsr ts_puts
        ldy #4
        lda [p2],y
        tax
        ldy #6
        lda [p2],y
        sta p2+2
        stx p2
        ldy #CO_NAME
        lda [p2],y
        lsr a
        lsr a
        jsr ts_putname
        lda #'>'
        jmp ts_putc
@gen:   lda #'<'                ; <TYPE object>
        jsr ts_putc
        jsr ts_typename
        jsr ts_puts
        ldx #s_object & $FFFF
        jmp ts_puts

s_none:  .byte "None",0
s_false: .byte "False",0
s_true:  .byte "True",0
s_builtin: .byte "<built-in function ",0
s_function: .byte "<function ",0
s_object: .byte " object>",0
