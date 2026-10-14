; =====================================================================
; Set and frozenset methods, done as CPython's setobject.c does them
; (which set is walked, which is looked up, when a copy comes first), so
; that a set of ints they make is laid out, and prints, as CPython's.
; Every walk of a set goes through its table slot by slot (st_live) and
; uses the hash each entry stores.
; =====================================================================

; ---- helpers -----------------------------------------------------------------

; For slot A of the set t3: carry set when it is past the table's end
; (or there is no table); else carry clear and A = the slot's entry, or
; $FFFF when the slot is empty or a dummy. p1, p2 = the table, entries.
; Entry A16 I16; exit A16 I16. Y clobbered.
st_live:
        pha
        ldy #10
        lda [t3],y
        beq @end
        jsr ht_ptrs
        ldy #4
        lda [p1],y
        cmp 1,s
        bcc @end
        pla
        asl a
        adc #HT_SLOTS
        tay
        lda [p1],y
        cmp #HT_DUMMY
        bcc @x
        lda #$FFFF
@x:     clc
        rts
@end:   pla
        sec
        rts

; t0 = the key of entry A (of p2), t2 = its hash.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
st_entry:
        jsr ent_off
        tay
        lda [p2],y
        sta t2
        iny
        iny
        lda [p2],y
        sta t2+2
        iny
        iny
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        rts

; Carry set when the key t0 (hash t2) is in the set or dict t3.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
st_has: ldy #10
        lda [t3],y
        bne @look
        clc
        rts
@look:  jmp ht_find

; Carry set when t0 is a set or frozenset (A = its type).
; Entry A16 I16; exit A16 I16. p2 clobbered.
st_any: jsr ts_type
        cmp #TY_SET
        beq @y
        cmp #TY_FROZENSET
        beq @y
        clc
        rts
@y:     sec
        rts

; t3 = t0.
; Entry A16 I16; exit A16 I16. A clobbered.
t0_t3:  lda t0
        sta t3
        lda t0+2
        sta t3+2
        rts

; A = the length of the set (or dict) t0 / t1.
; Entry A16 I16; exit A16 I16. Y clobbered.
st_len0:
        ldy #4
        lda [t0],y
        rts
st_len1:
        ldy #4
        lda [t1],y
        rts

; r0 = a new set of the type of t0 (set or frozenset) holding t0's items
; (CPython's make_new_set_basetype: a set_merge).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_copy:
        lda t0+2
        pha
        lda t0
        pha
        jsr ts_type
        jsr ht_new
        jsr hb_begin
        pla
        sta t0
        pla
        sta t0+2
        jsr held_t3
        jsr hs_update
        jsr hb_end
        jmp gc_drop

; ---- the operations ------------------------------------------------------------

; r0 = t0 & t1 (set_intersection), a new set of t0's type. Both are
; rooted by the caller.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_intersect:
        jsr is_same
        bcc @new
        jmp st_copy
@new:   lda t1+2                ; 7,s: so, 3,s: other (the one walked)
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha                     ; (5,s 7,s so; 1,s 3,s other... below)
        jsr ts_type
        jsr ht_new
        jsr hb_begin
        lda 5,s                 ; t0 = other
        sta t0
        lda 7,s
        sta t0+2
        jsr st_any
        bcs @sets
        jmp @iter
@sets:  jsr st_len0             ; walk the smaller: swap when other is
        pha                     ; the larger
        lda 3,s
        sta t1
        lda 5,s
        sta t1+2
        jsr st_len1
        cmp 1,s
        pla
        bcs @walk
        lda 1,s                 ; (swap so and other: 1,s <-> 5,s,
        tax                     ; 3,s <-> 7,s)
        lda 5,s
        sta 1,s
        txa
        sta 5,s
        lda 3,s
        tax
        lda 7,s
        sta 3,s
        txa
        sta 7,s
@walk:  lda #$0000
        pha                     ; 1,s: the slot; 3,s 5,s so; 7,s 9,s other
@w:     lda 7,s
        sta t3
        lda 9,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @done
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry            ; in so?
        lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        jsr st_has
        bcc @w
        jsr held_t3             ; yes: into the result
        jsr ht_add_h
        bra @w
@done:  pla
        bra @end
@iter:  jsr ts_iter             ; any iterable: walk it
        jsr p0_r0_hold
@il:    jsr vm_poll
        jsr held_it
        jsr ts_next
        bcs @item
        beq @iend
        jmp ts_frame_needed
@item:  jsr p0_r0_hold          ; (the item, held)
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        lda 1,s                 ; in so?
        sta t3
        lda 3,s
        sta t3+2
        jsr st_has
        bcc @inext
        jsr held_t3
        jsr ht_add_h
        jsr held_t3             ; as many as so has: done
        ldy #4
        lda [t3],y
        pha
        lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        pla
        cmp [t3],y
        bcc @inext
        jsr gc_drop
        bra @iend
@inext: jsr gc_drop
        bra @il
@iend:  jsr gc_drop             ; (the iterator)
@end:   pla
        pla
        pla
        pla
        jsr hb_end
        jmp gc_drop

; p0 = r0, held.
; Entry A16 I16; exit A16 I16. A, X clobbered.
p0_r0_hold:
        jmp p0_hold

; Remove from the set t0 every item of t1 (set_difference_update_internal):
; walking t1 when it is a set (or, when it is more than 8 times larger,
; the intersection of the two), else its iterator; then a resize when
; more than a quarter of the table are dummies. t0, t1 rooted by the
; caller.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_diff_update:
        jsr is_same
        bcc @diff
        ldy #4                  ; the set itself: cleared
        lda #$0000
@z:     sta [t0],y
        iny
        iny
        cpy #16
        bne @z
        rts
@diff:  lda t0+2
        pha
        lda t0
        pha                     ; 3,s 5,s: so
        lda t1+2
        pha
        lda t1
        pha                     ; 1,s 3,s: other (5,s 7,s: so)
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr st_any
        bcs @set
        jmp @iter
@set:   jsr st_len0             ; more than 8 times larger: the
        lsr a                   ; intersection instead
        lsr a
        lsr a
        pha
        lda 7,s
        sta t0
        lda 9,s
        sta t0+2
        jsr st_len0
        cmp 1,s
        pla
        bcs @walk0
        lda 1,s                 ; (so & other, held, walked instead)
        sta t1
        lda 3,s
        sta t1+2
        jsr st_intersect
        jsr p0_r0_hold
        lda r0
        sta 1,s
        lda r0+2
        sta 3,s
        lda #$0001
        bra @walk
@walk0: lda #$0000
@walk:  pha                     ; 3,s: held? (1 when the intersection)
        lda #$0000
        pha                     ; 1,s: the slot; 5,s 7,s other; 9,s 11,s so
@w:     lda 5,s
        sta t3
        lda 7,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @wend
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry
        lda 9,s
        sta t3
        lda 11,s
        sta t3+2
        jsr ht_del_h
        bra @w
@wend:  pla
        pla
        beq @end
        jsr gc_drop
        bra @end
@iter:  jsr ts_iter             ; any iterable
        jsr p0_r0_hold
@il:    jsr vm_poll
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        jsr ts_next
        bcs @item
        beq @iend
        jmp ts_frame_needed
@item:  jsr p0_r0_hold
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        lda 5,s
        sta t3
        lda 7,s
        sta t3+2
        jsr ht_del
        jsr gc_drop
        bra @il
@iend:  jsr gc_drop
@end:   pla                     ; other goes
        pla
        pla                     ; so
        sta t3
        pla
        sta t3+2
        ldy #6                  ; more than a quarter dummies: resize
        lda [t3],y
        ldy #4
        sec
        sbc [t3],y
        pha
        ldy #10
        lda [t3],y
        beq @nr
        jsr ht_ptrs
        ldy #4
        lda [p1],y
        lsr a
        lsr a
        cmp 1,s
        bcs @nr
        pla
        ldy #4
        lda [t3],y
        asl a
        asl a
        jmp ht_resize
@nr:    pla
        rts

; r0 = t0 - t1 (set_difference), a new set of t0's type.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_difference:
        lda t0                  ; other's size: a set's, a dict's, or a
        pha                     ; copy and remove (anything else)
        lda t0+2
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ts_type
        cmp #TY_DICT
        beq @sized
        jsr st_any
        bcc @copy
@sized: jsr st_len0
        sta m0
        pla
        sta t0+2
        pla
        sta t0
        jsr st_len0             ; len(so) >> 2 > other's: copy and remove
        lsr a
        lsr a
        cmp m0
        beq @walk
        bcc @walk
        bra @copy1
@copy:  pla
        sta t0+2
        pla
        sta t0
@copy1: lda t1+2                ; a copy of so, then remove other's
        pha
        lda t1
        pha
        jsr st_copy
        jsr p0_r0_hold
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
        jsr st_diff_update
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta r0
        lda f:gc_tmp-2,x
        sta r0+2
        jmp gc_drop
@walk:  lda t1+2                ; so's items not in other, in so's order
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha                     ; (3,s 5,s so; 7,s 9,s other, below the slot)
        jsr ts_type
        jsr ht_new
        jsr hb_begin
        lda #$0000
        pha
@w:     lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @done
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry
        lda 7,s
        sta t3
        lda 9,s
        sta t3+2
        jsr st_has
        bcs @w
        jsr held_t3
        jsr ht_add_h
        bra @w
@done:  pla
        pla
        pla
        pla
        pla
        jsr hb_end
        jmp gc_drop

; r0 = t0 ^ t1 (set_symmetric_difference): a set of t0's type made from
; t1, then each of t0's items taken out of it, or put in when absent.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_symdiff:
        lda t0+2
        pha
        lda t0
        pha                     ; 3,s 5,s: so (below the slot)
        jsr ts_type
        jsr ht_new
        jsr hb_begin
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr held_t3
        jsr hs_update
        lda #$0000
        pha
@w:     lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @done
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry
        jsr held_t3
        jsr ht_del_h
        bcs @w
        jsr held_t3
        jsr ht_add_h
        bra @w
@done:  pla
        pla
        pla
        jsr hb_end
        jmp gc_drop

; Carry set when the set t0 is a subset of the set t1.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_subset:
        jsr st_len0
        pha
        jsr st_len1
        cmp 1,s
        pla
        bcs @walk
        clc
        rts
@walk:  lda t1+2
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha
        lda #$0000
        pha                     ; 1,s: the slot; 3,s 5,s t0; 7,s 9,s t1
@w:     lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @yes
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry
        lda 7,s
        sta t3
        lda 9,s
        sta t3+2
        jsr st_has
        bcs @w
        clc
        bra @end
@yes:   sec
@end:   pla
        pla
        pla
        pla
        pla
        rts

; ---- the methods ---------------------------------------------------------------

; set.add(x)
sm_add: jsr mt_one
        lda #RS_HMETH+J_ADD       ; (an instance's __hash__: <hop>, U14)
        ldx #2
        jsr rs_set
        jsr st_self3
        lda #1
        jsr mt_arg
        jsr ht_add
        jmp ret_none

; t3 = self.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
st_self3:
        lda #0
        jsr mt_arg
        jmp t0_t3

; set.remove(x): KeyError: x when it is not there.
sm_remove:
        jsr mt_one
        lda #RS_HMETH+J_REMOVE       ; (an instance's __hash__: <hop>, U14)
        ldx #2
        jsr rs_set
        jsr st_self3
        lda #1
        jsr mt_arg
        jsr ht_del
        bcs @x
        lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        ldx #e_keyerror & $FFFF
        jmp ts_raise
@x:     jmp ret_none

; set.discard(x)
sm_discard:
        jsr mt_one
        lda #RS_HMETH+J_DISCARD       ; (an instance's __hash__: <hop>, U14)
        ldx #2
        jsr rs_set
        jsr st_self3
        lda #1
        jsr mt_arg
        jsr ht_del
        jmp ret_none

; set.pop(): the item at or after the finger (CPython's so->finger),
; taken out; the finger moves past it.
sm_pop: jsr mt_none
        jsr st_self3
        ldy #4
        lda [t3],y
        bne @some
        ldx #ec_setpop & $FFFF
        jmp ts_raise_fc
@some:  ldy #10                 ; slot: finger & mask
        lda [t3],y
        beq @some               ; (a live item means a table)
        jsr ht_ptrs
        ldy #4
        lda [p1],y
        ldy #16
        and [t3],y
        sta ht_slot
@l:     jsr ht_slotval
        cmp #HT_DUMMY
        bcc @got
        ldy #4                  ; the next, round to 0 past the mask
        lda [p1],y
        cmp ht_slot
        beq @wrap
        inc ht_slot
        bra @l
@wrap:  stz ht_slot
        bra @l
@got:   pha                     ; the slot: a dummy for it
        ora #HT_DUMMY
        sta [p1],y
        pla
        jsr ent_off
        clc
        adc #4
        tay
        lda [p2],y              ; r0 = the key; the entry dead
        sta r0
        lda #$0000
        sta [p2],y
        iny
        iny
        lda [p2],y
        sta r0+2
        lda #$0000
        sta [p2],y
        ldy #4
        lda [t3],y
        dec a
        sta [t3],y
        lda ht_slot
        inc a
        ldy #16
        sta [t3],y
        rts

; set.clear(): empty (the finger stays, as CPython's).
sm_clear:
        jsr mt_none
        jsr st_self3
        ldy #4
        lda #$0000
@z:     sta [t3],y
        iny
        iny
        cpy #16
        bne @z
        jmp ret_none

; set.copy() / frozenset.copy() (a frozenset: itself).
sm_copy:
        jsr mt_none
        lda #0
        jsr mt_arg
        jsr ts_type
        cmp #TY_FROZENSET
        bne @set
        jmp mt_t0_r0
@set:   jmp st_copy

; r0 = t0.
; Entry A16 I16; exit A16 I16. A clobbered.
mt_t0_r0:
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts

; Note set method A (J_*) in the restart record (RS_SMETH: an instance's
; __hash__ or __eq__ met in it runs it as the prelude's <hset>, U14b),
; when X is nonzero its arguments' native iterators drained first (it
; takes all of each anyway: bi_drain); when X is 0 (issuperset,
; isdisjoint: they may stop part-way) not at all if one is an iterator.
; Entry A16 I16; exit A16 I16. A, X, Y, t0-t2, p0-p2 clobbered.
sm_rec: pha
        phx
        lda #1
        pha                     ; 1,s: the argument; 3,s: drain?
@l:     lda 1,s
        cmp bi_argc
        bcs @d
        jsr mt_arg
        lda 3,s
        beq @ty
        lda 1,s
        asl a
        asl a
        tax
        jsl bi_drain_l
@ty:    jsr ts_type
        cmp #TY_ITER
        bne @nx
        pla                     ; an iterator, not drained (CALL_EX's, an
        pla                     ; instance's): no record
        pla
        jmp rs_clear
@nx:    lda 1,s
        inc a
        sta 1,s
        bra @l
@d:     pla
        pla
@r:     pla
        clc
        adc #RS_SMETH
        ldx #2
        jmp rs_set

; set.update(*others)
sm_update:
        lda #J_UPDATE
        ldx #1
        jsr sm_rec
        lda #0
        jsr mt_arg
        jsr mt_t0_r0
        jsr hb_begin
        lda #1
        pha
@l:     lda 1,s
        cmp bi_argc
        bcs @x
        jsr mt_arg
        lda t0                  ; (itself: nothing to do)
        cmp [bi_args]
        bne @go
        ldy #2
        lda t0+2
        cmp [bi_args],y
        beq @next
@go:    jsr held_t3
        jsr hs_update
@next:  lda 1,s
        inc a
        sta 1,s
        bra @l
@x:     pla
        jsr hb_end
        jsr gc_drop
        jmp ret_none

; set.union(*others): a copy, updated from each (not from itself).
sm_union:
        lda #J_UNION
        ldx #1
        jsr sm_rec
        lda #0
        jsr mt_arg
        jsr st_copy
        jsr p0_r0_hold
        lda #1
        pha
@l:     lda 1,s
        cmp bi_argc
        bcs @x
        jsr mt_arg
        lda t0
        cmp [bi_args]
        bne @go
        ldy #2
        lda t0+2
        cmp [bi_args],y
        beq @next
@go:    jsr hb_resume           ; (the copy: a builder's again)
        jsr held_t3
        jsr hs_update
        jsr hb_end
@next:  lda 1,s
        inc a
        sta 1,s
        bra @l
@x:     pla
        jsr st_newest
        jmp gc_drop

; r0 = the newest hold.
; Entry A16 I16; exit A16 I16. A, X clobbered.
st_newest:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta r0
        lda f:gc_tmp-2,x
        sta r0+2
        rts

; set.intersection(*others): each in turn, from self (none: a copy).
sm_intersection:
        lda #J_INTERSECTION
        ldx #1
        jsr sm_rec
sm_inter_go:                    ; (intersection_update's, its record its own)
        lda #0
        jsr mt_arg
        lda bi_argc
        cmp #2
        bcs @some
        jmp st_copy
@some:  jsr mt_t0_r0            ; r0: the result so far (self: no hold)
        lda #1
        pha
        lda #0
        pha                     ; 1,s: held?, 3,s: the next argument
@l:     lda 3,s
        cmp bi_argc
        bcs @x
        jsr mt_arg              ; t1 = it, t0 = the result so far
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr st_intersect
        lda 1,s                 ; the old one goes, the new one is held
        beq @hold
        jsr gc_drop
@hold:  jsr p0_r0_hold
        lda #1
        sta 1,s
        lda 3,s
        inc a
        sta 3,s
        bra @l
@x:     pla
        pla
        jsr st_newest
        jmp gc_drop

; set.difference(*others): from self less the first, then less each.
sm_difference:
        lda #J_DIFFERENCE
        ldx #1
        jsr sm_rec
        lda #0
        jsr mt_arg
        lda bi_argc
        cmp #2
        bcs @some
        jmp st_copy
@some:  lda #1
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr mt_arg
        jsr st_difference
        jsr p0_r0_hold
        lda #2
        pha
@l:     lda 1,s
        cmp bi_argc
        bcs @x
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr st_newest
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr st_diff_update
        lda 1,s
        inc a
        sta 1,s
        bra @l
@x:     pla
        jsr st_newest
        jmp gc_drop

; set.symmetric_difference(other)
sm_symdiff:
        lda #J_SYMDIFF
        ldx #1
        jsr sm_rec
        jsr mt_one
        jsr st_args01
        jmp st_symdiff

; set.intersection_update(*others): the intersection, then its body and
; self's swapped (set_swap_bodies: used, fill, table, entries; self's
; finger stays).
sm_intersection_update:
        lda #J_INTERSECTION_UPDATE
        ldx #1
        jsr sm_rec
        jsr sm_inter_go
        lda #0
        jsr mt_arg
        ldy #4
@s:     lda [r0],y
        tax
        lda [t0],y
        sta [r0],y
        txa
        sta [t0],y
        iny
        iny
        cpy #16
        bne @s
        jmp ret_none

; set.difference_update(*others): each taken from self in turn.
sm_difference_update:
        lda #J_DIFFERENCE_UPDATE
        ldx #1
        jsr sm_rec
        lda #1
        pha
@l:     lda 1,s
        cmp bi_argc
        bcs @x
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr mt_arg
        jsr st_diff_update
        lda 1,s
        inc a
        sta 1,s
        bra @l
@x:     pla
        jmp ret_none

; set.symmetric_difference_update(other) (set_symmetric_difference_update):
; itself: cleared. Else each key of other is taken out of self, or put
; in when absent: a dict's in its order, a set's slot by slot, anything
; else's from a set made of it first.
sm_symdiff_update:
        lda #J_SYMDIFF_UPDATE
        ldx #1
        jsr sm_rec
        jsr mt_one
        jsr st_args01           ; t0 = self, t1 = other
        jsr is_same
        bcc @go
        jsr st_diff_update      ; (itself: cleared)
        jmp ret_none
@go:    lda #$0000              ; 1,s: a set made of other is held
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ts_type
        cmp #TY_DICT
        beq @src
        jsr st_any
        bcs @src
        lda #TY_SET             ; a set of its items
        jsr ht_new
        jsr p0_r0
        jsr hb_begin
        lda #1
        jsr mt_arg
        jsr held_t3
        jsr hs_update
        jsr hb_end
        lda #1
        sta 1,s
        lda r0
        sta t0
        lda r0+2
        sta t0+2
@src:   lda t0                  ; (an instance in self or the source:
        sta t1                  ; in bytecode, U14b)
        lda t0+2
        sta t1+2
        lda #0
        jsr mt_arg
        jsr st_xorscan
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        lda t0+2                ; 5,s 7,s: the source
        pha
        lda t0
        pha
        lda #0                  ; self, the builder
        jsr mt_arg
        jsr mt_t0_r0
        jsr hb_begin
        lda #$0000              ; 1,s: where the walk is
        pha
        lda 3,s
        sta t0
        lda 5,s
        sta t0+2
        jsr ts_type
        cmp #TY_DICT
        beq @dw
@w:     lda 3,s                 ; a set: slot by slot
        sta t3
        lda 5,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @done
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry
        jsr st_toggle
        bra @w
@dw:    lda 3,s                 ; a dict: entry by entry
        sta t3
        lda 5,s
        sta t3+2
        ldy #10
        lda [t3],y
        beq @done
        ldy #6
        lda [t3],y
        cmp 1,s
        beq @done
        bcc @done
        jsr ht_ptrs
        lda 1,s
        pha
        inc a
        sta 3,s
        pla
        jsr st_entry
        lda t0
        ora t0+2
        beq @dw                 ; (deleted)
        jsr st_toggle
        bra @dw
@done:  pla
        pla
        pla
        jsr hb_end
        jsr gc_drop
        pla
        beq @x
        jsr gc_drop
@x:     jmp ret_none

; ^= and symmetric_difference_update take keys out and put them in, in
; place, so they can't be run again: when the set t0 or the set or dict
; t1 holds an instance, a frame is needed before anything changes (the
; record's op in bytecode, U14b), whatever its class (classify-at-entry).
; Entry A16 I16; exit A16 I16. A, X, Y, t3, p2, m0 clobbered; t0, t1 kept.
st_xorscan:
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        jsr @scan
        lda t1
        sta t3
        lda t1+2
        sta t3+2
@scan:  ldy #12                 ; its entries' keys
        lda [t3],y
        sta p2
        ldy #14
        lda [t3],y
        sta p2+2
        ora p2
        beq @x
        ldy #6
        lda [t3],y
        tax                     ; X: entries left
        ldy #10                 ; (the first's key, its high word)
@l:     txa
        beq @x
        dex
        lda [p2],y
        beq @n                  ; (deleted, or an immediate)
        pha
        dey
        dey
        lda [p2],y
        iny
        iny
        bit #$0003
        bne @n1
        sta m0
        pla
        sta m0+2
        lda [m0]
        and #$00FF
        cmp #TY_INST
        beq @f
        cmp #TY_EXC             ; (any exception: <hset> hashes it as
        bne @n                  ; CPython does)
@f:     jmp ts_frame_needed
@n1:    pla
@n:     tya
        clc
        adc #12
        tay
        bra @l
@x:     rts

; Take the key t0 (hash t2) out of the builder's set, or put it in when
; it is absent.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_toggle:
        jsr held_t3
        jsr ht_del_h
        bcs @x
        jsr held_t3
        jsr ht_add_h
@x:     rts

; t0 = self, t1 = argument 1.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
st_args01:
        lda #1
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jmp mt_arg

; set.issubset(other): a set, item by item; anything else, through the
; intersection (as CPython's).
sm_issubset:
        lda #J_ISSUBSET
        ldx #1
        jsr sm_rec
        jsr mt_one
        jsr st_args01
        lda t0+2
        pha
        lda t0
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr st_any
        pla
        sta t0
        pla
        sta t0+2
        bcc @inter
        jsr st_subset
        jmp ret_bool
@inter: jsr st_intersect        ; len(self & other) == len(self)
        lda r0
        sta t1
        lda r0+2
        sta t1+2
        lda #0
        jsr mt_arg
        jsr st_len0
        cmp [t1],y
        beq @t
        clc
        jmp ret_bool
@t:     sec
        jmp ret_bool

; set.issuperset(other): other a set, other.issubset(self); else each
; of its items in self.
sm_issuperset:
        lda #J_ISSUPERSET
        ldx #0
        jsr sm_rec
        jsr mt_one
        jsr st_args01
        lda t1+2
        pha
        lda t1
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr st_any
        pla
        sta t1
        pla
        sta t1+2
        php
        lda #0                  ; (t0 = self again)
        jsr mt_arg
        plp
        bcc @iter
        jsr ts_swap01
        jsr st_subset
        jmp ret_bool
@iter:  sec                     ; every item of other in self
        jmp st_each_in

; set.isdisjoint(other): no item in both.
sm_isdisjoint:
        lda #J_ISDISJOINT
        ldx #0
        jsr sm_rec

        jsr mt_one
        jsr st_args01
        jsr is_same
        bcc @two
        jsr st_len0             ; itself: when empty
        cmp #1
        jmp ret_notbool
@two:   lda t1+2
        pha
        lda t1
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr st_any
        pla
        sta t1
        pla
        sta t1+2
        bcs @sets
        clc                     ; any iterable: none of its items in self
        bra st_each_in
@sets:  lda #0                  ; walk the smaller, look in the larger
        jsr mt_arg
        jsr st_len0
        pha
        jsr st_len1
        cmp 1,s
        pla
        bcs @walk
        jsr ts_swap01           ; (t0 the smaller)
@walk:  lda t1+2
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha
        lda #$0000
        pha                     ; 1,s slot; 3,s 5,s walked; 7,s 9,s looked in
@w:     lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @yes
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry
        lda 7,s
        sta t3
        lda 9,s
        sta t3+2
        jsr st_has
        bcc @w
        clc                     ; one in both: not disjoint
        bra @end
@yes:   sec
@end:   pla
        pla
        pla
        pla
        pla
        jmp ret_bool

; r0 = True when each item of the iterable t1 is (carry set) / none of
; them is (carry clear) in the set self.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
st_each_in:
        lda #0
        rol a
        pha                     ; 1,s: 1 = all in, 0 = none in
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ts_iter
        jsr p0_r0_hold
@l:     jsr vm_poll
        jsr st_newest
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr ts_next
        bcs @item
        beq @end
        jmp ts_frame_needed
@item:  jsr p0_r0_hold
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr st_selfin           ; (t3 = self)
        php
        jsr gc_drop
        plp
        lda #0
        rol a
        cmp 1,s
        beq @l                  ; as wanted: on
        jsr gc_drop             ; not: the answer is no
        pla
        clc
        jmp ret_bool
@end:   jsr gc_drop
        pla
        sec
        jmp ret_bool

; Carry set when t0 (hash t2) is in the set self (t3 = self).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
st_selfin:
        lda [bi_args]
        sta t3
        ldy #2
        lda [bi_args],y
        sta t3+2
        jmp st_has


; ---- the set operators -------------------------------------------------------

; From ts_binary (err_op, bin_inpl set): when the operation is one the
; set types answer (- & ^ | and < <= > >=) and t0 or t1 is set-like (a
; set, a frozenset, or a dict's keys or items view), go to set_binary;
; dict | dict to dict_or. Otherwise back, nothing changed.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
sb_try: lda err_op
        cmp #B_SUB
        beq @set
        cmp #B_AND
        bcs @set
        cmp #B_LT
        bcc @no
        cmp #B_GE+1
        bcs @no
@set:   jsr sb_like0
        bcs @go
        jsr sb_like1
        bcs @go
        lda err_op
        cmp #B_OR
        bne @no
        jsr ts_type
        cmp #TY_DICT
        bne @no
        pla                     ; (ts_binary's caller gets the result)
        jmp dict_or
@go:    pla
        jmp set_binary
@no:    rts

; Carry set when t0 (sb_view0) / t1 (sb_view1) is a dict's keys or
; items view.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
sb_view1:
        jsr ts_swap01
        jsr sb_view0
        php
        jsr ts_swap01
        plp
        rts
sb_view0:
        jsr ts_type
        cmp #TY_VIEW
        bne @no
        ldy #4
        lda [t0],y
        lsr a
        cmp #VK_VALUES
        beq @no
        sec
        rts
@no:    clc
        rts

; Carry set when t0 (sb_like0) / t1 (sb_like1) is set-like.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
sb_like1:
        jsr ts_swap01
        jsr sb_like0
        php
        jsr ts_swap01
        plp
        rts
sb_like0:
        jsr st_any
        bcs @x
        cmp #TY_VIEW
        bne @no
        ldy #4                  ; keys or items, not values
        lda [t0],y
        lsr a
        cmp #VK_VALUES
        beq @no
        sec
@x:     rts
@no:    clc
        rts

; t0 <op> t1 for set-likes, as CPython's set and dict-view operators:
; & | ^ - make a new set of t0's type (a view's: set); augmented, a set
; changes in place (set_iand, _ior, _isub, _ixor); < <= > >= are proper
; and plain subset / superset. Both must be set-like: else
; "unsupported operand type(s)" or, comparing, "'<' not supported".
; Views are made sets first (held). Never returns to ts_binary: its
; caller gets r0.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
set_binary:
        lda err_a               ; the operands as given (a bool stays one)
        sta t0
        lda err_a+2
        sta t0+2
        lda err_b
        sta t1
        lda err_b+2
        sta t1+2
        lda f:gc_tmpn
        pha                     ; 1,s: the holds at entry
        lda err_op              ; < <= > >=: two set-likes
        cmp #B_LT
        bcc @ops
        cmp #B_GE+1
        bcs @ops
        jsr sb_like0
        bcc @bad0
        jsr sb_like1
        bcs @both
@bad0:  brl @bad
@ops:   jsr sb_view0            ; & | ^ - with a view: the other side may
        bcs @anyit              ; be any iterable (dictviews_and ...)
        jsr sb_view1
        bcs @anyit
        jsr st_any              ; else two sets or frozensets
        bcc @bad0
        jsr ts_swap01
        jsr st_any
        php
        jsr ts_swap01
        plp
        bcc @bad0
@both:  lda #$0000              ; 3,s (after it): t0 was a set (in place?)
        pha
        jsr ts_type
        cmp #TY_SET
        bne @nset
        lda #$0001
        sta 1,s
@nset:  jsr ts_type             ; views: sets of their items
        cmp #TY_VIEW
        bne @v1
        jsr sb_view_set
        jsr st_newest
        lda r0
        sta t0
        lda r0+2
        sta t0+2
@v1:    jsr ts_swap01
        jsr ts_type
        cmp #TY_VIEW
        bne @v2
        jsr sb_view_set
        jsr st_newest
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        bra @v2
@anyit: lda #$0000              ; (with a view: never in place; the
        pha                     ; result a set, as dictviews_and's)
        jsr ts_type             ; each side not a set: a set of its items
        cmp #TY_SET
        beq @a1
        jsr sb_view_set
        jsr st_newest
        lda r0
        sta t0
        lda r0+2
        sta t0+2
@a1:    jsr ts_swap01
        jsr ts_type
        cmp #TY_SET
        beq @v2
        jsr sb_view_set
        jsr st_newest
        lda r0
        sta t0
        lda r0+2
        sta t0+2
@v2:    jsr ts_swap01
        lda err_op
        cmp #B_LT
        bcc @op
        cmp #B_GE+1
        bcs @op
        jmp sb_compare
@op:    lda f:bin_inpl          ; in place: a set, augmented
        and 1,s
        bne @inpl
        lda err_op
        cmp #B_AND
        bne @n1
        jsr st_intersect
        bra @done
@n1:    cmp #B_SUB
        bne @n2
        jsr st_difference
        bra @done
@n2:    cmp #B_XOR
        bne @n3
        jsr st_symdiff
        bra @done
@n3:    jsr sb_union
@done:  pla
        pla                     ; the holds go (r0 is not allocated over)
        sta f:gc_tmpn
        rts
@inpl:  lda err_op
        cmp #B_SUB
        bne @i1
        jsr st_diff_update      ; (itself: cleared)
        bra @self
@i1:    cmp #B_AND
        bne @i2
        jsr sb_iand
        bra @self
@i2:    cmp #B_XOR
        bne @i3
        jsr sb_ixor
        bra @self
@i3:    jsr sb_ior
@self:  lda err_a                 ; r0 = the set itself
        sta r0
        lda err_a+2
        sta r0+2
        bra @done
@bad:   pla
        lda err_op
        cmp #B_LT
        bcc @nop
        cmp #B_GE+1
        bcs @nop
        ldx #ec_compare & $FFFF
        jmp ts_raise_fc
@nop:   jmp bin_err

; < <= > >= of two sets (t0, t1): A = err_op. r0 = True or False; the
; holds go as set_binary's do (1,s and 3,s of its caller's frame).
sb_compare:
        cmp #B_GT
        bcc @le                 ; < <=: t0 within t1
        jsr ts_swap01           ; > >=: t1 within t0
@le:    lda err_op
        and #$0001              ; B_LT 7, B_GT 9: proper (odd)
        beq @sub
        jsr st_len0             ; proper: t0 smaller
        sta m0
        jsr st_len1
        cmp m0
        bcc @no
        beq @no
@sub:   jsr st_subset
        bcs @yes
@no:    clc
        bra @r
@yes:   sec
@r:     jsr ret_bool
        pla
        pla
        sta f:gc_tmpn
        rts

; r0 = a new set of the items of the view t0, held.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sb_view_set:
        lda t1+2
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha
        lda #TY_SET
        jsr ht_new
        jsr hb_begin
        pla
        sta t0
        pla
        sta t0+2
        jsr held_t3
        jsr hs_update
        jsr hb_end
        pla
        sta t1
        pla
        sta t1+2
        rts

; r0 = t0 | t1 (set_or): a copy of t0, then t1's items (not itself).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sb_union:
        lda t1+2
        pha
        lda t1
        pha
        jsr st_copy
        jsr p0_r0_hold
        pla
        sta t0
        pla
        sta t0+2
        jsr hb_resume           ; (the copy: a builder's again)
        jsr held_t3
        jsr hs_update
        jsr hb_end
        jmp gc_drop

; t0 |= t1, in place (set_ior; t1 itself: nothing to do).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sb_ior: jsr is_same
        bcs @x
        lda t1+2
        pha
        lda t1
        pha
        jsr mt_t0_r0
        jsr hb_begin
        pla
        sta t0
        pla
        sta t0+2
        jsr held_t3
        jsr hs_update
        jsr hb_end
        jmp gc_drop
@x:     rts

; t0 &= t1, in place (set_iand): the intersection, then its body and
; t0's swapped, as sm_intersection_update.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sb_iand:
        lda t0+2
        pha
        lda t0
        pha
        jsr st_intersect
        pla
        sta t0
        pla
        sta t0+2
        ldy #4
@s:     lda [r0],y
        tax
        lda [t0],y
        sta [r0],y
        txa
        sta [t0],y
        iny
        iny
        cpy #16
        bne @s
        rts

; t0 ^= t1, in place (set_ixor: itself cleared; else t1's items toggled
; in, slot by slot).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sb_ixor:
        jsr is_same
        bcc @go
        jmp st_diff_update
@go:    jsr st_xorscan          ; (an instance: in bytecode, U14b)
        lda t1+2                ; 5,s 3,s: the source
        pha
        lda t1
        pha
        jsr mt_t0_r0            ; the target, the builder
        jsr hb_begin
        lda #$0000
        pha                     ; 1,s: the next slot
@w:     lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        lda 1,s
        jsr st_live
        bcs @end
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        cmp #$FFFF
        beq @w
        jsr st_entry
        jsr st_toggle
        bra @w
@end:   pla
        pla
        pla
        jsr hb_end
        jmp gc_drop
