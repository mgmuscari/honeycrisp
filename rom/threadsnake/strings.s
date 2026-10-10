; =====================================================================
; str methods. A str is bytes (the deviations doc's "Strings are bytes"),
; so case and character classes are ASCII's. Each method takes self in
; bi_args[0] (methods.s) and the messages are CPython's for each.
;
; This layer runs in bank $FC (DBR = $FC), the first to move out of $FE
; (mailbox #17, #18): methods.s's mt_tab reaches each method through a
; thunk in $FE and an entry here (seam.s), and everything of $FE's it
; uses it calls through seam.s's long veneers (X_l); its messages live in
; $FE (methods.s), where ts_raise reads them.
; =====================================================================

; ---- helpers -----------------------------------------------------------------

; $FE's smallest leaf routines, copied here: called in every method's
; inner loops, they would cost more through a veneer than they do. Each
; is exactly its namesake (objects.s, gc.s, methods.s, containers.s).
; Entry A16 I16; exit A16 I16; as its namesake.
fc_arg: asl a                   ; mt_arg: t0 = argument A
        asl a
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        rts
fc_p0_r0:                       ; p0_r0
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts
fc_ret_bool:                    ; ret_bool: r0 = True when carry is set
        lda #C_TRUE
        bcs @t
        lda #C_FALSE
@t:     sta r0
        stz r0+2
        rts
fc_hold:                        ; gc_hold: p0 a root until fc_drop
        lda f:gc_tmpn
        cmp #GC_TMP_N*4
        bcc @room
        ldx #e_held & $FFFF
        jml ts_raise_l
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
fc_drop:                        ; gc_drop
        lda f:gc_tmpn
        sec
        sbc #4
        sta f:gc_tmpn
        rts
fc_str_t0:                      ; str_t0: carry set when t0 is a str (p2)
        lda t0
        sta p2
        lda t0+2
        beq @no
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

; t0 = argument A, which must be a str: TypeError (the message X, \2 its
; type, \5 = A) otherwise. p2 = it.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ss_str: sta err_n
        phx
        jsr fc_arg
        plx
        jsr fc_str_t0
        bcs @x
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jml ts_raise_l
@x:     rts

; m1 = the length of self, p1 = its first character.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ss_self:
        lda [bi_args]
        clc
        adc #6
        sta p1
        ldy #2
        lda [bi_args],y
        sta p1+2
        lda [bi_args]
        sta p2
        lda [bi_args],y
        sta p2+2
        ldy #4
        lda [p2],y
        sta m1
        rts

; The start and end (arguments A and A + 1, either may be None or not
; given) of a search over m1 characters, adjusted as CPython's
; ADJUST_INDICES: ss_st, ss_en (bank 3, 0 .. m1).
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
ss_range:
        pha
        lda #$0000              ; start: 0
        sta f:ss_st
        lda m1                  ; end: the length
        sta f:ss_en
        lda 1,s
        jsr ss_bound
        bcs @nst
        sta f:ss_st
@nst:   pla
        inc a
        jsr ss_bound
        bcs @x
        cmp m1                  ; (an end past the length: the length)
        bcc @en
        lda m1
@en:    sta f:ss_en
@x:     rts

; Argument A as a start or end over m1 characters: carry set when it is
; not given or None; else A = it, negative from the end (and then at
; least 0), $FFFF for anything past 65534. TypeError for anything else
; (slice indices' message).
; Entry A16 I16; exit A16 I16. X, Y, m0 clobbered.
ss_bound:
        cmp bi_argc
        bcc @given
        sec
        rts
@given: pha
        jsr fc_arg
        pla
        lda t0+2
        bne @int
        lda t0
        cmp #C_NONE
        bne @nn
        sec
        rts
@nn:    cmp #C_TRUE
        bne @nt
        lda #1
        bra @clamp1
@nt:    cmp #C_FALSE
        bne @int
        lda #0
        bra @clamp1
@int:   lda t0
        lsr a
        bcs @isint
        ldx #e_sliceidx & $FFFF
        jml ts_raise_l
@isint: jsl int_untag0_l
        lda m0+2
        bpl @pos
        lda m0                  ; from the end
        clc
        adc m1
        sta m0
        lda m0+2
        adc #0
        bpl @c0
        lda #$0000
        clc
        rts
@c0:    lda m0
        clc
        rts
@pos:   bne @big
        lda m0
        cmp #$FFFF
        bne @c
@big:   lda #$FFFF
@c:     clc
        rts
@clamp1:
        clc
        rts

; Carry set when the str t1 (p2 its characters, m0 its length) occurs in
; self (p1) at index A (within the length m1).
; Entry A16 I16; exit A16 I16. A, Y clobbered; X kept.
ss_at:  pha
        clc
        adc m0
        bcs @no
        cmp m1
        beq @fit
        bcs @no
@fit:   ldy #$0000
        lda 1,s
        clc
        adc p1
        sta mp                  ; (where it would start)
        lda p1+2
        sta mp+2
        M8
@c:     cpy m0
        beq @yes
        lda [mp],y
        cmp [p2],y
        bne @no8
        iny
        bra @c
@yes:   M16
        pla
        sec
        rts
@no8:   M16
@no:    pla
        clc
        rts

; p2 = the characters of the str t1, m0 = its length.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ss_sub: lda t1
        clc
        adc #6
        sta p2
        lda t1+2
        sta p2+2
        ldy #4
        lda [t1],y
        sta m0
        rts

; t1 = t3 (split's separator), then ss_sub.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ss_sep: lda t3
        sta t1
        lda t3+2
        sta t1+2
        jmp ss_sub

; r0 = a new str of the A characters of self from index X.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
ss_piece:
        phx
        pha
        jsl str_new_l
        jsr ss_self
        pla                     ; (the count)
        plx
        sta m0
        stx m0+2
        txa
        clc
        adc p1
        sta p1
        ldy #$0000
        M8
@c:     cpy m0
        beq @x
        lda [p1],y
        phy
        iny
        iny
        iny
        iny
        iny
        iny
        sta [p0],y
        ply
        iny
        bra @c
@x:     M16
        jsr fc_p0_r0
        rts

; ---- find, rfind, index, count, startswith, endswith ---------------------------

; str.find(sub[, start[, end]])
sx_find:
        jsr sx_search
        bcs @x
        lda #$FFFF              ; -1
        sta m0
        sta m0+2
@x:     jsl int_tag_l
        rts

; str.index(sub[, start[, end]])
sx_index:
        jsr sx_search
        bcs @x
        ldx #e_substr & $FFFF
        jml ts_raise_l
@x:     jsl int_tag_l
        rts

; str.rfind(sub[, start[, end]])
sx_rfind:
        jsr sx_rsearch
        bcs @x
        lda #$FFFF
        sta m0
        sta m0+2
@x:     jsl int_tag_l
        rts

; str.rindex(sub[, start[, end]])
sx_rindex:
        jsr sx_rsearch
        bcs @x
        ldx #e_substr & $FFFF
        jml ts_raise_l
@x:     jsl int_tag_l
        rts

; Search self for argument 1 from its start..end (arguments 2, 3): carry
; set and m0 = where it is first, as a 32-bit int.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sx_search:
        jsr sx_args
@l:     lda f:ss_st             ; (it must also end by ss_en)
        clc
        adc m0
        bcs @no
        cmp f:ss_en
        beq @try
        bcs @no
@try:   lda f:ss_st
        jsr ss_at
        bcs @yes
        lda f:ss_st
        inc a
        sta f:ss_st
        bra @l
@yes:   lda f:ss_st
        sta m0
        stz m0+2
        sec
        rts
@no:    clc
        rts

; As sx_search, the last place it is.
sx_rsearch:
        jsr sx_args
        lda f:ss_en             ; the last start: end - len(sub)
        sec
        sbc m0
        bcc @no
        sta f:ss_en
@l:     lda f:ss_en
        cmp f:ss_st
        bcc @no
        jsr ss_at
        bcs @yes
        lda f:ss_en
        beq @no
        dec a
        sta f:ss_en
        bra @l
@yes:   lda f:ss_en
        sta m0
        stz m0+2
        sec
        rts
@no:    clc
        rts

; The common arguments of find, rfind, index and count: (sub[, start[,
; end]]), sub a str ("find() argument 1 must be str, not int"): t1 = sub
; (p2, m0), the range in ss_st, ss_en, self in p1, m1.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sx_args:
        ldx #1
        ldy #3
        jsl mt_range_l
        lda #1
        ldx #e_argstr & $FFFF
        jsr ss_str
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr ss_self
        lda #2
        jsr ss_range
        jsr ss_self
        jmp ss_sub

; str.count(sub[, start[, end]]): how many times, not overlapping (an
; empty sub: once more than the characters in the range).
sx_count:
        jsr sx_args
        lda #$0000
        sta f:ss_n
        lda m0
        bne @l
        lda f:ss_en             ; empty: end - start + 1 (0 past it)
        sec
        sbc f:ss_st
        bcc @zero
        inc a
        sta f:ss_n
        bra @end
@l:     lda f:ss_st
        clc
        adc m0
        bcs @end
        cmp f:ss_en
        beq @try
        bcs @end
@try:   lda f:ss_st
        jsr ss_at
        bcc @one
        lda f:ss_n              ; found: on past it
        inc a
        sta f:ss_n
        lda f:ss_st
        clc
        adc m0
        sta f:ss_st
        bra @l
@one:   lda f:ss_st
        inc a
        sta f:ss_st
        bra @l
@zero:  lda #$0000
        sta f:ss_n
@end:   lda f:ss_n
        sta m0
        stz m0+2
        jsl int_tag_l
        rts

; str.startswith(prefix[, start[, end]]) / endswith: prefix a str or a
; tuple of strs (any of them).
sx_startswith:
        lda #0
        bra sx_with
sx_endswith:
        lda #1
sx_with:
        pha                     ; 1,s: 0 starts, 1 ends
        ldx #1
        ldy #3
        jsl mt_range_l
        jsr ss_self
        lda #2
        jsr ss_range
        lda #1
        jsr fc_arg
        jsr fc_str_t0
        bcc @n1one
        brl @one
@n1one:
        jsl ts_type_l             ; a tuple of strs?
        cmp #TY_TUPLE
        bne @bad
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        ldy #4
        lda [t3],y
        pha                     ; 1,s: items left; 3,s: the side
        lda #8
        pha                     ; (1,s: the offset; 3,s left; 5,s side)
@t:     lda 3,s
        beq @tno
        dec a
        sta 3,s
        lda 1,s
        tay
        lda [t3],y
        sta t1
        iny
        iny
        lda [t3],y
        sta t1+2
        iny
        iny
        tya
        sta 1,s
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr fc_str_t0
        bcc @tbad
        lda 5,s
        jsr sx_with1
        bcc @t
        pla
        pla
        pla
        sec
        jsr fc_ret_bool
        rts
@tno:   pla
        pla
        pla
        clc
        jsr fc_ret_bool
        rts
@tbad:  ldx #e_withtuple & $FFFF
        lda 5,s                 ; (the side, for the name)
        bra @tb
@bad:   ldx #e_withtype & $FFFF
        lda 1,s
@tb:    pha
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        pla
        tay                     ; err_name: startswith or endswith
        lda #MT_FIRST+J_STARTSWITH
        cpy #0
        beq @nm
        lda #MT_FIRST+J_ENDSWITH
@nm:    sta err_name
        jml ts_raise_l
@one:   lda t0
        sta t1
        lda t0+2
        sta t1+2
        pla
        jsr sx_with1
        jsr fc_ret_bool
        rts

; Carry set when the str t1 is at the start (A = 0) or end (A = 1) of
; self's range ss_st .. ss_en.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, m0, mp clobbered.
sx_with1:
        pha
        jsr ss_self
        jsr ss_sub
        lda f:ss_en             ; the range must hold it
        sec
        sbc f:ss_st
        bcc @no
        cmp m0
        bcc @no
        lda f:ss_en             ; m1 = the range's end (ss_at's limit)
        sta m1
        pla
        beq @start
        lda f:ss_en
        sec
        sbc m0
        jmp ss_at
@start: lda f:ss_st
        jmp ss_at
@no:    pla
        clc
        rts

; ---- case and classes ------------------------------------------------------------

; r0 = a copy of self with each character mapped by X: 0 upper, 2
; lower, 4 swap-free capitalize (first upper, the rest lower), 6 title.
ss_map: phx
        jsl mt_none_l
        jsr ss_self
        lda m1
        jsl str_new_l
        jsr ss_self
        lda #$0001              ; (title: at a word's start)
        sta m0
        ldy #$0000
@c:     cpy m1
        beq @x
        lda [p1],y
        and #$00FF
        phy
        pha
        lda 5,s                 ; (the map)
        tax
        pla
        jsr (ss_maps,x)
        ply
        phy
        iny
        iny
        iny
        iny
        iny
        iny
        M8
        sta [p0],y
        M16
        ply
        iny
        bra @c
@x:     pla
        jsr fc_p0_r0
        rts
ss_maps: .word ss_up & $FFFF, ss_low & $FFFF, ss_cap & $FFFF, ss_tit & $FFFF
sx_upper:
        ldx #0
        bra ss_map
sx_lower:
        ldx #2
        bra ss_map
sx_capitalize:
        ldx #4
        bra ss_map
sx_title:
        ldx #6
        bra ss_map

; A (a character) in upper / lower case.
; Entry A16 I16; exit A16 I16.
ss_up:  cmp #'a'
        bcc @x
        cmp #'z'+1
        bcs @x
        and #$00DF
@x:     rts
ss_low: cmp #'A'
        bcc @x
        cmp #'Z'+1
        bcs @x
        ora #$0020
@x:     rts
; capitalize: the first upper (Y = 0, at 1,s+2 here), the rest lower.
ss_cap: pha
        lda 5,s                 ; (the index: pushed by ss_map)
        bne @low
        pla
        bra ss_up
@low:   pla
        bra ss_low
; title: a letter after a non-letter upper, after a letter lower (m0:
; 1 when the last was not a letter).
ss_tit: jsr ss_isalpha
        bcc @other
        ldx m0
        stz m0
        cpx #0
        bne ss_up
        bra ss_low
@other: ldx #1
        stx m0
        rts

; Carry set when A is an ASCII letter / digit / whitespace.
; Entry A16 I16; exit A16 I16, A kept.
ss_isalpha:
        cmp #'A'
        bcc @no
        cmp #'Z'+1
        bcc @yes
        cmp #'a'
        bcc @no
        cmp #'z'+1
        bcs @no
@yes:   sec
        rts
@no:    clc
        rts
ss_isdigit:
        cmp #'0'
        bcc @no
        cmp #'9'+1
        bcs @no
        sec
        rts
@no:    clc
        rts
ss_isspace:
        cmp #' '
        beq @yes
        cmp #9
        bcc @no
        cmp #14
        bcc @yes
        cmp #28
        bcc @no
        cmp #32
        bcc @yes
@no:    clc
        rts
@yes:   sec
        rts
ss_isalnum:
        jsr ss_isalpha
        bcs @x
        jmp ss_isdigit
@x:     rts

; True when self is not empty and each character passes the test X.
ss_all: phx
        jsl mt_none_l
        jsr ss_self
        lda m1
        beq @no
        ldy #$0000
@c:     cpy m1
        beq @yes
        lda [p1],y
        and #$00FF
        phy
        pha
        lda 5,s                 ; (the test)
        tax
        pla
        jsr (ss_tests,x)
        ply
        bcc @no
        iny
        bra @c
@yes:   pla
        sec
        jsr fc_ret_bool
        rts
@no:    pla
        clc
        jsr fc_ret_bool
        rts
ss_tests: .word ss_isdigit & $FFFF, ss_isalpha & $FFFF, ss_isspace & $FFFF
        .word ss_isalnum & $FFFF
sx_isdigit:
        ldx #0
        bra ss_all
sx_isalpha:
        ldx #2
        bra ss_all
sx_isspace:
        ldx #4
        bra ss_all
sx_isalnum:
        ldx #6
        bra ss_all

; str.isupper() / islower(): a cased character, and none of the other
; case.
sx_isupper:
        lda #'a'
        bra ss_cased
sx_islower:
        lda #'A'
ss_cased:
        pha                     ; 1,s: the first letter of the wrong case
        jsl mt_none_l
        jsr ss_self
        stz m0                  ; a cased one seen
        ldy #$0000
@c:     cpy m1
        beq @end
        lda [p1],y
        and #$00FF
        jsr ss_isalpha
        bcc @next
        inc m0
        eor 1,s                 ; bit 5 clear: the wrong case
        and #$0020              ; (lower when bit 5 is set)
        beq @no
@next:  iny
        bra @c
@end:   pla
        lda m0
        cmp #1
        jsr fc_ret_bool
        rts
@no:    pla
        clc
        jsr fc_ret_bool
        rts

; ---- strip ---------------------------------------------------------------------

; str.strip([chars]) / lstrip / rstrip: whitespace (or the characters
; of chars) off both ends / the left / the right.
sx_strip:
        lda #3
        bra ss_strip
sx_lstrip:
        lda #1
        bra ss_strip
sx_rstrip:
        lda #2
ss_strip:
        pha                     ; 1,s: bit 0 left, bit 1 right
        ldx #0
        ldy #1
        jsl mt_range_l
        lda #$0000              ; t1 = chars, or 0 for whitespace
        sta t1
        sta t1+2
        lda bi_argc
        cmp #2
        bcc @go
        lda #1
        jsr fc_arg
        lda t0+2
        bne @s
        lda t0
        cmp #C_NONE
        beq @go
@s:     jsr fc_str_t0
        bcs @chars
        lda 1,s                 ; "strip arg must be None or str"
        tay
        ldx #e_stripl & $FFFF
        cpy #1
        beq @e
        ldx #e_stripr & $FFFF
        cpy #2
        beq @e
        ldx #e_strip & $FFFF
@e:     jml ts_raise_l
@chars: lda t0
        sta t1
        lda t0+2
        sta t1+2
@go:    jsr ss_self
        lda #$0000              ; X = the first kept, Y = past the last
        tax
        ldy m1
        lda 1,s
        and #1
        beq @right
@l:     cpx m1
        beq @right
        phy
        txy
        lda [p1],y
        ply
        jsr ss_strips
        bcc @right
        inx
        bra @l
@right: lda 1,s
        and #2
        beq @cut
        stx mp+4                ; (the first kept)
@r:     cpy mp+4
        bcc @cut
        beq @cut
        dey
        lda [p1],y
        iny
        jsr ss_strips
        bcc @cut
        dey
        bra @r
@cut:   pla
        tya                     ; r0 = self[X:Y]
        stx m0
        sec
        sbc m0
        jmp ss_piece

; Carry set when the character A is stripped: whitespace (t1 = 0) or a
; character of the str t1.
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
ss_strips:
        and #$00FF
        pha
        lda t1+2
        bne @chars
        pla
        jmp ss_isspace
@chars: phy
        phx
        lda t1
        clc
        adc #6
        sta mp
        lda t1+2
        sta mp+2
        ldy #4
        lda [t1],y
        tax
        ldy #$0000
@c:     cpx #$0000
        beq @no
        lda [mp],y
        and #$00FF
        cmp 5,s
        beq @yes
        iny
        dex
        bra @c
@yes:   plx
        ply
        pla
        sec
        rts
@no:    plx
        ply
        pla
        clc
        rts

; ---- split, join, replace, partition, splitlines ----------------------------------

; str.split(sep=None, maxsplit=-1) / str.rsplit: from the left / right.
sx_rsplit:
        lda #MT_FIRST+J_RSPLIT
        bra ss_split
sx_split:
        lda #MT_FIRST+J_SPLIT
ss_split:
        sta err_name
        pha                     ; 1,s: which
        lda bi_argc             ; (positional and keywords: at most 2)
        dec a
        clc
        adc f:bi_kwc
        cmp #3
        bcc @n
        sta err_n
        lda #2
        sta err_b
        ldx #e_splitargs & $FFFF
        jml ts_raise_l
@n:     ldx #kw_split & $FFFF
        jsl kw_only_l
        lda #$0000              ; t1 = sep (0: whitespace)
        sta t1
        sta t1+2
        lda #$FFFF              ; ss_n = maxsplit (-1: all)
        sta f:ss_n
        lda bi_argc
        cmp #2
        bcc @kwsep
        lda #1
        jsr fc_arg
        bra @sep
@kwsep: lda #MT_FIRST+J_SEP
        jsl kw_get_l
        bcc @max
@sep:   lda t0+2
        bne @ssep
        lda t0
        cmp #C_NONE
        beq @max
@ssep:  jsr fc_str_t0
        bcs @sok
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #e_mustnone & $FFFF
        jml ts_raise_l
@sok:   ldy #4
        lda [t0],y
        bne @sne
        ldx #e_emptysep & $FFFF
        jml ts_raise_l
@sne:   lda t0
        sta t1
        lda t0+2
        sta t1+2
@max:   lda bi_argc
        cmp #3
        bcc @kwmax
        lda #2
        jsr fc_arg
        bra @mx
@kwmax: lda #MT_FIRST+J_MAXSPLIT
        jsl kw_get_l
        bcc @go
@mx:    jsl bi_int_l
        lda m0+2
        bmi @go                 ; negative: all
        bne @big
        lda m0
        cmp #$FFFF
        bne @mset
@big:   lda #$FFFE
@mset:  sta f:ss_n
@go:    lda #0                  ; the result list, held
        jsl ls_new_l
        jsr fc_hold
        pla
        cmp #MT_FIRST+J_RSPLIT
        beq @r
        lda t1+2
        bne @bysep
        jmp ss_wsplit
@bysep: jmp ss_ssplit
@r:     lda t1+2
        bne @rsep
        jmp ss_rwsplit
@rsep:  jmp ss_rssplit


; Append self[X:Y] (a new str) to the held list.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and the
; bank-3 ss_* clobbered; X, Y kept.
ss_add: phx
        phy
        tya
        stx m0
        sec
        sbc m0
        jsr ss_piece            ; (its X: the start)
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p1
        lda f:gc_tmp-2,x
        sta p1+2
        lda r0
        sta t1
        lda r0+2
        sta t1+2
        lda r0                  ; (the piece: a root while the list grows)
        sta p0
        lda r0+2
        sta p0+2
        jsr fc_hold
        jsl ls_append_l
        jsr fc_drop
        ply
        plx
        rts

; The held list = self split at runs of whitespace (no empty pieces),
; at most ss_n splits (the rest one piece, left-stripped).
ss_wsplit:
        jsr ss_self
        ldx #$0000
@skip:  cpx m1                  ; past whitespace
        beq @done
        phy
        txy
        lda [p1],y
        ply
        and #$00FF
        jsr ss_isspace
        bcc @word
        inx
        bra @skip
@word:  lda f:ss_n              ; no splits left: the rest
        bne @find
        ldy m1
        jsr ss_add
        bra @done
@find:  txy                     ; Y: the word's end
@w:     cpy m1
        beq @last
        lda [p1],y
        and #$00FF
        jsr ss_isspace
        bcs @end
        iny
        bra @w
@last:  jsr ss_add
        bra @done
@end:   jsr ss_add
        lda f:ss_n
        dec a
        sta f:ss_n
        tyx
        jsr ss_self
        bra @skip
@done:  lda f:gc_tmpn           ; r0 = the list
        tax
        lda f:gc_tmp-4,x
        sta r0
        lda f:gc_tmp-2,x
        sta r0+2
        jsr fc_drop
        rts

; The held list = self split at each sep (t1), at most ss_n splits.
ss_ssplit:
        lda t1                  ; (t3: sep; ss_add takes t1)
        sta t3
        lda t1+2
        sta t3+2
        jsr ss_self
        ldx #$0000              ; X: where this piece starts
        txa
        sta f:ss_st
@l:     lda f:ss_n
        beq @rest
        jsr ss_self
        jsr ss_sep
@f:     lda f:ss_st             ; the next sep from ss_st
        jsr ss_at
        bcs @hit
        lda f:ss_st
        clc
        adc m0
        bcs @rest
        cmp m1
        bcs @rest
        lda f:ss_st
        inc a
        sta f:ss_st
        bra @f
@hit:   lda f:ss_st
        tay
        jsr ss_add
        jsr ss_self
        jsr ss_sep
        lda f:ss_st
        clc
        adc m0
        sta f:ss_st
        tax
        lda f:ss_n
        dec a
        sta f:ss_n
        bra @l
@rest:  jsr ss_self             ; the last piece: from X to the end
        ldy m1
        jsr ss_add
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta r0
        lda f:gc_tmp-2,x
        sta r0+2
        jsr fc_drop
        rts

; The held list = self split at runs of whitespace from the right, at
; most ss_n splits (the rest one piece, right-stripped), as CPython's
; rsplit_whitespace. X: the characters left to look at.
ss_rwsplit:
        jsr ss_self
        ldx m1
@l:     lda f:ss_n
        beq @rest
@skip:  cpx #$0000              ; past whitespace
        beq @fin
        jsr ss_before
        bcc @word
        dex
        bra @skip
@word:  txy                     ; Y: the word's end
        dex
@w:     cpx #$0000
        beq @add
        jsr ss_before
        bcs @add
        dex
        bra @w
@add:   jsr ss_add
        jsr ss_self
        lda f:ss_n
        dec a
        sta f:ss_n
        bra @l
@rest:  cpx #$0000
        beq @fin
        jsr ss_before
        bcc @last
        dex
        bra @rest
@last:  txy
        ldx #$0000
        jsr ss_add
@fin:
; The held list, reversed, in r0; let go.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ss_rdone:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta r0
        sta t0
        lda f:gc_tmp-2,x
        sta r0+2
        sta t0+2
        jsl ts_type_l
        jsl sq_cells_l
        pha
        lda p2
        sta p1
        lda p2+2
        sta p1+2
        pla
        jsl cl_reverse_l
        jsr fc_drop
        rts

; Carry set when self's character before X (p1) is whitespace.
; Entry A16 I16; exit A16 I16. A clobbered (X, Y kept).
ss_before:
        phy
        txy
        dey
        lda [p1],y
        ply
        and #$00FF
        jmp ss_isspace

; The held list = self split at each sep (t1) from the right, at most
; ss_n splits. ss_en: where the piece being looked at ends.
ss_rssplit:
        lda t1                  ; (t3: sep; ss_add takes t1)
        sta t3
        lda t1+2
        sta t3+2
        jsr ss_self
        lda m1
        sta f:ss_en
@l:     lda f:ss_n
        beq @rest
        jsr ss_self
        jsr ss_sep
        lda f:ss_en             ; the last start: end - len(sep)
        sec
        sbc m0
        bcc @rest
        sta f:ss_st
@f:     lda f:ss_st
        jsr ss_at
        bcs @hit
        lda f:ss_st
        beq @rest
        dec a
        sta f:ss_st
        bra @f
@hit:   lda f:ss_st             ; self[at + len(sep) : end]
        clc
        adc m0
        tax
        lda f:ss_en
        tay
        jsr ss_add
        lda f:ss_st
        sta f:ss_en
        lda f:ss_n
        dec a
        sta f:ss_n
        bra @l
@rest:  jsr ss_self             ; the first piece: self[0 : end]
        ldx #$0000
        lda f:ss_en
        tay
        jsr ss_add
        jmp ss_rdone

; str.join(iterable): its items (strs only) with self between them.
; classify-at-entry: the items are taken into a list first.
sx_join:
        jsl mt_one_l
        lda #1
        jsr fc_arg
        lda #e_joiniter & $FFFF ; (not iterable: "can only join an iterable")
        sta f:it_msg
        jsl ts_iter_m_l
        lda #0                  ; the items, in a list, held
        jsl ls_new_l
        jsr fc_hold
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        lda #1
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsl ls_extend_l
        lda p1                  ; t2 = the list; each a str? the total
        sta t2
        lda p1+2
        sta t2+2
        jsr ss_self
        lda #$0000
        sta f:ss_n              ; the length
        sta f:ss_st             ; the item
@chk:   lda t2
        sta t0
        lda t2+2
        sta t0+2
        jsl ts_type_l
        jsl sq_cells_l
        cmp f:ss_st
        beq @sum
        bcc @sum
        lda f:ss_st
        asl a
        asl a
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        jsr fc_str_t0
        bcs @ok
        lda f:ss_st
        sta err_n
        lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        ldx #e_joinitem & $FFFF
        jml ts_raise_l
@ok:    ldy #4
        lda [t0],y
        clc
        adc f:ss_n
        bcs @big
        sta f:ss_n
        lda f:ss_st
        beq @nsep
        lda f:ss_n              ; and a separator before it
        clc
        adc m1
        bcs @big
        sta f:ss_n
@nsep:  lda f:ss_st
        inc a
        sta f:ss_st
        jsr ss_self
        bra @chk
@big:   lda #$FFFF
        sta f:ss_n
@sum:   lda f:ss_n
        jsl str_new_l             ; (MemoryError past the limit)
        lda #$0000
        sta f:ss_st             ; the item
        sta f:ss_en             ; where it goes
@put:   lda t2
        sta t0
        lda t2+2
        sta t0+2
        jsl ts_type_l
        jsl sq_cells_l
        cmp f:ss_st
        beq @done
        bcc @done
        lda f:ss_st
        beq @item
        lda [bi_args]           ; the separator: self
        sta p1
        ldy #2
        lda [bi_args],y
        sta p1+2
        lda f:ss_en
        pha
        jsl str_put_l
        jsr ss_self
        pla
        clc
        adc m1
        sta f:ss_en
        lda t2
        sta t0
        lda t2+2
        sta t0+2
        jsl ts_type_l
        jsl sq_cells_l
@item:  lda f:ss_st
        asl a
        asl a
        tay
        lda [p2],y
        sta p1
        iny
        iny
        lda [p2],y
        sta p1+2
        ldy #4
        lda [p1],y
        pha
        lda f:ss_en
        jsl str_put_l
        pla
        clc
        adc f:ss_en
        sta f:ss_en
        lda f:ss_st
        inc a
        sta f:ss_st
        brl @put
@done:  jsr fc_p0_r0
        jsr fc_drop
        rts

; str.replace(old, new[, count])
sx_replace:
        lda bi_argc
        cmp #3
        bcs @two
        dec a
        sta err_n
        ldx #e_replace2 & $FFFF
        jml ts_raise_l
@two:   cmp #5
        bcc @n
        dec a
        sta err_n
        ldx #e_replace3 & $FFFF
        jml ts_raise_l
@n:     lda #1
        ldx #e_rarg & $FFFF
        jsr ss_str
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #2
        ldx #e_rarg & $FFFF
        jsr ss_str
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        lda #$FFFF              ; count (-1: all)
        sta f:ss_n
        lda bi_argc
        cmp #4
        bcc @go
        lda #3
        jsr fc_arg
        jsl bi_int_l
        lda m0+2
        bmi @go
        bne @go
        lda m0
        cmp #$FFFF
        beq @go
        sta f:ss_n
@go:    jsr ss_self             ; p1 = self's characters, m1 = its length
        jsr ss_sub              ; p2 = old's, m0 = its length
        lda #$0000              ; pass 1: ss_en = the hits (up to count)
        sta f:ss_st
        sta f:ss_en
        lda m0
        bne @c
        lda m1                  ; an empty old: before each character
        inc a                   ; and at the end
        cmp f:ss_n
        bcc @e1
        lda f:ss_n
@e1:    sta f:ss_en
        bra @size
@c:     lda f:ss_en
        cmp f:ss_n
        beq @size
        jsr ss_poll
        lda f:ss_st
        jsr ss_at
        bcs @hit
        lda f:ss_st
        clc
        adc m0
        bcs @size
        cmp m1
        bcs @size
        lda f:ss_st
        inc a
        sta f:ss_st
        bra @c
@hit:   lda f:ss_en
        inc a
        sta f:ss_en
        lda f:ss_st
        clc
        adc m0
        sta f:ss_st
        bra @c
@size:  lda f:ss_en             ; none: self
        bne @some
        jmp ss_selfr
@some:  lda #2                  ; ss_n = len(new)
        jsr fc_arg
        ldy #4
        lda [t0],y
        sta f:ss_n
        lda m1                  ; the length: len - hits * len(old)
        pha                     ; + hits * len(new)
        lda m0
        pha
        lda f:ss_en
        sta m0
        stz m0+2
        stz m1+2
        lda 1,s
        sta m1
        jsl umul32_l
        lda 3,s
        sec
        sbc mp
        pha                     ; (1,s: what is left of self)
        lda f:ss_n
        sta m1
        jsl umul32_l
        pla
        clc
        adc mp
        sta mp
        lda mp+2
        adc #0
        bne @bigx
        lda mp
        cmp #STR_MAX+1
        bcc @fits
@bigx:  ldx #e_memory & $FFFF
        jml ts_raise_l
@fits:  jsl str_new_l
        jsr fc_p0_r0               ; r0: the result
        pla
        sta m0
        pla
        sta m1
        lda p0                  ; t2: where the next character goes
        clc
        adc #6
        sta t2
        lda p0+2
        sta t2+2
        lda #2                  ; t0: new's characters
        jsr fc_arg
        lda t0
        clc
        adc #6
        sta t0
        jsr ss_self
        lda #1
        jsr fc_arg
        lda t0                  ; (mt_arg took t0: new's again after)
        sta t1
        lda t0+2
        sta t1+2
        jsr ss_sub
        lda #2
        jsr fc_arg
        lda t0
        clc
        adc #6
        sta t0
        lda #$0000              ; pass 2: copy, from ss_st
        sta f:ss_st
@p:     lda f:ss_en
        beq @tail
        lda m0
        bne @find
        jsr ss_poll
        jsr @new                ; an empty old: new, then a character
        lda f:ss_en
        dec a
        sta f:ss_en
        lda f:ss_st
        cmp m1
        beq @p
        jsr @one
        bra @p
@find:  jsr ss_poll
        lda f:ss_st
        jsr ss_at
        bcs @h
        jsr @one
        bra @p
@h:     jsr @new
        lda f:ss_st
        clc
        adc m0
        sta f:ss_st
        lda f:ss_en
        dec a
        sta f:ss_en
        bra @p
@tail:  lda f:ss_st             ; the rest of self
        cmp m1
        beq @x
        jsr @one
        bra @tail
@x:     rts
@one:   lda f:ss_st             ; self[ss_st] to t2, both on one
        tay
        inc a
        sta f:ss_st
        M8
        lda [p1],y
        sta [t2]
        M16
        inc t2
        rts
@new:   ldy #$0000              ; new to t2, t2 past it
@nl:    tya
        cmp f:ss_n
        beq @nx
        M8
        lda [t0],y
        sta [t2],y
        M16
        iny
        bra @nl
@nx:    tya
        clc
        adc t2
        sta t2
        rts

; Ctrl-C, every 256 calls (a long native loop).
; Entry A16 I16; exit A16 I16. A, X, Y, t3 clobbered.
ss_poll:
        lda f:ss_pc
        inc a
        sta f:ss_pc
        and #$00FF
        bne @x
        jsl vm_poll_l
        rts
@x:     rts

; str.partition(sep) / rpartition: (before, sep, after) at the first /
; last sep; not there: (self, '', '') / ('', '', self).
sx_partition:
        lda #0
        bra ss_part
sx_rpartition:
        lda #1
ss_part:
        pha
        jsl mt_one_l
        lda #1
        ldx #e_mustbe & $FFFF
        jsr ss_str
        ldy #4
        lda [t0],y
        bne @ok
        ldx #e_emptysep & $FFFF
        jml ts_raise_l
@ok:    lda #2                  ; (find wants the range: the whole str)
        sta bi_argc
        lda 1,s
        bne @r
        jsr sx_search
        bra @got
@r:     jsr sx_rsearch
@got:   php                     ; the tuple, held (its items None until
        lda #3                  ; they are filled in)
        jsl tp_new_l
        ldy #8
@none:  lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        cpy #20
        bne @none
        jsr fc_hold
        plp
        bcs @found
        jsr ss_empty            ; not there
        lda 1,s
        bne @rnot
        lda #4                  ; (self, '', '')
        jsr ss_tput
        lda #8
        jsr ss_tput
        lda #0
        jsr ss_tself
        bra @done
@rnot:  lda #0                  ; ('', '', self)
        jsr ss_tput
        lda #4
        jsr ss_tput
        lda #8
        jsr ss_tself
        bra @done
@found: lda m0                  ; where; before: self[:where]
        pha
        tay
        ldx #$0000
        jsr ss_piece
        lda #0
        jsr ss_tput
        lda #1                  ; sep: the argument
        jsr fc_arg
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda #4
        jsr ss_tput
        jsr ss_self             ; after: self[where + len(sep):]
        lda #1
        jsr fc_arg
        ldy #4
        lda [t0],y
        clc
        adc 1,s
        tax
        lda m1
        stx m0
        sec
        sbc m0
        jsr ss_piece
        lda #8
        jsr ss_tput
        pla
@done:  pla
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta r0
        lda f:gc_tmp-2,x
        sta r0+2
        jsr fc_drop
        rts

; r0 = a new empty str.
ss_empty:
        lda #0
        jsl str_new_l
        jsr fc_p0_r0
        rts

; The held tuple's item at +8+A = r0 / = self.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ss_tself:
        pha
        lda [bi_args]
        sta r0
        ldy #2
        lda [bi_args],y
        sta r0+2
        pla
ss_tput:
        clc
        adc #8
        tay
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p2
        lda f:gc_tmp-2,x
        sta p2+2
        lda r0
        sta [p2],y
        iny
        iny
        lda r0+2
        sta [p2],y
        rts

; str.splitlines([keepends]): split at \n, \r, \r\n, \v, \f, \x1c-\x1e.
sx_splitlines:
        lda bi_argc
        cmp #3
        bcc @n
        dec a
        sta err_n
        ldx #e_slargs & $FFFF
        jml ts_raise_l
@n:     lda #$0000              ; ss_n: keep the ends?
        sta f:ss_n
        lda bi_argc
        cmp #2
        bcc @go
        lda #1
        jsr fc_arg
        jsl ts_truth_l
        beq @go
        lda #$0001
        sta f:ss_n
@go:    lda #0
        jsl ls_new_l
        jsr fc_hold
        jsr ss_self
        ldx #$0000              ; X: the line's start
        txy
@l:     cpy m1
        beq @last
        lda [p1],y
        and #$00FF
        jsr ss_isbreak
        bcs @brk
        iny
        bra @l
@brk:   phy                     ; 3,s (below): the break
        iny
        cmp #13                 ; \r\n is one break
        bne @one
        cpy m1
        beq @one
        lda [p1],y
        and #$00FF
        cmp #10
        bne @one
        iny
@one:   phy                     ; 1,s: past it, where the next starts
        lda f:ss_n              ; the line ends at the break, or past it
        bne @keep               ; when the ends are kept
        lda 3,s
        tay
@keep:  jsr ss_add
        jsr ss_self             ; (clobbers Y)
        pla
        tax
        tay
        pla
        bra @l
@last:  txa                     ; a last line without a break
        cmp m1
        beq @done
        jsr ss_add
@done:  lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta r0
        lda f:gc_tmp-2,x
        sta r0+2
        jsr fc_drop
        rts

; Carry set when A breaks a line (splitlines).
; Entry A16 I16; exit A16 I16, A kept.
ss_isbreak:
        cmp #10
        bcc @no
        cmp #14
        bcc @yes
        cmp #28
        bcc @no
        cmp #31
        bcc @yes
@no:    clc
        rts
@yes:   sec
        rts

; ---- padding ---------------------------------------------------------------------

; str.zfill(width)
sx_zfill:
        jsl mt_one_l
        lda #1
        jsr fc_arg
        jsl bi_int_l
        jsr ss_self
        jsr ss_width            ; A = the padding (0: self)
        bne @pad
        jmp ss_selfr
@pad:   pha
        clc
        adc m1
        jsl str_new_l
        jsr ss_self
        pla
        sta m0                  ; zeros to add
        ldy #$0000              ; Y: where the next goes
        ldx #$0000              ; X: the next of self
        lda m1                  ; a sign first stays first
        beq @z
        lda [p1]
        and #$00FF
        cmp #'+'
        beq @sign
        cmp #'-'
        bne @z
@sign:  jsr ss_putc
        inx
@z:     lda m0
        beq @rl
        dec m0
        lda #'0'
        jsr ss_putc
        bra @z
@rl:    cpx m1                  ; the rest of self
        beq @x
        phy
        txy
        lda [p1],y
        ply
        jsr ss_putc
        inx
        bra @rl
@x:     jsr fc_p0_r0
        rts

; The character A at Y of the new str p0; Y on one.
; Entry A16 I16; exit A16 I16. A clobbered.
ss_putc:
        phy
        iny
        iny
        iny
        iny
        iny
        iny
        M8
        sta [p0],y
        M16
        ply
        iny
        rts

; r0 = self.
ss_selfr:
        lda [bi_args]
        sta r0
        ldy #2
        lda [bi_args],y
        sta r0+2
        rts

; A = width m0 (32-bit) less the length m1, or 0 when not more; Z set
; for 0. MemoryError past a str's limit.
; Entry A16 I16; exit A16 I16.
ss_width:
        lda m0+2
        bmi @zero
        bne @big
        lda m0
        sec
        sbc m1
        bcc @zero
        beq @zero
        cmp #STR_MAX
        bcs @big
        rts
@zero:  lda #$0000
        rts
@big:   ldx #e_memory & $FFFF
        jml ts_raise_l

; str.ljust(width[, fillchar]) / rjust / center
sx_ljust:
        lda #0
        bra ss_just
sx_rjust:
        lda #1
        bra ss_just
sx_center:
        lda #2
ss_just:
        pha                     ; 1,s: 0 left, 1 right, 2 center
        ldx #1
        ldy #2
        jsl mt_range_l
        lda #' '                ; the fill character
        sta f:ss_n
        lda bi_argc
        cmp #3
        bcc @w
        lda #2
        jsr fc_arg
        jsr fc_str_t0
        bcs @s
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #e_fillchr & $FFFF
        jml ts_raise_l
@s:     ldy #4
        lda [t0],y
        cmp #1
        beq @c1
        ldx #e_fill1 & $FFFF
        jml ts_raise_l
@c1:    ldy #6
        lda [t0],y
        and #$00FF
        sta f:ss_n
@w:     lda #1
        jsr fc_arg
        jsl bi_int_l
        jsr ss_self
        jsr ss_width
        bne @pad
        pla
        jmp ss_selfr
@pad:   sta f:ss_en             ; the padding in all
        lda 1,s                 ; left = 0 / all / center's split
        beq @left0
        cmp #1
        beq @lall
        lda f:ss_en             ; CPython: left = marg/2 + (marg & width & 1)
        and m0
        and #1
        sta mp
        lda f:ss_en
        lsr a
        clc
        adc mp
        bra @lset
@left0: lda #$0000
        bra @lset
@lall:  lda f:ss_en
@lset:  sta f:ss_st
        lda f:ss_en
        clc
        adc m1
        jsl str_new_l
        jsr ss_self
        ldy #$0000              ; left fill, self, the right fill
        lda f:ss_st
        tax
        jsr @fill
        ldx #$0000
@cp:    cpx m1
        beq @rf
        phy
        txy
        lda [p1],y
        ply
        jsr @put
        inx
        bra @cp
@rf:    lda f:ss_en
        sec
        sbc f:ss_st
        tax
        jsr @fill
        pla
        jsr fc_p0_r0
        rts
@fill:  cpx #$0000
        beq @fx
        lda f:ss_n
        jsr @put
        dex
        bra @fill
@fx:    rts
@put:   phy                     ; the character A at Y, Y on one
        iny
        iny
        iny
        iny
        iny
        iny
        M8
        sta [p0],y
        M16
        ply
        iny
        rts

