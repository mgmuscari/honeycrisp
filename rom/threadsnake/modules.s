; =====================================================================
; Modules (T6a U2). A module is a TY_MODULE holding its namespace, a
; dict with __name__ in it (MO_DICT), and its name and file for its
; repr (MO_NAME, MO_FILE: kept here, so printing allocates nothing).
; A code object names its module's dict (CO_GLOBALS, stamped by
; cp_finish from cp_gd, the argument every cp_compile_l caller gives),
; so a function runs in its own module wherever it is called from.
; LOAD_GLOBAL looks in that dict, then in the builtins, which are not a
; dict but a rule on the name's index (bt_get): no program can bind one
; anywhere but in a module, and `del len` after `len = 3` is only a
; dict's delete.
; A name is looked up by its str's bytes (ht_noeq's HTN_STR): no
; __eq__ can run inside LOAD_GLOBAL.
; sys.modules (md_mods) holds every module a program can name; the
; prelude's and the driver's dicts are roots of their own (md_pre,
; md_py), never in it (#5.1d).
; =====================================================================

; ---- the builtins ---------------------------------------------------------

; Carry set and r0 = the builtin named A (a name index): builtin k is
; KW_N + k's, exception class k ex_first + k's, NotImplemented its own.
; Entry A16 I16; exit A16 I16. A clobbered.
bt_get: pha
        sec
        sbc #KW_N
        cmp #BI_N
        bcs @nbi
        asl a
        asl a
        adc #C_BUILTIN
        bra @yes
@nbi:   lda 1,s
        sec
        sbc f:ex_first
        cmp #EX_N
        bcs @nex
        asl a
        asl a
        adc #C_EXC
        bra @yes
@nex:   lda f:cn_first
        clc
        adc #DN_NOTIMPL
        cmp 1,s
        bne @no
        lda #C_NOTIMPL
@yes:   sta r0
        stz r0+2
        pla
        sec
        rts
@no:    pla
        clc
        rts

; ---- globals --------------------------------------------------------------

; t3 = the dict of the running code's module (CO_GLOBALS).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
gl_dict:
        ldy #CO_GLOBALS
        lda [vm_co],y
        sta t3
        iny
        iny
        lda [vm_co],y
        sta t3+2
        rts

; t0 = the str of the name A (nm_str's: its cache, or ROM, roots it),
; t2 = its hash.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, m0, m1, mp
; clobbered; t1, t3 kept.
gl_key: jsr nm_str
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        rts

; Carry set and r0 = the value of the key t0 (a str, hash t2) in the
; dict t3, compared by its bytes. Allocates nothing.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, m0, m1 clobbered.
gl_find:
        ldy #10                 ; (no table yet: nothing in it)
        lda [t3],y
        beq @no
        lda #HTN_STR
        sta f:ht_noeq
        jsr ht_find
        tax
        lda #$0000
        sta f:ht_noeq
        bcc @no
        txa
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
        sec
        rts
@no:    clc
        rts

; r0 = the global named A (err_name, for the message) of the running
; code's module, else the builtin; NameError when neither.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
gl_load:
        pha
        jsr gl_dict
        lda 1,s
        jsr gl_key
        jsr gl_find
        bcs @x
        lda 1,s
        jsr bt_get
        bcs @x
        ldx #ec_name & $FFFF
        jmp ts_raise_fc
@x:     pla
        rts

; ---- the global cache ---------------------------------------------------------
; LOAD_GLOBAL and STORE_GLOBAL find a name's value through a line of glc
; (defs.s) keyed by the instruction's own address: a site in a code
; object, which names both the name and the module. The line says where
; the value is, valid while gl_epoch is the line's. The epoch moves when
; a module's dict gains or loses a key or moves its entries (hash.s
; ht_mod), and when a code object is made (cp_finish: it may have a
; freed one's address, so its sites a freed one's). An entries object
; is freed only after its dict moved off it, which moved the epoch; so
; a collection needs nothing. A value written in place needs nothing
; either: the line points at it.

; X = the line of the instruction at vm_ip.
; Entry A16 I16; exit A16 I16. A clobbered.
glc_line:
        lda vm_ip
        asl a
        asl a
        asl a
        asl a
        and #(GLC_N-1)*GLC_SIZE
        tax
        .assert GLC_SIZE = 16, "glc_line's arithmetic"
        rts

; The cache goes stale: a new epoch (never 0; on wrapping, every line is
; emptied, so an old line's epoch can't come round again).
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
gl_stale:
        lda f:gl_epoch
        inc a
        bne @s
        jsr glc_flush
        lda #$0001
@s:     sta f:gl_epoch
        rts
; Every line empty (epoch 0, which gl_epoch never is), epoch 1.
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
glc_flush:
        phx
        ldx #(GLC_N-1)*GLC_SIZE
@l:     lda #$0000
        sta f:glc+4,x
        txa
        sec
        sbc #GLC_SIZE
        tax
        bpl @l
        plx
        lda #$0001
        sta f:gl_epoch
        rts

; LOAD_GLOBAL (u16 name): [] -> [the global, or the builtin]. The line
; first; else the dict, then the builtins, and the line filled.
op_load_global:
        lda vm_ip               ; (glc_line, inline: the hot path)
        asl a
        asl a
        asl a
        asl a
        and #(GLC_N-1)*GLC_SIZE
        tax
        lda vm_ip
        cmp f:glc,x
        bne @miss
        lda vm_ip+2
        cmp f:glc+2,x
        bne @miss
        lda f:gl_epoch
        cmp f:glc+4,x
        bne @miss
        lda f:glc+6,x
        sta p2
        lda f:glc+8,x
        sta p2+2
        lda [p2]                ; (vm_push_r0_3, inline)
        sta [vm_sp]
        ldy #2
        lda [p2],y
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        lda vm_ip
        adc #3
        sta vm_ip
        jmp vm_next
@miss:  ldy #1
        lda [vm_ip],y
        sta err_name
        jsr gl_dict
        lda err_name
        jsr gl_key
        jsr gl_findat           ; (p2: where its value is)
        bcs @fill
        lda err_name
        jsr bt_get
        bcc @none
        jsr glc_line            ; a builtin: in the line itself
        lda r0
        sta f:glc+10,x
        lda r0+2
        sta f:glc+12,x
        txa
        clc
        adc #glc+10 & $FFFF
        sta p2
        lda #^glc
        sta p2+2
        bra @put
@fill:  jsr glc_line
@put:   jsr glc_put
        jmp vm_push_r0_3
@none:  ldx #ec_name & $FFFF
        jmp ts_raise_fc

; Line X = (vm_ip, gl_epoch) -> p2.
; Entry A16 I16; exit A16 I16. A clobbered.
glc_put:
        lda vm_ip
        sta f:glc,x
        lda vm_ip+2
        sta f:glc+2,x
        lda f:gl_epoch
        sta f:glc+4,x
        lda p2
        sta f:glc+6,x
        lda p2+2
        sta f:glc+8,x
        rts

; gl_find, with p2 = where the value is (its entry's value cell).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, m0, m1 clobbered.
gl_findat:
        jsr gl_find
        bcc @x
        tya                     ; (gl_find's Y: the value's offset, + 2)
        dec a
        dec a
        clc
        adc p2
        sta p2
        sec
@x:     rts

; STORE_GLOBAL (u16 name): [v] -> [], into the module's dict. A line
; for a key that is there: the value written where it is. Otherwise the
; dict's insert, and the line; the value stays on the stack (a root)
; until it is in, as a new key can resize the dict (#5's verifier note).
op_store_global:
        lda vm_ip               ; (glc_line, inline)
        asl a
        asl a
        asl a
        asl a
        and #(GLC_N-1)*GLC_SIZE
        tax
        lda vm_ip
        cmp f:glc,x
        bne @miss
        lda vm_ip+2
        cmp f:glc+2,x
        bne @miss
        lda f:gl_epoch
        cmp f:glc+4,x
        bne @miss
        lda f:glc+8,x
        sta p2+2
        lda f:glc+6,x
        sta p2
        lda vm_sp               ; (vm_pop_t0, inline)
        sec
        sbc #4
        sta vm_sp
        lda [vm_sp]
        sta [p2]
        ldy #2
        lda [vm_sp],y
        sta [p2],y
        lda vm_ip               ; (vm_next3, inline)
        clc
        adc #3
        sta vm_ip
        jmp vm_next
@miss:  jsr vm_peek_t0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr gl_dict
        ldy #1
        lda [vm_ip],y
        jsr gl_key
        lda #HTN_STR
        sta f:ht_noeq
        jsr ht_add_h
        lda #$0000
        sta f:ht_noeq
        jsr gl_findat           ; (and its line: where it is now)
        bcc @x
        jsr glc_line
        jsr glc_put
@x:     jsr vm_drop
        jmp vm_next3

; DELETE_GLOBAL (u16 name): del NAME, a global: NameError unless the
; module's dict has it (a builtin is never a global: CPython's).
op_delete_global:
        jsr gl_dict
        ldy #1
        lda [vm_ip],y
        sta err_name
        jsr gl_key
        lda #HTN_STR
        sta f:ht_noeq
        jsr ht_del_h
        lda #$0000
        sta f:ht_noeq
        bcc @unb
        jmp vm_next3
@unb:   ldx #ec_name & $FFFF
        jmp ts_raise_fc

kw_globals: .word KW_N+BI_GLOBALS, 0 ; (exec's, eval's keywords: pythia.s)

; globals(): the running code's module's dict.
bi_globals:
        ldx #0
        ldy #0
        jsr bi_nargs
        jsr gl_dict
        lda t3
        sta r0
        lda t3+2
        sta r0+2
        rts

; ---- module objects -------------------------------------------------------

; p0 = a new module named by the str t1 (its file: None), t3 = its dict,
; __name__ = t1 in it. The caller roots t1 (or it is in ROM); the module
; isn't rooted on return.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
md_new: lda t1+2
        pha
        lda t1
        pha
        lda #TY_DICT
        jsr ht_new
        ldy #HT_MODNS           ; (a module's namespace: hash.s ht_mod)
        lda #$0001
        sta [p0],y
        jsr gc_hold             ; (the dict)
        lda f:nm_xname          ; dict['__name__'] = the name
        jsr gl_key
        jsr md_held
        lda 1,s
        sta t1
        lda 3,s
        sta t1+2
        jsr ht_add_h
        lda #MO_SIZE
        ldx #TY_MODULE
        jsr ts_alloc
        jsr md_held
        ldy #MO_DICT
        lda t3
        sta [p0],y
        iny
        iny
        lda t3+2
        sta [p0],y
        pla
        ldy #MO_NAME
        sta [p0],y
        pla
        iny
        iny
        sta [p0],y
        ldy #MO_FILE
        lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        jmp gc_drop
; t3 = the newest hold.
md_held:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t3
        lda f:gc_tmp-2,x
        sta t3+2
        rts

; Boot: the prelude's own dict (md_pre); then a fresh sys.modules with
; __main__ (md_newmain).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
md_boot:
        jsr glc_flush           ; (no lines; epoch 1)
        lda #$0000
        ldx #MD_END-md_mods-2
@z:     sta f:md_mods,x
        dex
        dex
        bpl @z
        lda #s_prename & $FFFF  ; (a str in ROM: <prelude>)
        sta t1
        lda #^s_prename
        sta t1+2
        jsr md_new
        lda t3
        sta f:md_pre
        lda t3+2
        sta f:md_pre+2
; A new sys.modules holding a new __main__: at boot, and for run(), whose
; program starts afresh, its imports too.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
md_newmain:
        lda #TY_DICT
        jsr ht_new
        lda p0
        sta f:md_mods
        lda p0+2
        sta f:md_mods+2
        lda f:cn_first          ; '__main__' (a str in ROM)
        clc
        adc #CN_MAIN
        jsr nm_str
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        jsr md_new
        lda t3
        sta f:md_main
        lda t3+2
        sta f:md_main+2
        jsr gc_hold             ; sys.modules['__main__'] = it (held: the
        lda p0                  ; first key makes the table)
        sta t1
        lda p0+2
        sta t1+2
        lda f:md_mods
        sta t3
        lda f:md_mods+2
        sta t3+2
        ldy #MO_NAME
        lda [p0],y
        sta t0
        iny
        iny
        lda [p0],y
        sta t0+2
        jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr ht_add_h
        jmp gc_drop
s_prename: NAMESTR 9, "<prelude>"

; cp_gd = __main__'s dict / the prelude's: the module a compile binds.
; Entry A16 I16; exit A16 I16. A clobbered.
md_use_main:
        lda f:md_main
        sta f:cp_gd
        lda f:md_main+2
        sta f:cp_gd+2
        rts
md_use_pre:
        lda f:md_pre
        sta f:cp_gd
        lda f:md_pre+2
        sta f:cp_gd+2
        rts

; ---- a module's attributes ----------------------------------------------------

; r0 = attribute err_name of the module t0 (= err_a): its dict's;
; AttributeError: module 'x' has no attribute 'y' otherwise.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
mo_getattr:
        jsr mo_dict
        lda err_name
        jsr gl_key
        jsr gl_find
        bcs @x
        lda err_a               ; (its name, for the message)
        sta p2
        lda err_a+2
        sta p2+2
        ldy #MO_NAME
        lda [p2],y
        sta err_b
        iny
        iny
        lda [p2],y
        sta err_b+2
        ldx #e_modattr & $FFFF
        jmp ts_raise
@x:     rts

; t3 = the dict of the module t0.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
mo_dict:
        ldy #MO_DICT
        lda [t0],y
        sta t3
        iny
        iny
        lda [t0],y
        sta t3+2
        rts

; m.name = v: t0 = the module, t1 = v (both rooted by the caller), name
; err_name: into its dict.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
mo_setattr:
        jsr mo_dict
        lda err_name
        jsr gl_key
        lda #HTN_STR
        sta f:ht_noeq
        jsr ht_add_h
        lda #$0000
        sta f:ht_noeq
        rts

; del m.name: t0 = the module, name err_name; CPython's words when its
; dict hasn't it.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
mo_delattr:
        jsr mo_dict
        lda err_name
        jsr gl_key
        lda #HTN_STR
        sta f:ht_noeq
        jsr ht_del_h
        lda #$0000
        sta f:ht_noeq
        bcs @x
        ldx #e_modattrd & $FFFF
        jmp ts_raise
@x:     rts

; Print the module t0 (p2): <module 'name' from 'file'>, or
; <module 'name' (built-in)> with no file.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered; t0 kept.
mo_print:
        lda t0+2
        pha
        lda t0
        pha
        ldx #s_module0 & $FFFF
        jsr ts_puts
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #MO_NAME
        jsr mo_cell
        jsr ts_print_repr
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #MO_FILE
        jsr mo_cell
        ldx #s_module2 & $FFFF
        lda t0+2
        beq @end
        ldx #s_module1 & $FFFF
        jsr ts_puts
        jsr ts_print_repr
        ldx #s_module3 & $FFFF
@end:   jsr ts_puts
        pla
        sta t0
        pla
        sta t0+2
        rts
; t0 = the cell at [p2]+Y.
mo_cell:
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        rts

s_module0: .byte "<module ",0
s_module1: .byte " from ",0
s_module2: .byte " (built-in)>",0
s_module3: .byte ">",0
e_modattr: .byte "AttributeError: module ",7," has no attribute '",1,"'",0
e_modattrd: .byte "AttributeError: 'module' object has no attribute '",1,"'",0
