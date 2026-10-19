; =====================================================================
; Hash tables: dict, set and frozenset share one layout.
;
; The object (TY_DICT, TY_SET, TY_FROZENSET): +4 used (live items), +6
; fill (entries appended, live or deleted), +8 the table (TY_HTAB; 0
; until the first item), +12 the entries (TY_CELLS).
; The table: +4 mask (slots - 1), +6 thresh (resize when fill reaches
; it: ceil(mask * 3 / 5)), +8 cap (entries the entries object holds),
; +10 the slots, 2 bytes each: $FFFF empty, an entry's index, or
; HT_DUMMY + the index of a deleted entry.
; An entry, 12 bytes: its hash (an int cell), the key, the value (0 in
; a set). A deleted entry's key is 0.
;
; Probing and resizing follow CPython's Objects/setobject.c: runs of
; LINEAR_PROBES = 9 slots, the next run at (i * 5 + 1 + perturb) & mask
; with the 64-bit hash shifted right 5 each time, the last dummy seen
; reused for a set, a resize to the smallest power of 2 above used * 4
; copying the old slots in table order. So a set of ints is laid out,
; and iterates, as CPython's; a dict iterates its entries, in insertion
; order. Lookup: the stored hash, then the same object, then ts_eq;
; a resize never computes a hash again.
; =====================================================================

HT_MAX     = (HEAP_BANK_END-4)/12   ; the most entries an entries object holds
HT_SLOTS_MAX = 16384                ; the most slots a table has
HT_DUMMY   = $8000
HT_MODNS   = 18                     ; a dict's +18: 1 when it is a module's
                                    ; namespace (T6a U2; ht_mod)
HT_SLOTS   = 10                     ; where a table's slots start
HASH_NONE  = $7950C841              ; hash(None), as CPython's low 30 bits

; ---- hashing ---------------------------------------------------------------

; r0 = hash(t0), an int cell. Ints and bools as CPython's (hash(-1) is
; -2); strs, tuples, frozensets, ranges and slices by their contents
; (equal ones hash equal; the numbers are not CPython's); None as
; CPython's low bits; anything else by identity. TypeError for a list,
; dict or set. The one routine for hashing: T4's instances with __hash__
; leave through ts_frame_needed from here.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1, mp clobbered; t0-t3
; kept.
ts_hash:
        lda t0
        lsr a
        bcs @int
        lda t0+2
        bne @obj
        lda t0                  ; an immediate
        cmp #C_TRUE
        beq @true
        cmp #C_FALSE
        beq @false
        cmp #C_NONE
        bne @id
        lda #HASH_NONE & $FFFF
        sta r0
        lda #HASH_NONE >> 16
        sta r0+2
        rts
@true:  lda #$0003
        bra @small
@false: lda #$0001
@small: sta r0
        stz r0+2
        rts
@int:   lda t0                  ; itself, but -1 is -2
        sta r0
        lda t0+2
        sta r0+2
        and r0
        cmp #$FFFF
        bne @x
        lda #$FFFD
        sta r0
@x:     rts
@id:    lda t0                  ; by identity
        ora #$0001
        sta r0
        lda t0+2
        sta r0+2
        rts
@obj:   jsr ts_type
        cmp #TY_STR
        bne @nstr
        jmp str_hash
@nstr:  cmp #TY_TUPLE
        bne @ntup
        jmp tp_hash
@ntup:  cmp #TY_FROZENSET
        bne @nfs
        jmp fs_hash
@nfs:   cmp #TY_RANGE
        bne @nrg
        jmp rg_hash
@nrg:   cmp #TY_SLICE
        bne @nsl
        jmp sl_hash
@nsl:   cmp #TY_LIST
        beq @no
        cmp #TY_BYTES
        beq @no
        cmp #TY_DICT
        beq @no
        cmp #TY_SET
        beq @no
        jsr ty_inst             ; an instance: its class's __hash__ (U14:
        bne @id                 ; dunders.s, back here when it has none)
        jsl dn_hashinst_l
        bra @id
@no:    lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_unhashable & $FFFF
        jmp ts_raise_fc

; m0 = m0 * 33 ^ A: one step of the hashes below (32 bits).
; Entry A16 I16; exit A16 I16. A, X, m1 clobbered.
hs_mix: pha
        lda m0
        sta m1
        lda m0+2
        sta m1+2
        ldx #5
@s:     asl m1
        rol m1+2
        dex
        bne @s
        lda m0
        clc
        adc m1
        sta m0
        lda m0+2
        adc m1+2
        sta m0+2
        pla
        eor m0
        sta m0
        rts

; m0 = m0 * 33 ^ (the cell r0, as 32 bits): mix in an item's hash.
; Entry A16 I16; exit A16 I16. A, X, m1 clobbered.
hs_mix_r0:
        lda r0+2
        eor m0+2
        sta m0+2
        lda r0
        jmp hs_mix

; r0 = m0 as a hash: an int cell, and never -1.
; Entry A16 I16; exit A16 I16. A clobbered.
hs_done:
        lda m0
        ora #$0001
        sta r0
        lda m0+2
        sta r0+2
        and r0
        cmp #$FFFF
        bne @x
        lda #$FFFD
        sta r0
@x:     rts

; The str t0 (p2): djb2, h * 33 ^ c over its characters (hs_bytes),
; once per str between collections (hm_*: an attribute's name, the same
; str from nm_str's cache at every lookup and every class of an MRO, was
; hashed each time at ~230 cycles a letter: deck-impl #17).
str_hash:
        jsr hm_look
        bcs @x
        phx
        ldy #4
        lda [p2],y              ; its length
        pha
        lda p2                  ; (its characters: a str never crosses a
        clc                     ; bank)
        adc #6
        sta p2
        pla
        jsr hs_bytes
        plx
        lda t0
        sta f:hm_ptr,x
        lda t0+2
        sta f:hm_ptr+2,x
        lda r0
        sta f:hm_val,x
        lda r0+2
        sta f:hm_val+2,x
@x:     rts

; Carry set and r0 = the str t0's hash when the memo has it; else carry
; clear. X = its slot's offset either way (a slot by the address's bits;
; the memo emptied first when a collection has run since it was filled).
; Entry A16 I16; exit A16 I16. A, X clobbered.
hm_look:
        lda f:gc_count
        cmp f:hm_epoch
        bne @new
        lda f:gc_count+2
        cmp f:hm_epoch+2
        bne @new
@slot:  lda t0
        lsr a
        lsr a
        eor t0+2
        and #HM_N-1
        asl a
        asl a
        tax
        lda f:hm_ptr,x
        cmp t0
        bne @no
        lda f:hm_ptr+2,x
        cmp t0+2
        bne @no
        lda f:hm_val,x
        sta r0
        lda f:hm_val+2,x
        sta r0+2
        sec
        rts
@no:    clc
        rts
@new:   lda f:gc_count          ; a collection since: empty, this count's
        sta f:hm_epoch
        lda f:gc_count+2
        sta f:hm_epoch+2
        ldx #(HM_N-1)*4
        lda #$0000
@z:     sta f:hm_ptr+2,x        ; (high word 0: no str's)
        dex
        dex
        dex
        dex
        bpl @z
        bra @slot

; r0 = the hash of the A bytes at [p2]: a str's characters, or a name's
; text (modules.s gl_key, T6a U3c), the one loop for both.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, mp clobbered.
hs_bytes:
        sta mp                  ; where they end
        lda #5381
        sta m0
        stz m0+2
        ldy #$0000
@c:     cpy mp
        beq @end
        lda [p2],y
        and #$00FF
        phy
        jsr hs_mix
        ply
        iny
        bra @c
@end:   lda m0+2                ; the low word mixed (T6a U3c): h * 33's
        eor m0                  ; low bits are only the characters' XOR,
        sta m1                  ; and a table's index is its low bits, so
        lsr a                   ; 'f0' .. 'f499' piled up (20 probes an
        lsr a                   ; insert; 0.2 now). x = lo ^ hi, then a
        lsr a                   ; xorshift: x ^= x >> 7, x ^= x << 9,
        lsr a                   ; x ^= x >> 13
        lsr a
        lsr a
        lsr a
        eor m1
        sta m1
        xba
        and #$FF00
        asl a
        eor m1
        sta m1
        xba
        and #$00FF
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        eor m1
        sta m0
        jmp hs_done

; The cells of a tuple t0 (+8, its length) or a slice (+4, 3), each
; hashed in turn (recursively, on the native stack).
tp_hash:
        ldy #4
        lda [p2],y
        ldx #8
        bra hs_cells
sl_hash:
        lda #3
        ldx #4
; Hash A cells of t0 from offset X: m0 = their mix, then r0.
hs_cells:
        pha                     ; 7,s: how many
        phx                     ; 5,s: the next one's offset
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_hashdepth & $FFFF
        jmp ts_raise_fc
@room:  lda t0+2
        pha
        lda t0
        pha                     ; 1,s: the object
        lda #$5678
        sta m0
        lda #$0034
        sta m0+2
@l:     lda 7,s
        beq @end
        dec a
        sta 7,s
        lda m0+2                ; the mix so far, while the item hashes
        pha
        lda m0
        pha
        lda 5,s
        sta p2
        lda 7,s
        sta p2+2
        lda 9,s
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        iny
        iny
        tya
        sta 9,s
        jsr ts_hash
        pla
        sta m0
        pla
        sta m0+2
        jsr hs_mix_r0
        bra @l
@end:   pla
        sta t0
        pla
        sta t0+2
        pla
        pla
        jmp hs_done

; A frozenset t0: its items' stored hashes, mixed in an order that does
; not matter (equal frozensets hash equal).
fs_hash:
        lda t3+2
        pha
        lda t3
        pha
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        stz mp                  ; the xor of each item's mix
        stz mp+2
        ldy #10                 ; no table: nothing
        lda [t3],y
        beq @end
        jsr ht_ptrs
        ldy #6
        lda [t3],y
        sta mp+4                ; entries to look at
        lda #4
        sta mp+6                ; the next one (bytes)
@l:     lda mp+4
        beq @end
        dec mp+4
        ldy mp+6
        iny
        iny
        iny
        iny
        lda [p2],y              ; deleted?
        iny
        iny
        ora [p2],y
        beq @next
        ldy mp+6
        lda [p2],y
        sta m0
        iny
        iny
        lda [p2],y
        sta m0+2
        lda #$9E37
        jsr hs_mix
        lda #$79B9
        jsr hs_mix
        lda m0
        eor mp
        sta mp
        lda m0+2
        eor mp+2
        sta mp+2
@next:  lda mp+6
        clc
        adc #12
        sta mp+6
        bra @l
@end:   lda mp
        sta m0
        lda mp+2
        sta m0+2
        lda #$F5E5
        jsr hs_mix
        pla
        sta t3
        pla
        sta t3+2
        jmp hs_done

; A range t0 (p2): (length, start, step) mixed, with the start and step
; left out as CPython does when they do not matter (equal ranges hash
; equal: range(0) == range(5, 5)).
rg_hash:
        jsr rg_len
        lda m0
        ora m0+2
        pha                     ; 0: empty
        lda m0
        dec a
        ora m0+2
        pha                     ; 0: one number
        lda m0
        sta r0
        lda m0+2
        sta r0+2
        lda #$5678
        sta m0
        lda #$0034
        sta m0+2
        jsr hs_mix_r0
        lda 3,s
        beq @end
        ldy #4                  ; the start
        jsr @cell
        lda 1,s
        beq @end
        ldy #12                 ; the step
        jsr @cell
@end:   pla
        pla
        jmp hs_done
@cell:  lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        jmp hs_mix_r0

; ---- the table ---------------------------------------------------------------

; p1 = the table of the dict or set t3, p2 = its entries.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ht_ptrs:
        ldy #8
        lda [t3],y
        sta p1
        iny
        iny
        lda [t3],y
        sta p1+2
        iny
        iny
        lda [t3],y
        sta p2
        iny
        iny
        lda [t3],y
        sta p2+2
        rts

; A = the offset of entry A in an entries object (4 + 12A).
; Entry A16 I16; exit A16 I16.
ent_off:
        asl a
        asl a
        pha
        asl a
        clc
        adc 1,s
        sta 1,s
        pla
        clc
        adc #4
        rts

; A = the slot ht_slot of the table p1; Y = its offset.
; Entry A16 I16; exit A16 I16.
ht_slotval:
        lda ht_slot
        asl a
        adc #HT_SLOTS
        tay
        lda [p1],y
        rts

; ht_pert = the hash cell t2 as a 64-bit number (its value, sign
; extended); ht_i = its low bits (ht_pert & the mask of the table p1).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ht_start:
        lda t2+2
        cmp #$8000
        ror a
        sta ht_pert+2
        lda t2
        ror a
        sta ht_pert
        lda ht_pert+2
        and #$8000
        beq @pos
        lda #$FFFF
@pos:   sta ht_pert+4
        sta ht_pert+6
        ldy #4
        lda [p1],y
        and ht_pert
        sta ht_i
        rts

; The next run of probes: ht_pert >>= 5, ht_i = (ht_i * 5 + 1 + ht_pert)
; & the mask of the table p1.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ht_step:
        ldx #5
@s:     lsr ht_pert+6
        ror ht_pert+4
        ror ht_pert+2
        ror ht_pert
        dex
        bne @s
        lda ht_i
        asl a
        asl a
        adc ht_i
        sec
        adc ht_pert
        ldy #4
        and [p1],y
        sta ht_i
        rts

; ht_n = how many more slots this run looks at: 9 when ht_i + 9 is
; within the table, else 0; ht_slot = ht_i.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ht_run: lda ht_i
        sta ht_slot
        clc
        adc #9
        ldy #4
        cmp [p1],y
        beq @nine
        bcc @nine
        stz ht_n
        rts
@nine:  lda #9
        sta ht_n
        rts

; Find the key t0 (its hash cell t2) in the dict or set t3, which has a
; table. Carry set when it is there: A = its entry's index, ht_slot its
; slot. Carry clear when not: ht_free = the slot to put it in (the last
; dummy before the empty slot that ended the search, or that slot).
; restartable: it only reads.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered (t0-t3 kept).
ht_find:
        jsr ht_ptrs
        jsr ht_start
        lda #$FFFF
        sta ht_free
@run:   jsr ht_run
@probe: jsr ht_slotval
        cmp #$FFFF
        beq @empty
        cmp #HT_DUMMY
        bcc @live
        lda ht_slot             ; a dummy: the last one is the place
        sta ht_free
        bra @next
@live:  jsr ent_off             ; the same hash?
        tay
        lda [p2],y
        cmp t2
        bne @next
        iny
        iny
        lda [p2],y
        cmp t2+2
        bne @next
        iny                     ; the same object?
        iny
        lda [p2],y
        cmp t0
        bne @eq
        iny
        iny
        lda [p2],y
        cmp t0+2
        beq @found
        dey
        dey
@eq:    lda f:ht_noeq           ; (<ht>'s: the prelude compared, U14)
        beq @full
        cmp #HTN_STR            ; (a module's names: strs by their bytes,
        bne @next               ; T6a U2)
        jsr ht_streq
        bcs @found
        bra @next
@full:  jsr ht_eq               ; equal?
        bcs @found
        jsr ht_ptrs
@next:  lda ht_n
        beq @step
        dec ht_n
        inc ht_slot
        bra @probe
@step:  jsr ht_step
        bra @run
@empty: lda ht_free
        cmp #$FFFF
        bne @nf
        lda ht_slot
        sta ht_free
@nf:    clc
        rts
@found: jsr ht_ptrs
        jsr ht_slotval
        sec
        rts

; r0 = a tuple of the entries (their indices, as ints) whose stored hash
; is the cell t2, in the order t2's probes meet them in the dict or set
; t3, up to the first empty slot: the keys a lookup would compare, for
; the prelude's <hfind> (dunders.s <ht>, U14). Two passes: count, then
; fill (tp_new's cells before anything else allocates).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, mp clobbered.
ht_cands:
        stz mp+2                ; counting
        jsr @scan
        lda mp
        jsr tp_new
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        lda #$0001              ; filling
        sta mp+2
@scan:  stz mp
        ldy #10                 ; no table: none
        lda [t3],y
        bne @t
        rts
@t:     jsr ht_ptrs
        jsr ht_start
@run:   jsr ht_run
@probe: jsr ht_slotval
        cmp #$FFFF
        beq @x
        cmp #HT_DUMMY
        bcs @next
        pha                     ; 1,s: the entry
        jsr ent_off
        tay
        lda [p2],y
        cmp t2
        bne @nm
        iny
        iny
        lda [p2],y
        cmp t2+2
        bne @nm
        lda mp+2
        beq @cnt
        lda mp                  ; tuple cell mp = the entry, an int
        asl a
        asl a
        adc #8
        tay
        lda 1,s
        asl a
        ora #$0001
        sta [r0],y
        iny
        iny
        lda #$0000
        sta [r0],y
@cnt:   inc mp
@nm:    pla
@next:  lda ht_n
        beq @step
        dec ht_n
        inc ht_slot
        bra @probe
@step:  jsr ht_step
        bra @run
@x:     rts

; r0 = the hash of the tuple or slice t0 from its items' hashes, the
; ints in the tuple t1: tp_hash's mix, the hashes given (<ht>'s: a frame
; computed them, U14).
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, mp clobbered.
ts_thash:
        lda #$5678
        sta m0
        lda #$0034
        sta m0+2
        ldy #4
        lda [t1],y
        sta mp
        lda #8
        sta mp+2
@l:     lda mp
        beq @end
        dec mp
        ldy mp+2
        lda [t1],y
        sta r0
        iny
        iny
        lda [t1],y
        sta r0+2
        iny
        iny
        sty mp+2
        jsr hs_mix_r0
        bra @l
@end:   jmp hs_done

; Carry set when the key t0 equals the key at [p2]+Y (ts_eq), with the
; caller's t0-p0 and probing state as they were.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, m0, m1, mp clobbered.
ht_eq:  ldx #$12                ; t0..p0
@s1:    lda t0,x
        pha
        dex
        dex
        bpl @s1
        ldx #$0E                ; ht_pert..ht_slot
@s2:    lda ht_pert,x
        pha
        dex
        dex
        bpl @s2
        lda [p2],y              ; t1 = the key there
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        jsr ts_eq
        ldy #$0000              ; Y: the answer
        bcc @r
        iny
@r:     ldx #$0000
@r2:    pla
        sta ht_pert,x
        inx
        inx
        cpx #$10
        bne @r2
        ldx #$0000
@r1:    pla
        sta t0,x
        inx
        inx
        cpx #$14
        bne @r1
        cpy #1                  ; carry set when equal
        rts

; Carry set when the key at [p2]+Y is a str whose characters are the
; gl_kn bytes at [gl_kp], a name's text (modules.s gl_key): ht_noeq's
; HTN_STR, a module dict looked up by a name, where no __eq__ may run and
; nothing is made (T6a U2, U3c). Any other key is different.
; Entry A16 I16; exit A16 I16. A, m0, m1, mp clobbered; X, Y kept.
ht_streq:
        phy
        lda [p2],y
        sta m0
        iny
        iny
        lda [p2],y
        sta m0+2
        beq @no                 ; (an immediate)
        lda m0
        and #$0003
        bne @no                 ; (an int, a name)
        lda [m0]
        and #$00FF
        cmp #TY_STR
        bne @no
        ldy #4
        lda [m0],y
        cmp f:gl_kn
        bne @no
        sta m1                  ; how many
        lda m0                  ; (its characters)
        clc
        adc #6
        sta m0
        lda f:gl_kp
        sta mp
        lda f:gl_kp+2
        sta mp+2
        ldy #$0000
        M8
@c:     cpy m1
        beq @yes
        lda [m0],y
        cmp [mp],y
        bne @no8
        iny
        bra @c
@yes:   M16
        ply
        sec
        rts
@no8:   M16
@no:    ply
        clc
        rts

; Put entry A of the table t1 (being built: no dummies, the key absent)
; in the first empty slot its hash t2 probes (set_insert_clean).
; Entry A16 I16; exit A16 I16. A, X, Y, p1 clobbered.
ht_insert_clean:
        pha
        lda t1
        sta p1
        lda t1+2
        sta p1+2
        jsr ht_start
@run:   jsr ht_run
@probe: jsr ht_slotval
        cmp #$FFFF
        beq @put
        lda ht_n
        beq @step
        dec ht_n
        inc ht_slot
        bra @probe
@step:  jsr ht_step
        bra @run
@put:   pla
        sta [p1],y
        rts

; Make the dict or set t3 a new table of the smallest power of 2 above A
; slots (8 at least, HT_SLOTS_MAX at most) and new entries, holding its
; live items: a dict's in their order, a set's in the old table's slot
; order (as CPython's set_table_resize). Nothing happens for 8 slots
; already, with no dummies, as in CPython. MemoryError leaves t3 as it
; was. The caller roots t3 and what it holds.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, m0, m1, mp
; clobbered (t0-t3 kept).
ht_resize:
        pha
        jsr ht_mod              ; (its entries move: T6a U2)
        pla
        sta m0
        lda #8
@n:     cmp m0
        beq @dbl
        bcs @got
@dbl:   cmp #HT_SLOTS_MAX
        bcs @got
        asl a
        bra @n
@got:   sta m1                  ; the new size
        ldy #10
        lda [t3],y
        beq @go                 ; no table yet
        lda [t3]                ; (a dict always rebuilds)
        and #$00FF
        cmp #TY_DICT
        beq @go
        lda m1
        cmp #8
        bne @go
        jsr ht_ptrs
        ldy #4
        lda [p1],y
        cmp #7
        bne @go
        ldy #4                  ; fill = used: no dummies to purge
        lda [t3],y
        ldy #6
        cmp [t3],y
        bne @go
        rts
@go:    ldx #$000E              ; keep t0..t3
@sv:    lda t0,x
        pha
        dex
        dex
        bpl @sv
        lda m1
        jsr ht_new_table        ; p0, held
        jsr gc_hold
        lda [t3]                ; a dict: CPython's dict sizes instead,
        and #$00FF              ; entries for 2/3 of the slots, and no
        cmp #TY_DICT            ; resize but when they are used up
        bne @ent
        ldy #4
        lda [p0],y
        inc a
        asl a
        sta m0
        stz m0+2
        lda #3
        sta m1
        stz m1+2
        jsr udiv32
        lda m0
        cmp #HT_MAX+1
        bcc @dcap
        lda #HT_MAX
@dcap:  ldy #8
        sta [p0],y
        lda #$FFFF
        ldy #6
        sta [p0],y
@ent:   ldy #8                  ; its entries, held
        lda [p0],y
        jsr ent_off
        ldx #TY_CELLS
        jsr ts_alloc
        jsr gc_hold
        lda p0                  ; t0 = the new entries, t1 the new table
        sta t0
        lda p0+2
        sta t0+2
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-8,x
        sta t1
        lda f:gc_tmp-6,x
        sta t1+2
        lda #$0000
        pha                     ; 1,s: the new entries so far
        ldy #10
        lda [t3],y
        beq @link               ; no old table: nothing to copy
        lda [t3]
        and #$00FF
        cmp #TY_DICT
        beq @dict
        stz ht_slot             ; a set: the old slots, in order
@sl:    jsr ht_ptrs
        ldy #4
        lda [p1],y
        cmp ht_slot
        bcc @link
        jsr ht_slotval
        cmp #HT_DUMMY
        bcs @snext
        jsr @copy
@snext: inc ht_slot
        bra @sl
@dict:  ldy #6                  ; a dict: the old entries, in order
        lda [t3],y
        sta mp+4                ; how many
        stz mp+6                ; the next
@dl:    lda mp+6
        cmp mp+4
        beq @link
        jsr ht_ptrs
        lda mp+6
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
        beq @dnext              ; deleted
        lda mp+6
        jsr @copy
@dnext: inc mp+6
        bra @dl
@link:  pla                     ; the count: fill = used
        ldy #6
        sta [t3],y
        ldy #8
        lda t1
        sta [t3],y
        iny
        iny
        lda t1+2
        sta [t3],y
        iny
        iny
        lda t0
        sta [t3],y
        iny
        iny
        lda t0+2
        sta [t3],y
        jsr gc_drop
        jsr gc_drop
        ldx #$0000
@rs:    pla
        sta t0,x
        inx
        inx
        cpx #$10
        bne @rs
        rts
@copy:  jsr ent_off             ; old entry A (p2) to the new entries t0,
        tay                     ; at index 3,s (bumped), and to its slot
        ldx #$0000
@cw:    lda [p2],y
        pha
        iny
        iny
        inx
        inx
        cpx #12
        bne @cw
        lda 15,s                ; (3,s before the 6 words, and jsr's 2)
        jsr ent_off
        clc
        adc #10
        tay
@cr:    pla
        sta [t0],y
        dey
        dey
        dex
        dex
        bne @cr
        iny
        iny
        lda [t0],y              ; t2 = its hash, for the slot
        sta t2
        iny
        iny
        lda [t0],y
        sta t2+2
        lda ht_slot             ; (ht_insert_clean probes with ht_*)
        pha
        lda 5,s
        jsr ht_insert_clean
        pla
        sta ht_slot
        lda 3,s
        inc a
        sta 3,s
        rts

; p0 = a new table of A slots (a power of 2): all empty, its thresh and
; the entries it allows (cap) worked out.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, mp clobbered.
ht_new_table:
        pha
        asl a
        clc
        adc #HT_SLOTS+3
        and #$FFFC
        ldx #TY_HTAB
        jsr ts_alloc
        pla
        dec a
        ldy #4
        sta [p0],y              ; the mask
        sta m0                  ; thresh = (mask * 3 + 4) / 5
        asl a
        adc m0
        adc #4
        sta m0
        stz m0+2
        lda #5
        sta m1
        stz m1+2
        jsr udiv32
        lda m0
        ldy #6
        sta [p0],y
        cmp #HT_MAX+1           ; cap: that, up to HT_MAX
        bcc @cap
        lda #HT_MAX
@cap:   ldy #8
        sta [p0],y
        ldy #4                  ; every slot empty
        lda [p0],y
        inc a
        asl a
        adc #HT_SLOTS
        sta m0
        ldy #HT_SLOTS
        lda #$FFFF
@e:     cpy m0
        beq @x
        sta [p0],y
        iny
        iny
        bra @e
@x:     rts

; Add the key t0 (value t1, for a dict) to the dict or set t3: a dict
; whose key is there takes the new value (the key stays as it was). The
; caller roots t0, t1 and t3. Only a MemoryError or the key's hash
; (unhashable) can stop it, before anything changes.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and t0,
; t1, t3 clobbered.
ht_add: jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
; ...with its hash cell already in t2.
ht_add_h:
        ldy #10
        lda [t3],y
        bne @have
        lda #7                  ; the first: a table of 8
        jsr ht_resize
@have:  jsr ht_find
        bcc @new
        tax                     ; there: a dict takes the value
        lda [t3]
        and #$00FF
        cmp #TY_DICT
        bne @x
        txa
        jsr ent_off
        clc
        adc #8
        tay
        lda t1
        sta [p2],y
        iny
        iny
        lda t1+2
        sta [p2],y
@x:     rts
@new:   jsr ht_modnew           ; (a new key: T6a U2, U3c)
        lda [t3]                ; a set reuses the dummy found
        and #$00FF
        cmp #TY_DICT
        beq @append
        lda ht_free
        sta ht_slot
        jsr ht_slotval
        cmp #$FFFF
        beq @append             ; empty
        and #$7FFF
        sta [p1],y
        jsr @fill
        ldy #4                  ; used + 1, fill as it was
        lda [t3],y
        inc a
        sta [t3],y
        rts
@append:
        ldy #6                  ; room for one more entry?
        lda [t3],y
        ldy #8
        cmp [p1],y
        bcc @room
        ldy #4                  ; no: rebuild (bigger, or without the
        lda [t3],y              ; deleted ones): a set to used * 4, a
        sta m0                  ; dict as CPython's, to used * 3 or more
        lda [t3]
        and #$00FF
        cmp #TY_DICT
        beq @dgrow
        lda m0
        asl a
        asl a
        bra @grow
@dgrow: lda m0                  ; (the smallest power of 2 >= used * 3,
        asl a                   ; at least 8)
        adc m0
        cmp #8
        bcs @g3
        lda #8
@g3:    dec a
@grow:  jsr ht_resize
        jsr ht_ptrs
        ldy #6
        lda [t3],y
        ldy #8
        cmp [p1],y
        bcc @refind
        ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@refind:
        jsr ht_find             ; (not there: where it goes now)
@room:  ldy #6                  ; entry fill, in slot ht_free
        lda [t3],y
        pha
        lda ht_free
        sta ht_slot
        jsr ht_slotval
        pla
        sta [p1],y
        jsr @fill
        ldy #4                  ; used + 1, fill + 1
        lda [t3],y
        inc a
        sta [t3],y
        ldy #6
        lda [t3],y
        inc a
        sta [t3],y
        ldy #6                  ; past the threshold: grow
        cmp [p1],y
        bcc @done
        ldy #4
        lda [t3],y
        asl a
        asl a
        jmp ht_resize
@done:  rts
@fill:  lda ht_slot              ; entry (the slot's) = hash t2, key t0, value t1
        asl a
        clc
        adc #HT_SLOTS
        tay
        lda [p1],y
        jsr ent_off
        tay
        lda t2
        sta [p2],y
        iny
        iny
        lda t2+2
        sta [p2],y
        iny
        iny
        lda t0
        sta [p2],y
        iny
        iny
        lda t0+2
        sta [p2],y
        iny
        iny
        lda [t3]                ; (a set's value stays 0)
        and #$00FF
        cmp #TY_DICT
        bne @nov
        lda t1
        sta [p2],y
        iny
        iny
        lda t1+2
        sta [p2],y
        rts
@nov:   lda #$0000
        sta [p2],y
        iny
        iny
        sta [p2],y
        rts

; Remove the key t0 from the dict or set t3: carry set when it was there.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and t0,
; t1, t3 clobbered.
ht_del: jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
; ...with its hash cell already in t2.
ht_del_h:
        ldy #10
        lda [t3],y
        beq @no
        jsr ht_find
        bcc @no
        pha                     ; the slot: a dummy for that entry
        ora #HT_DUMMY
        sta [p1],y
        pla
        jsr ent_off             ; the entry: key and value 0
        clc
        adc #4
        tay
        lda #$0000
        ldx #4
@z:     sta [p2],y
        iny
        iny
        dex
        bne @z
        ldy #4
        lda [t3],y
        dec a
        sta [t3],y
        jsr ht_mod              ; (a key gone: T6a U2)
        sec
        rts
@no:    clc
        rts

; The dict or set t3 changes its keys, or where they are: a module's
; namespace (HT_MODNS) makes the global cache stale (modules.s).
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
ht_mod: phy
        ldy #HT_MODNS
        lda [t3],y
        ply
        and #$00FF
        beq @x
        jmp gl_stale
@x:     rts

; The dict or set t3 gains a key. No entry moves, so a module's global
; sites that point at entries stay right; only one resolved to a builtin
; the new key could shadow goes stale. The caller says the key is no
; builtin's name with gl_nob = 1 (modules.s: STORE_GLOBAL, a module's
; __name__); unsaid, it may be one: ht_mod (U3c).
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
ht_modnew:
        lda f:gl_nob
        beq ht_mod
        rts

; Carry set when the key t0 is in the dict or set t1.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and t0,
; t1 clobbered.
ht_contains:
        lda t1
        sta t3
        lda t1+2
        sta t3+2
        jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        ldy #10
        lda [t3],y
        beq @no
        jmp ht_find
@no:    clc
        rts

; r0 = a new, empty dict, set or frozenset (type A).
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
ht_new: tax
        lda #20                 ; (+16: a set's pop finger, CPython's)
        jsr ts_alloc
        lda #$0000
        ldy #4
@z:     sta [p0],y
        iny
        iny
        cpy #20
        bne @z
        jmp p0_r0

; ---- iterating ------------------------------------------------------------------

; nx_dict: the dict iterator t0 (p2): a = the dict (0 once finished), b
; = the next entry's index, c = its size when the iteration started, d
; = the items still to come (CPython's di_len: one more found when it is
; 0 means keys were swapped in, "dictionary keys changed").
nx_dict:
        jsr ht_itcheck
        bcs @done
@l:     jsr it_index
        sta t1
        ldy #6
        lda [t3],y
        cmp t1
        beq @fin
        bcc @fin
        jsr it_bump
        ldy #10
        lda [t3],y
        beq @done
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
        beq @next               ; deleted
        ldy #20                 ; d: one fewer to come
        lda [t0],y
        cmp #$0001
        bne @more
        iny
        iny
        lda [t0],y
        bne @more
        ldx #ec_dictkeys & $FFFF
        jmp ts_raise_fc
@more:  ldy #20
        lda [t0],y
        sec
        sbc #2
        sta [t0],y
        iny
        iny
        lda [t0],y
        sbc #0
        sta [t0],y
        jsr dt_yield            ; (a values or items iterator)
        jsr ht_itdone
        sec
        rts
@next:  lda t0
        sta p2
        lda t0+2
        sta p2+2
        bra @l
@fin:   jsr it_finish
@done:  jsr ht_itdone
        jmp nx_done

; The iterator t0 is finished: it lets go of its container (a = 0), so
; it stays finished whatever happens to that later, as CPython's.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
it_finish:
        lda #$0000
        ldy #8
        sta [t0],y
        ldy #10
        sta [t0],y
        rts

; nx_set: the set iterator t0 (p2): b = the next slot.
nx_set: jsr ht_itcheck
        bcs @done
        ldy #10
        lda [t3],y
        beq @fin
@l:     jsr it_index
        sta ht_slot
        jsr ht_ptrs
        ldy #4
        lda [p1],y
        cmp ht_slot
        bcc @fin
        jsr it_bump
        jsr ht_ptrs
        jsr ht_slotval
        cmp #HT_DUMMY
        bcc @live
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        bra @l
@live:  jsr ent_off
        clc
        adc #4
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        jsr ht_itdone
        sec
        rts
@fin:   jsr it_finish
@done:  jsr ht_itdone
        jmp nx_done

; For the iterator t0 (p2) over a dict or set: keep t3 on the stack and
; make it the container; carry set when the iterator has finished;
; RuntimeError when the size changed since the iteration began
; (CPython's words for each).
; Entry A16 I16; exit A16 I16 with t3's old value under the return
; address (ht_itdone takes it back). A, Y clobbered.
ht_itcheck:
        pla                     ; (the return address goes back on top)
        tax
        lda t3+2
        pha
        lda t3
        pha
        phx
        jsr it_seq              ; t3 = the container
        lda p2
        sta t3
        lda p2+2
        sta t3+2
        bne @live
        sec                     ; finished
        rts
@live:  lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #16                 ; c: its size then
        lda [p2],y
        lsr a
        ldy #4
        cmp [t3],y
        beq @x
        lda [t3]
        and #$00FF
        ldx #e_dictsize & $FFFF
        cmp #TY_DICT
        beq @err
        ldx #e_setsize & $FFFF
@err:   jmp ts_raise
@x:     clc
        rts
; Entry A16 I16; exit A16 I16. A, X clobbered.
ht_itdone:
        plx                     ; the return address
        pla
        sta t3
        pla
        sta t3+2
        phx
        rts

; ---- printing ---------------------------------------------------------------

; Print the dict, set or frozenset t0 as its repr: {k: v, ...}, {a, b},
; set(), frozenset({a, b}), frozenset(); a dict that contains itself is
; {...} inside, as seq_print does (the same records, rp_head).
; classify-at-entry, as seq_print.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered (t0 kept).
ht_print:
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_reprdepth & $FFFF
        jmp ts_raise_fc
@room:  jsr ts_type
        cmp #TY_DICT
        beq @dict
        pha                     ; a set: set() / frozenset(...)
        ldy #4
        lda [p2],y
        bne @items
        ldx #s_set0 & $FFFF
        pla
        cmp #TY_SET
        beq @puts
        ldx #s_fset0 & $FFFF
@puts:  jmp ts_puts
@items: pla
        cmp #TY_SET
        beq @open
        ldx #s_fset & $FFFF
        jsr ts_puts
        jsr @open
        lda #')'
        jmp ts_putc
@dict:  lda f:rp_head           ; already being printed?
@find:  beq @open
        tax
        lda f:$000002,x
        cmp t0
        bne @nf
        lda f:$000004,x
        cmp t0+2
        beq @again
@nf:    lda f:$000000,x
        bra @find
@again: ldx #s_dictdots & $FFFF
        jmp ts_puts
@open:  lda t0+2                ; this record: 1,s link, 3,s the object
        pha
        lda t0
        pha
        lda f:rp_head
        pha
        tsc
        inc a
        sta f:rp_head
        lda #'{'
        jsr ts_putc
        lda #$0000
        pha                     ; 3,s: items printed
        pha                     ; 1,s: the next entry or slot
@item:  lda 7,s                 ; (1,s next, 3,s count, 5,s link, 7,s t0)
        sta t0
        sta t3
        lda 9,s
        sta t0+2
        sta t3+2
        jsr ts_type
        cmp #TY_DICT
        beq @dent
        ldy #10                 ; a set: the next live slot
        lda [t3],y
        bne @sl
        brl @end
@sl:
        jsr ht_ptrs
        lda 1,s
        sta ht_slot
        ldy #4
        lda [p1],y
        cmp ht_slot
        bcc @end
        lda 1,s
        inc a
        sta 1,s
        jsr ht_slotval
        cmp #HT_DUMMY
        bcs @item
        bra @show
@dent:  ldy #6                  ; a dict: the next live entry
        lda 1,s
        cmp [t3],y
        bcs @end
        inc a
        sta 1,s
        dec a
        pha
        jsr ht_ptrs
        pla
        jsr ent_off
        clc
        adc #4
        tay
        lda [p2],y
        iny
        iny
        ora [p2],y
        beq @item
        lda 1,s
        dec a
@show:  jsr ent_off             ; the key (and a dict's value)
        clc
        adc #4
        pha                     ; 1,s: the key's offset
        lda 5,s
        beq @first
        ldx #s_comma & $FFFF
        jsr ts_puts
@first: lda 5,s
        inc a
        sta 5,s
        jsr @cell
        jsr ts_print_repr
        lda 9,s                 ; (1,s the key's offset: t0 at 9,s)
        sta t0
        sta t3
        lda 11,s
        sta t0+2
        sta t3+2
        jsr ts_type
        cmp #TY_DICT
        bne @nval
        ldx #s_colon & $FFFF
        jsr ts_puts
        lda 1,s
        clc
        adc #4
        sta 1,s
        jsr @cell
        jsr ts_print_repr
@nval:  pla
        brl @item
@end:   pla
        pla
        pla
        sta f:rp_head
        pla
        sta t0
        pla
        sta t0+2
        lda #'}'
        jmp ts_putc
@cell:  lda 11,s                ; t0 = the cell at offset 3,s of the
        sta t3                  ; entries of the container at 11,s
        lda 13,s
        sta t3+2
        jsr ht_ptrs
        lda 3,s
        tay
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        sta t0+2
        stx t0
        rts

; ---- equality -----------------------------------------------------------------

; Carry set when the dicts t0 and t1 are equal: the same keys (looked up
; by their stored hashes), with equal values. Or, for two sets or
; frozensets, the same items. restartable: it only reads. Recursive (on
; the native stack, RecursionError when too deep), with t0 and t1 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, t2, t3, m0, m1, mp
; clobbered.
ht_eq2: tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_cmpdepth & $FFFF
        jmp ts_raise_fc
@room:  ldy #4                  ; the same size?
        lda [t0],y
        cmp [t1],y
        beq @same
        clc
        rts
@same:  lda t1+2
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha                     ; 3-9,s: t0, t1
        lda #$0000
        pha                     ; 1,s: the next entry of t0
@l:     lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        ldy #6
        lda 1,s
        cmp [t3],y
        bcc @more
        brl @yes
@more:
        inc a
        sta 1,s
        dec a
        pha
        ldy #10
        lda [t3],y
        beq @nt
        jsr ht_ptrs
@nt:    pla
        jsr ent_off
        tay
        lda [p2],y              ; t2 = its hash, t0 its key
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
        ora t0
        beq @l                  ; deleted
        lda 7,s                 ; in t1?
        sta t3
        lda 9,s
        sta t3+2
        ldy #10
        lda [t3],y
        beq @no
        jsr ht_find
        bcc @no
        pha
        lda [t3]
        and #$00FF
        cmp #TY_DICT
        beq @val
        pla
        bra @l
@val:   pla                     ; a dict: and the values equal?
        jsr ent_off
        clc
        adc #8
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        lda 3,s
        sta t3
        lda 5,s
        sta t3+2
        jsr ht_ptrs
        lda 1,s
        dec a
        jsr ent_off
        clc
        adc #8
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        jsr ts_eq
        bcc @no
        brl @l
@no:    clc
        bra @end
@yes:   sec
@end:   pla
        pla
        sta t0
        pla
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
        rts

; ---- subscripts ------------------------------------------------------------------

; r0 = t0[t1] for a dict t0; KeyError (err_b, the key) when it is not
; there.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dict_get:
        jsr dict_key
        ldy #10
        lda [t3],y
        beq @no
        jsr ht_find
        bcc @no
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
        rts
@no:    ldx #e_keyerror & $FFFF
        jmp ts_raise

; t3 = the dict t0, t0 = the key t1, t2 = its hash.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1, mp clobbered.
dict_key:
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        rts

; t0[t1] = t2 for a dict t0 (all three roots on the VM stack).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dict_set:
        lda t2+2                ; the value, to t1 (ht_add_h's)
        pha
        lda t2
        pha
        jsr dict_key
        pla
        sta t1
        pla
        sta t1+2
        jmp ht_add_h

; del t0[t1] for a dict t0; KeyError when the key is not there.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dict_del:
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ht_del
        bcs @x
        ldx #e_keyerror & $FFFF
        jmp ts_raise
@x:     rts

; ---- builtins and opcodes -------------------------------------------------------

; dict(), dict(a dict), dict(an iterable of pairs), and NAME=value.
bi_dict:
        lda bi_argc
        cmp #2
        bcc @ok
        sta err_n
        ldx #ec_dictargs & $FFFF
        jmp ts_raise_fc
@ok:    lda bi_argc             ; (an instance's __hash__ in it: <hmap>,
        beq @nr                 ; U14b; an iterator drained first)
        jsr bi_arg0
        lda #BI_DICT
        jsl bi_rs_l
@nr:    lda #TY_DICT
        jsr ht_new
        lda bi_argc
        ora f:bi_kwc
        bne @arg
        rts
@arg:   jsr hb_begin            ; the new dict, held
        lda #$0000              ; its source: argument 0
        sta f:hd_src
        lda bi_argc
        beq @kw
        jsr hd_merge
@kw:    jsr hd_kwargs
        jsr hb_end
        jmp gc_drop

; The source of hd_merge: t0 = argument hd_src/4 (as bi_arg0).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
hd_arg: lda f:hd_src
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        rts

; Add the items of t0 (= hd_arg) to the builder's dict (held_t3): a
; dict's entries in its order (sized first as CPython's dict_merge), or
; pairs from any iterable, with CPython's two messages for a bad one.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
hd_merge:
        jsr hd_arg
        jsr ts_type
        cmp #TY_DICT
        beq @dict
        brl @pairs
@dict:  jsr hs_dsized           ; a dict: sized as CPython's dict_merge,
        jsr held_t3             ; then its entries, in order: into an
        ldy #4                  ; empty dict from a clean one (no deleted
        lda [t3],y              ; entries), cloned in CPython, nothing
        bne @cmp                ; compared (ht_noeq: U14b)
        jsr hd_arg
        ldy #4
        lda [t0],y
        ldy #6
        cmp [t0],y
        bne @cmp
        lda #$0001
        sta f:ht_noeq
@cmp:   stz mp+6
@de:    jsr hd_arg
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        ldy #6
        lda mp+6
        cmp [t3],y
        bcs @done
        inc mp+6
        jsr ht_ptrs
        lda mp+6
        dec a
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
        iny
        iny
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        lda t0
        ora t0+2
        beq @de
        jsr held_t3
        lda mp+6
        pha
        jsr ht_add_h
        pla
        sta mp+6
        bra @de
@done:  lda #$0000
        sta f:ht_noeq
        rts
@pairs: jsr ts_iter             ; anything else: pairs from an iterator
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold
        lda #$0000
        pha                     ; 1,s: the element's number
@pl:    jsr vm_poll
        jsr held_it
        jsr ts_next
        bcs @pair
        beq @pend
        jmp ts_frame_needed
@pend:  pla
        jmp gc_drop
@pair:  lda r0                  ; a sequence of 2: the element, held
        sta t0
        sta p0
        lda r0+2
        sta t0+2
        sta p0+2
        jsr gc_hold
        lda #1
        pha                     ; 1,s: holds to drop; 3,s: its number
        jsr ts_type
        cmp #TY_LIST
        beq @two
        cmp #TY_TUPLE
        beq @two
        lda 3,s
        sta err_n
        lda #e_dictseq & $FFFF
        sta f:it_msg
        jsr ts_iter_m           ; (not iterable: that message)
        lda #0                  ; its items, in a list, held too
        jsr ls_new
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jsr gc_hold
        lda 1,s
        inc a
        sta 1,s
        jsr hb_x                ; (the element)
        lda f:gc_tmp+8,x
        sta t1
        lda f:gc_tmp+10,x
        sta t1+2
        jsr ls_extend
        lda p1
        sta t0
        lda p1+2
        sta t0+2
@two:   jsr ts_type
        jsr sq_cells
        cmp #2
        beq @add
        sta err_b
        lda 3,s
        sta err_n
        ldx #ec_dictlen & $FFFF
        jmp ts_raise_fc
@add:   lda [p2]                ; key and value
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
        jsr held_t3
        jsr ht_add
        pla                     ; the holds
@drop:  pha
        jsr gc_drop
        pla
        dec a
        bne @drop
        lda 1,s
        inc a
        sta 1,s
        brl @pl

; The builders here (dict(), set(), frozenset(), BUILD_MAP/BUILD_SET)
; hold what they make from ht_hbase on: the gc_tmp slot that was next
; when they began (hb_begin), so a caller's own holds below are never
; theirs. One builder does not call another: ht_hbase is $FFFF when no
; builder runs (hb_end, ts_abandon, the prompt), and hb_begin refuses
; to start while one does.

; SystemError unless ht_hbase is idle (a defect: a builder inside a
; builder).
; Entry A16 I16; exit A16 I16. A, X clobbered.
hb_idle:
        lda f:ht_hbase
        cmp #$FFFF
        bne @no
        rts
@no:    ldx #ec_builder & $FFFF
        jmp ts_raise_fc

; The newest hold is a builder's again (ht_hbase = its slot); refused,
; as hb_begin, unless no builder is going.
; Entry A16 I16; exit A16 I16. A, X clobbered.
hb_resume:
        jsr hb_idle
        lda f:gc_tmpn
        sec
        sbc #4
        sta f:ht_hbase
        rts

; p0 = r0, held; ht_hbase = the slot it takes (a builder begins).
; Entry A16 I16; exit A16 I16. A, X clobbered.
hb_begin:
        jsr hb_idle
        lda f:gc_tmpn
        sta f:ht_hbase
; p0 = r0, held.
; Entry A16 I16; exit A16 I16. A, X clobbered.
p0_hold:
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jmp gc_hold

; t3 = the builder's first hold (the container it is building) / r0 =
; it / t0 = its second (the iterator it steps).
; Entry A16 I16; exit A16 I16. A, X clobbered.
held_t3:
        jsr hb_x
        lda f:gc_tmp,x
        sta t3
        lda f:gc_tmp+2,x
        sta t3+2
        rts
; r0 = the builder's first hold, and the builder is done (ht_hbase idle;
; its holds are dropped after).
; Entry A16 I16; exit A16 I16. A, X clobbered.
hb_end: jsr hb_x
        lda f:gc_tmp,x
        sta r0
        lda f:gc_tmp+2,x
        sta r0+2
        lda #$FFFF
        sta f:ht_hbase
        rts
held_it:
        jsr hb_x
        lda f:gc_tmp+4,x
        sta t0
        lda f:gc_tmp+6,x
        sta t0+2
        rts
; X = ht_hbase.
; Entry A16 I16; exit A16 I16. A clobbered.
hb_x:   lda f:ht_hbase
        tax
        rts

; set(), set(iterable) / frozenset(), frozenset(iterable); frozenset of a
; frozenset is that one.
bi_set: lda #TY_SET
        ldx #e_setargs & $FFFF
        bra hs_build
bi_frozenset:
        lda #TY_FROZENSET
        ldx #e_fsargs & $FFFF
hs_build:
        pha
        lda bi_argc
        cmp #2
        bcc @ok
        sta err_n
        jmp ts_raise
@ok:    lda bi_argc
        beq @empty
        jsr bi_arg0
        lda 1,s                 ; (an instance's __hash__ in it: <hset>,
        cmp #TY_FROZENSET       ; U14b; an iterator drained first)
        beq @fs
        lda #BI_SET
        bra @rs
@fs:    lda #BI_FROZENSET
@rs:    jsl bi_rs_l
        lda 1,s
        cmp #TY_FROZENSET
        bne @new
        jsr ts_type
        cmp #TY_FROZENSET
        bne @new
        pla
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts
@empty: pla
        jmp ht_new
@new:   pla
        jsr ht_new
        jsr hb_begin
        jsr bi_arg0
        jsr held_t3
        jsr hs_update
        jsr hb_end
        jmp gc_drop

; Add every item of t0 (any iterable) to the set t3 (held: the oldest
; hold), as CPython's set_update_internal: from a set, its slots copied
; when they fit as they are, else each inserted in table order; from a
; dict, its keys, the table grown first; else each item in turn.
; classify-at-entry: the items of an iterator are taken one at a time,
; and its kind settles at the first.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
hs_update:
        jsr ts_type
        cmp #TY_SET
        beq @set
        cmp #TY_FROZENSET
        beq @set
        cmp #TY_DICT
        bne @iter
        ldy #4                  ; a dict: grow first, when it will need to
        lda [t0],y
        jsr hs_room
        brl hs_add_entries
@set:   ldy #4
        lda [t0],y
        beq @x                  ; nothing to add
        jsr hs_room
        jsr hs_copy
        bcs @x
        brl hs_add_entries
@x:     rts
@iter:  jsr ts_iter
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold
@il:    jsr vm_poll
        jsr held_it
        jsr ts_next
        bcs @item
        beq @end
        jmp ts_frame_needed
@end:   jmp gc_drop
@item:  lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr held_t3
        lda t0                  ; (the item: a root while it is added)
        sta p0
        lda t0+2
        sta p0+2
        jsr gc_hold
        jsr ht_add
        jsr gc_drop
        bra @il

; Before adding A items to the set t3 (the source t0): when (fill + A)
; * 5 >= mask * 3, resize to (used + A) * 2 first (CPython's one big
; resize). A set with no table counts as 8 empty slots.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, m0, m1, mp clobbered.
hs_room:
        pha
        ldy #10
        lda [t3],y
        bne @tab
        lda 1,s                 ; no table: mask 7, fill 0
        asl a
        asl a
        adc 1,s
        cmp #21
        bcc @x
        bra @grow
@tab:   jsr ht_ptrs
        ldy #6
        lda [t3],y
        clc
        adc 1,s
        sta m0
        stz m0+2
        lda #5
        sta m1
        stz m1+2
        jsr umul32              ; (fill + A) * 5
        lda mp
        sta m0
        lda mp+2
        sta m0+2
        ldy #4
        lda [p1],y
        sta m1
        asl a
        adc m1
        sta m1                  ; mask * 3 <= that?
        lda m0
        cmp m1
        lda m0+2
        sbc #0
        bcc @x
@grow:  ldy #4
        lda [t3],y
        clc
        adc 1,s
        asl a
        bcc @n
        lda #$FFFF
@n:     jsr ht_resize
@x:     pla
        rts

; From the set t0 into the set t3 when t3 is empty, with the same mask
; and t0 has no dummies: its slots copied as they are. Carry set when it
; was done.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
hs_copy:
        ldy #6
        lda [t3],y
        beq @emp
        brl @no
@emp:
        ldy #4                  ; t0 without dummies?
        lda [t0],y
        ldy #6
        cmp [t0],y
        beq @clean
        brl @no
@clean: ldy #10
        lda [t3],y
        bne @tab
        lda #0                  ; t3 has no table: one of 8
        jsr ht_resize
@tab:   jsr ht_ptrs             ; the same mask?
        lda p1
        sta p0
        lda p1+2
        sta p0+2
        lda t3
        pha
        lda t3+2
        pha
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        jsr ht_ptrs             ; p1, p2: t0's
        pla
        sta t3+2
        pla
        sta t3
        ldy #4
        lda [p0],y
        cmp [p1],y
        bne @no
        inc a                   ; each slot: its entry appended to t3's,
        sta mp+4                ; the slot the same
        stz ht_slot
@s:     lda ht_slot
        cmp mp+4
        beq @done
        lda p0
        pha
        lda p0+2
        pha
        jsr hs_t0ptrs
        jsr ht_slotval
        tax
        pla
        sta p0+2
        pla
        sta p0
        txa
        cmp #HT_DUMMY
        bcs @next               ; empty
        jsr ent_off
        tay
        ldx #$0000
@cw:    lda [p2],y
        pha
        iny
        iny
        inx
        inx
        cpx #12
        bne @cw
        jsr ht_ptrs             ; t3's entries: the next one
        ldy #6
        lda [t3],y
        pha
        inc a
        sta [t3],y
        ldy #4
        lda [t3],y
        inc a
        sta [t3],y
        lda 1,s
        jsr ent_off
        clc
        adc #10
        tay
@cr:    lda 3,s                 ; (each word, the last first)
        sta [p2],y
        dey
        dey
        pla
        sta 1,s
        dex
        dex
        bne @cr
        pla                     ; the index, into t3's slot
        pha
        lda ht_slot
        asl a
        adc #HT_SLOTS
        tay
        pla
        sta [p1],y
@next:  inc ht_slot
        bra @s
@done:  sec
        rts
@no:    clc
        rts

; p1, p2 = the table and entries of the set t0.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
hs_t0ptrs:
        lda t3
        pha
        lda t3+2
        pha
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        jsr ht_ptrs
        pla
        sta t3+2
        pla
        sta t3
        rts

; Add the live keys of the dict or set t0, with their stored hashes, to
; the set t3, in t0's iteration order (entries for a dict, slots for a
; set).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
hs_add_entries:
        ldy #10
        lda [t0],y
        bne @go
        rts
@go:    lda [t0]                ; a set's into an empty one: inserted clean,
        and #$00FF              ; nothing compared, as CPython's set_merge
        cmp #TY_DICT            ; (ht_noeq: U14b)
        beq @gd
        ldy #6
        lda [t3],y
        bne @gd
        lda #$0001
        sta f:ht_noeq
@gd:    lda t0+2
        pha
        lda t0
        pha                     ; 3,s: the source
        lda #$0000
        pha                     ; 1,s: the next entry or slot
@l:     lda 3,s
        sta t0
        lda 5,s
        sta t0+2
        jsr hs_t0ptrs
        lda [t0]
        and #$00FF
        cmp #TY_DICT
        bne @slot
        ldy #6                  ; a dict: entry 1,s
        lda 1,s
        cmp [t0],y
        bcs @end
        bra @take
@slot:  ldy #4
        lda [p1],y
        cmp 1,s
        bcc @end
        lda 1,s
        sta ht_slot
        jsr ht_slotval
        cmp #HT_DUMMY
        bcs @next
        pha
        lda 3,s
        inc a
        sta 3,s
        pla
        bra @have
@take:  inc a
        sta 1,s
        dec a
@have:  jsr ent_off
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
        ora t0
        beq @l
        jsr held_t3
        jsr ht_add_h
        bra @l
@next:  lda 1,s
        inc a
        sta 1,s
        bra @l
@end:   pla
        pla
        pla
        lda #$0000
        sta f:ht_noeq
        rts

; hash(x)
bi_hash:
        lda bi_argc
        cmp #1
        beq @one
        sta err_n
        ldx #ec_hashargs & $FFFF
        jmp ts_raise_fc
@one:   lda #RS_CALL+BI_HASH    ; (an instance's __hash__: <hash>, U14)
        ldx #2
        jsr rs_set
        jsr bi_arg0
        jmp ts_hash

; [k1 v1 ... kn vn] -> [{k1: v1, ...}] (BUILD_MAP n): the items stay
; roots until the dict replaces them.
op_build_map:
        lda #OP_BUILD_MAP+1     ; (an instance's __hash__: <hmap>, U14b)
        ldx #$0000
        jsr rs_set
        lda #TY_DICT
        bra hs_op

; [tuple] -> [set] for a constant set display too big for the stack
; (compiler.s cp_set_fold): its items, in order, to a frozenset, then as
; op_build_set's constant path from there.
op_set_consts:
        lda #TY_FROZENSET
        jsr ht_new
        jsr hb_begin
        lda #$0000
        pha                     ; 1,s: the next item
@l:     jsr vm_peek_t0          ; the tuple
        ldy #4
        lda [t0],y
        cmp 1,s
        beq @all
        lda 1,s
        asl a
        asl a
        adc #8
        tay
        lda [t0],y
        tax
        iny
        iny
        lda [t0],y
        sta t0+2
        stx t0
        jsr held_t3
        jsr ht_add
        lda 1,s
        inc a
        sta 1,s
        bra @l
@all:   pla
        lda #TY_FROZENSET       ; made again, and into a set: as
        jsr hs_again            ; op_build_set's constants
        jsr hs_add_entries
        jsr gc_drop
        lda #TY_SET
        jsr hs_again
        jsr hs_update
        jsr gc_drop
        jsr hb_end
        jsr gc_drop
        jsr vm_drop
        jmp vm_push_r0_1
; [a ... n] -> [{a, ... n}] (BUILD_SET n). With bit 15 of n set (three
; or more constants), the items go to a frozenset first, and the set is
; made from that, as CPython's compiler does it (a frozenset constant and
; SET_UPDATE): that is what lays out such a set.
op_build_set:
        lda #OP_BUILD_SET+1     ; (an instance's __hash__: <hmap>, U14b)
        ldx #$0000
        jsr rs_set
        jsr vm_items
        bmi @fold
        lda #TY_SET
        bra hs_op
@fold:  lda #TY_FROZENSET
hs_op:  pha
        jsr ht_new
        jsr hb_begin
        jsr vm_items            ; t2: the items' cells, from the first
        and #$7FFF
        sta mp+4
        pla
        cmp #TY_DICT
        bne @n
        lda mp+4                ; more than 5 pairs: sized for them first,
        cmp #6                  ; as _PyDict_FromItems does
        bcc @dn
        asl a                   ; (n * 3 + 1) / 2
        adc mp+4
        inc a
        lsr a
        jsr hs_dsize
        jsr held_t3
        jsr ht_resize
@dn:    jsr vm_items
        and #$7FFF
        asl a
        sta mp+4
@n:     lda mp+4
        asl a
        asl a
        sta mp+4                ; their bytes
        lda vm_sp
        sec
        sbc mp+4
        sta mp+6                ; where they start
        pha                     ; (and where the stack goes back to)
@l:     lda mp+6
        cmp vm_sp
        beq @done
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        ldy #4
        lda [p2],y
        sta t1
        ldy #6
        lda [p2],y
        sta t1+2
        jsr held_t3
        lda mp+6
        pha
        jsr ht_add
        pla
        clc
        adc #4
        sta mp+6
        lda [t3]
        and #$00FF
        cmp #TY_DICT
        bne @l
        lda mp+6
        clc
        adc #4
        sta mp+6
        bra @l
@done:  pla
        sta vm_sp
        jsr held_t3             ; a frozenset of constants: the compiler
        lda [t3]                ; makes it again, from its items in their
        and #$00FF              ; order (merge_consts_recursive)...
        cmp #TY_FROZENSET
        bne @push
        lda #TY_FROZENSET
        jsr hs_again
        jsr hs_add_entries
        jsr gc_drop
        lda #TY_SET             ; ...and SET_UPDATE puts that in a set
        jsr hs_again
        jsr hs_update
        jsr gc_drop
@push:  jsr rs_clear
        jsr hb_end
        jsr gc_drop
        jmp vm_push_r0_3

; Size the new, empty dict (the builder's) for the dict t0's items, as
; CPython's dict_merge does: a clean dict (no deleted entries) of 8
; slots, or whose items fill more than a third of them, is cloned (the
; same size); otherwise room for them (estimate_log2_keysize).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, m0, m1, mp clobbered.
hs_dsized:
        ldy #4
        lda [t0],y
        bne @some
        rts                     ; nothing in it
@some:  sta mp+4                ; used
        jsr held_t3             ; the dict filled is not empty (update):
        ldy #4                  ; only when its entries are too few, to
        lda [t3],y              ; room for both (estimate_log2_keysize)
        beq @empty
        clc
        adc mp+4
        sta mp+4
        ldy #10
        lda [t3],y
        beq @est
        jsr ht_ptrs
        ldy #8
        lda [p1],y              ; (its usable entries)
        ldy #4
        cmp [t0],y
        bcc @est
        rts
@empty: lda mp+4
        ldy #6
        cmp [t0],y
        bne @est                ; deleted entries: not clean
        jsr hs_t0ptrs
        ldy #4
        lda [p1],y
        inc a                   ; its size
        cmp #8
        beq @clone
        sta m0                  ; size / 3 < used?
        stz m0+2
        lda #3
        sta m1
        stz m1+2
        jsr udiv32
        lda m0
        cmp mp+4
        bcs @est
        jsr hs_t0ptrs
        ldy #4
        lda [p1],y
        bra @rs                 ; (mask: the size less one)
@clone: dec a
        bra @rs
@est:   lda mp+4                ; (used * 3 + 1) / 2
        asl a
        adc mp+4
        inc a
        lsr a
        jsr hs_dsize
@rs:    pha
        jsr held_t3
        pla
        jmp ht_resize

; A = what ht_resize wants for a dict table of at least A slots (8 at
; least): A - 1 (CPython's calculate_log2_keysize).
; Entry A16 I16; exit A16 I16.
hs_dsize:
        cmp #8
        bcs @x
        lda #8
@x:     dec a
        rts

; A new, empty dict or set of type A takes the oldest hold's place (t3),
; the one that was there the next (t0).
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
hs_again:
        jsr ht_new
        jsr p0_hold
        jsr hb_x
        lda #2
        pha                     ; (two words)
@sw:    lda f:gc_tmp,x
        pha
        lda f:gc_tmp+4,x
        sta f:gc_tmp,x
        pla
        sta f:gc_tmp+4,x
        inx
        inx
        lda 1,s
        dec a
        sta 1,s
        bne @sw
        pla
        jsr hb_x
        lda f:gc_tmp+4,x
        sta t0
        lda f:gc_tmp+6,x
        sta t0+2
        jmp held_t3

s_set0: .byte "set()",0
s_fset0: .byte "frozenset()",0
s_fset: .byte "frozenset(",0
s_dictdots: .byte "{...}",0
s_colon: .byte ": ",0
e_keyerror: .byte "KeyError: ",7,0
e_dictsize: .byte "RuntimeError: dictionary changed size during iteration",0
e_setsize: .byte "RuntimeError: Set changed size during iteration",0
e_dictseq: .byte "TypeError: cannot convert dictionary update sequence element #",5," to a sequence",0
e_setargs: .byte "TypeError: set expected at most 1 argument, got ",5,0
e_fsargs: .byte "TypeError: frozenset expected at most 1 argument, got ",5,0
