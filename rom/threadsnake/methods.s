; =====================================================================
; Attributes and methods of the builtin types, and keyword arguments.
;
; A method is called like a builtin: x.name(a) compiles to LOAD_METHOD
; name, which leaves [method x] on the stack (a method cell, C_METHOD +
; 4k for entry k of mt_tab, and the object), then CALL_METHOD 1, which
; calls entry k's routine with bi_args = [x a] -- no object is made.
; x.name alone (LOAD_ATTR) makes a bound method (TY_BOUND), which calls
; the same way. The method names are interned first (objects.s
; mt_names: name MT_FIRST + j), and mt_init lays out mt_grid: per type
; row (MR_*) and name j, the entry + 1 (0: no such method).
;
; Keyword arguments: CALL_KW / CALL_METHOD_KW take a tuple of their
; names off the top (bi_kwt, bi_kwc of them); the values follow the
; positional ones. A builtin or method that takes none says so (bi_kwok,
; mt_tab's MK_KW); the others look theirs up (kw_get) and refuse the
; rest (kw_only). Python functions take none until Tier 2.
; =====================================================================

MT_FIRST   = KW_N + BI_END    ; the first method name
; method names (MT_FIRST + J_*)
J_APPEND   = 0
J_EXTEND   = 1
J_INSERT   = 2
J_POP      = 3
J_REMOVE   = 4
J_INDEX    = 5
J_COUNT    = 6
J_REVERSE  = 7
J_SORT     = 8
J_COPY     = 9
J_CLEAR    = 10
J_KEYS     = 11
J_VALUES   = 12
J_ITEMS    = 13
J_GET      = 14
J_SETDEFAULT = 15
J_UPDATE   = 16
J_POPITEM  = 17
J_ADD      = 18
J_DISCARD  = 19
J_UNION    = 20
J_INTERSECTION = 21
J_DIFFERENCE = 22
J_SYMDIFF  = 23
J_ISSUBSET = 24
J_ISSUPERSET = 25
J_ISDISJOINT = 26
J_SPLIT    = 27
J_JOIN     = 28
J_STRIP    = 29
J_LSTRIP   = 30
J_RSTRIP   = 31
J_STARTSWITH = 32
J_ENDSWITH = 33
J_FIND     = 34
J_RFIND    = 35
J_REPLACE  = 36
J_UPPER    = 37
J_LOWER    = 38
J_ISDIGIT  = 39
J_ISALPHA  = 40
J_ISSPACE  = 41
J_ISALNUM  = 42
J_ISUPPER  = 43
J_ISLOWER  = 44
J_SPLITLINES = 45
J_PARTITION = 46
J_RPARTITION = 47
J_ZFILL    = 48
J_LJUST    = 49
J_RJUST    = 50
J_CENTER   = 51
J_CAPITALIZE = 52
J_TITLE    = 53
J_RINDEX   = 54
J_START    = 55             ; attributes and keyword names
J_STOP     = 56
J_STEP     = 57
J_SEP      = 58
J_END      = 59
J_KEY      = 60
J_DEFAULT  = 61
J_MAXSPLIT = 62
J_FLUSH    = 63
J_REAL     = 64             ; an int's (int_attr: in this order)
J_IMAG     = 65
J_NUMERATOR = 66
J_DENOMINATOR = 67
J_INTERSECTION_UPDATE = 68
J_DIFFERENCE_UPDATE = 69
J_SYMDIFF_UPDATE = 70
J_STRICT   = 71
J_BASE     = 72
J_RSPLIT   = 73
J_FROMKEYS = 74
J_SEND     = 75
J_CLOSE    = 76
J_THROW    = 77
J_MODE     = 79             ; iigs.shr's keyword (T6b U2)
J_FRAMES   = 80             ; iigs.note's, instrument's (U6a)
J_WAVE     = 81
J_VOL      = 82
J_V        = 83             ; iigs.play's (U6b)
J_LOOP     = 84
J_MASK     = 85             ; iigs.sprite's (graphics U8)
J_FG       = 86             ; iigs.text_at's (text.s: in this order)
J_BG       = 87
J_FONT     = 88
J_XOR      = 89             ; iigs.rect's (modules.s xr_args)
J_FORMAT   = 78             ; str.format (T5 U3): named "format", the builtin's
                            ; name, which mt_find and mu_name map to it
; type rows
MR_LIST    = 0
MR_TUPLE   = 1
MR_STR     = 2
MR_DICT    = 3
MR_SET     = 4
MR_FROZENSET = 5
MR_RANGE   = 6
MR_GEN     = 7
MR_BYTES   = 8              ; (graphics U3: bytearray.s)
MK_KW      = $80            ; (mt_tab: the method takes keyword arguments)
MK_GEN     = $40            ; (mt_tab: it takes iterables; a generator among
                            ; them sends the call to prelude.s's <via>)
MK_ROW     = $3F

; Per row: the type's name (<method 'x' of 'TYPE' objects>, errors).
mr_names: .word ty_list & $FFFF, ty_tuple & $FFFF, ty_str & $FFFF
        .word ty_dict & $FFFF, ty_set & $FFFF, ty_frozenset & $FFFF
        .word ty_range & $FFFF, ty_generator & $FFFF
        .word ty_bytes & $FFFF
        .assert * - mr_names = MR_ROWS * 2, "a method row without a name"
; Per builtin: the row of the type it is, or $FF (str.lower, dict.get).
bi_mrow: .byte $FF, $FF, MR_STR, $FF, $FF, $FF, $FF, MR_RANGE, MR_LIST
        .byte MR_TUPLE, $FF, MR_DICT, MR_SET, MR_FROZENSET
        .res BI_BYTEARRAY - 14, $FF
        .byte MR_BYTES
        .res BI_END - BI_BYTEARRAY - 1, $FF
        .assert * - bi_mrow = BI_END, "a builtin without its method row"

; Per heap type: its row, or $FF.
ty_mrow: .byte $FF, MR_STR, $FF, $FF, $FF, MR_RANGE, $FF, MR_LIST, $FF
        .byte MR_TUPLE, $FF, MR_DICT, MR_SET, MR_FROZENSET, $FF, $FF, $FF, $FF
        .byte MR_GEN, $FF, $FF, $FF, $FF, $FF, $FF
        .byte MR_BYTES          ; TY_BYTES
        .byte $FF               ; TY_SPRITE
        .assert * - ty_mrow = TY_N, "a heap type without a method row"

; The methods: type row (| MK_KW), name j, routine.
mt_tab: .byte MR_LIST, J_APPEND
        .word lm_append & $FFFF
        .byte MR_LIST|MK_GEN, J_EXTEND
        .word lm_extend & $FFFF
        .byte MR_LIST, J_INSERT
        .word lm_insert & $FFFF
        .byte MR_LIST, J_POP
        .word lm_pop & $FFFF
        .byte MR_LIST, J_REMOVE
        .word lm_remove & $FFFF
        .byte MR_LIST, J_INDEX
        .word sm_index & $FFFF
        .byte MR_LIST, J_COUNT
        .word sm_count & $FFFF
        .byte MR_LIST, J_REVERSE
        .word lm_reverse & $FFFF
        .byte MR_LIST|MK_KW, J_SORT
        .word lm_sort & $FFFF
        .byte MR_LIST, J_COPY
        .word lm_copy & $FFFF
        .byte MR_LIST, J_CLEAR
        .word lm_clear & $FFFF
        .byte MR_TUPLE, J_INDEX
        .word sm_index & $FFFF
        .byte MR_TUPLE, J_COUNT
        .word sm_count & $FFFF
        .byte MR_RANGE, J_INDEX
        .word rm_index & $FFFF
        .byte MR_RANGE, J_COUNT
        .word rm_count & $FFFF
        .byte MR_DICT, J_KEYS
        .word dm_keys & $FFFF
        .byte MR_DICT, J_VALUES
        .word dm_values & $FFFF
        .byte MR_DICT, J_ITEMS
        .word dm_items & $FFFF
        .byte MR_DICT, J_GET
        .word dm_get & $FFFF
        .byte MR_DICT, J_POP
        .word dm_pop & $FFFF
        .byte MR_DICT, J_SETDEFAULT
        .word dm_setdefault & $FFFF
        .byte MR_DICT|MK_KW|MK_GEN, J_UPDATE
        .word dm_update & $FFFF
        .byte MR_DICT, J_COPY
        .word dm_copy & $FFFF
        .byte MR_DICT, J_CLEAR
        .word dm_clear & $FFFF
        .byte MR_DICT, J_POPITEM
        .word dm_popitem & $FFFF
        .byte MR_SET, J_ADD
        .word sm_add & $FFFF
        .byte MR_SET, J_REMOVE
        .word sm_remove & $FFFF
        .byte MR_SET, J_DISCARD
        .word sm_discard & $FFFF
        .byte MR_SET, J_POP
        .word sm_pop & $FFFF
        .byte MR_SET, J_CLEAR
        .word sm_clear & $FFFF
        .byte MR_SET|MK_GEN, J_UPDATE
        .word sm_update & $FFFF
        .byte MR_SET, J_COPY
        .word sm_copy & $FFFF
        .byte MR_FROZENSET, J_COPY
        .word sm_copy & $FFFF
        .byte MR_SET|MK_GEN, J_UNION
        .word sm_union & $FFFF
        .byte MR_FROZENSET|MK_GEN, J_UNION
        .word sm_union & $FFFF
        .byte MR_SET|MK_GEN, J_INTERSECTION
        .word sm_intersection & $FFFF
        .byte MR_FROZENSET|MK_GEN, J_INTERSECTION
        .word sm_intersection & $FFFF
        .byte MR_SET|MK_GEN, J_DIFFERENCE
        .word sm_difference & $FFFF
        .byte MR_FROZENSET|MK_GEN, J_DIFFERENCE
        .word sm_difference & $FFFF
        .byte MR_SET|MK_GEN, J_SYMDIFF
        .word sm_symdiff & $FFFF
        .byte MR_FROZENSET|MK_GEN, J_SYMDIFF
        .word sm_symdiff & $FFFF
        .byte MR_SET|MK_GEN, J_ISSUBSET
        .word sm_issubset & $FFFF
        .byte MR_FROZENSET|MK_GEN, J_ISSUBSET
        .word sm_issubset & $FFFF
        .byte MR_SET|MK_GEN, J_ISSUPERSET
        .word sm_issuperset & $FFFF
        .byte MR_FROZENSET|MK_GEN, J_ISSUPERSET
        .word sm_issuperset & $FFFF
        .byte MR_SET|MK_GEN, J_ISDISJOINT
        .word sm_isdisjoint & $FFFF
        .byte MR_FROZENSET|MK_GEN, J_ISDISJOINT
        .word sm_isdisjoint & $FFFF
        .byte MR_SET|MK_GEN, J_INTERSECTION_UPDATE
        .word sm_intersection_update & $FFFF
        .byte MR_SET|MK_GEN, J_DIFFERENCE_UPDATE
        .word sm_difference_update & $FFFF
        .byte MR_SET|MK_GEN, J_SYMDIFF_UPDATE
        .word sm_symdiff_update & $FFFF
        .byte MR_STR|MK_KW, J_RSPLIT
        .word sxv_rsplit & $FFFF
        .byte MR_STR|MK_KW, J_SPLIT
        .word sxv_split & $FFFF
        .byte MR_STR|MK_GEN, J_JOIN
        .word sxv_join & $FFFF
        .byte MR_STR, J_STRIP
        .word sxv_strip & $FFFF
        .byte MR_STR, J_LSTRIP
        .word sxv_lstrip & $FFFF
        .byte MR_STR, J_RSTRIP
        .word sxv_rstrip & $FFFF
        .byte MR_STR, J_STARTSWITH
        .word sxv_startswith & $FFFF
        .byte MR_STR, J_ENDSWITH
        .word sxv_endswith & $FFFF
        .byte MR_STR, J_FIND
        .word sxv_find & $FFFF
        .byte MR_STR, J_RFIND
        .word sxv_rfind & $FFFF
        .byte MR_STR, J_RINDEX
        .word sxv_rindex & $FFFF
        .byte MR_STR, J_INDEX
        .word sxv_index & $FFFF
        .byte MR_STR, J_COUNT
        .word sxv_count & $FFFF
        .byte MR_STR, J_REPLACE
        .word sxv_replace & $FFFF
        .byte MR_STR, J_UPPER
        .word sxv_upper & $FFFF
        .byte MR_STR, J_LOWER
        .word sxv_lower & $FFFF
        .byte MR_STR, J_ISDIGIT
        .word sxv_isdigit & $FFFF
        .byte MR_STR, J_ISALPHA
        .word sxv_isalpha & $FFFF
        .byte MR_STR, J_ISSPACE
        .word sxv_isspace & $FFFF
        .byte MR_STR, J_ISALNUM
        .word sxv_isalnum & $FFFF
        .byte MR_STR, J_ISUPPER
        .word sxv_isupper & $FFFF
        .byte MR_STR, J_ISLOWER
        .word sxv_islower & $FFFF
        .byte MR_STR, J_SPLITLINES
        .word sxv_splitlines & $FFFF
        .byte MR_STR, J_PARTITION
        .word sxv_partition & $FFFF
        .byte MR_STR, J_RPARTITION
        .word sxv_rpartition & $FFFF
        .byte MR_STR, J_ZFILL
        .word sxv_zfill & $FFFF
        .byte MR_STR, J_LJUST
        .word sxv_ljust & $FFFF
        .byte MR_STR, J_RJUST
        .word sxv_rjust & $FFFF
        .byte MR_STR, J_CENTER
        .word sxv_center & $FFFF
        .byte MR_STR, J_CAPITALIZE
        .word sxv_capitalize & $FFFF
        .byte MR_STR, J_TITLE
        .word sxv_title & $FFFF
        .byte MR_GEN, J_SEND
        .word gm_send & $FFFF
        .byte MR_GEN, J_CLOSE
        .word gmv_close & $FFFF
        .byte MR_GEN, J_THROW
        .word gmv_throw & $FFFF
        .byte MR_STR|MK_KW, J_FORMAT
        .word sxv_format & $FFFF
        .byte MR_BYTES, J_APPEND        ; (graphics U3: bytearray.s, by
        .word bam_append & $FFFF        ; modules.s's THUNKs)
        .byte MR_BYTES|MK_GEN, J_EXTEND
        .word bam_extend & $FFFF
        .byte MR_BYTES, J_POP
        .word bam_pop & $FFFF
        .byte MR_BYTES, J_CLEAR
        .word bam_clear & $FFFF
        .byte MR_BYTES, J_COPY
        .word bam_copy & $FFFF
mt_tab_end:
MT_K       = (mt_tab_end - mt_tab) / 4
        .assert C_METHOD + 4*MT_K <= C_TYPEX, "a method's cell among the types' (#7)"

; Lay out mt_grid from mt_tab.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
mt_init:
        ldx #MR_ROWS*MT_NAMES
        lda #$0000
@z:     dex
        bmi @fill
        M8
        sta f:mt_grid,x
        M16
        bra @z
@fill:  ldy #$0000              ; Y: entry k * 4
@e:     cpy #MT_K*4
        beq @x
        lda mt_tab,y            ; row * MT_NAMES + j
        and #MK_ROW
        asl a
        tax
        lda mr_base,x
        sta m0
        lda mt_tab+1,y
        and #$00FF
        clc
        adc m0
        tax
        tya
        lsr a
        lsr a
        inc a
        M8
        sta f:mt_grid,x
        M16
        iny
        iny
        iny
        iny
        bra @e
@x:     rts

; Where each row starts in mt_grid: row * MT_NAMES.
mr_base: .word 0, MT_NAMES, 2*MT_NAMES, 3*MT_NAMES, 4*MT_NAMES, 5*MT_NAMES
        .word 6*MT_NAMES, 7*MT_NAMES, 8*MT_NAMES
        .assert MR_ROWS = 9, "mr_base has a word per row"

; A = entry k's routine; X = its row byte (row | MK_KW). k in A.
; Entry A16 I16; exit A16 I16. Y clobbered.
mt_entry:
        asl a
        asl a
        tay
        lda mt_tab,y
        and #$00FF
        tax
        lda mt_tab+2,y
        rts

; A = the method entry + 1 for name A on the object t0, or 0.
; Entry A16 I16; exit A16 I16. X, Y, p2 clobbered.
mt_find:
        jsr mt_fmap
        sec
        sbc #MT_FIRST
        bcc @no
        cmp #MT_NAMES
        bcs @no
        pha
        jsr ts_type
        cmp #$FFFF
        beq @no1
        tax
        lda ty_mrow,x
        and #$00FF
        cmp #$00FF
        beq @no1
        asl a                   ; row * MT_NAMES + j
        tax
        lda mr_base,x
        clc
        adc 1,s
        tax
        pla
        lda f:mt_grid,x
        and #$00FF
        rts
@no1:   pla
@no:    lda #$0000
        rts

; [x] -> [x.name] (u16 name).
op_load_attr:
        jsr vm_peek_t0
        ldy #1
        lda [vm_ip],y
        sta err_name
        jsr mt_find
        beq @data
        dec a                   ; a method: bound to x
        asl a
        asl a
        adc #C_METHOD
        pha
        lda #12
        ldx #TY_BOUND
        jsr ts_alloc            ; (x is still on the stack)
        pla
        ldy #4
        sta [p0],y
        lda #$0000
        ldy #6
        sta [p0],y
        jsr vm_peek_t0
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        jsr p0_r0
        bra @put
@data:  jsr mt_data             ; (AttributeError when it has none)
        lda f:tc_fn+2           ; a property: its getter's frame (U6)
        beq @put
        lda #0
        jsl dn_attrcall_l
        jmp vm_push
@put:   jsr vm_drop
        jmp vm_push_r0_3

; [x] -> [method x] for x.name(...), or [x.name 0] when name is not a
; method of x (CALL_METHOD then calls that, without x). A module first:
; it has no method row (mt_find's 0), its attribute is its dict's, and
; no property is met (tc_fn stays clear): iigs.plot's path (U1-A).
op_load_method:
        jsr vm_peek_t0
        ldy #1
        lda [vm_ip],y
        sta err_name
        lda t0+2                ; (ts_type, inline: a heap object's type)
        beq @nmod
        lda t0
        bit #$0003
        bne @nmod
        lda [t0]
        and #$00FF
        cmp #TY_MODULE
        bne @nmod
        ldy #MO_DICT            ; its dict's line (mo_getattr's first
        lda [t0],y              ; step, inline): its value, or a miss
        sta t3
        iny
        iny
        lda [t0],y
        sta t3+2
        jsr gll_get
        bcc @mmiss
        lda p2+2
        cmp #^gll               ; (a builtin's line: no attribute)
        beq @mmiss
        lda [p2]
        sta r0
        ldy #2
        lda [p2],y
        sta r0+2
        bra @mput
@mmiss: lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr mo_getattr
@mput:  lda vm_sp               ; [x] -> [f 0]: f over x, a 0 on top
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda r0
        sta [p2]
        ldy #2
        lda r0+2
        sta [p2],y
        lda #$0000
        ldy #4
        sta [p2],y
        ldy #6
        sta [p2],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        lda vm_ip
        clc
        adc #3
        sta vm_ip
        jmp vm_next
@nmod:  lda err_name              ; (mt_find's A)
        jsr mt_find
        beq @data
        dec a
        asl a
        asl a
        adc #C_METHOD
        pha
        jsr vm_drop
        pla
        sta r0
        stz r0+2
        jsr vm_push_r0
        lda t0                  ; (vm_peek_t0's)
        sta r0
        lda t0+2
        sta r0+2
        jmp vm_push_r0_3
@data:  jsr ts_type             ; an instance's method: [f x], unbound
        cmp #TY_INST            ; (super's: [f its x])
        beq @in
        cmp #TY_SUPER
        bne @d
@in:
        jsl cl_method_l         ; (carry: r0 = f, found on its class;
        bcc @d1                 ; else r0 = the attribute; t0 kept)
        jsr vm_drop
        jsr vm_push_r0
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jmp vm_push_r0_3
@d:     jsr mt_data
@d1:    lda f:tc_fn+2           ; a property: its getter's frame, then a
        beq @d2                 ; NULL self (FRK_PROPM, U6)
        lda #FRK_PROPM
        jsl dn_attrcall_l
        jmp vm_push
@d2:    jsr vm_drop
        jsr vm_push_r0
        stz r0
        stz r0+2
        jmp vm_push_r0_3

; r0 = the data attribute err_name of t0: an int's real, imag, numerator
; and denominator; a range's or a slice's start, stop and step; a
; function's __name__ and the attributes given it. AttributeError for
; anything else.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
mt_data:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda t0+2                ; a type's attribute? (str.lower)
        bne @nt
        lda t0
        cmp #C_BUILTIN
        bcc @nt
        cmp #C_METHOD
        bcs @tx
        jmp ty_attr
@tx:    cmp #C_TYPEX
        bcc @nt
        jmp ty_attr
@nt:    jsr int_attr
        bcc @ni
        lsr a                   ; imag 0, denominator 1
        bcc @val
        and #$0001
        asl a
        ora #$0001
        sta r0
        stz r0+2
        rts
@val:   lda t0+2                ; real, numerator: the int itself
        sta r0+2
        lda t0
        sta r0
        lsr a
        bcs @x
        lsr a                   ; (a bool: C_FALSE 0, C_TRUE 1 in bit 0)
        and #$0001
        asl a
        ora #$0001
        sta r0
@x:     rts
@ni:    jsr ts_type
        cmp #TY_FUNC
        bne @nmod
        jmp fn_getattr
@nmod:  cmp #TY_MODULE
        bne @nexc
        jmp mo_getattr
@nexc:  cmp #TY_EXC
        bne @ncls
        jsl ex_getattr_l        ; (exc.s)
        rts
@ncls:  cmp #TY_CLASS
        bne @ninst
        jsl cl_getattr_l        ; (classes.s)
        rts
@ninst: cmp #TY_INST
        beq @cl
        cmp #TY_SUPER
        beq @cl
        cmp #TY_DESCR
        beq @cl
        cmp #TY_BOUND
        bne @nf
@cl:    jsl cl_instattr_l       ; (an instance's, a bound method's)
        rts
@nf:    cmp #TY_RANGE
        beq @rs
        cmp #TY_SLICE
        bne @no
@rs:    lda err_name
        sec
        sbc #MT_FIRST+J_START
        cmp #3
        bcs @no
        asl a                   ; +4, +8, +12
        asl a
        adc #4
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts
@no:    jsr mt_xattr            ; (__class__, __format__: T5 U6)
        bcs @x
        ldx #ec_noattr & $FFFF
        jmp ts_raise_fc

; Carry set and r0 = the attribute err_name of the builtin value t0 when
; it is __class__ (its type) or __format__ (format(), bound to it: a
; builtin type's __format__ is format()'s, T5 U6); carry clear else.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
mt_xattr:
        lda err_name
        sec
        sbc f:cn_first
        cmp #CN_CLASS
        beq @cls
        cmp #DN_FORMAT
        bne @no
        lda #C_BUILTIN+4*BI_FORMAT
        sta r0
        stz r0+2
        jsl cl_bind_l
        sec
        rts
@cls:   jsr ts_typecell
        sec
        rts
@no:    clc
        rts

; A = which of an int's attributes err_name is when t0 is an int or a
; bool (J_REAL - J_REAL .. J_DENOMINATOR - J_REAL), carry set; carry clear
; otherwise.
; Entry A16 I16; exit A16 I16.
int_attr:
        lda t0
        lsr a
        bcs @int
        lda t0+2
        bne @no
        lda t0
        cmp #C_FALSE
        beq @int
        cmp #C_TRUE
        bne @no
@int:   lda err_name
        sec
        sbc #MT_FIRST+J_REAL
        cmp #J_DENOMINATOR-J_REAL+1
        bcs @no
        sec
        rts
@no:    clc
        rts

; r0 = attribute err_name of the type (or builtin) t0, an immediate:
; __name__; a method of a builtin type, unbound (its method cell, called
; with self first: str.lower("A")); dict.fromkeys (<fromkeys>).
; AttributeError "type object 'str' has no attribute 'x'" otherwise.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ty_attr:
        lda err_name
        cmp f:nm_xname
        bne @meth
        lda t0                  ; __name__
        cmp #C_EXC
        bcs @exn
        cmp #C_TYPEX
        bcs @txn
        sec
        sbc #C_BUILTIN
        lsr a
        lsr a
        cmp #BI_N
        bcs @ign
        clc
        adc #KW_N
        jmp nm_str
@ign:   jsr ig_pubname          ; an iigs native's: its public name
        jmp nm_str
@txn:   sec
        sbc #C_TYPEX
        lsr a
        lsr a
        jsr tx_name
        jmp str_cstr
@exn:   jsr ex_name_x           ; an exception class's
        jmp str_cstr
@meth:  lda t0
        cmp #C_EXC              ; an exception class's: BaseException's
        bcc @nexc               ; __init__, __str__, __repr__, object's
        jsl ex_cellattr_l       ; __eq__, __ne__, __hash__ (exc.s, #57)
        bcc @no
        bra @cell
@nexc:  cmp #C_BUILTIN+4*BI_OBJECT ; object's __init__, __eq__, __ne__,
        bne @nobj               ; __repr__, __str__ (dunders.s)
        jsl dn_objattr_l
        bcc @no
@cell:  sta r0
        stz r0+2
        rts
@nobj:  lda t0
        cmp #C_TYPEX
        bcs @no
        sec
        sbc #C_BUILTIN
        bcc @no
        lsr a
        lsr a
        cmp #BI_END
        bcs @no
        tax
        cmp #BI_DICT            ; dict.fromkeys
        bne @row
        lda err_name
        cmp #MT_FIRST+J_FROMKEYS
        bne @row
        lda #C_BUILTIN+4*BI_FROMKEYS
        sta r0
        stz r0+2
        rts
@row:   lda bi_mrow,x
        and #$00FF
        cmp #$00FF
        beq @no
        pha                     ; the row's entry for the name
        lda err_name
        jsr mt_fmap
        sec
        sbc #MT_FIRST
        bcc @no1
        cmp #MT_NAMES
        bcs @no1
        sta m0
        pla
        asl a
        tax
        lda mr_base,x
        clc
        adc m0
        tax
        lda f:mt_grid,x
        and #$00FF
        beq @no
        dec a                   ; the method cell
        asl a
        asl a
        adc #C_METHOD
        sta r0
        stz r0+2
        rts
@no1:   pla
@no:    lda err_name            ; a builtin type's __format__: format()
        sec                     ; (unbound); its __class__: type (T5 U6)
        sbc f:cn_first
        ldx #C_BUILTIN+4*BI_FORMAT
        cmp #DN_FORMAT
        beq @xr
        ldx #C_BUILTIN+4*BI_TYPE
        cmp #CN_CLASS
        bne @nx
@xr:    stx r0
        stz r0+2
        rts
@nx:    jsr ts_typename         ; (a type: its own name, below)
        jsr ts_err_begin
        ldx #s_tyattr0 & $FFFF
        jsr ts_puts
        jsr ty_pname
        ldx #s_tyattr1 & $FFFF
        jsr ts_puts
        lda err_name
        jsr ts_putname
        lda #$27
        jsr ts_putc
        jmp ts_err_end
; Print the name of the type cell t0: a builtin type's, an exception
; class's, or C_TYPEX + 4k's (ty_attr's; classes.s ga_find's, T5 U3b).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ty_pname:
        lda t0
        cmp #C_EXC
        bcs @exe
        cmp #C_TYPEX
        bcs @txe
        jmp pr_biname
@exe:   jsr ex_name_x
        jmp ts_puts
@txe:   sec
        sbc #C_TYPEX
        lsr a
        lsr a
        jsr tx_name
        jmp ts_puts
s_tyattr0: .byte "AttributeError: type object '",0
s_tyattr1: .byte "' has no attribute '",0

; A method cell called directly (str.lower("A"), or as a key=): its
; first argument is self, and must be of the method's type, as
; CPython's method descriptors check.
mt_call_unbound:
        lda t0
        sec
        sbc #C_METHOD
        cmp #MT_K*4
        bcc @ok
        jmp mt_call             ; (its "not callable")
@ok:    tax                     ; X: entry k * 4
        lda bi_argc
        bne @self
        jmp mu_noarg
@self:  phx
        lda t0+2
        pha
        lda t0
        pha
        lda [bi_args]           ; self's row
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        jsr ts_type
        cmp #TY_N
        bcs @bad
        tax
        lda ty_mrow,x
        and #$00FF
        sta m0
        lda 5,s
        tax
        lda mt_tab,x
        and #MK_ROW
        cmp m0
        bne @bad
        pla
        sta t0
        pla
        sta t0+2
        plx
        jmp mt_call
@bad:   pla
        pla
        plx
        jmp mu_desc

; "TypeError: descriptor 'lower' for 'str' objects doesn't apply to a
; 'int' object": X = entry k * 4, t0 = self. Never returns.
mu_desc:
        phx
        jsr ts_err_begin
        ldx #s_desc0 & $FFFF
        jsr ts_puts
        lda 1,s
        jsr mu_name
        ldx #s_desc1 & $FFFF
        jsr ts_puts
        lda 1,s
        jsr mu_row
        ldx #s_desc2 & $FFFF
        jsr ts_puts
        jsr ts_typename
        jsr ts_puts
        ldx #s_desc3 & $FFFF
        jsr ts_puts
        jmp ts_err_end

; "TypeError: unbound method str.lower() needs an argument": X = entry
; k * 4. Never returns.
mu_noarg:
        phx
        jsr ts_err_begin
        ldx #s_unbound0 & $FFFF
        jsr ts_puts
        lda 1,s
        jsr mu_row
        lda #'.'
        jsr ts_putc
        lda 1,s
        jsr mu_name
        ldx #s_unbound1 & $FFFF
        jsr ts_puts
        jmp ts_err_end

; Print the name / the type's name of method entry A (k * 4).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
mu_name:
        jsr mt_jname
        jmp ts_putname

; The two ways between a method's name and its entry, the one place each
; that knows str.format's name is the builtin "format"'s (its column,
; J_FORMAT, holds a placeholder, <format>: T5 U3). Lint: only these and
; mt_init read mt_tab's name column (rom.rs).
; A = the name of method entry A (k * 4).
; Entry A16 I16; exit A16 I16. X clobbered.
mt_jname:
        tax
        lda mt_tab+1,x
        and #$00FF
        cmp #J_FORMAT
        bne @n
        lda #KW_N+BI_FORMAT-MT_FIRST
@n:     clc
        adc #MT_FIRST
        rts
; A = the name A as mt_grid's columns have it.
; Entry A16 I16; exit A16 I16.
mt_fmap:
        cmp #KW_N+BI_FORMAT
        bne @x
        lda #MT_FIRST+J_FORMAT
@x:     rts
mu_row: tax
        lda mt_tab,x
        and #MK_ROW
        asl a
        tax
        lda mr_names,x
        tax
        jmp ts_puts
s_unbound0: .byte "TypeError: unbound method ",0
s_unbound1: .byte "() needs an argument",0
s_desc0: .byte "TypeError: descriptor '",0
s_desc1: .byte "' for '",0
s_desc2: .byte "' objects doesn't apply to a '",0
s_desc3: .byte "' object",0

; ---- attribute assignment ------------------------------------------------------

; [v x] -> [], x.name = v (u16 name): a function keeps it in its own
; dict; the builtin types refuse, in CPython's words.
op_store_attr:
        jsr vm_peek2            ; t0 = v, t1 = x
        jsr ts_swap01
        ldy #1
        lda [vm_ip],y
        sta err_name
        jsr ts_setattr
        lda f:tc_fn+2           ; a property: its setter's frame (U6)
        beq @pop
        jsl dn_setcall_l
        jmp vm_push
@pop:   lda vm_sp
        sec
        sbc #8
        sta vm_sp
        jmp vm_next3

; x.name = v: t0 = x, t1 = v, name err_name (both rooted by the caller:
; STORE_ATTR's stack, setattr()'s arguments). A class and an instance:
; classes.s; a function keeps it in its own dict; the builtin types
; refuse, in CPython's words.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_setattr:
        jsr ts_type
        cmp #TY_CLASS
        beq @cs
        cmp #TY_EXC             ; (an exception's dict: U15)
        beq @cs
        cmp #TY_INST
        bne @nc
@cs:    jsl cl_setattr_l        ; (classes.s; t1 = v)
        rts
@nc:    cmp #TY_MODULE
        bne @nm
        jmp mo_setattr
@nm:    cmp #TY_FUNC
        bne @no
        lda err_name            ; __name__ must be a str
        cmp f:nm_xname
        bne @any
        jsr ts_swap01
        jsr ts_type
        cmp #TY_STR
        bne @nstr
        jsr ts_swap01
@any:   lda t1+2                ; (the value, kept)
        pha
        lda t1
        pha
        jsr fn_dict             ; (t3 = its dict)
        jsr fn_key              ; t0 = the name as a str, held
        pla
        sta t1
        pla
        sta t1+2
        jsr ht_add
        jmp gc_drop
@no:    jmp mt_noset
@nstr:  ldx #ec_namestr & $FFFF
        jmp ts_raise_fc

; [x] -> [], del x.name (u16 name).
op_delete_attr:
        jsr vm_peek_t0
        ldy #1
        lda [vm_ip],y
        sta err_name
        jsr ts_delattr
        lda f:tc_fn+2           ; a property: its deleter's frame (U6)
        beq @pop
        lda #FRK_DROPA
        jsl dn_attrcall_l
        jmp vm_push
@pop:   jsr vm_drop
        jmp vm_next3

; del x.name: t0 = x (rooted by the caller), name err_name.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_delattr:
        jsr ts_type
        cmp #TY_CLASS
        beq @cd
        cmp #TY_EXC
        beq @cd
        cmp #TY_INST
        bne @nc
@cd:    jsl cl_delattr_l        ; (classes.s)
        rts
@nc:    cmp #TY_MODULE
        bne @nm
        jmp mo_delattr
@nm:    cmp #TY_FUNC
        bne @no
        lda err_name            ; (__name__ cannot go)
        cmp f:nm_xname
        bne @nn
        ldx #ec_namestr & $FFFF
        jmp ts_raise_fc
@nn:    lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldy #10
        lda [t0],y
        beq @none
        jsr fn_dict
        jsr fn_key
        jsr ht_del
        bcc @none
        jmp gc_drop
@none:  ldx #ec_noattr & $FFFF
        jmp ts_raise_fc
@no:    jmp mt_noset

; AttributeError for setting or deleting attribute err_name of the
; builtin object t0: an int's real, imag, numerator and denominator are
; "not writable", a range's or slice's start/stop/step are "readonly", a
; method "is read-only", anything else has no __dict__.
; Never returns.
mt_noset:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr int_attr
        bcc @ni
        ldx #ec_notw & $FFFF
        jmp ts_raise_fc
@ni:    jsr ts_type
        cmp #TY_RANGE
        beq @rs
        cmp #TY_SLICE
        bne @meth
@rs:    lda err_name
        sec
        sbc #MT_FIRST+J_START
        cmp #3
        bcs @meth
        ldx #ec_roattr & $FFFF
        jmp ts_raise_fc
@meth:  lda err_name
        jsr mt_find
        beq @nod
        ldx #ec_mro_m & $FFFF
        jmp ts_raise_fc
@nod:   ldx #ec_nodict_m & $FFFF
        jmp ts_raise_fc

; t3 = the attribute dict of the function t0 (made when it has none;
; t0 is a root).
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
fn_dict:
        ldy #10
        lda [t0],y
        bne @have
        lda #TY_DICT
        jsr ht_new
        ldy #8
        lda p0
        sta [t0],y
        iny
        iny
        lda p0+2
        sta [t0],y
@have:  ldy #8
        lda [t0],y
        sta t3
        iny
        iny
        lda [t0],y
        sta t3+2
        rts

; t0 = the name err_name as a new str, held (gc_drop it after).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
fn_key: lda t3+2                ; (t3 kept)
        pha
        lda t3
        pha
        lda err_name
        jsr nm_str
        jsr p0_hold
        pla
        sta t3
        pla
        sta t3+2
; t0 = the newest hold (the key).
; Entry A16 I16; exit A16 I16. A, X clobbered.
fn_held_key:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        rts

; r0 = attribute err_name of the function t0 (= err_a): one given it, or
; else its __name__ from its code; AttributeError otherwise.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fn_getattr:
        ldy #10
        lda [t0],y
        beq @name
        jsr fn_dict
        lda t3                  ; t1 = the dict
        sta t1
        lda t3+2
        sta t1+2
        jsr fn_key
        jsr ht_contains
        bcc @nf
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
        jmp gc_drop             ; (the key)
@nf:    jsr gc_drop
        lda err_a               ; (fn_key took t0)
        sta t0
        lda err_a+2
        sta t0+2
@name:  lda f:cn_first          ; __doc__ not given it: None
        clc
        adc #CN_DOC
        cmp err_name
        bne @ndoc
        jmp ret_none
@ndoc:  lda f:cn_first          ; __qualname__: its code's (classes.s)
        clc
        adc #CN_QUAL
        cmp err_name
        bne @nq
        ldy #FN_CODE
        lda [t0],y
        sta p1
        ldy #FN_CODE+2
        lda [t0],y
        sta p1+2
        jsl cl_qualstr_l
        rts
@nq:    lda f:cn_first          ; __globals__: its module's dict, its
        clc                     ; code's (T6a U2)
        adc #CN_GLOBALS
        cmp err_name
        bne @ng
        ldy #FN_CODE
        lda [t0],y
        sta p2
        ldy #FN_CODE+2
        lda [t0],y
        sta p2+2
        ldy #CO_GLOBALS
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts
@ng:    lda err_name
        cmp f:nm_xname
        bne @no
        ldy #4                  ; __name__: its code's name
        lda [t0],y
        sta p2
        iny
        iny
        lda [t0],y
        sta p2+2
        ldy #CO_NAME
        lda [p2],y
        lsr a
        lsr a
        jmp nm_str
@no:    ldx #ec_noattr & $FFFF
        jmp ts_raise_fc

; Print the bound method t0: <built-in method NAME of TYPE object>.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered (t0 kept).
mt_print_bound:
        ldy #6                  ; a Python function's (classes.s)
        lda [t0],y
        beq @cell
        jsl cl_print_bound_l
        rts
@cell:  lda t0+2
        pha
        lda t0
        pha
        ldx #s_bmethod & $FFFF
        jsr ts_puts
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #4                  ; the name
        lda [p2],y
        sec
        sbc #C_METHOD
        and #$FFFC              ; (entry k * 4)
        jsr mu_name
        ldx #s_of & $FFFF
        jsr ts_puts
        lda 1,s                 ; self's type
        sta p2
        lda 3,s
        sta p2+2
        ldy #8
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        jsr ts_typename
        jsr ts_puts
        pla
        sta t0
        pla
        sta t0+2
        ldx #s_object & $FFFF
        jmp ts_puts

; ---- calls -------------------------------------------------------------------

; [f a.. kv.. names] -> [f(a.., k=v..)] (u8: the values).
op_call_kw:
        jsr kw_pop
        ldy #1
        lda [vm_ip],y
        and #$00FF
        sec
        sbc f:bi_kwc
        jmp vm_call

; [m self a..] -> [m(self, a..)] (u8: the values after self); a self of
; 0 (LOAD_METHOD found no method) is taken out: [f a..] -> [f(a..)].
op_call_method:
        lda #$0000
        sta f:bi_kwc
        bra mc_self
op_call_method_kw:
        jsr kw_pop
mc_self:
        ldy #1
        lda [vm_ip],y
        and #$00FF
        sta t2                  ; the values
        inc a                   ; p2 = the self slot
        asl a
        asl a
        eor #$FFFF
        sec
        adc vm_sp
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        ldy #2
        ora [p2],y
        bne @self
        lda #$0001              ; (no method's record can run it again:
        sta f:mc_null           ; dunders.s dn_redirect, #51.2)
        ldx t2                  ; none: the values move down over it, a
        beq @moved              ; cell a pass from p1 = the first to p2
                                ; (U1-B: ~40 cycles a cell, not ~100)
        lda p2
        clc
        adc #4
        sta p1
        lda p2+2
        sta p1+2
        ldy #0
@mv:    lda [p1],y
        sta [p2],y
        iny
        iny
        lda [p1],y
        sta [p2],y
        iny
        iny
        dex
        bne @mv
@moved: lda vm_sp
        sec
        sbc #4
        sta vm_sp
        lda t2
        bra @go
@self:  lda #$0000
        sta f:mc_null
        lda t2
        inc a
@go:    sec
        sbc f:bi_kwc
        jmp vm_call

; dunders.s dn_redirect's re-run of a CALL_METHOD whose self was NULL
; (mc_null): the values closed over it, the stack is a CALL's, so the
; call runs as one, the prelude function in its callee's slot (#51.2).
; Never returns.
mc_rerun:
        lda #$0000
        sta f:bi_kwc
        lda [vm_ip]
        and #$00FF
        cmp #OP_CALL_METHOD_KW
        bne @n
        jsr kw_pop
@n:     ldy #1
        lda [vm_ip],y
        and #$00FF
        sec
        sbc f:bi_kwc
        jmp vm_call

; bi_kwt = the tuple of keyword names on top of the VM stack (popped; it
; is a constant of the code), bi_kwc = how many.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
kw_pop: jsr vm_pop_t0
        lda t0
        sta f:bi_kwt
        sta p2
        lda t0+2
        sta f:bi_kwt+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta f:bi_kwc
        rts

; Call the method cell t0 (vm_call: bi_args = [self args.. kw..]):
; err_a = self and err_name = the method's name, for its messages.
mt_call:
        lda t0
        sec
        sbc #C_METHOD
        lsr a
        lsr a
        cmp #MT_K
        bcc @ok
        ldx #e_notcallable & $FFFF
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jmp ts_raise
@ok:    asl a                   ; X: entry k's offset in mt_tab
        asl a
        tax
        lda [bi_args]
        sta err_a
        ldy #2
        lda [bi_args],y
        sta err_a+2
        lda mt_tab+1,x          ; (inline, not mt_jname: every method
        and #$00FF              ; call's hot path, T5 U6 #22; no message
        clc                     ; of str.format's prints this name, #12)
        adc #MT_FIRST
        sta err_name
        lda f:bi_kwc            ; keywords: only where MK_KW
        beq @call
        lda mt_tab,x
        and #MK_KW
        bne @call
        ldx #ec_mnokw & $FFFF
        jmp ts_raise_fc
@call:  lda mt_tab,x            ; a generator among its iterables:
        and #MK_GEN             ; prelude.s's <via> drains it (gens.s)
        beq @run
        jsr gen_mtcheck
        bcc @run
        lda #PL_VIA
        jmp gen_redirect
@run:   jsr (mt_tab+2,x)
        jmp vm_done

; Call the bound method t0 (p2): its self goes in front of the
; arguments, its method cell in the callee's place.
mt_call_bound:
        lda vm_sp               ; the arguments and keyword values up one
        sec
        sbc bi_args
        tay
@up:    tya
        beq @in
        dey
        dey
        lda [bi_args],y
        iny
        iny
        iny
        iny
        sta [bi_args],y
        dey
        dey
        dey
        dey
        bra @up
@in:    ldy #8                  ; self, first
        lda [p2],y
        sta [bi_args]
        iny
        iny
        lda [p2],y
        ldy #2
        sta [bi_args],y
        ldy #6                  ; the method in the callee's place (a
        lda [p2],y              ; method cell, or a Python function: T4)
        sta t0+2
        ldy #4
        lda [p2],y
        sta t0
        lda bi_args
        sec
        sbc #4
        sta p1
        lda bi_args+2
        sta p1+2
        lda t0
        sta [p1]
        lda t0+2
        ldy #2
        sta [p1],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        inc bi_argc
        lda t0+2
        beq @cell
        jmp vm_call_obj
@cell:  lda t0                  ; (a builtin, bound: object.__init__)
        cmp #C_METHOD
        bcs @mt
        jmp vm_call_cell
@mt:    jmp mt_call

; ---- keyword arguments ------------------------------------------------------

; Carry set when keyword A (a name index) was given: t0 = its value.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
kw_get: sta m0
        lda f:bi_kwt
        sta p2
        lda f:bi_kwt+2
        sta p2+2
        ldx #$0000
@l:     txa
        cmp f:bi_kwc
        beq @no
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        lsr a
        lsr a
        cmp m0
        beq @yes
        inx
        bra @l
@yes:   txa                     ; its value: after the positional ones
        clc
        adc bi_argc
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        sec
        rts
@no:    clc
        rts

; Refuse any keyword not in the list at X ($FE, name indices, 0 ends it):
; "f() got an unexpected keyword argument 'k'" (err_name = f).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
kw_only:
        stx m0
        lda f:bi_kwt
        sta p2
        lda f:bi_kwt+2
        sta p2+2
        ldy #8
        lda f:bi_kwc
        sta m0+2
@k:     lda m0+2
        beq @x
        dec m0+2
        lda [p2],y
        lsr a
        lsr a
        ldx m0
@l:     pha
        lda a:0,x
        beq @bad
        pla
        cmp a:0,x
        beq @ok
        inx
        inx
        bra @l
@ok:    iny
        iny
        iny
        iny
        bra @k
@bad:   pla
        sta err_n
        ldx #ec_kwunexp & $FFFF
        jmp ts_raise_fc
@x:     rts

; ---- argument counts, for the messages --------------------------------------

; A = the arguments after self.
; Entry A16 I16; exit A16 I16.
mt_n:   lda bi_argc
        dec a
        rts

; TypeError unless the method has exactly one argument after self:
; "list.append() takes exactly one argument (0 given)".
; Entry A16 I16; exit A16 I16. A, X clobbered.
mt_one: jsr mt_n
        cmp #1
        bne @err
        rts
@err:   sta err_n
        ldx #ec_mone & $FFFF
        jmp ts_raise_fc

; ... no argument after self: "list.copy() takes no arguments (1 given)".
mt_none:
        jsr mt_n
        bne @err
        rts
@err:   sta err_n
        ldx #ec_mnone & $FFFF
        jmp ts_raise_fc

; ... between X and Y arguments after self, in Argument Clinic's words:
; "pop expected at most 1 argument, got 2", "insert expected 2
; arguments, got 1", "index expected at least 1 argument, got 0".
; Entry A16 I16; exit A16 I16. A clobbered.
mt_range:
        stx m1
        sty m1+2
        jsr mt_n
        bra ar_check
; ... the same for a builtin's arguments (err_name: the builtin):
; "sorted expected 1 argument, got 0".
bi_nargs:
        stx m1
        sty m1+2
        lda bi_argc
ar_check:
        cmp m1
        bcc @few
        cmp m1+2
        beq @x
        bcs @many
@x:     rts
@few:   sta err_n
        ldx #s_atleast & $FFFF
        lda m1
        bra @err
@many:  sta err_n
        ldx #s_atmost & $FFFF
        lda m1+2
@err:   sta m0                  ; (ts_abandon resets the stack: these
        stx m0+2                ; wait in m0 meanwhile)
        jsr ts_abandon
        lda m0
        pha
        lda m0+2
        pha
        jsr ts_err_begin
        ldx #s_typeerror & $FFFF
        jsr ts_puts
        lda err_name
        jsr ts_putname
        ldx #s_expected & $FFFF
        jsr ts_puts
        lda m1                  ; (exactly: no "at least" / "at most")
        cmp m1+2
        beq @exact
        plx
        jsr ts_puts
        bra @num
@exact: plx
@num:   lda 1,s
        jsr ts_putdec
        ldx #s_argument & $FFFF
        jsr ts_puts
        pla
        cmp #1
        beq @one
        lda #'s'
        jsr ts_putc
@one:   ldx #s_got & $FFFF
        jsr ts_puts
        lda err_n
        jsr ts_putdec
        jmp ts_err_end

; t0 = argument A (0 = self).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
mt_arg: LEAF_MT_ARG

; ---- list methods -----------------------------------------------------------

; list.append(x)
lm_append:
        jsr mt_one
        jsr lm_self
        lda #1
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr ls_append
        jmp ret_none

; p1 = t0 = self.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
lm_self:
        lda #0
        jsr mt_arg
        jmp t0_p1

; list.extend(iterable): classify-at-entry (ls_extend).
lm_extend:
        jsr mt_one
        jsr lm_self
        lda #1
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr ls_extend
        jmp ret_none

; list.insert(i, x): before index i (clamped; negative from the end).
lm_insert:
        ldx #2
        ldy #2
        jsr mt_range
        lda #1                  ; i
        jsr mt_arg
        jsr bi_int
        jsr lm_self
        ldy #4
        lda [t0],y
        sta m1                  ; the length
        jsr lm_clamp            ; A = where
        sta f:sl_start
        lda #$0000
        sta f:sl_n
        lda #1
        sta t3
        jsr ls_resize           ; room for one there
        lda #2
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr lm_self
        jsr ts_type
        jsr sq_cells
        lda f:sl_start
        asl a
        asl a
        tay
        lda t1
        sta [p2],y
        iny
        iny
        lda t1+2
        sta [p2],y
        jmp ret_none

; A = the index m0 (32-bit int) into m1 items, as insert takes it: below
; 0 it counts from the end, then clamped to 0 .. m1.
; Entry A16 I16; exit A16 I16.
lm_clamp:
        lda m0+2
        bpl @pos
        lda m0                  ; from the end
        clc
        adc m1
        sta m0
        lda m0+2
        adc #0
        sta m0+2
        bpl @pos
        lda #$0000
        rts
@pos:   lda m0+2
        bne @end
        lda m0
        cmp m1
        bcc @x
@end:   lda m1
@x:     rts

; list.pop([i]): the item at i (the last), taken out.
lm_pop: ldx #0
        ldy #1
        jsr mt_range
        lda #$FFFF              ; i: -1 unless given
        sta m0
        sta m0+2
        jsr mt_n
        beq @have
        lda #1
        jsr mt_arg
        jsr bi_int
@have:  jsr lm_self             ; (m0 kept)
        ldy #4
        lda [t0],y
        sta m1
        bne @some
        ldx #ec_popempty & $FFFF
        jmp ts_raise_fc
@some:  lda m0+2                ; negative: from the end
        bpl @pos
        lda m0
        clc
        adc m1
        sta m0
        lda m0+2
        adc #0
        sta m0+2
        bmi @out
@pos:   lda m0+2
        bne @out
        lda m0
        cmp m1
        bcs @out
        pha                     ; the item, then the rest move down
        jsr lm_self
        jsr ts_type
        jsr sq_cells
        lda 1,s
        asl a
        asl a
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        pla
        jmp ls_take
@out:   ldx #ec_popindex & $FFFF
        jmp ts_raise_fc

; Take item A out of the list t0 (p2 = its cells): the ones after it
; move down, the length drops by one.
; Entry A16 I16; exit A16 I16. A, Y, m0 clobbered.
ls_take:
        asl a
        asl a
        tay
        phy
        ldy #4
        lda [t0],y
        dec a
        sta [t0],y
        asl a
        asl a
        sta m0                  ; where the cells end now
        ply
@mv:    cpy m0
        bcs @x
        iny
        iny
        iny
        iny
        lda [p2],y
        dey
        dey
        dey
        dey
        sta [p2],y
        iny
        iny
        bra @mv
@x:     rts

; list.remove(x): the first item equal to x, taken out. restartable up
; to the taking: the search only reads.
lm_remove:
        lda #RS_METH+J_REMOVE   ; restartable: it finds before it removes
        ldx #2                  ; (an instance's __eq__: prelude.s, U12)
        jsr rs_set
        jsr mt_one
        jsr lm_self
        lda #0
        pha                     ; from the start
        ldy #4
        lda [t0],y
        pha                     ; to the end
        jsr sm_find
        bcs @found
        ldx #ec_remove & $FFFF
        jmp ts_raise_fc
@found: pha
        jsr lm_self
        jsr ts_type
        jsr sq_cells
        pla
        jsr ls_take
        jmp ret_none

; list.reverse()
lm_reverse:
        jsr mt_none
        jsr lm_self
        jsr ts_type
        jsr sq_cells
        pha
        lda p2
        sta p1
        lda p2+2
        sta p1+2
        pla
        jsr cl_reverse
        jmp ret_none

; list.copy()
lm_copy:
        jsr mt_none
        lda #0
        jsr ls_new
        jsr gc_hold
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        lda #0
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr ls_extend
        jsr gc_drop
        jmp p1_r0

; list.clear()
lm_clear:
        jsr mt_none
        jsr lm_self
        lda #$0000
        ldy #4
        sta [t0],y
        jmp ret_none

; ---- index and count: lists, tuples, ranges -----------------------------------

; Carry set when an item of the list or tuple self, from the index the
; caller pushed first up to the one it pushed next (both below this
; call: 5,s and 3,s here), equals argument 1: A = its index. The two
; words go. restartable: it only reads.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sm_find:
@l:     jsr vm_poll
        lda 5,s                 ; the next index
        cmp 3,s
        bcs @no
        lda #0
        jsr mt_arg
        jsr ts_type
        jsr sq_cells
        cmp 5,s                 ; (past its end)
        bcc @no
        beq @no
        lda 5,s
        asl a
        asl a
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        lda #1
        jsr mt_arg
        jsr ts_eq
        bcs @yes
        lda 5,s
        inc a
        sta 5,s
        bra @l
@yes:   lda 5,s
        sec
        bra @x
@no:    clc
@x:     plx                     ; (the caller's two words go)
        ply
        ply
        phx
        rts

; list.index(x[, start[, stop]]) / tuple.index(...): the first index of
; an item equal to x, from start up to stop (slice-clamped).
sm_index:
        lda #RS_METH+J_INDEX    ; restartable: it only reads (U12)
        ldx #2
        jsr rs_set
        ldx #1
        ldy #3
        jsr mt_range
        lda #0                  ; t0 = self, its length in m1
        jsr mt_arg
        jsr ts_type
        jsr sq_cells
        sta m1
        stz m1+2
        lda #2                  ; start: 0 unless given
        jsr sm_bound
        pha
        lda #3                  ; stop: the length unless given
        jsr sm_bound
        pha
        lda #1
        jsr mt_arg              ; (the value, for the message)
        lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        lda #0
        jsr mt_arg
        jsr sm_find
        bcc @no
        sta m0
        stz m0+2
        jmp int_tag
@no:    lda #0
        jsr mt_arg
        jsr ts_type
        ldx #e_tpindex & $FFFF
        cmp #TY_TUPLE
        beq @err
        ldx #e_lsindex & $FFFF
@err:   jmp ts_raise

; A = argument A of index() as a start or stop over m1 items: when not
; given, 0 for the start (A = 2) or m1 (A = 3); negative counts from the
; end; clamped to 0 .. m1. TypeError for a non-int.
; Entry A16 I16; exit A16 I16. X, Y, m0 clobbered.
sm_bound:
        pha
        inc a
        cmp bi_argc
        beq @given
        bcc @given
        pla
        cmp #2
        beq @zero
        lda m1                  ; the stop: the length
        rts
@zero:  lda #$0000
        rts
@given: pla
        jsr mt_arg
        lda t0
        lsr a
        bcs @int
        lda t0+2
        bne @bad
        lda t0
        cmp #C_TRUE
        beq @true
        cmp #C_FALSE
        bne @bad
        lda #$0000
        rts
@true:  lda #1
        cmp m1
        bcc @x
        lda m1
@x:     rts
@bad:   ldx #ec_idxint & $FFFF
        jmp ts_raise_fc
@int:   jsr int_untag0
        jmp lm_clamp

; list.count(x) / tuple.count(x): how many items equal x. restartable.
sm_count:
        lda #RS_METH+J_COUNT    ; restartable: it only reads (U12)
        ldx #2
        jsr rs_set
        jsr mt_one
        lda #$0000
        pha                     ; 3,s: the count
        pha                     ; 1,s: the index
@l:     jsr vm_poll
        lda #0
        jsr mt_arg
        jsr ts_type
        jsr sq_cells
        cmp 1,s
        beq @end
        bcc @end
        lda 1,s
        asl a
        asl a
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        lda #1
        jsr mt_arg
        jsr ts_eq
        bcc @next
        lda 3,s
        inc a
        sta 3,s
@next:  lda 1,s
        inc a
        sta 1,s
        bra @l
@end:   pla
        pla
        sta m0
        stz m0+2
        jmp int_tag

; range.count(x): 1 when x is one of its numbers, else 0.
rm_count:
        jsr mt_one
        jsr rm_has
        lda #$0001
        bcc @n
        lda #$0003
@n:     sta r0
        stz r0+2
        rts

; Carry set when argument 1 is in the range self (rg_contains).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
rm_has: lda #0
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #1
        jsr mt_arg
        jmp rg_contains

; range.index(x): (x - start) // step, when x is one of its numbers.
rm_index:
        jsr mt_one
        jsr rm_has
        bcs @in
        lda #1
        jsr mt_arg
        lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        ldx #ec_rgindex & $FFFF
        jmp ts_raise_fc
@in:    lda #1                  ; (an int, or a bool: it is in the range)
        jsr mt_arg
        jsr ts_bool2int
        lda #0
        jsr mt_arg              ; t0 = self; t1 = the value
        lda #1
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t1
        iny
        iny
        lda [bi_args],y
        sta t1+2
        jsr ts_bool2int
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda t1                  ; x - start
        sta t0
        lda t1+2
        sta t0+2
        jsr rg_t1_start
        jsr int_sub
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr rg_t1_step          ; // step
        jmp int_floordiv

; t1 = the start of the range err_a.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
rg_t1_start:
        lda err_a
        sta p2
        lda err_a+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        rts

; ---- sort -------------------------------------------------------------------

; list.sort(*, key=None, reverse=False): stable, by ts_lt. The items are
; sorted in a copy and written back at the end, so the list changes all
; at once: restartable (T4 can run it again after a __lt__ frame).
lm_sort:
        lda #RS_METH+J_SORT     ; an instance's __lt__: the call again as
        ldx #2                  ; prelude.s <lsort> (U13)
        jsr rs_set
        jsr mt_n
        beq @nopos
        ldx #ec_sortpos & $FFFF
        jmp ts_raise_fc
@nopos: jsr srt_kw
        pha
        lda f:bi_keyf
        bne @keyed
        jsr lm_self
        pla
        jsr srt_list
        jmp ret_none
@keyed: lda #0                  ; key=: prelude.s's <sort>
        jsr mt_arg
        pla
        ldx #PL_SORT
        jmp srt_tail

; The keywords of list.sort() and sorted(), in sort()'s name: A = 1 for
; a true reverse=, else 0; bi_keyf = 1 and srt_key = the key for a key=
; that is not None.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
srt_kw: lda f:bi_kwc
        cmp #3
        bcc @kwn
        sta err_n
        ldx #ec_sortkw & $FFFF
        jmp ts_raise_fc
@kwn:   lda #MT_FIRST+J_SORT
        sta err_name
        ldx #kw_sort & $FFFF
        jsr kw_only
        jsr bi_key
        lda #MT_FIRST+J_REVERSE
        jsr kw_get
        bcc @fwd
        jsr ts_truth
        beq @fwd
        lda #$0001
        rts
@fwd:   lda #$0000
        rts

; Sort the list t0 (a root) in place, reversed when A = 1: in a copy,
; written back at the end.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
srt_list:
        pha                     ; 5,s: reverse?
        lda t0+2
        pha
        lda t0
        pha                     ; 1,s: the list
        ldy #4
        lda [t0],y
        sta f:srt_n
        cmp #2
        bcs @go
        pla                     ; 0 or 1 items: sorted
        pla
        pla
        rts
@go:    jsr ms_buffers          ; srt_a: a copy of the items, srt_b
        lda 5,s
        beq @sort
        jsr ms_rev_a
@sort:  jsr ms_sort             ; (srt_a: the result)
        lda 5,s
        beq @back
        jsr ms_rev_a
@back:  pla                     ; the items, back in the list
        sta t0
        pla
        sta t0+2
        pla
        jsr ts_type
        jsr sq_cells
        lda p2
        sta p1
        lda p2+2
        sta p1+2
        lda f:srt_a
        clc
        adc #4
        sta p2
        lda f:srt_a+2
        sta p2+2
        lda f:srt_n
        asl a
        asl a
        sta t3
        jsr ms_copy
        jsr gc_drop
        jmp gc_drop

kw_sort: .word MT_FIRST+J_KEY, MT_FIRST+J_REVERSE, 0

; srt_a = a cells object holding a copy of the srt_n items of the list
; on srt_list's stack, srt_b = another of the same size; both held.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, t3 clobbered.
ms_buffers:
        lda f:srt_n
        asl a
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
        lda 3,s                 ; t0 = srt_list's list
        sta t0
        lda 5,s
        sta t0+2
        jsr ts_type
        jsr sq_cells            ; (p2 = the list's items)
        lda f:srt_a
        clc
        adc #4
        sta p1
        lda f:srt_a+2
        sta p1+2
        lda f:srt_n
        asl a
        asl a
        sta t3
; Copy t3 bytes of cells from [p2] to [p1].
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ms_copy:
        ldy #$0000
@c:     cpy t3
        beq @x
        lda [p2],y
        sta [p1],y
        iny
        iny
        bra @c
@x:     rts

; Reverse srt_a's srt_n cells.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, m0, m1 clobbered.
ms_rev_a:
        lda f:srt_a
        clc
        adc #4
        sta p1
        lda f:srt_a+2
        sta p1+2
        lda f:srt_n
        jmp cl_reverse

; Sort srt_a's srt_n cells (stably, by ts_lt), with srt_b to merge into.
; Fewer than 64: CPython 3.13's own way (ms_small), so its comparisons,
; and so its TypeError for unorderable items, are CPython's (mailbox #24).
; 64 or more: runs of 1, 2, 4 ... merged pairwise (timsort merges in
; another order: a pinned deviation), the result in srt_a at the end.
; State in bank 3 (srt_*): ts_lt clobbers everything else.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
SRT_LO     = srt_i
SRT_MID    = srt_i+2
SRT_HI     = srt_i+4
SRT_I      = srt_i+6
SRT_J      = srt_i+8
SRT_K      = srt_i+10
ms_sort:
        jsr ms_classify
        lda f:srt_n
        cmp #64
        bcs @merge
        jmp ms_small
@merge: lda #1
        sta f:srt_w
@pass:  lda f:srt_w
        cmp f:srt_n
        bcc @more
        rts
@more:  lda #$0000
        sta f:SRT_LO
@pair:  lda f:SRT_LO            ; each pair of runs: lo .. mid .. hi
        cmp f:srt_n
        bcs @swap
        clc
        adc f:srt_w
        jsr ms_min
        sta f:SRT_MID
        clc
        adc f:srt_w
        jsr ms_min
        sta f:SRT_HI
        jsr ms_merge_any
        lda f:SRT_HI
        sta f:SRT_LO
        bra @pair
@swap:  ldx #$0002              ; srt_a <-> srt_b
@sw:    lda f:srt_a,x
        pha
        lda f:srt_b,x
        sta f:srt_a,x
        pla
        sta f:srt_b,x
        dex
        dex
        bpl @sw
        lda f:srt_w
        asl a
        sta f:srt_w
        bra @pass

; ms_merge, or for plain ints (srt_fast 1, no keys) ms_merge_int.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ms_merge_any:
        lda f:srt_fast
        cmp #1
        bne @gen
        lda f:srt_kp+2
        bne @gen
        jmp ms_merge_int
@gen:   jmp ms_merge

; ms_merge for int cells: the same merge (the right item first only
; when strictly less), compared inline, with the offsets in the direct
; page: m0 = i, m0+2 = mid, m1 = j, m1+2 = hi, mp = k (bytes from the
; first cell); p1 = srt_a's first cell, p2 = srt_b's.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, m0, m1, mp, p1, p2 clobbered.
ms_merge_int:
        lda f:srt_a
        clc
        adc #4
        sta p1
        lda f:srt_a+2
        sta p1+2
        lda f:srt_b
        clc
        adc #4
        sta p2
        lda f:srt_b+2
        sta p2+2
        lda f:SRT_LO
        asl a
        asl a
        sta m0
        sta mp
        lda f:SRT_MID
        asl a
        asl a
        sta m0+2
        sta m1
        lda f:SRT_HI
        asl a
        asl a
        sta m1+2
        jsr vm_poll             ; (Ctrl-C: once a merge)
@l:     lda m0
        cmp m0+2
        bcs @right              ; left run done: the rest of the right
        lda m1
        cmp m1+2
        bcs @left               ; right run done: the rest of the left
        ldy m1                  ; t0 = right; right < left?
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        ldy m0
        lda t0
        cmp [p1],y
        iny
        iny
        lda t0+2
        sbc [p1],y
        bvc @v
        eor #$8000
@v:     bpl @takl
        ldy mp                  ; the right one (t0) to srt_b
        lda t0
        sta [p2],y
        iny
        iny
        lda t0+2
        sta [p2],y
        iny
        iny
        sty mp
        lda m1
        clc
        adc #4
        sta m1
        bra @l
@takl:  ldy m0                  ; the left one
        lda [p1],y
        tax
        iny
        iny
        lda [p1],y
        ldy mp
        iny
        iny
        sta [p2],y
        dey
        dey
        txa
        sta [p2],y
        tya
        clc
        adc #4
        sta mp
        lda m0
        clc
        adc #4
        sta m0
        bra @l
@left:  lda m0                  ; the rest of the left
        cmp m0+2
        bcs @done
        tax
        jsr @put
        stx m0
        bra @left
@right: lda m1
        cmp m1+2
        bcs @done
        tax
        jsr @put
        stx m1
        bra @right
@done:  rts
@put:   txy                     ; srt_b's cell at mp = srt_a's at X; X, mp on
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        ldy mp
        iny
        iny
        sta [p2],y
        dey
        dey
        lda t0
        sta [p2],y
        tya
        clc
        adc #4
        sta mp
        txa
        clc
        adc #4
        tax
        rts

; A = the smaller of A and srt_n.
; Entry A16 I16; exit A16 I16.
ms_min: cmp f:srt_n
        bcc @x
        lda f:srt_n
@x:     rts

; Merge srt_a's lo..mid and mid..hi into srt_b's lo..hi: the right
; item first only when it is strictly less (stable).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ms_merge:
        lda f:SRT_LO
        sta f:SRT_I
        sta f:SRT_K
        lda f:SRT_MID
        sta f:SRT_J
@l:     lda f:SRT_I
        cmp f:SRT_MID
        bcs @right              ; left run done: the rest of the right
        lda f:SRT_J
        cmp f:SRT_HI
        bcs @left               ; right run done: the rest of the left
        jsr vm_poll
        lda f:SRT_J             ; t0 = right, t1 = left: right < left?
        jsr ms_a_item           ; (by their keys, for <keysort>)
        jsr ms_key
        sta t0
        stx t0+2
        lda f:SRT_I
        jsr ms_a_item
        jsr ms_key
        sta t1
        stx t1+2
        jsr ms_lt
        bcs @right1
@left:  lda f:SRT_I
        cmp f:SRT_MID
        bcs @done
        jsr ms_put
        lda f:SRT_I
        inc a
        sta f:SRT_I
        bra @l
@right1:
        lda f:SRT_J
        jsr ms_put
        lda f:SRT_J
        inc a
        sta f:SRT_J
        bra @l
@right: lda f:SRT_J
        cmp f:SRT_HI
        bcs @done
        jsr ms_put
        lda f:SRT_J
        inc a
        sta f:SRT_J
        bra @right
@done:  rts

; A, X = srt_a's cell A (low, high).
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
ms_a_item:
        asl a
        asl a
        adc #4
        tay
        lda f:srt_a
        sta p2
        lda f:srt_a+2
        sta p2+2
        iny
        iny
        lda [p2],y
        tax
        dey
        dey
        lda [p2],y
        rts

; ---- CPython 3.13's sort for fewer than 64 items (listobject.c) ---------

; count_run, then binarysort from the end of that run (minrun = n below
; 64, so one run is the whole slice). Each compare is ISLT(x, y) = x < y
; with x the later item, as CPython's: its TypeError names them in that
; order. SRT_I: n, SRT_J: neq, SRT_LO / SRT_HI / SRT_MID: L, R, M,
; SRT_K: ok.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ms_small:
        lda #1                  ; n = 1: the non-descending prefix
        sta f:SRT_I
@up:    lda f:SRT_I
        cmp f:srt_n
        beq @all                ; all of it: sorted
        jsr ms_next_smaller
        bcs @dn
        jsr ms_inc_n
        bra @up
@all:   rts
@dn:    lda f:SRT_I             ; n > 1: lo[0] < lo[n-1]? then that run
        cmp #2
        bcc @desc
        dec a
        tax
        lda #0
        jsr ms_lt_ij
        bcc @eqs
        brl @bin
@eqs:   lda f:SRT_I             ; (all equal so far: reversed, as CPython)
        tax
        lda #0
        jsr ms_rev
@desc:  jsr ms_inc_n            ; a descending run, its ties reversed
        lda #0                  ; in place (gh-116554)
        sta f:SRT_J
@d:     lda f:SRT_I
        cmp f:srt_n
        beq @dend
        jsr ms_next_smaller
        bcc @nsm
        jsr ms_rev_neq
        bra @dnext
@nsm:   lda f:SRT_I             ; next larger: the run ends
        dec a
        tax
        lda f:SRT_I
        jsr ms_lt_ij_r
        bcs @dend
        lda f:SRT_J             ; equal: one more tie
        inc a
        sta f:SRT_J
@dnext: jsr ms_inc_n
        bra @d
@dend:  jsr ms_rev_neq
        lda f:SRT_I
        tax
        lda #0
        jsr ms_rev
@up2:   lda f:SRT_I             ; then non-descending again
        cmp f:srt_n
        beq @bin
        jsr ms_next_smaller
        bcs @bin
        jsr ms_inc_n
        bra @up2
@bin:   lda f:SRT_I             ; binarysort(n, ok = the run)
        sta f:SRT_K
@b:     lda f:SRT_K
        cmp f:srt_n
        bcc @bs
        rts
@bs:    lda #$0000              ; L = 0, R = ok
        sta f:SRT_LO
        lda f:SRT_K
        sta f:SRT_HI
@m:     lda f:SRT_LO            ; M = (L + R) / 2
        clc
        adc f:SRT_HI
        lsr a
        sta f:SRT_MID
        tax                     ; pivot < a[M]?
        lda f:SRT_K
        jsr ms_lt_ij
        bcc @ge
        lda f:SRT_MID
        sta f:SRT_HI
        bra @mx
@ge:    lda f:SRT_MID
        inc a
        sta f:SRT_LO
@mx:    lda f:SRT_LO
        cmp f:SRT_HI
        bcc @m
        jsr ms_insert           ; a[ok] to L, the rest up one
        lda f:SRT_K
        inc a
        sta f:SRT_K
        bra @b

; n += 1 (SRT_I). Entry A16 I16; exit A16 I16. A clobbered.
ms_inc_n:
        lda f:SRT_I
        inc a
        sta f:SRT_I
        rts

; Carry set when lo[n] < lo[n-1] (IF_NEXT_SMALLER).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ms_next_smaller:
        lda f:SRT_I
        dec a
        tax
        lda f:SRT_I
        jmp ms_lt_ij

; Carry set when cell X < cell A (as ms_lt_ij, the other way round:
; IF_NEXT_LARGER, lo[n-1] < lo[n]).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ms_lt_ij_r:
        pha
        txa
        plx
; Carry set when srt_a's cell A < cell X (by their keys, for <keysort>).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ms_lt_ij:
        phx
        jsr ms_a_item
        jsr ms_key
        sta t0
        stx t0+2
        pla
        jsr ms_a_item
        jsr ms_key
        sta t1
        stx t1+2
        jmp ms_lt

; REVERSE_LAST_NEQ: if neq, the last neq + 1 items before n reversed;
; neq = 0.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, m0, m1 clobbered.
ms_rev_neq:
        lda f:SRT_J
        beq @x
        inc a
        tax                     ; X: how many
        lda f:SRT_I
        sec
        sbc f:SRT_J
        dec a                   ; from n - (neq + 1)
        jsr ms_rev
        lda #$0000
        sta f:SRT_J
@x:     rts

; Reverse srt_a's X cells from cell A.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, m0, m1 clobbered.
ms_rev: asl a
        asl a
        clc
        adc #4
        adc f:srt_a
        sta p1
        lda f:srt_a+2
        sta p1+2
        txa
        jmp cl_reverse

; binarysort's move: srt_a's cell SRT_K to SRT_LO, cells SRT_LO ..
; SRT_K - 1 up one.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ms_insert:
        lda f:srt_a
        sta p2
        lda f:srt_a+2
        sta p2+2
        lda f:SRT_K             ; the pivot
        asl a
        asl a
        adc #4
        tay
        lda [p2],y
        sta f:srt_pv
        iny
        iny
        lda [p2],y
        sta f:srt_pv+2
        dey                     ; Y: the pivot's cell, low word
        dey
        lda f:SRT_LO            ; X: L's
        asl a
        asl a
        adc #4
        tax
@up:    stx m0
        cpy m0
        beq @put
        dey                     ; cell Y = cell Y - 4
        dey
        dey
        dey
        lda [p2],y
        iny
        iny
        iny
        iny
        sta [p2],y
        iny
        iny
        dey
        dey
        dey
        dey
        lda [p2],y
        iny
        iny
        iny
        iny
        sta [p2],y
        dey
        dey
        dey
        dey
        dey
        dey
        bra @up
@put:   lda f:srt_pv
        sta [p2],y
        iny
        iny
        lda f:srt_pv+2
        sta [p2],y
        rts

; ---- the compare, with a fast path -------------------------------------------

; srt_fast = 1 when every item (or key, for <keysort>) is an int, 2 when
; every one is a str, else 0 (ts_lt for each compare). An int or str
; compare never fails, so the fast paths order exactly as ts_lt does.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ms_classify:
        lda #$0003              ; (bit 0: ints so far, bit 1: strs)
        sta f:srt_fast
        ldx #$0000
@l:     txa
        cmp f:srt_n
        beq @x
        phx
        jsr ms_a_item
        jsr ms_key
        pha                     ; (low word)
        lsr a
        bcs @int
        lda f:srt_fast          ; not an int
        and #$0002
        sta f:srt_fast
        beq @no                 ; neither: done
        stx p2+2                ; a str?
        pla
        sta p2
        and #$0003
        bne @nostr
        lda p2+2
        beq @nostr
        lda [p2]
        and #$00FF
        cmp #TY_STR
        beq @next
@nostr: lda #$0000
        sta f:srt_fast
        plx
        rts
@int:   pla
        lda f:srt_fast          ; an int
        and #$0001
        sta f:srt_fast
        beq @x1
@next:  plx
        inx
        bra @l
@no:    pla
@x1:    plx
@x:     rts

; Carry set when t0 < t1: by srt_fast's shortcut, else ts_lt.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ms_lt:  lda f:srt_fast
        beq @gen
        cmp #1
        bne @str
        lda t0                  ; two int cells: their order is the ints'
        cmp t1
        lda t0+2
        sbc t1+2
        bvc @v
        eor #$8000
@v:     asl a                   ; (carry = the sign: set when less)
        rts
@str:   jsr str_cmp
        cmp #1
        beq @lt
        clc
        rts
@lt:    sec
        rts
@gen:   jmp ts_lt

; For <keysort> (srt_kp set), A, X = the key of item index A, X (an int
; cell); else unchanged.
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
ms_key: pha
        lda f:srt_kp+2
        bne @key
        pla
        rts
@key:   sta p2+2
        lda f:srt_kp
        sta p2
        pla                     ; 2i + 1 -> 4i
        and #$FFFE
        asl a
        tay
        iny
        iny
        lda [p2],y
        tax
        dey
        dey
        lda [p2],y
        rts

; srt_b's cell SRT_K (then one on) = srt_a's cell A.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ms_put: jsr ms_a_item
        pha
        lda f:srt_b
        sta p1
        lda f:srt_b+2
        sta p1+2
        lda f:SRT_K
        asl a
        asl a
        adc #4
        tay
        pla
        sta [p1],y
        iny
        iny
        txa
        sta [p1],y
        lda f:SRT_K
        inc a
        sta f:SRT_K
        rts

; ---- print(*args, sep=' ', end='\n') ----------------------------------------

; t0 = the value of print's keyword A when it is a str: carry set; carry
; clear when it is not given, or None (the default). TypeError for
; anything else, in CPython's words (X = the message).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
pr_kw:  phx
        jsr kw_get
        bcc @dflt
        lda t0+2
        bne @obj
        lda t0
        cmp #C_NONE
        beq @dflt
@obj:   jsr str_t0
        bcc @bad
        plx
        sec
        rts
@bad:   plx
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jmp ts_raise
@dflt:  plx
        clc
        rts

kw_print: .word MT_FIRST+J_SEP, MT_FIRST+J_END, MT_FIRST+J_FLUSH, 0

s_bmethod: .byte "<built-in method ",0
s_of:   .byte " of ",0
s_expected: .byte " expected ",0
s_atleast: .byte "at least ",0
s_atmost: .byte "at most ",0
s_argument: .byte " argument",0
s_got:  .byte ", got ",0
e_lsindex: .byte "ValueError: ",7," is not in list",0
e_tpindex: .byte "ValueError: tuple.index(x): x not in tuple",0
e_prsep: .byte "TypeError: sep must be None or a string, not ",2,0
e_prend: .byte "TypeError: end must be None or a string, not ",2,0

; strings.s's messages and keyword lists (it runs in $FC; ts_raise and
; kw_only read $FE)
kw_split: .word MT_FIRST+J_SEP, MT_FIRST+J_MAXSPLIT, 0
e_argstr: .byte "TypeError: ",1,"() argument ",5," must be str, not ",2,0
e_rarg: .byte "TypeError: replace() argument ",5," must be str, not ",2,0
e_mustbe: .byte "TypeError: must be str, not ",2,0
e_withtype: .byte "TypeError: ",1," first arg must be str or a tuple of str, not ",2,0
e_withtuple: .byte "TypeError: tuple for ",1," must only contain str, not ",2,0
e_joiniter: .byte "TypeError: can only join an iterable",0
e_strip: .byte "TypeError: strip arg must be None or str",0
e_stripl: .byte "TypeError: lstrip arg must be None or str",0
e_stripr: .byte "TypeError: rstrip arg must be None or str",0
