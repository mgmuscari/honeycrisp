; =====================================================================
; The builtins over iterables: sorted, reversed, enumerate, zip, min,
; max, sum, any, all; and the iterators the middle four make.
;
; enumerate and zip step other iterators. They decide at construction
; whether they step natively (it_native): one inner iterator that does
; not makes the whole one not, so ls_extend's "always or never" holds for
; them too (mailbox #11b). In T1 every iterator steps natively.
;
; A loop here over an iterable is restartable when the builtin made the
; iterator itself (it only reads, or builds a new object), and
; classify-at-entry when it was given one: bi_rs notes which.
; =====================================================================

; ---- helpers -----------------------------------------------------------------

; Note in the restart record that builtin A, about to iterate t0, can be
; run again from the start: only when t0 is a builtin container that
; iterates afresh each time (rs_rerun). Anything else (an iterator, and
; whatever later tiers add) is rs_clear, so a frame needed there is a
; loud SystemError rather than a rerun that has lost items.
; Entry A16 I16; exit A16 I16. A, X, p2 clobbered.
bi_rs:  pha
        jsr ts_type
        cmp #TY_N
        bcs @no
        tax
        lda rs_rerun,x
        and #$00FF
        bne @yes
@no:    pla
        jmp rs_clear
@yes:   pla
; ... can (A: the builtin).
bi_rs_set:
        clc
        adc #RS_CALL
        ldx #2
        jmp rs_set
; Per heap type: 1 when iterating it starts afresh each time (str, range,
; list, tuple, dict, set, frozenset, a dict's view).
rs_rerun:
        .byte 0, 1, 0, 0, 0, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 0, 1, 0, 0
        .assert * - rs_rerun = TY_N, "a heap type without its rerun flag"
        .assert TY_STR = 1, "rs_rerun's order"
        .assert TY_RANGE = 5, "rs_rerun's order"
        .assert TY_LIST = 7, "rs_rerun's order"
        .assert TY_TUPLE = 9, "rs_rerun's order"
        .assert TY_DICT = 11, "rs_rerun's order"
        .assert TY_FROZENSET = 13, "rs_rerun's order"
        .assert TY_VIEW = 16, "rs_rerun's order"

; r0 = an iterator over t0, held (p0).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
it_hold:
        jsr ts_iter
        jmp p0_hold

; t0 = hold A back from the newest (0: the newest) / hold A = r0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
hd_t0:  jsr hd_x
        lda f:gc_tmp,x
        sta t0
        lda f:gc_tmp+2,x
        sta t0+2
        rts
hd_set: jsr hd_x
        lda r0
        sta f:gc_tmp,x
        lda r0+2
        sta f:gc_tmp+2,x
        rts
; X = the gc_tmp offset of hold A back from the newest.
hd_x:   asl a
        asl a
        eor #$FFFF
        sec
        adc f:gc_tmpn
        sec
        sbc #4
        tax
        rts

; The next item of the iterator in hold A back (vm_poll first: these
; loops can run long): carry set and r0 = it; carry clear when there
; are no more. A Python frame needed (none in T1) leaves through
; ts_frame_needed.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
hd_next:
        pha
        jsr vm_poll
        pla
        jsr hd_t0
        jsr ts_next
        bcs @x
        tax
        bne @frame
        clc
@x:     rts
@frame: jmp ts_frame_needed

; Carry set when the iterator t0 steps natively, by its kind (it_natv):
; every T1 kind does; an enumerate or zip when its inner iterators all
; do (its d cell 0).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
it_native:
        ldy #4
        lda [t0],y
        tax
        lda it_natv,x
        and #$00FF
        beq @no
        cmp #IN_D
        bne @yes
        ldy #20
        lda [t0],y
        beq @yes
@no:    clc
        rts
@yes:   sec
        rts
IN_D       = 2              ; it_natv: as its d cell says
; Per iterator kind: 1 native, 0 not, IN_D by the d cell (enumerate, zip).
it_natv:
        .byte 1, 1, 1, 1, 1, 1, 1, 1, IN_D, IN_D, 1, 1, 1, 1, 1, 0
        .assert * - it_natv = IT_N, "an iterator kind without its native flag"
        .assert IT_ENUM = 8, "it_natv's order"
        .assert IT_ZIP = 9, "it_natv's order"

; The iterator p0 (just made, of kind enumerate or zip) does not step
; natively when the iterator t0 does not: d = 1.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
it_inherit:
        jsr it_native
        bcs @x
        lda #$0001
        ldy #20
        sta [p0],y
@x:     rts

; TypeError unless there is exactly one argument: "any() takes exactly
; one argument (2 given)".
; Entry A16 I16; exit A16 I16. A, X clobbered.
bi_one: lda bi_argc
        cmp #1
        bne @err
        rts
@err:   sta err_n
        ldx #e_bione & $FFFF
        jmp ts_raise

; TypeError when there are more than A arguments, keywords included:
; "sum() takes at most 2 arguments (3 given)".
; Entry A16 I16; exit A16 I16. A, X clobbered.
bi_atmost:
        sta err_b
        stz err_b+2
        lda bi_argc
        clc
        adc f:bi_kwc
        cmp err_b
        beq @x
        bcc @x
        sta err_n
        ldx #e_atmostn & $FFFF
        jmp ts_raise
@x:     rts

; ---- sorted ------------------------------------------------------------------

; sorted(iterable, /, *, key=None, reverse=False): a new list of its
; items, sorted as list.sort sorts. restartable unless given an iterator
; (bi_rs): the list is new, and the sort writes it back at the end.
bi_sorted:
        ldx #1
        ldy #1
        jsr bi_nargs
        jsr bi_arg0
        lda #BI_SORTED
        jsr bi_rs
        jsr bi_listof           ; the list, held
        jsr srt_kw              ; (CPython takes the items first)
        pha
        lda f:bi_keyf
        beq @nat
        lda #0                  ; key=: prelude.s's <sorted>, on the list
        jsr hd_t0
        pla
        ldx #PL_SORTED
        jsr srt_tail
        jmp gc_drop
@nat:   lda #0
        jsr hd_t0
        pla
        jsr srt_list
        jsr st_newest
        jmp gc_drop

; p0 = r0 = a new list of the items of t0, held. classify-at-entry
; (ls_extend).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_listof:
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr ls_new
        jsr gc_hold
        jsr p0_p1
        jsr ls_extend
        jsr st_newest
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        rts
; p1 = p0.
p0_p1:
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        rts

; ---- reversed ----------------------------------------------------------------

; reversed(seq): a list's list_reverseiterator, a tuple's or str's
; reversed object, a range's range_iterator running backwards, a dict's
; or a dict view's reverse iterator. TypeError for anything else (a set,
; an iterator): "'set' object is not reversible".
bi_reversed:
        ldx #1
        ldy #1
        jsr bi_nargs
        jsr bi_arg0
        jsr ts_type
        ldx #IT_REVLIST
        cmp #TY_LIST
        beq @seq
        ldx #IT_REVSEQ
        cmp #TY_TUPLE
        beq @seq
        cmp #TY_STR
        beq @str
        cmp #TY_RANGE
        bne @nrg
        jmp rg_reversed
@nrg:   cmp #TY_DICT
        beq @dict
        cmp #TY_VIEW
        beq @view
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #e_notrev & $FFFF
        jmp ts_raise
@str:   ldy #4                  ; a str: its length
        lda [t0],y
        bra @len
@seq:   phx
        jsr sq_cells
        plx
@len:   phx                     ; b = the length: the items left
        pha
        lda 3,s
        jsr it_new
        pla
        sec
        rol a
        ldy #12
        sta [p0],y
        pla
        jmp it_seta
@view:  jsr vw_kind             ; (t3 = its dict)
        clc
        adc #IT_RDICT
        tax
        lda t3
        sta t0
        lda t3+2
        sta t0+2
        bra @rd
@dict:  ldx #IT_RDICT
@rd:    txa                     ; a = the dict, b = its entries (the next
        jsr it_new              ; index + 1), c = its size then
        ldy #6
        lda [t0],y
        sec
        rol a
        ldy #12
        sta [p0],y
        ldy #4
        lda [t0],y
        sec
        rol a
        ldy #16
        sta [p0],y
; a = t0, r0 = the iterator p0.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
it_seta:
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        jmp p0_r0

; reversed(range): a range_iterator from the last value down by the
; step, to start - step (as CPython's range_reverse; a stop past 31 bits
; is an OverflowError, as every int result is).
; Entry A16 I16 (p2 = t0 = the range); exit A16 I16.
rg_reversed:
        jsr rg_len              ; m0 = its length
        lda m0
        ora m0+2
        bne @some
        lda #IT_RANGE           ; empty: 0 to 0
        jsr it_new
        lda #$0001
        ldy #8
        sta [p0],y
        ldy #12
        sta [p0],y
        lda #$0003
        ldy #16
        sta [p0],y
        jmp p0_r0
@some:  lda m0                  ; m0 = length - 1
        sec
        sbc #1
        sta m0
        lda m0+2
        sbc #0
        sta m0+2
        ldy #12                 ; m1 = |step|
        lda [t0],y
        sta t1
        ldy #14
        lda [t0],y
        sta t1+2
        jsr int_untag1
        lda m1+2
        pha                     ; 1,s: the step's sign
        bpl @pos
        jsr rg_neg1
@pos:   jsr umul32              ; mp = (length - 1) * |step|
        pla
        bpl @add
        lda #$0000              ; (a negative step: subtract)
        sec
        sbc mp
        sta mp
        lda #$0000
        sbc mp+2
        sta mp+2
@add:   ldy #4                  ; m0 = start + that: the last value
        lda [t0],y
        sta t1
        ldy #6
        lda [t0],y
        sta t1+2
        jsr int_untag1
        lda m1
        clc
        adc mp
        sta m0
        lda m1+2
        adc mp+2
        sta m0+2
        lda #IT_RANGE
        jsr it_new
        jsr gc_hold
        jsr int_tag             ; a = the last value
        ldy #8
        jsr rg_put
        ldy #12                 ; c = -step
        lda [t0],y
        sta t1
        ldy #14
        lda [t0],y
        sta t1+2
        jsr int_untag1
        jsr rg_neg1
        lda m1
        sta m0
        lda m1+2
        sta m0+2
        jsr int_tag
        ldy #16
        jsr rg_put
        ldy #4                  ; b = start - step
        lda [t0],y
        sta t1
        ldy #6
        lda [t0],y
        sta t1+2
        jsr int_untag1
        lda m1
        sta m0
        lda m1+2
        sta m0+2
        ldy #12
        lda [t0],y
        sta t1
        ldy #14
        lda [t0],y
        sta t1+2
        jsr int_untag1
        lda m0
        sec
        sbc m1
        sta m0
        lda m0+2
        sbc m1+2
        sta m0+2
        jsr int_tag
        ldy #12
        jsr rg_put
        jsr st_newest
        jmp gc_drop
; m1 = -m1.
rg_neg1:
        lda #$0000
        sec
        sbc m1
        sta m1
        lda #$0000
        sbc m1+2
        sta m1+2
        rts
; The newest hold's cell at Y = r0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
rg_put: lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p0
        lda f:gc_tmp-2,x
        sta p0+2
        lda r0
        sta [p0],y
        iny
        iny
        lda r0+2
        sta [p0],y
        rts

; reversed list: b = the next index + 1, while that index is below the
; list's length (CPython's listreviter: a list that shrank ends it).
nx_revlist:
        jsr it_index
        beq nx_rvfin
        dec a
        sta t1
        jsr it_seq
        lda [p2]
        and #$00FF
        jsr sq_cells
        cmp t1
        beq nx_rvfin
        bcc nx_rvfin
        lda t1
        asl a
        asl a
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
; b = t1 (the index just given), carry set.
nx_rvback:
        lda t1
        sec
        rol a
        ldy #12
        sta [t0],y
        sec
        rts
; finished: a = 0, b = 0.
nx_rvfin:
        jsr it_finish
        ldy #12
        lda #$0001
        sta [t0],y
        jmp nx_done

; reversed tuple or str: as nx_revlist (they do not change).
nx_revseq:
        jsr it_index
        beq nx_rvfin
        jsr it_seq
        lda [p2]
        and #$00FF
        cmp #TY_STR
        beq @str
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        jmp nx_revlist
@str:   lda t0
        sta p2
        lda t0+2
        sta p2+2
        jsr it_index
        dec a
        sta t1
        jsr it_seq
        lda t1
        clc
        adc #6
        tay
        lda [p2],y
        jsr str_char
        bra nx_rvback

; reversed dict: b = the next index + 1, down over the live entries;
; the size check as the forward one (ht_itcheck), but no "keys
; changed" count (CPython's dictreviter has none either).
nx_rdict:
        jsr ht_itcheck
        bcs @done
@l:     jsr it_index
        beq @fin
        dec a
        sta t1
        sec                     ; b = it
        rol a
        ldy #12
        sta [t0],y
        ldy #10
        lda [t3],y
        beq @fin
        ldy #6                  ; (past its entries now: none there)
        lda t1
        cmp [t3],y
        bcs @dead
        jsr ht_ptrs
        lda t1
        jsr ent_off
        clc
        adc #4
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        ora r0
        bne @live
@dead:  lda t0                  ; deleted: the one before
        sta p2
        lda t0+2
        sta p2+2
        bra @l
@live:  jsr dt_yield
        jsr ht_itdone
        sec
        rts
@fin:   jsr it_finish
@done:  jsr ht_itdone
        jmp nx_done

; ---- enumerate ---------------------------------------------------------------

; enumerate(iterable, start=0): a = its iterator, b = the count, d = 1
; when it does not step natively.
bi_enumerate:
        lda #2
        jsr bi_atmost
        jsr en_kw
        lda bi_argc
        bne @arg
        ldx #e_enumarg & $FFFF
        jmp ts_raise
@arg:   lda #$0001              ; the start: 0, or the second argument,
        sta t2                  ; or start=
        stz t2+2
        lda bi_argc
        cmp #2
        bcc @kw
        lda #1
        jsr mt_arg
        bra @st
@kw:    lda #MT_FIRST+J_START
        jsr kw_get
        bcc @go
@st:    jsr bi_int              ; (a bool counts)
        jsr int_tag
        lda r0
        sta t2
        lda r0+2
        sta t2+2
@go:    lda t2+2
        pha
        lda t2
        pha
        jsr bi_arg0
        jsr it_hold
        lda #IT_ENUM
        jsr it_new
        pla
        ldy #12
        sta [p0],y
        pla
        ldy #14
        sta [p0],y
        jsr st_newest           ; t0 = the inner one
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr it_inherit
        jsr it_seta
        jmp gc_drop

; enumerate's keywords: start= only, else CPython's "'x' is an invalid
; keyword argument for enumerate()".
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
en_kw:  lda f:bi_kwt
        sta p2
        lda f:bi_kwt+2
        sta p2+2
        ldy #8
        lda f:bi_kwc
        tax
@l:     dex
        bmi @x
        lda [p2],y
        lsr a
        lsr a
        cmp #MT_FIRST+J_START
        bne @bad
        iny
        iny
        iny
        iny
        bra @l
@bad:   sta err_n
        ldx #e_enumkw & $FFFF
        jmp ts_raise
@x:     rts

; enumerate: (count, item) for each item of a.
nx_enum:
        ldy #20
        lda [p2],y
        beq @nat
        clc                     ; (A <> 0: a frame is needed)
        rts
@nat:   lda t0+2                ; (t0 kept)
        pha
        lda t0
        pha
        ldy #8
        lda [p2],y
        tax
        ldy #10
        lda [p2],y
        sta t0+2
        stx t0
        jsr ts_next
        ply
        sty t0
        ply
        sty t0+2
        bcs @item
        ora #$0000              ; (A: 0, or a frame is needed; Z by A)
        rts
@item:  lda r0                  ; the item, held while the tuple is made
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold
        lda #2
        jsr tp_new
        ldy #12                 ; (count, item)
        lda [t0],y
        ldy #8
        sta [p0],y
        ldy #14
        lda [t0],y
        ldy #10
        sta [p0],y
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        ldy #12
        sta [p0],y
        lda f:gc_tmp-2,x
        ldy #14
        sta [p0],y
        jsr gc_drop
        ldy #12                 ; the count goes up
        lda [t0],y
        clc
        adc #2
        sta [t0],y
        ldy #14
        lda [t0],y
        adc #0
        bvs @ovf
        sta [t0],y
        jsr p0_r0
        sec
        rts
@ovf:   ldx #e_overflow & $FFFF
        jmp ts_raise

; ---- zip ---------------------------------------------------------------------

; zip(*iterables, strict=False): a = a tuple of their iterators, b =
; strict (a bool), d = 1 when one of them does not step natively.
bi_zip:
        lda f:bi_kwc
        cmp #2
        bcc @kw
        sta err_n
        ldx #e_zipkw & $FFFF
        jmp ts_raise
@kw:    ldx #kw_zip & $FFFF
        jsr kw_only
        lda #C_FALSE
        sta t2
        lda #MT_FIRST+J_STRICT
        jsr kw_get
        bcc @nos
        jsr ts_truth
        beq @nos
        lda #C_TRUE
        sta t2
@nos:   lda t2
        pha                     ; 3,s: strict
        lda bi_argc
        jsr tp_new              ; the iterators: None until made
        ldy #8
@z:     tya
        lsr a
        lsr a
        dec a
        dec a
        cmp bi_argc
        beq @made
        lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        bra @z
@made:  jsr gc_hold
        lda #$0000
        pha                     ; 1,s: the next argument
@a:     lda 1,s
        cmp bi_argc
        beq @all
        jsr mt_arg
        jsr ts_iter
        lda #0
        jsr hd_t0
        lda 1,s
        asl a
        asl a
        adc #8
        tay
        lda r0
        sta [t0],y
        iny
        iny
        lda r0+2
        sta [t0],y
        lda 1,s
        inc a
        sta 1,s
        bra @a
@all:   pla
        lda #IT_ZIP
        jsr it_new
        pla                     ; b = strict
        ldy #12
        sta [p0],y
        lda #0                  ; d: from each
        jsr hd_t0
        ldy #4
        lda [t0],y
        asl a
        asl a
        adc #8
        pha
        ldy #8
@n:     tya
        cmp 1,s
        beq @done
        phy
        lda [t0],y              ; (t0: the tuple; the inner one in t1)
        sta t1
        iny
        iny
        lda [t0],y
        sta t1+2
        lda t0+2
        pha
        lda t0
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr it_inherit
        pla
        sta t0
        pla
        sta t0+2
        ply
        iny
        iny
        iny
        iny
        bra @n
@done:  pla
        jsr it_seta             ; a = the tuple (t0)
        jmp gc_drop

kw_zip: .word MT_FIRST+J_STRICT, 0

; zip: a tuple of the next item of each, made first and filled in; when
; one has no more, none (strict: CPython's errors for unequal lengths).
nx_zip: ldy #20
        lda [p2],y
        beq @nat
        clc
        rts                     ; (A <> 0: a frame is needed)
@nat:   jsr it_seq              ; the iterators
        ldy #4
        lda [p2],y
        bne @some
        jmp nx_done
@some:  pha                     ; 5,s: how many
        lda t0+2
        pha
        lda t0
        pha                     ; 1,s: the zip (t0 kept)
        lda 5,s
        jsr tp_new
        ldy #8
@z:     tya
        lsr a
        lsr a
        dec a
        dec a
        cmp 5,s
        beq @held
        lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        bra @z
@held:  jsr gc_hold
        lda #$0000
        pha                     ; 1,s: i (3,s the zip, 7,s how many)
@l:     lda 1,s
        cmp 7,s
        beq @out
        jsr zp_iter             ; t0 = iterator i
        jsr ts_next
        bcc @end
        lda #0                  ; the result's cell i = it
        jsr hd_t0
        lda 1,s
        asl a
        asl a
        adc #8
        tay
        lda r0
        sta [t0],y
        iny
        iny
        lda r0+2
        sta [t0],y
        lda 1,s
        inc a
        sta 1,s
        bra @l
@out:   pla
        jsr st_newest
        jsr gc_drop
        pla
        sta t0
        pla
        sta t0+2
        pla
        sec
        rts
@end:   tax
        beq @no
        jmp ts_frame_needed
@no:    jsr zp_strict
        jsr gc_drop
        pla
        pla
        sta t0
        pla
        sta t0+2
        pla
        jmp nx_done

; t0 = iterator i (3,s) of the zip at 5,s.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
zp_iter:
        lda 5,s
        sta p2
        lda 7,s
        sta p2+2
        jsr it_seq
        lda 3,s
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        rts

; Iterator 3,s (i) of the zip at 5,s (how many: 9,s) has no more. Strict: i > 0 is
; "zip() argument i+1 is shorter than argument(s) ..."; i = 0 asks each
; of the others for one more, "... is longer than ..." if it has one.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
zp_strict:
        lda 5,s
        sta p2
        lda 7,s
        sta p2+2
        ldy #12
        lda [p2],y
        cmp #C_TRUE
        bne @x
        lda 3,s
        beq @first
        sta err_b
        inc a
        sta err_n
        ldx #e_zshort & $FFFF
        lda err_b
        cmp #1
        beq @raise
        ldx #e_zshorts & $FFFF
@raise: stz err_b+2
        jmp ts_raise
@first: lda #1
        sta 3,s
@o:     lda 3,s
        cmp 9,s
        beq @x
        lda 7,s                 ; (zp_iter's frame: i, the zip, copied)
        pha
        lda 7,s
        pha
        lda 7,s
        pha
        jsr zp_iter
        pla
        pla
        pla
        jsr ts_next
        bcs @long
        tax
        beq @next
        jmp ts_frame_needed
@next:  lda 3,s
        inc a
        sta 3,s
        bra @o
@long:  lda 3,s
        sta err_b
        inc a
        sta err_n
        ldx #e_zlong & $FFFF
        lda err_b
        cmp #1
        beq @raise
        ldx #e_zlongs & $FFFF
        bra @raise
@x:     rts

; ---- min and max -------------------------------------------------------------

; min(iterable, *[, default=obj, key=None]) / min(a, b, *args[, key]):
; the first smallest (max: the first largest), by val < best (max: >),
; as CPython's min_max.
bi_min:
        lda #B_LT
        bra mm_go
bi_max:
        lda #B_GT
mm_go:  pha                     ; 3,s: the comparison
        lda f:gc_tmpn
        pha                     ; 1,s: the holds at entry
        ldx #1
        ldy #$7FFF
        jsr bi_nargs
        lda f:bi_kwc
        cmp #3
        bcc @kwn
        sta err_n
        ldx #e_mmkw & $FFFF
        jmp ts_raise
@kwn:   ldx #kw_mm & $FFFF
        jsr kw_only
        jsr bi_key
        lda bi_argc             ; one iterable, or the arguments
        cmp #2
        bcc @one
        lda #MT_FIRST+J_DEFAULT
        jsr kw_get
        bcc @args
        ldx #e_mmdefault & $FFFF
        jmp ts_raise
@args:  lda bi_argc             ; (a tuple of them, iterated)
        jsr tp_new
        lda bi_argc
        asl a
        asl a
        tax
        ldy #0
@cp:    lda [bi_args],y
        phy
        pha
        tya
        clc
        adc #8
        tay
        pla
        sta [p0],y
        ply
        iny
        iny
        dex
        dex
        bne @cp
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr gc_hold
        lda 3,s                 ; (a tuple of its own: restartable)
        jsr mm_bi
        jsr bi_rs_set
        bra @it
@one:   jsr bi_arg0
        lda 3,s                 ; min or max: rerun as itself
        jsr mm_bi
        jsr bi_rs
@it:    lda f:bi_keyf
        beq @nat
        jmp mm_keyed
@nat:   jsr it_hold
        lda #C_NONE             ; the best so far: none yet
        sta p0
        stz p0+2
        jsr gc_hold
        lda #$0000
        pha                     ; 1,s: any yet? (5,s the comparison)
@l:     lda #1
        jsr hd_next
        bcc @end
        lda 1,s
        bne @cmp
        lda #1
        sta 1,s
        bra @best
@cmp:   lda r0+2                ; the item waits on the stack
        pha
        lda r0
        pha                     ; (now 9,s: the comparison)
        lda #0                  ; t1 = the best
        jsr hd_t0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda 1,s                 ; t0 = the item
        sta t0
        lda 3,s
        sta t0+2
        lda 9,s                 ; restartable or classify-at-entry (bi_rs)
        jsr ts_cmp
        pla
        sta r0
        pla
        sta r0+2
        bcc @l
@best:  lda #0
        jsr hd_set
        bra @l
@end:   pla
        beq @empty
        lda #0
        jsr hd_t0
        lda t0
        sta r0
        lda t0+2
        sta r0+2
@x:     pla                     ; the holds go
        sta f:gc_tmpn
        pla
        rts
@empty: lda #MT_FIRST+J_DEFAULT
        jsr kw_get
        bcc @none
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        bra @x
@none:  ldx #e_mmempty & $FFFF
        jmp ts_raise

; A = BI_MIN for the comparison A = B_LT, else BI_MAX.
; Entry A16 I16; exit A16 I16.
mm_bi:  cmp #B_LT
        beq @min
        lda #BI_MAX
        rts
@min:   lda #BI_MIN
        rts

; min/max with key=: prelude.s's <minmax>((iterable, key, max?,
; default)), the default a 1-tuple or (). t0 = the iterable (rooted: an
; argument, or a held tuple of them); 1,s the holds at mm_go's entry,
; 3,s the comparison.
mm_keyed:
        lda t0+2
        pha
        lda t0
        pha
        lda #4                  ; the pack: None until filled
        jsr tp_new
        ldy #8
@z:     lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        cpy #24
        bne @z
        jsr gc_hold
        pla                     ; the iterable
        ldy #8
        sta [p0],y
        pla
        ldy #10
        sta [p0],y
        lda f:srt_key           ; the key
        ldy #12
        sta [p0],y
        lda f:srt_key+2
        ldy #14
        sta [p0],y
        lda 3,s                 ; max?
        jsr mm_bi
        cmp #BI_MAX
        lda #C_FALSE
        bcc @b
        lda #C_TRUE
@b:     ldy #16
        sta [p0],y
        lda #MT_FIRST+J_DEFAULT ; the default: (d,) or ()
        jsr kw_get
        bcs @dv
        lda #0
        jsr tp_new
        bra @d
@dv:    lda t0+2
        pha
        lda t0
        pha
        lda #1
        jsr tp_new
        pla
        ldy #8
        sta [p0],y
        pla
        ldy #10
        sta [p0],y
@d:     lda #0                  ; into the pack
        jsr hd_t0
        lda p0
        ldy #20
        sta [t0],y
        lda p0+2
        ldy #22
        sta [t0],y
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        pla                     ; the holds go (nothing allocates before
        sta f:gc_tmpn           ; vm_tail roots r0)
        pla
        lda #PL_MINMAX
        jmp bi_tail

kw_mm:  .word MT_FIRST+J_KEY, MT_FIRST+J_DEFAULT, 0

; ---- sum, any, all -----------------------------------------------------------

; sum(iterable, /, start=0): start + each item in turn (by ts_binary);
; a str start is refused, as CPython's.
bi_sum:
        lda bi_argc
        bne @some
        sta err_n
        ldx #e_sumargs & $FFFF
        jmp ts_raise
@some:  lda #2
        jsr bi_atmost
        ldx #kw_sum & $FFFF
        jsr kw_only
        lda #$0001              ; start: 0, the second argument or start=
        sta t0
        stz t0+2
        lda bi_argc
        cmp #2
        bcc @kw
        lda #1
        jsr mt_arg
        bra @st
@kw:    lda #MT_FIRST+J_START
        jsr kw_get
@st:    jsr str_t0
        bcc @nstr
        ldx #e_sumstr & $FFFF
        jmp ts_raise
@nstr:  lda t0+2
        pha
        lda t0
        pha
        jsr bi_arg0
        lda #BI_SUM
        jsr bi_rs
        jsr it_hold
        pla
        sta p0
        pla
        sta p0+2
        jsr gc_hold             ; the total
@l:     lda #1
        jsr hd_next
        bcc @end
        lda r0
        sta t1
        lda r0+2
        sta t1+2
        lda #0
        jsr hd_t0
        lda #B_ADD
        jsr ts_binary
        lda #0
        jsr hd_set
        bra @l
@end:   jsr st_newest
        jsr gc_drop
        jmp gc_drop

kw_sum: .word MT_FIRST+J_START, 0

; any(iterable) / all(iterable): the first true (false) item decides.
bi_any: lda #$0000
        bra aa_go
bi_all: lda #$0001
aa_go:  pha                     ; 1,s: 0 any, 1 all
        jsr bi_one
        jsr bi_arg0
        lda 1,s
        clc
        adc #BI_ANY
        jsr bi_rs
        jsr it_hold
@l:     lda #0
        jsr hd_next
        bcc @end
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr ts_truth
        beq @f
        lda 1,s                 ; true: any is done (True)
        beq @flip
        bra @l
@f:     lda 1,s                 ; false: all is done (False)
        beq @l
@flip:  pla
        eor #$0001
        bra @ret
@end:   pla                     ; none decided: all True, any False
@ret:   pha
        jsr gc_drop
        pla
        lsr a
        jmp ret_bool

; ---- key= (mailbox #23) -------------------------------------------------------

PL_SORTED  = 0              ; prelude.s's functions, as <prelude>(...) lists them
PL_SORT    = 1
PL_MINMAX  = 2
        .assert PL_MINMAX + 1 = PL_PYTHIA, "pl_tab's prelude part"

; bi_keyf = 1 and srt_key = key= when it was given and is not None; else
; bi_keyf = 0.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
bi_key: lda #$0000
        sta f:bi_keyf
        lda #MT_FIRST+J_KEY
        jsr kw_get
        bcc @x
        lda t0+2
        bne @key
        lda t0
        cmp #C_NONE
        beq @x
@key:   lda t0
        sta f:srt_key
        lda t0+2
        sta f:srt_key+2
        lda #$0001
        sta f:bi_keyf
@x:     rts

; Tail-call prelude function X with (the list t0, srt_key, reverse): A =
; 1 for reverse. t0 is rooted by the caller.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, r0 clobbered.
srt_tail:
        phx
        pha
        lda #3
        jsr tp_new
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        iny
        iny
        lda f:srt_key
        sta [p0],y
        iny
        iny
        lda f:srt_key+2
        sta [p0],y
        iny
        iny
        pla
        cmp #1
        lda #C_FALSE
        bcc @f
        lda #C_TRUE
@f:     sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        jsr p0_r0
        pla
        jmp bi_tail

; <keysort>(lst, items, keys, rev): prelude.s's sort by keys, one per
; item, already computed in order. items is lst itself (sorted(): a list
; no one else sees) or what <detach> took out of lst (list.sort()). The
; items are sorted in place by ts_lt on the keys, stably (reversed first
; and after for a true rev, as CPython does); taken-out items then go
; back into lst, replacing whatever a key call put there, and if lst was
; touched meanwhile, ValueError "list modified during sort" after (as
; listobject.c). The sort runs over item indices (srt_kp: the keys); it
; only reads until the items are written (restartable).
bi_keysort:
        lda #2                  ; srt_kp = the keys' cells
        jsr mt_arg
        jsr ts_type
        jsr sq_cells
        sta f:srt_n
        lda p2
        sta f:srt_kp
        lda p2+2
        sta f:srt_kp+2
        lda f:srt_n
        bne @go
        jmp ks_back
@go:    asl a                   ; two buffers, held
        asl a
        adc #4
        pha
        ldx #TY_CELLS
        jsr ts_alloc
        jsr gc_hold
        lda p0
        sta f:srt_b
        lda p0+2
        sta f:srt_b+2
        pla
        ldx #TY_CELLS
        jsr ts_alloc
        jsr gc_hold
        lda p0
        sta f:srt_a
        lda p0+2
        sta f:srt_a+2
        lda f:srt_n             ; srt_a: the indices, as int cells
        tax
        ldy #4
        lda #$0001
@i:     sta [p0],y
        pha
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        pla
        inc a
        inc a
        dex
        bne @i
        lda #3                  ; rev?
        jsr mt_arg
        jsr ts_truth
        php
        beq @fwd
        jsr ms_rev_a
@fwd:   jsr ms_sort
        plp
        beq @back
        jsr ms_rev_a
@back:  lda #1                  ; srt_b = the items as they were
        jsr mt_arg
        jsr ts_type
        jsr sq_cells
        lda f:srt_b
        clc
        adc #4
        sta p1
        lda f:srt_b+2
        sta p1+2
        lda f:srt_n
        asl a
        asl a
        sta t3
        jsr ms_copy
        lda #$0000              ; items' cell t2 = item srt_a[t2]
        sta t2
@p:     lda t2
        cmp f:srt_n
        beq @done
        jsr ms_a_item           ; (index cell: 2i + 1)
        and #$FFFE
        asl a
        clc
        adc #4
        tay
        lda f:srt_b
        sta p1
        lda f:srt_b+2
        sta p1+2
        lda [p1],y
        sta t1
        iny
        iny
        lda [p1],y
        sta t1+2
        lda #1
        jsr mt_arg
        jsr ts_type
        jsr sq_cells
        lda t2
        asl a
        asl a
        tay
        lda t1
        sta [p2],y
        iny
        iny
        lda t1+2
        sta [p2],y
        inc t2
        bra @p
@done:  jsr gc_drop
        jsr gc_drop
; (taken out: back into lst)
ks_back:
        lda #$0000
        sta f:srt_kp
        sta f:srt_kp+2
        lda #0                  ; items is lst itself: done
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #1
        jsr mt_arg
        jsr is_same
        bcs @x
        jsr ds_pop              ; (this sort's entry goes first)
        lda #0
        jsr mt_arg
        ldy #4                  ; touched? (items, or storage, since)
        lda [t0],y
        ldy #8
        ora [t0],y
        ldy #10
        ora [t0],y
        pha
        lda #1
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr mt_arg
        jsr ds_put_back         ; lst = items, wholesale
        pla
        beq @x
        ldx #e_sortmod & $FFFF
        jmp ts_raise
@x:     jmp ret_none

; <detach>(lst): list.sort(key=)'s first step, as listobject.c's: lst's
; items move to a new hidden list (returned), lst is left empty (no
; storage), and the pair (lst, hidden) goes on the stack of sorts in
; progress (ds_list, a root) first, as one 2-tuple in one append, so an
; error anywhere leaves the stack whole (ds_restore puts the items back).
bi_detach:
        lda f:ds_list+2         ; the stack, made once
        bne @have
        lda #0
        jsr ls_new
        lda p0
        sta f:ds_list
        lda p0+2
        sta f:ds_list+2
@have:  lda #0                  ; the hidden list, held
        jsr ls_new
        jsr gc_hold
        lda #2                  ; the pair, held
        jsr tp_new
        lda #0
        jsr mt_arg
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        iny
        iny
        lda #0                  ; (the hidden list: the newest hold)
        jsr hd_t0
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        jsr gc_hold
        lda f:ds_list           ; pushed, whole
        sta p1
        lda f:ds_list+2
        sta p1+2
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        jsr ls_append
        jsr gc_drop
        lda #0                  ; the items move: lst -> hidden
        jsr mt_arg
        jsr st_newest
        lda r0
        sta t1
        lda r0+2
        sta t1+2
        ldy #4
@mv:    lda [t0],y
        sta [t1],y
        lda #$0000
        sta [t0],y
        iny
        iny
        cpy #12
        bne @mv
        jmp gc_drop             ; (r0: the hidden list)

; The newest sort in progress is done: off the stack.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
ds_pop: lda f:ds_list
        sta p2
        lda f:ds_list+2
        sta p2+2
        ldy #4
        lda [p2],y
        dec a
        sta [p2],y
        rts

; The list t0 gets the items of the hidden list t1, wholesale (its own,
; if any, are dropped); t1 is left empty.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ds_put_back:
        ldy #4
@mv:    lda [t1],y
        sta [t0],y
        lda #$0000
        sta [t1],y
        iny
        iny
        cpy #12
        bne @mv
        rts

; The program is being left (an error, the prompt, run(); vm_discard):
; every sort in progress puts its items back, innermost first, and the
; stack empties (mailbox #39, #40, #42). Never in ts_abandon: that also
; serves ts_frame_needed, which in T4 restarts work inside a key call,
; and restoring there would put the outer list back mid-sort. Allocates
; nothing.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p2 clobbered.
ds_restore:
        lda f:ds_list+2
        beq @x
        sta t0+2
        lda f:ds_list
        sta t0
        ldy #4                  ; X: the pairs, from the last
        lda [t0],y
        beq @x
        tax
        lda #$0000
        sta [t0],y
@l:     txa
        beq @x
        dex
        phx
        lda f:ds_list           ; p2 = its first cell
        sta t0
        lda f:ds_list+2
        sta t0+2
        jsr ts_type
        jsr sq_cells
        lda 1,s                 ; the pair X
        asl a
        asl a
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        ldy #8                  ; t0 = its list, t1 = its hidden list
        lda [t1],y
        sta t0
        ldy #10
        lda [t1],y
        sta t0+2
        ldy #14
        lda [t1],y
        pha
        ldy #12
        lda [t1],y
        sta t1
        pla
        sta t1+2
        jsr ds_put_back
        plx
        bra @l
@x:     rts

; <mmempty>(max?): ValueError "min() iterable argument is empty" (max()).
bi_mmempty:
        lda #0
        jsr mt_arg
        lda #KW_N+BI_MIN
        ldx t0
        cpx #C_TRUE
        bne @n
        lda #KW_N+BI_MAX
@n:     sta err_name
        ldx #e_mmempty & $FFFF
        jmp ts_raise

; <prelude>(sorted, sort, minmax): prelude.s's functions, kept (roots).
bi_prelude:
        ldx #$0000
@l:     txa
        lsr a
        lsr a
        cmp bi_argc
        beq @x
        txy
        lda [bi_args],y
        sta f:pl_tab,x
        iny
        iny
        lda [bi_args],y
        sta f:pl_tab+2,x
        inx
        inx
        inx
        inx
        bra @l
@x:     jmp ret_none

; ---- messages ----------------------------------------------------------------

e_bione: .byte "TypeError: ",1,"() takes exactly one argument (",5," given)",0
e_atmostn: .byte "TypeError: ",1,"() takes at most ",6," arguments (",5," given)",0
e_notrev: .byte "TypeError: '",2,"' object is not reversible",0
e_enumarg: .byte "TypeError: enumerate() missing required argument 'iterable'",0
e_enumkw: .byte "TypeError: '",8,"' is an invalid keyword argument for enumerate()",0
e_zipkw: .byte "TypeError: zip() takes at most 1 keyword argument (",5," given)",0
e_zshort: .byte "ValueError: zip() argument ",5," is shorter than argument 1",0
e_zshorts: .byte "ValueError: zip() argument ",5," is shorter than arguments 1-",6,0
e_zlong: .byte "ValueError: zip() argument ",5," is longer than argument 1",0
e_zlongs: .byte "ValueError: zip() argument ",5," is longer than arguments 1-",6,0
e_mmkw: .byte "TypeError: ",1,"() takes at most 2 keyword arguments (",5," given)",0
e_sortmod: .byte "ValueError: list modified during sort",0
e_mmdefault: .byte "TypeError: Cannot specify a default for ",1,"() with multiple positional arguments",0
e_mmempty: .byte "ValueError: ",1,"() iterable argument is empty",0
e_sumargs: .byte "TypeError: sum() takes at least 1 positional argument (0 given)",0
e_sumstr: .byte "TypeError: sum() can't sum strings [use ''.join(seq) instead]",0
