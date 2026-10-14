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

; The name A as a key sought: gl_kp, gl_kn = its text, t2 = its hash
; (hash.s hs_bytes, str_hash's own loop, so a str key with its bytes is
; found), t0 = 0 (no object: HTN_STR compares by bytes). Nothing is made
; (#7, #14: U3c; U2 made the name's str here).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1, mp clobbered; t1, t3
; kept.
gl_key: asl a
        tax
        lda f:nm_ent,x          ; its text: the length, then the characters
        tax
        lda f:nm_text,x
        and #$00FF
        sta f:gl_kn
        txa
        inc a
        sta f:gl_kp
        sta p2
        lda #^nm_text
        sta f:gl_kp+2
        sta p2+2
        lda f:gl_kn
        jsr hs_bytes
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        stz t0
        stz t0+2
        rts

; t0 = the str of the name A, for a key put in (nm_str's: its cache, or
; ROM, roots it). gl_key's t1, t2, t3 and gl_kp kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
gl_keystr:
        jsr nm_str
        lda p0
        sta t0
        lda p0+2
        sta t0+2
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

; ---- the global sites (T6a U3b) ------------------------------------------------
; Each LOAD_GLOBAL and STORE_GLOBAL in a code object has a slot of its own
; in it (GS_*; cp_finish numbers them and puts the slot's offset in the
; operand), so no two sites share one (U2's 128 shared lines thrashed on
; real code, mailbox #10). A slot says where its name's value is, valid
; while gl_epoch is the slot's. The epoch moves when a module's dict
; gains or loses a key or moves its entries (hash.s ht_mod). An entries
; object is freed only after its dict moved off it, which moved the
; epoch, and a slot lives and dies with its code; so neither a
; collection nor a new code object needs anything. A value written in
; place needs nothing either: the slot points at it.

; The sites go stale: a new epoch (never 0). On wrapping, every code
; object's slots are emptied (gl_scrub), so an old slot's epoch can't
; come round again.
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
gl_stale:
        lda f:gl_epoch
        inc a
        bne @s
        jsr gl_scrub
        lda #$0001
@s:     sta f:gl_epoch
        rts

; Every code object's slots empty (epoch 0): a walk of the heap, as gc.s
; gc_rescan's. Nothing allocates, and the caller's scratch is kept.
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
gl_scrub:
        phx
        phy
        ldx #$0E                ; (t3 .. p0, and p2: kept)
@sv:    lda t3,x
        pha
        dex
        dex
        bpl @sv
        lda p2+2
        pha
        lda p2
        pha
        lda #HEAP_BANK
        sta p2+2
@bank:  stz p2
        lda #HEAP_BANK_END
        ldx p2+2
        cpx hp_ptr+2
        bne @full
        lda hp_ptr
@full:  sta t3
@obj:   lda p2
        cmp t3
        bcs @end
        lda [p2]
        and #$00FF
        cmp #TY_CODE
        bne @step
        ldy #2                  ; its slots: from CO_GSL to its end
        lda [p2],y
        sec
        sbc #GS_SIZE-1
        sta p0
        ldy #CO_GSL
        lda [p2],y
@sl:    cmp p0
        bcs @step
        tay
        lda #$0000
        sta [p2],y
        tya
        clc
        adc #GS_SIZE
        bra @sl
@step:  ldy #2
        lda [p2],y
        clc
        adc p2
        sta p2
        bra @obj
@end:   lda p2+2
        cmp hp_ptr+2
        bcs @done
        inc p2+2
        bra @bank
@done:  jsr gll_clear           ; (and the name lines)
        pla
        sta p2
        pla
        sta p2+2
        ldx #$00
@rs:    pla
        sta t3,x
        inx
        inx
        cpx #$10
        bne @rs
        ply
        plx
        rts

; LOAD_GLOBAL (u16: its slot): [] -> [the global, or the builtin]. The
; slot first; else the dict, then the builtins, and the slot filled.
op_load_global:
        ldy #1
        lda [vm_ip],y
        tay
        lda [vm_co],y           ; (GS_EPOCH)
        cmp f:gl_epoch
        bne @miss
        iny
        iny
        lda [vm_co],y           ; (GS_LOC)
        sta p2
        iny
        iny
        lda [vm_co],y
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
        .assert GS_EPOCH = 0 && GS_LOC = 2, "op_load_global's slot walk"
@miss:  jsr gs_name             ; err_name = its name
        jsr gl_dict
        jsr gll_get             ; its line: another site's find (U3c)
        bcs @have
        lda err_name
        jsr gl_key
        jsr gl_findat           ; (p2: where its value is)
        bcs @found
        lda err_name
        jsr bt_get
        bcc @none
        jsr gll_line            ; a builtin: kept in its line's cell
        lda r0
        sta f:gll+GL_CELL,x
        lda r0+2
        sta f:gll+GL_CELL+2,x
        txa
        clc
        adc #(gll & $FFFF)+GL_CELL
        sta p2
        lda #^gll
        sta p2+2
@found: jsr gll_put
@have:  lda p2+2                ; a builtin, in a line: the site keeps its
        cmp #^gll               ; own copy (GS_CELL), which no other name
        bne @fill               ; takes over
        lda [p2]
        sta r0
        ldy #2
        lda [p2],y
        sta r0+2
        jsr gs_slot
        clc
        adc #GS_CELL
        tay
        lda r0
        sta [vm_co],y
        iny
        iny
        lda r0+2
        sta [vm_co],y
        tya
        dec a
        dec a
        clc
        adc vm_co
        sta p2
        lda vm_co+2
        sta p2+2
@fill:  jsr gs_put
        lda [p2]
        sta r0
        ldy #2
        lda [p2],y
        sta r0+2
        jmp vm_push_r0_3
@none:  ldx #ec_name & $FFFF
        jmp ts_raise_fc

; ---- the name lines (U3c) -------------------------------------------------------

; X = the line of (err_name, the dict t3).
; Entry A16 I16; exit A16 I16. A clobbered.
gll_line:
        lda err_name
        eor t3
        and #GLL_N-1
        asl a
        asl a
        asl a
        asl a
        tax
        .assert GLL_SIZE = 16, "gll_line's arithmetic"
        rts

; Carry set when (err_name, t3)'s line is good: p2 = where its value is.
; Entry A16 I16; exit A16 I16. A, X clobbered.
gll_get:
        jsr gll_line
        lda f:gll+GL_NAME,x
        cmp err_name
        bne @no
        lda f:gll+GL_DICT,x
        cmp t3
        bne @no
        lda f:gll+GL_DICT+2,x
        cmp t3+2
        bne @no
        lda f:gll+GL_EPOCH,x
        cmp f:gl_epoch
        bne @no
        lda f:gll+GL_LOC,x
        sta p2
        lda f:gll+GL_LOC+2,x
        sta p2+2
        sec
        rts
@no:    clc
        rts

; Every name line empty (epoch 0, which gl_epoch never is).
; Entry A16 I16; exit A16 I16. A clobbered; X kept.
gll_clear:
        phx
        ldx #(GLL_N-1)*GLL_SIZE
@l:     lda #$0000
        sta f:gll+GL_EPOCH,x
        txa
        sec
        sbc #GLL_SIZE
        tax
        bcs @l
        plx
        rts

; The dict t0 made a module's namespace (md_new's, exec's given dict:
; pythia.s): its changes move the epoch from now on (hash.s ht_mod), and
; now, as it may have a freed module dict's address (the name lines,
; U3c). The one place HT_MODNS is written (#16; rom.rs checks).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
md_flag:
        ldy #HT_MODNS
        lda #$0001
        sta [t0],y
        jmp gl_stale

; (err_name, t3)'s line = (gl_epoch, p2).
; Entry A16 I16; exit A16 I16. A, X clobbered.
gll_put:
        jsr gll_line
        lda err_name
        sta f:gll+GL_NAME,x
        lda t3
        sta f:gll+GL_DICT,x
        lda t3+2
        sta f:gll+GL_DICT+2,x
        lda f:gl_epoch
        sta f:gll+GL_EPOCH,x
        lda p2
        sta f:gll+GL_LOC,x
        lda p2+2
        sta f:gll+GL_LOC+2,x
        rts

; A = this site's slot (its offset in vm_co); err_name = its name.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
gs_name:
        jsr gs_slot
        clc
        adc #GS_NAME
        tay
        lda [vm_co],y
        sta err_name
        rts
gs_slot:
        ldy #1
        lda [vm_ip],y
        rts

; This site's slot = (gl_epoch, p2).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
gs_put: jsr gs_slot
        tay
        lda f:gl_epoch
        sta [vm_co],y
        iny
        iny
        lda p2
        sta [vm_co],y
        iny
        iny
        lda p2+2
        sta [vm_co],y
        .assert GS_EPOCH = 0 && GS_LOC = 2, "gs_put's slot walk"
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

; STORE_GLOBAL (u16: its slot): [v] -> [], into the module's dict. A
; filled slot: the value written where it is. Otherwise the dict's
; insert, and the slot; the value stays on the stack (a root) until it
; is in, as a new key can resize the dict (#5's verifier note). (A store
; site's slot only ever points at an entry: a builtin fills a load's.)
op_store_global:
        ldy #1
        lda [vm_ip],y
        tay
        lda [vm_co],y           ; (GS_EPOCH)
        cmp f:gl_epoch
        bne @miss
        iny
        iny
        lda [vm_co],y           ; (GS_LOC)
        sta p2
        iny
        iny
        lda [vm_co],y
        sta p2+2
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
        jsr gs_name
        jsr gl_dict
        jsr gll_get             ; its line: another site's find (U3c), if
        bcc @look               ; an entry's (a builtin's: no key yet)
        lda p2+2
        cmp #^gll
        bne @put
@look:  lda err_name
        jsr gl_key
        jsr gl_findat           ; there: the value where it is
        bcc @new
        jsr gll_put
@put:   lda t1
        sta [p2]
        ldy #2
        lda t1+2
        sta [p2],y
        bra @slot
@new:   lda err_name            ; a new key: its str, made now; no slot
        jsr bt_get              ; goes stale unless it shadows a builtin
        lda #$0000              ; (ht_modnew, U3c)
        rol a
        eor #$0001
        sta f:gl_nob
        lda err_name
        jsr gl_keystr
        lda #HTN_STR
        sta f:ht_noeq
        jsr ht_add_h
        lda #$0000
        sta f:ht_noeq
        sta f:gl_nob
        jsr gl_findat           ; (and its slot: where it is now)
        bcc @x
        jsr gll_put
@slot:  jsr gs_put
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
        lda p0                  ; (a module's namespace: md_flag, the one
        sta t0                  ; place a dict becomes one, #16)
        lda p0+2
        sta t0+2
        jsr md_flag
        jsr gc_hold             ; (the dict)
        lda f:nm_xname          ; dict['__name__'] = the name
        jsr gl_key
        lda f:nm_xname
        jsr gl_keystr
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
        jsr gll_clear           ; (the name lines outlive a reset: U3c)
        lda #$0001              ; (an epoch no slot has: slots start at 0)
        sta f:gl_epoch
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
        .align 4                ; (a cell: its low bits 00)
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
        lda err_name            ; (the key, for a new one)
        jsr gl_keystr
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

; ---- open() (T6a U5) ------------------------------------------------------------

; open(path, mode='r'): prelude.s's <open>(path, mode), a tail call (its
; class is made, the first time, from prodos.s's source; the file is
; read whole by <fread>).
bi_open:
        ldx #1
        ldy #2
        jsr bi_nargs
        lda #PL_OPEN            ; (compiled the first time: gens.s)
        jsr gn_load
        lda #2                  ; r0 = (path, mode)
        jsr tp_new
        jsr gc_hold
        jsr bi_arg0
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        lda bi_argc
        cmp #2
        bcc @r
        ldy #4
        lda [bi_args],y
        tax
        ldy #6
        lda [bi_args],y
        bra @m
@r:     lda #s_moder & $FFFF    ; (a str in ROM: 'r')
        tax
        lda #^s_moder
@m:     ldy #14
        sta [p0],y
        dey
        dey
        txa
        sta [p0],y
        jsr gc_drop
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        lda f:pl_tab+PL_OPEN*4
        sta f:tc_fn
        lda f:pl_tab+PL_OPEN*4+2
        sta f:tc_fn+2
        rts
        .align 4                ; (a cell: its low bits 00)
s_moder: NAMESTR 1, "r"

; <fread>(path): the text of the file at the Python path, a str, read
; whole (prodos.s), with CPython's newlines. FileNotFoundError when it
; isn't there (no disk is the same: nothing is there), OSError for a
; read that fails or a directory, MemoryError past a str's size.
bi_fread:
        ldx #1
        ldy #1
        jsr bi_nargs
        jsr bi_arg0
        jsr str_t0
        bcs @str
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_fname & $FFFF
        jmp ts_raise_fc
@str:   lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        lda t0                  ; p1 = its characters
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        ldy #4
        lda [t0],y
        jsl pd_find_l
        bcs @found
        pha
        jsl pd_done_l
        pla
        beq @fnf                ; (not there; no disk is the same)
        cmp #$28
        beq @fnf
        cmp #PD_EMAP
        beq @map
@eio:   ldx #e_eio & $FFFF      ; (a damaged disk or a failed read)
        jmp ts_raise
@fnf:   ldx #e_fnf & $FFFF
        jmp ts_raise
@map:   lda f:pd_cp             ; (a name map past 8 KB: its folder, the
        beq @root               ; path before the component, its '/'
        dec a                   ; left off; or the root's)
        beq @root
        pha
        jsr str_new
        lda err_b
        clc
        adc #6
        sta p1
        lda err_b+2
        sta p1+2
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        pla
        jsr ts_copy
        lda p0
        sta err_b
        lda p0+2
        sta err_b+2
        bra @mr
@root:  lda #s_root & $FFFF
        sta err_b
        lda #^s_root
        sta err_b+2
@mr:    ldx #e_bigmap & $FFFF
        jmp ts_raise
@found: lda f:pd_est            ; a directory: its own error
        cmp #$000D
        bne @file
        jsl pd_done_l
        ldx #e_isdir & $FFFF
        jmp ts_raise
@file:  lda f:pd_eeof+2         ; (past a str: MemoryError)
        bne @big
        lda f:pd_eeof
        cmp #STR_MAX+1
        bcc @fits
@big:   jsl pd_done_l
        ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@fits:  jsr str_new             ; the str, then its characters
        jsr gc_hold
        lda p0
        clc
        adc #6
        sta p0
        jsl pd_read_l
        php
        jsl pd_done_l
        plp
        bcs @read
        jsr gc_drop
        brl @eio
@read:  jsr gc_drop             ; (the str: its length, newlines made LF)
        lda p0
        sec
        sbc #6
        sta p0
        sta r0
        lda p0+2
        sta r0+2
        lda f:pd_left
        ldy #4
        sta [p0],y
        rts

; <filecode>(): open()'s file class (prodos.s fl_src), compiled into the
; prelude's module as the driver's code is (TSF_DRIVER: CF_DRIVER), so
; hidden from pauses and tracebacks, as CPython's C one is (U5b, #18.2):
; the module's code, which <open> runs (exec).
bi_fcode:
        ldx #0
        ldy #0
        jsr bi_nargs
        lda #fl_src & $FFFF
        sta p1
        lda #^fl_src
        sta p1+2
        lda ts_flags
        ora #TSF_PRELUDE|TSF_DRIVER
        sta ts_flags
        jsr md_use_pre
        lda #CU_MODULE
        jsl cp_compile_l
        lda ts_flags
        and #$FFFF-TSF_PRELUDE-TSF_DRIVER
        sta ts_flags
        jmp p0_r0

        .align 4                ; (a cell: its low bits 00)
s_root: NAMESTR 1, "/"
e_fnf:  .byte "FileNotFoundError: [Errno 2] No such file or directory: ",7,0
e_eio:  .byte "OSError: [Errno 5] Input/output error",0
e_isdir: .byte "OSError: [Errno 21] Is a directory: ",7,0
e_bigmap: .byte "OSError: the name map of folder ",7," is over 8 KB",0
