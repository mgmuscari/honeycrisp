; =====================================================================
; Dict methods and views (dict.keys(), values(), items(): TY_VIEW, a
; kind and the dict, iterated by hash.s nx_dict).
; =====================================================================

VK_KEYS    = 0
VK_VALUES  = 1
VK_ITEMS   = 2

; For a values or items iterator t0 that just found entry t1 of the
; dict t3 (key in r0): r0 = the value, or a new (key, value) tuple.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
dt_yield:
        ldy #4
        lda [t0],y
        cmp #IT_DVALUES
        beq @val
        cmp #IT_RDVALUES
        beq @val
        cmp #IT_DITEMS
        beq @item
        cmp #IT_RDITEMS
        beq @item
        rts
@val:   jsr dt_entry            ; (Y: at the value)
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts
@item:  lda #2                  ; (the dict keeps both alive meanwhile)
        jsr tp_new
        jsr dt_entry
        dey
        dey
        dey
        dey                     ; (the key)
        ldx #8                  ; to the tuple's cells, +8 .. +16
@c:     lda [p2],y
        phy
        txy
        sta [p0],y
        ply
        iny
        iny
        inx
        inx
        cpx #16
        bne @c
        jmp p0_r0

; p2 = the entries of the dict t3, Y = the offset of entry t1's value.
; Entry A16 I16; exit A16 I16. A clobbered.
dt_entry:
        jsr ht_ptrs
        lda t1
        jsr ent_off
        clc
        adc #8
        tay
        rts

; ---- views ------------------------------------------------------------------

; dict.keys() / values() / items(): a view of the dict self.
dm_keys:
        lda #VK_KEYS
        bra dm_view
dm_values:
        lda #VK_VALUES
        bra dm_view
dm_items:
        lda #VK_ITEMS
dm_view:
        pha
        jsr mt_none
        lda #12
        ldx #TY_VIEW
        jsr ts_alloc
        pla
        sec
        rol a
        ldy #4
        sta [p0],y
        lda #$0000
        iny
        iny
        sta [p0],y
        lda #0
        jsr mt_arg
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        jmp p0_r0

; r0 = an iterator over the view t0: the dict's, giving keys, values or
; items by the view's kind.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2, t3 clobbered (t0 kept).
vw_iter:
        jsr vw_kind
        tax
        lda vw_its,x
        and #$00FF
        pha
        lda t0+2                ; ts_iter over the dict, then the kind
        pha
        lda t0
        pha
        lda t3
        sta t0
        lda t3+2
        sta t0+2
        jsr ts_iter
        pla
        sta t0
        pla
        sta t0+2
        pla
        ldy #4
        sta [p0],y
        rts
vw_its: .byte IT_DICT, IT_DVALUES, IT_DITEMS

; A = the kind (VK_*) of the view t0 (p2), t3 = its dict.
; Entry A16 I16; exit A16 I16. Y clobbered.
vw_kind:
        ldy #8
        lda [t0],y
        sta t3
        iny
        iny
        lda [t0],y
        sta t3+2
        ldy #4
        lda [t0],y
        lsr a
        rts

; Print the view t0: dict_keys([...]), dict_values([...]),
; dict_items([(k, v), ...]).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered (t0 kept).
vw_print:
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_reprdepth & $FFFF
        jmp ts_raise_fc
@room:  jsr ts_typename
        jsr ts_puts
        ldx #s_vopen & $FFFF
        jsr ts_puts
        lda t0+2
        pha
        lda t0
        pha                     ; 5,s: the view
        lda #$0000
        pha                     ; 3,s: items printed
        pha                     ; 1,s: the next entry
@l:     lda 5,s
        sta t0
        lda 7,s
        sta t0+2
        jsr vw_kind
        ldy #6
        lda 1,s
        cmp [t3],y
        bcs @end
        inc a
        sta 1,s
        dec a
        sta t1
        jsr dt_entry            ; (Y at the value; key 4 before)
        dey
        dey
        dey
        dey
        lda [p2],y
        iny
        iny
        ora [p2],y
        beq @l                  ; deleted
        lda 3,s
        beq @first
        ldx #s_comma & $FFFF
        jsr ts_puts
@first: lda 3,s
        inc a
        sta 3,s
        lda 5,s
        sta t0
        lda 7,s
        sta t0+2
        jsr vw_kind
        cmp #VK_ITEMS
        bne @one
        lda #'('
        jsr ts_putc
        lda #4
        jsr @cell
        ldx #s_comma & $FFFF
        jsr ts_puts
        lda #8
        jsr @cell
        lda #')'
        jsr ts_putc
        bra @l
@one:   asl a                   ; keys: +4, values: +8
        asl a
        adc #4
        jsr @cell
        bra @l
@end:   pla
        pla
        pla
        sta t0
        pla
        sta t0+2
        ldx #s_vclose & $FFFF
        jmp ts_puts
@cell:  pha                     ; print the repr of the entry's cell at A
        lda 9,s                 ; (the view, under this call and A)
        sta t0
        lda 11,s
        sta t0+2
        jsr vw_kind
        jsr ht_ptrs
        lda 5,s                 ; (the next entry: this one + 1)
        dec a
        jsr ent_off
        clc
        adc 1,s
        tay
        pla
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        sta t0+2
        stx t0
        jmp ts_print_repr

; Carry set when t0 is in the view t1: a key (a lookup), a (key, value)
; pair whose key is there with an equal value, or a value equal to one.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
vw_contains:
        lda t0
        pha
        lda t0+2
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr vw_kind
        tax
        pla
        sta t0+2
        pla
        sta t0
        lda t3                  ; t1 = the dict
        sta t1
        lda t3+2
        sta t1+2
        cpx #VK_KEYS
        bne @nk
        jmp ht_contains
@nk:    cpx #VK_ITEMS
        beq @items
        lda #0                  ; values: each, by ts_eq (restartable)
        pha
@vl:    lda t1
        sta t3
        lda t1+2
        sta t3+2
        ldy #6
        lda 1,s
        cmp [t3],y
        bcs @vno
        inc a
        sta 1,s
        dec a
        pha
        jsr ht_ptrs
        pla
        jsr ent_off
        tay
        iny
        iny
        iny
        iny
        lda [p2],y
        iny
        iny
        ora [p2],y
        beq @vl                 ; deleted
        iny
        iny
        lda t1+2                ; (ts_eq takes t0 and the value in t1)
        pha
        lda t1
        pha
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        jsr ts_eq
        pla
        sta t1
        pla
        sta t1+2
        bcc @vl
        pla
        sec
        rts
@vno:   pla
        clc
        rts
@items: jsr ts_type             ; a tuple of 2, or not in it
        cmp #TY_TUPLE
        bne @no
        ldy #4
        lda [t0],y
        cmp #2
        bne @no
        lda t0+2                ; the key's entry
        pha
        lda t0
        pha
        ldy #8
        lda [t0],y
        tax
        ldy #10
        lda [t0],y
        sta t0+2
        stx t0
        jsr ht_contains
        tax                     ; (the entry)
        pla
        sta t0
        pla
        sta t0+2
        bcc @no
        txa
        jsr ent_off             ; ... and its value equal?
        clc
        adc #8
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        ldy #12
        lda [t0],y
        tax
        ldy #14
        lda [t0],y
        sta t0+2
        stx t0
        jmp ts_eq
@no:    clc
        rts

; Carry set when the view t0 equals t1 as CPython's set-like views do:
; a keys or items view equals a set, a frozenset or a view of the same
; kind with the same items (each of t0's in t1); values views only
; themselves. restartable: it only reads (an items view makes tuples).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
vw_eq:  jsr ts_type             ; (t0 the view)
        cmp #TY_VIEW
        beq @t0v
        jsr ts_swap01           ; (the view first)
@t0v:   jsr vw_kind
        cmp #VK_VALUES
        beq @not
        pha                     ; t1: a set, frozenset, or same-kind view
        jsr ts_type1
        cmp #TY_SET
        beq @ok
        cmp #TY_FROZENSET
        beq @ok
        cmp #TY_VIEW
        bne @not1
        ldy #4
        lda [t1],y
        lsr a
        cmp 1,s
        beq @ok
@not1:  pla
@not:   clc
        rts
@ok:    pla
        jsr ts_len              ; the same size?
        lda m0
        pha
        lda t0                  ; (t1's length)
        pha
        lda t0+2
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ts_len
        pla
        sta t0+2
        pla
        sta t0
        pla
        cmp m0
        bne @no
        lda t1+2                ; each of t0's in t1
        pha
        lda t1
        pha
        jsr ts_iter
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold
@l:     lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        jsr ts_next
        bcc @end
        lda r0                  ; (held while ts_contains runs)
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        lda 1,s
        sta t1
        lda 3,s
        sta t1+2
        jsr ts_contains
        php
        jsr gc_drop
        plp
        bcs @l
        jsr gc_drop
        pla
        pla
        clc
        rts
@end:   jsr gc_drop
        pla
        pla
        sec
        rts
@no1:   pla
@no:    clc
        rts

; ---- methods ------------------------------------------------------------------

; dict.get(key[, default=None])
dm_get: ldx #1
        ldy #2
        jsr mt_range
        lda #RS_HMETH+J_GET       ; (an instance's __hash__: <hop>, U14)
        ldx #2
        jsr rs_set
        jsr dm_find
        bcs @x
        lda #C_NONE             ; the default
        sta r0
        stz r0+2
        lda bi_argc
        cmp #3
        bcc @x
        lda #2
        jsr mt_arg
        lda t0
        sta r0
        lda t0+2
        sta r0+2
@x:     rts

; Carry set when argument 1 is a key of the dict self: r0 = its value
; (t3 = the dict, A = the entry); carry clear when it is not.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dm_find:
        lda #0
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #1
        jsr mt_arg
        jsr ht_contains         ; (t3 = the dict)
        bcc @no
        pha
        jsr ent_off
        clc
        adc #8
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        pla
        sec
@no:    rts

; dict.pop(key[, default])
dm_pop: ldx #1
        ldy #2
        jsr mt_range
        lda #RS_HMETH+J_POP       ; (an instance's __hash__: <hop>, U14)
        ldx #2
        jsr rs_set
        jsr dm_find
        bcc @miss
        lda r0                  ; (the value, held while the key goes)
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold
        lda #1
        jsr mt_arg
        jsr ht_del
        jsr gc_drop
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts
@miss:  lda bi_argc
        cmp #3
        bcc @key
        lda #2
        jsr mt_arg
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts
@key:   lda #1
        jsr mt_arg
        lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        ldx #e_keyerror & $FFFF
        jmp ts_raise

; dict.setdefault(key[, default=None])
dm_setdefault:
        ldx #1
        ldy #2
        jsr mt_range
        lda #RS_HMETH+J_SETDEFAULT       ; (an instance's __hash__: <hop>, U14)
        ldx #2
        jsr rs_set
        jsr dm_find
        bcs @x
        lda #C_NONE             ; t1 = the default
        sta t1
        stz t1+2
        lda bi_argc
        cmp #3
        bcc @put
        lda #2
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
@put:   lda #1                  ; (key and default: roots on the stack)
        jsr mt_arg
        jsr ht_add              ; (t3 = the dict, from dm_find)
        lda t1
        sta r0
        lda t1+2
        sta r0+2
@x:     rts

; dict.update([other], **kwargs)
dm_update:
        ldx #0
        ldy #1
        jsr mt_range
        lda bi_argc             ; (an instance's __hash__: <hmap>, U14b;
        cmp #2                  ; an iterator drained first)
        bcc @rec
        lda #1
        jsr mt_arg
        ldx #4
        jsl bi_drain_l
        jsr ts_type             ; (still an iterator: CALL_EX's: no record)
        cmp #TY_ITER
        beq @nor
@rec:   lda #RS_HMETH+J_UPDATE
        ldx #2
        jsr rs_set
@nor:   lda #0
        jsr mt_arg
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr hb_begin            ; (self, as the builder's dict)
        lda bi_argc
        cmp #2
        bcc @kw
        lda #4                  ; its source: argument 1
        sta f:hd_src
        jsr hd_merge
@kw:    jsr hd_kwargs
        jsr hb_end
        jsr gc_drop
        jmp ret_none

; Add the keyword arguments to the builder's dict: their names as str
; keys.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
hd_kwargs:
        lda #$0000
        pha                     ; 1,s: the next keyword
@l:     lda 1,s
        cmp f:bi_kwc
        bcs @x
        asl a
        asl a
        adc #8
        tay
        lda f:bi_kwt
        sta p2
        lda f:bi_kwt+2
        sta p2+2
        lda [p2],y
        lsr a
        lsr a
        jsr nm_str              ; r0 = its name, a new str, held
        jsr p0_hold
        lda 1,s                 ; its value
        clc
        adc bi_argc
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t1
        iny
        iny
        lda [bi_args],y
        sta t1+2
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr held_t3
        jsr ht_add
        jsr gc_drop
        lda 1,s
        inc a
        sta 1,s
        bra @l
@x:     pla
        rts

; r0 = p0 = the str of the name with index A. A class's and a dunder's
; names (CN_*, DN_*: cn_first on) have theirs in ROM (dunders.s cn_strs),
; so a dunder's lookup never allocates and an operand held only in t0
; survives it (#58.2). The rest: one str per name, kept in a small cache
; (nm_cache: NM_CLINES lines of [str, 2n + 1], a root of the collector),
; so a lookup by name allocates nothing once its str is made (#38.3). A
; str never changes once made, so sharing it is safe (CPython interns
; names too).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
nm_str: pha                     ; 3,s: the name
        sec                     ; a class's or a dunder's: in ROM
        sbc f:cn_first
        cmp #CN_N+DN_N
        bcs @cache
        asl a                   ; (NS_SIZE: 20 = 16 + 4)
        asl a
        sta p0
        asl a
        asl a
        clc
        adc p0
        adc #cn_strs & $FFFF
        sta p0
        lda #^cn_strs
        sta p0+2
        pla
        jmp p0_r0
        .assert NS_SIZE = 20, "nm_str's slot arithmetic"
@cache: lda 1,s
        and #NM_CLINES-1
        asl a
        asl a
        asl a
        adc #8
        pha                     ; 1,s: its line's offset in the tuple
        lda f:nm_cache+2
        beq @make
        sta p2+2
        lda f:nm_cache
        sta p2
        lda 1,s
        tay
        iny
        iny
        iny
        iny
        lda 3,s                 ; the line's name: this one?
        asl a
        ora #$0001
        cmp [p2],y
        bne @new
        dey
        dey
        dey
        dey
        lda [p2],y
        sta p0
        iny
        iny
        lda [p2],y
        sta p0+2
        pla
        pla
        jmp p0_r0
@make:  lda #NM_CLINES*2        ; the cache, its lines empty (0)
        jsr tp_new
        ldy #8
        lda #$0000
@z:     sta [p0],y
        iny
        iny
        cpy #NM_CLINES*8+8
        bcc @z
        lda p0
        sta f:nm_cache
        lda p0+2
        sta f:nm_cache+2
@new:   lda 3,s                 ; a new str
        asl a
        tax
        lda f:nm_ent,x          ; (its text: the length, then the characters)
        tax
        inc a
        sta p1
        lda #^nm_text
        sta p1+2
        lda f:nm_text,x
        and #$00FF
        pha
        jsr str_new
        pla
        sta p2                  ; (a count)
        ldy #$0000
        M8
@c:     cpy p2
        beq @in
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
@in:    M16
        lda f:nm_cache          ; into its line
        sta p2
        lda f:nm_cache+2
        sta p2+2
        lda 1,s
        tay
        lda p0
        sta [p2],y
        iny
        iny
        lda p0+2
        sta [p2],y
        iny
        iny
        lda 3,s
        asl a
        ora #$0001
        sta [p2],y
        iny
        iny
        lda #$0000
        sta [p2],y
        pla
        pla
        jmp p0_r0

; dict.copy(): a new dict with the same items, sized as dict_merge.
dm_copy:
        jsr mt_none
        lda #RS_HMETH+J_COPY    ; (an instance's __eq__ met copying a dict
        ldx #2                  ; with deleted entries: <hmap>, U14b)
        jsr rs_set
        lda #TY_DICT
        jsr ht_new
        jsr hb_begin
        lda #$0000
        sta f:hd_src
        jsr hd_merge
        jsr hb_end
        jmp gc_drop

; dict.clear(): empty, its table and entries gone.
dm_clear:
        jsr mt_none
        lda #0
        jsr mt_arg
        lda t0                  ; (a module's: the global cache, T6a U2)
        sta t3
        lda t0+2
        sta t3+2
        jsr ht_mod
        lda #$0000
        ldy #4
@z:     sta [t0],y
        iny
        iny
        cpy #16
        bne @z
        jmp ret_none

; dict.popitem(): the last item in, as (key, value), taken out.
dm_popitem:
        jsr mt_none
        lda #0
        jsr mt_arg
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        ldy #4
        lda [t3],y
        bne @some
        ldx #ec_popitem & $FFFF
        jmp ts_raise_fc
@some:  ldy #6                  ; the last live entry
        lda [t3],y
        sta t1
@back:  dec t1
        jsr dt_entry
        dey
        dey
        dey
        dey
        lda [p2],y
        iny
        iny
        ora [p2],y
        beq @back
        lda #2                  ; (key, value)
        jsr tp_new
        jsr dt_entry
        dey
        dey
        dey
        dey
        ldx #8
@c:     lda [p2],y
        phy
        txy
        sta [p0],y
        ply
        iny
        iny
        inx
        inx
        cpx #16
        bne @c
        jsr p0_r0
        jsr p0_hold             ; (held while its entry goes)
        lda r0                  ; t0 = the key: delete it, by its stored
        sta p2                  ; hash and itself (CPython hashes nothing
        lda r0+2                ; here, and no __eq__ runs: U14)
        sta p2+2
        ldy #8
        lda [p2],y
        sta t0
        ldy #10
        lda [p2],y
        sta t0+2
        jsr dt_entry
        tya
        sec
        sbc #8
        tay
        lda [p2],y
        sta t2
        iny
        iny
        lda [p2],y
        sta t2+2
        lda #$0001
        sta f:ht_noeq
        jsr ht_del_h
        lda #$0000
        sta f:ht_noeq
        lda t1                  ; and the entries end there (nentries)
        ldy #6
        sta [t3],y
        jsr gc_drop
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

s_vopen: .byte "([",0
s_vclose: .byte "])",0

; ---- dict | dict ------------------------------------------------------------

; t0 | t1 for a dict t0 (dict_or, 3.9+): a copy of t0, updated from the
; dict t1; augmented (dict_ior), t0 updated in place from t1, any
; mapping or iterable of pairs, as dict.update. hd_merge reads its
; sources as arguments: they are put in bo_args for it meanwhile.
; Never returns to ts_binary: its caller gets r0.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dict_or:
        lda f:bin_inpl
        bne @go
        jsr ts_type1            ; not in place: a dict only
        cmp #TY_DICT
        beq @go
        jmp bin_err
@go:    lda bi_args+2           ; (the call's arguments, if any, kept)
        pha
        lda bi_args
        pha
        lda t0
        sta f:bo_args
        lda t0+2
        sta f:bo_args+2
        lda t1
        sta f:bo_args+4
        lda t1+2
        sta f:bo_args+6
        lda #bo_args & $FFFF
        sta bi_args
        lda #^bo_args
        sta bi_args+2
        lda f:bin_inpl
        bne @inpl
        lda #TY_DICT            ; a new dict: t0's items, then t1's
        jsr ht_new
        jsr hb_begin
        lda #$0000
        sta f:hd_src
        jsr hd_merge
        bra @t1
@inpl:  jsr mt_t0_r0            ; t0 itself, the builder
        jsr hb_begin
@t1:    lda #$0004
        sta f:hd_src
        jsr hd_merge
        jsr hb_end
        jsr gc_drop
        pla
        sta bi_args
        pla
        sta bi_args+2
        rts
