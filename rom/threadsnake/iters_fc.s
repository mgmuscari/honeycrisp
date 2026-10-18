; =====================================================================
; The builtins over iterables, in bank $FC (T3-0, mailbox #85): sorted,
; reversed, enumerate, zip, min, max, sum, any, all, and the prelude's
; hidden <keysort>, <detach>, <mmempty> and <prelude>.
;
; Moved here from iters.s, which keeps what the hot core and $FE's other
; builtins use: the iterators' steps (ts_next's table: nx_*), the hold
; helpers, and the
; messages and keyword lists, read with DBR = $FE. As strings.s, this
; runs with DBR = $FC: bi_table names a thunk in $FE for each (seam.s
; bxv_*), and everything of $FE's it uses it calls through seam.s's long
; veneers (X_l), the loops' smallest leaves excepted (fc_*, defs.s
; LEAF_*). A builtin that ends by a tail call to $FE ends with jsl, rts,
; so no veneer frame is stranded.
;
; enumerate and zip step other iterators. They decide at construction
; whether they step natively (it_native): one inner iterator that does
; not makes the whole one not, so ls_extend's "always or never" holds for
; them too (mailbox #11b).
;
; A loop here over an iterable is restartable when the builtin made the
; iterator itself (it only reads, or builds a new object), and
; classify-at-entry when it was given one: bi_rs notes which.
; =====================================================================

; ---- helpers -----------------------------------------------------------------

; $FE's hold leaves, instances of their one source (defs.s), for the
; loops of min, max and sum.
; Entry A16 I16; exit A16 I16; as hd_t0 and hd_set.
fc_hd_t0: LEAF_HD_T0
fc_hd_set: LEAF_HD_SET

; Note in the restart record that builtin A, about to iterate t0, can be
; run again from the start: only when t0 is a builtin container that
; iterates afresh each time (rs_rerun). A native iterator given to one
; that takes all of it anyway (sorted(), min(), max(), sum(), dict(),
; set(), frozenset(), dict.fromkeys()) is drained first (bi_drain), CPython's
; sorted() exactly (#51.1). Anything else (an iterator any() or all()
; may leave partly taken, an instance's, arguments in a tuple: CALL_EX's)
; is rs_clear, so a frame needed there is a loud SystemError rather than
; a rerun that has lost items.
; Entry A16 I16; exit A16 I16. A, X, Y, t1, t2, p0, p1, p2 clobbered.
bi_rs:  pha
        cmp #BI_ANY             ; any(), all(): never drained
        beq @t0
        cmp #BI_ALL
        beq @t0
        ldx #0
        jsr bi_drain
@t0:    jsl ts_type_l
        cmp #TY_N
        bcs @no
        tax
        lda rs_rerun,x
        and #$00FF
        bne @yes
@no:    pla
        jsl rs_clear_l
        rts
@yes:   pla
; ... can (A: the builtin).
bi_rs_set:
        clc
        adc #RS_CALL
        ldx #2
        jsl rs_set_l
        rts
; The argument t0, X bytes into bi_args (0: the first; a method's self
; is 0), a native iterator over what can hold an instance (bd_kinds),
; drained into a list that takes its place there (t0 = it): a builtin or
; method that takes all of it anyway can then be run again (#51.1, U14b).
; Not a range's or a str's (no instance there, and sum(iter(range(n)))
; stays O(1) in memory), nor an enumerate's or zip's, nor an instance's
; (it needs frames), nor arguments in CALL_EX's tuple (not the stack's).
; Entry A16 I16; exit A16 I16. A, X, Y, t1, t2, p0, p1, p2 clobbered.
bi_drain:
        jsl ts_type_l
        cmp #TY_ITER
        bne @x
        ldy #4                  ; only one over what can hold an instance
        lda [t0],y              ; (a range's, a str's: never one, and a
        asl a                   ; list of them could be huge; an
        tay                     ; instance's: it needs frames; the kind
        cpy #IT_N*2             ; raw, as it_new puts it)
        bcs @x
        lda bd_kinds,y
        beq @x
        lda f:bi_base           ; its arguments not on the stack: no
        clc
        adc #4
        cmp bi_args
        bne @x
        phx
        lda #0                  ; the list
        jsl ls_new_l
        jsr fc_hold
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jsl ls_extend_l
        ply                     ; in the iterator's place
        lda p1
        sta t0
        sta [bi_args],y
        iny
        iny
        lda p1+2
        sta t0+2
        sta [bi_args],y
        jmp fc_drop
@x:     rts

; Per iterator kind (IT_*): nonzero when bi_drain takes it: a list's,
; tuple's, dict's, set's, view's, and their reversed forms.
bd_kinds:
        .word 0, 1, 1, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 0, 0
        .word 0                 ; IT_BYTES (ints only)
        .assert * - bd_kinds = IT_N * 2, "an iterator kind without its drain flag"
        .assert IT_RANGE = 0 && IT_STR = 3 && IT_ENUM = 8 && IT_ZIP = 9 && IT_GEN = 15 && IT_INST = 16, "bd_kinds' order"

; Per heap type: 1 when iterating it starts afresh each time (str, range,
; list, tuple, dict, set, frozenset, a dict's view).
rs_rerun:
        .byte 0, 1, 0, 0, 0, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 0, 1, 0, 0, 0
        .byte 0                 ; TY_CLASS
        .byte 0                 ; TY_INST
        .byte 0                 ; TY_SUPER
        .byte 0                 ; TY_DESCR
        .byte 0                 ; TY_MODULE
        .byte 1                 ; TY_BYTES
        .byte 0                 ; TY_SPRITE
        .assert * - rs_rerun = TY_N, "a heap type without its rerun flag"
        .assert TY_STR = 1, "rs_rerun's order"
        .assert TY_RANGE = 5, "rs_rerun's order"
        .assert TY_LIST = 7, "rs_rerun's order"
        .assert TY_TUPLE = 9, "rs_rerun's order"
        .assert TY_DICT = 11, "rs_rerun's order"
        .assert TY_FROZENSET = 13, "rs_rerun's order"
        .assert TY_VIEW = 16, "rs_rerun's order"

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
        .byte 0                 ; IT_INST
        .byte 1                 ; IT_BYTES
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

; ---- sorted ------------------------------------------------------------------

; sorted(iterable, /, *, key=None, reverse=False): a new list of its
; items, sorted as list.sort sorts. restartable unless given an iterator
; (bi_rs): the list is new, and the sort writes it back at the end.
bi_sorted:
        ldx #1
        ldy #1
        jsl bi_nargs_l
        jsl bi_arg0_l
        lda #BI_SORTED
        jsr bi_rs
        jsr bi_listof           ; the list, held
        jsl srt_kw_l            ; (CPython takes the items first)
        pha
        lda f:bi_keyf
        beq @nat
        lda #0                  ; key=: prelude.s's <sorted>, on the list
        jsr fc_hd_t0
        pla
        ldx #PL_SORTED
        jsl srt_tail_l
        jmp fc_drop
@nat:   lda #0
        jsr fc_hd_t0
        pla
        jsl srt_list_l
        jsl st_newest_l
        jmp fc_drop

; p0 = r0 = a new list of the items of t0, held. classify-at-entry
; (ls_extend).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_listof:
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsl ls_new_l
        jsr fc_hold
        jsr p0_p1
        jsl ls_extend_l
        jsl st_newest_l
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
        jsl bi_nargs_l
        jsl bi_arg0_l
        jsl ts_type_l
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
        cmp #TY_INST            ; an instance: __reversed__, or __len__ and
        beq @inst               ; __getitem__ (dunders.s, #45.2); an
        cmp #TY_EXC             ; exception: dn_reversed asks its class
        bne @nrev
@inst:
        jsr dn_reversed
        bcc @nrev
        rts
@nrev:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_notrev & $FFFF
        jml ts_raise_fc_l
@str:   ldy #4                  ; a str: its length
        lda [t0],y
        bra @len
@seq:   phx
        jsl sq_cells_l
        plx
@len:   phx                     ; b = the length: the items left
        pha
        lda 3,s
        jsl it_new_l
        pla
        sec
        rol a
        ldy #12
        sta [p0],y
        pla
        jmp it_seta
@view:  jsl vw_kind_l           ; (t3 = its dict)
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
        jsl it_new_l            ; index + 1), c = its size then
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
        jmp fc_p0_r0

; reversed(range): a range_iterator from the last value down by the
; step, to start - step (as CPython's range_reverse; a stop past 31 bits
; is an OverflowError, as every int result is).
; Entry A16 I16 (p2 = t0 = the range); exit A16 I16.
rg_reversed:
        jsl rg_len_l            ; m0 = its length
        lda m0
        ora m0+2
        bne @some
        lda #IT_RANGE           ; empty: 0 to 0
        jsl it_new_l
        lda #$0001
        ldy #8
        sta [p0],y
        ldy #12
        sta [p0],y
        lda #$0003
        ldy #16
        sta [p0],y
        jmp fc_p0_r0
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
        jsl int_untag1_l
        lda m1+2
        pha                     ; 1,s: the step's sign
        bpl @pos
        jsr rg_neg1
@pos:   jsl umul32_l            ; mp = (length - 1) * |step|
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
        jsl int_untag1_l
        lda m1
        clc
        adc mp
        sta m0
        lda m1+2
        adc mp+2
        sta m0+2
        lda #IT_RANGE
        jsl it_new_l
        jsr fc_hold
        jsl int_tag_l           ; a = the last value
        ldy #8
        jsr rg_put
        ldy #12                 ; c = -step
        lda [t0],y
        sta t1
        ldy #14
        lda [t0],y
        sta t1+2
        jsl int_untag1_l
        jsr rg_neg1
        lda m1
        sta m0
        lda m1+2
        sta m0+2
        jsl int_tag_l
        ldy #16
        jsr rg_put
        ldy #4                  ; b = start - step
        lda [t0],y
        sta t1
        ldy #6
        lda [t0],y
        sta t1+2
        jsl int_untag1_l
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
        jsl int_untag1_l
        lda m0
        sec
        sbc m1
        sta m0
        lda m0+2
        sbc m1+2
        sta m0+2
        jsl int_tag_l
        ldy #12
        jsr rg_put
        jsl st_newest_l
        jmp fc_drop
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

; ---- enumerate ---------------------------------------------------------------

; enumerate(iterable, start=0): a = its iterator, b = the count, d = 1
; when it does not step natively.
bi_enumerate:
        lda #2
        jsl bi_atmost_l
        jsr en_kw
        lda bi_argc
        bne @arg
        ldx #ec_enumarg & $FFFF
        jml ts_raise_fc_l
@arg:   lda #$0001              ; the start: 0, or the second argument,
        sta t2                  ; or start=
        stz t2+2
        lda bi_argc
        cmp #2
        bcc @kw
        lda #1
        jsr fc_arg
        bra @st
@kw:    lda #MT_FIRST+J_START
        jsl kw_get_l
        bcc @go
@st:    jsl bi_int_l            ; (a bool counts)
        jsl int_tag_l
        lda r0
        sta t2
        lda r0+2
        sta t2+2
@go:    lda t2+2
        pha
        lda t2
        pha
        jsl bi_arg0_l
        jsl it_hold_l
        lda #IT_ENUM
        jsl it_new_l
        pla
        ldy #12
        sta [p0],y
        pla
        ldy #14
        sta [p0],y
        jsl st_newest_l         ; t0 = the inner one
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr it_inherit
        jsr it_seta
        jmp fc_drop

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
        ldx #ec_enumkw & $FFFF
        jml ts_raise_fc_l
@x:     rts

; ---- zip ---------------------------------------------------------------------

; zip(*iterables, strict=False): a = a tuple of their iterators, b =
; strict (a bool), d = 1 when one of them does not step natively.
bi_zip:
        lda f:bi_kwc
        cmp #2
        bcc @kw
        sta err_n
        ldx #ec_zipkw & $FFFF
        jml ts_raise_fc_l
@kw:    ldx #kw_zip & $FFFF
        jsl kw_only_l
        lda #C_FALSE
        sta t2
        lda #MT_FIRST+J_STRICT
        jsl kw_get_l
        bcc @nos
        jsl ts_truth_l
        beq @nos
        lda #C_TRUE
        sta t2
@nos:   lda t2
        pha                     ; 3,s: strict
        lda bi_argc
        jsl tp_new_l            ; the iterators: None until made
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
@made:  jsr fc_hold
        lda #$0000
        pha                     ; 1,s: the next argument
@a:     lda 1,s
        cmp bi_argc
        beq @all
        jsr fc_arg
        jsl ts_iter_l
        lda #0
        jsr fc_hd_t0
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
        jsl it_new_l
        pla                     ; b = strict
        ldy #12
        sta [p0],y
        lda #0                  ; d: from each
        jsr fc_hd_t0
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
        jmp fc_drop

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
        jsl bi_nargs_l
        lda f:bi_kwc
        cmp #3
        bcc @kwn
        sta err_n
        ldx #ec_mmkw & $FFFF
        jml ts_raise_fc_l
@kwn:   ldx #kw_mm & $FFFF
        jsl kw_only_l
        jsl bi_key_l
        lda bi_argc             ; one iterable, or the arguments
        cmp #2
        bcc @one
        lda #MT_FIRST+J_DEFAULT
        jsl kw_get_l
        bcc @args
        ldx #ec_mmdefault & $FFFF
        jml ts_raise_fc_l
@args:  lda bi_argc             ; (a tuple of them, iterated)
        jsl tp_new_l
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
        jsr fc_hold
        lda 3,s                 ; (a tuple of its own: restartable)
        jsr mm_bi
        jsr bi_rs_set
        bra @it
@one:   jsl bi_arg0_l
        lda 3,s                 ; min or max: rerun as itself
        jsr mm_bi
        jsr bi_rs
@it:    lda f:bi_keyf
        beq @nat
        jmp mm_keyed
@nat:   jsl it_hold_l
        lda #C_NONE             ; the best so far: none yet
        sta p0
        stz p0+2
        jsr fc_hold
        lda #$0000
        pha                     ; 1,s: any yet? (5,s the comparison)
@l:     lda #1
        jsl hd_next_l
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
        jsr fc_hd_t0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda 1,s                 ; t0 = the item
        sta t0
        lda 3,s
        sta t0+2
        lda 9,s                 ; restartable or classify-at-entry (bi_rs)
        jsl ts_cmp_l
        pla
        sta r0
        pla
        sta r0+2
        bcc @l
@best:  lda #0
        jsr fc_hd_set
        bra @l
@end:   pla
        beq @empty
        lda #0
        jsr fc_hd_t0
        lda t0
        sta r0
        lda t0+2
        sta r0+2
@x:     pla                     ; the holds go
        sta f:gc_tmpn
        pla
        rts
@empty: lda #MT_FIRST+J_DEFAULT
        jsl kw_get_l
        bcc @none
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        bra @x
@none:  ldx #ec_mmempty & $FFFF
        jml ts_raise_fc_l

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
        jsl tp_new_l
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
        jsr fc_hold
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
        jsl kw_get_l
        bcs @dv
        lda #0
        jsl tp_new_l
        bra @d
@dv:    lda t0+2
        pha
        lda t0
        pha
        lda #1
        jsl tp_new_l
        pla
        ldy #8
        sta [p0],y
        pla
        ldy #10
        sta [p0],y
@d:     lda #0                  ; into the pack
        jsr fc_hd_t0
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
        jsl bi_tail_l
        rts

; ---- sum, any, all -----------------------------------------------------------

; sum(iterable, /, start=0): start + each item in turn (by ts_binary);
; a str start is refused, as CPython's.
bi_sum:
        lda bi_argc
        bne @some
        sta err_n
        ldx #ec_sumargs & $FFFF
        jml ts_raise_fc_l
@some:  lda #2
        jsl bi_atmost_l
        ldx #kw_sum & $FFFF
        jsl kw_only_l
        lda #$0001              ; start: 0, the second argument or start=
        sta t0
        stz t0+2
        lda bi_argc
        cmp #2
        bcc @kw
        lda #1
        jsr fc_arg
        bra @st
@kw:    lda #MT_FIRST+J_START
        jsl kw_get_l
@st:    jsr fc_str_t0
        bcc @nstr
        ldx #ec_sumstr & $FFFF
        jml ts_raise_fc_l
@nstr:  lda t0+2
        pha
        lda t0
        pha
        jsl bi_arg0_l
        lda #BI_SUM
        jsr bi_rs
        jsl it_hold_l
        pla
        sta p0
        pla
        sta p0+2
        jsr fc_hold             ; the total
@l:     lda #1
        jsl hd_next_l
        bcc @end
        lda r0
        sta t1
        lda r0+2
        sta t1+2
        lda #0
        jsr fc_hd_t0
        lda #B_ADD
        jsl ts_binary_l
        lda #0
        jsr fc_hd_set
        bra @l
@end:   jsl st_newest_l
        jsr fc_drop
        jmp fc_drop

; any(iterable) / all(iterable): the first true (false) item decides.
bi_any: lda #$0000
        bra aa_go
bi_all: lda #$0001
aa_go:  pha                     ; 1,s: 0 any, 1 all
        jsl bi_one_l
        jsl bi_arg0_l
        lda 1,s
        clc
        adc #BI_ANY
        jsr bi_rs
        .assert BI_ALL = BI_ANY + 1, "aa_go's record: BI_ANY, BI_ALL"
        jsl it_hold_l
@l:     lda #0
        jsl hd_next_l
        bcc @end
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsl ts_truth_l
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
        jsr fc_drop
        pla
        lsr a
        jmp fc_ret_bool

; ---- key= (mailbox #23) -------------------------------------------------------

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
        lda #BI_KEYSORT         ; an instance's __lt__: the call again as
        jsr bi_rs_set           ; prelude.s <ksort> (U13)
        lda #2                  ; srt_kp = the keys' cells
        jsr fc_arg
        jsl ts_type_l
        jsl sq_cells_l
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
        jsl ts_alloc_l
        jsr fc_hold
        lda p0
        sta f:srt_b
        lda p0+2
        sta f:srt_b+2
        pla
        ldx #TY_CELLS
        jsl ts_alloc_l
        jsr fc_hold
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
        jsr fc_arg
        jsl ts_truth_l
        php
        beq @fwd
        jsl ms_rev_a_l
@fwd:   jsl ms_sort_l
        plp
        beq @back
        jsl ms_rev_a_l
@back:  lda #1                  ; srt_b = the items as they were
        jsr fc_arg
        jsl ts_type_l
        jsl sq_cells_l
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
        jsl ms_copy_l
        lda #$0000              ; items' cell t2 = item srt_a[t2]
        sta t2
@p:     lda t2
        cmp f:srt_n
        beq @done
        jsl ms_a_item_l         ; (index cell: 2i + 1)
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
        jsr fc_arg
        jsl ts_type_l
        jsl sq_cells_l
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
@done:  jsr fc_drop
        jsr fc_drop
; (sorted: done)
ks_back:
        lda #$0000
        sta f:srt_kp
        sta f:srt_kp+2
        jsl ret_none_l
        rts

; <detach>(lst): list.sort(key=)'s first step, as listobject.c's: lst's
; items move to a new hidden list (returned), and lst is left empty (no
; storage). <detach>(lst, items, done): its last, in <sort>'s finally,
; so on every way out: lst gets the items back, wholesale (replacing
; whatever a key call put there), and if lst was touched meanwhile and
; the sort is done (no error pending), ValueError "list modified during
; sort" (as listobject.c).
bi_detach:
        lda bi_argc
        cmp #3
        beq @back
        lda #0                  ; the hidden list, held
        jsl ls_new_l
        jsr fc_hold
        lda #0                  ; the items move: lst -> hidden
        jsr fc_arg
        jsl st_newest_l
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
        jmp fc_drop             ; (r0: the hidden list)
@back:  lda #0
        jsr fc_arg
        ldy #4                  ; touched? (items, or storage, since)
        lda [t0],y
        ldy #8
        ora [t0],y
        ldy #10
        ora [t0],y
        pha
        lda #1
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr fc_arg
        jsl ds_put_back_l       ; lst = items, wholesale
        lda #2                  ; (done: no error pending)
        jsr fc_arg
        plx
        lda t0
        cmp #C_TRUE
        bne @x
        txa
        beq @x
        ldx #ec_sortmod & $FFFF
        jml ts_raise_fc_l
@x:     jsl ret_none_l
        rts

; <mmempty>(max?): ValueError "min() iterable argument is empty" (max()).
bi_mmempty:
        lda #0
        jsr fc_arg
        lda #KW_N+BI_MIN
        ldx t0
        cpx #C_TRUE
        bne @n
        lda #KW_N+BI_MAX
@n:     sta err_name
        ldx #ec_mmempty & $FFFF
        jml ts_raise_fc_l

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
@x:     jsl ret_none_l
        rts
