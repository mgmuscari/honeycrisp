; =====================================================================
; The iterators over iterables that $FE's hot core steps (ts_next's
; table: reversed, enumerate, zip), the hold helpers $FE's builtins use,
; and the sorts in progress (ds_restore, for vm_discard). The builtins
; themselves (sorted, reversed, enumerate, zip, min, max, sum, any, all
; and the prelude's hidden ones) run in bank $FC: iters_fc.s (T3-0,
; mailbox #85). Their messages and keyword lists stay here, read with
; DBR = $FE.
; =====================================================================

; ---- helpers -----------------------------------------------------------------

; r0 = an iterator over t0, held (p0).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
it_hold:
        jsr ts_iter
        jmp p0_hold

; t0 = hold A back from the newest (0: the newest) / hold A = r0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
hd_t0:  LEAF_HD_T0
hd_set: LEAF_HD_SET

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

; keyword lists, read by kw_only with DBR = $FE (iters_fc.s's min, max
; and sum)
kw_mm:  .word MT_FIRST+J_KEY, MT_FIRST+J_DEFAULT, 0
kw_sum: .word MT_FIRST+J_START, 0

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
