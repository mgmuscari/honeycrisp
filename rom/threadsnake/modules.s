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
; KW_N + k's, exception class k ex_first + k's, NotImplemented and
; __builtins__ (md_bi, once boot has made it) their own.
; Entry A16 I16; exit A16 I16. A clobbered.
bt_get: pha
        sec
        sbc #KW_N
        cmp #BI_END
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
@nex:   lda f:nm_xname          ; __name__: 'builtins', as CPython's
        cmp 1,s                 ; __builtins__ has it (a dict exec runs
        beq @bname              ; in without one: T6a U6b, #26)
        lda f:cn_first
        clc
        adc #DN_NOTIMPL
        cmp 1,s
        bne @nbm
        lda #C_NOTIMPL
@yes:   sta r0
        stz r0+2
        pla
        sec
        rts
@nbm:   lda f:cn_first          ; __builtins__: the module
        clc
        adc #CN_BUILTINS
        cmp 1,s
        bne @no
        lda f:md_bi+2
        beq @no
        sta r0+2
        lda f:md_bi
        sta r0
        pla
        sec
        rts
@no:    pla
        clc
        rts
@bname: lda #s_builtins & $FFFF
        sta r0
        lda #^s_builtins
        sta r0+2
        pla
        sec
        rts

; r0 = the running code's module's __name__ (its dict's), or 'builtins'
; when it has none: type()'s __module__, as a class body's (T6a U6b).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
md_modname:
        jsr gl_dict
        lda f:nm_xname
        jsr gl_key
        jsr gl_find
        bcs @x
        lda #s_builtins & $FFFF
        sta r0
        lda #^s_builtins
        sta r0+2
@x:     rts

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
        .assert GLL_SIZE = 16, "gll_line's (and gll_get's) arithmetic"
        rts

; Carry set when (err_name, t3)'s line is good: p2 = where its value is.
; Entry A16 I16; exit A16 I16. A, X clobbered.
gll_get:
        lda err_name            ; (gll_line, inline: every attribute
        eor t3                  ; call's path)
        and #GLL_N-1
        asl a
        asl a
        asl a
        asl a
        tax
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
        lda f:cn_first          ; dict['__doc__'] = None, until a docstring
        clc                     ; (the compiler's, T6a U11)
        adc #CN_DOC
        pha
        jsr gl_key
        pla
        jsr gl_keystr
        jsr md_held
        lda #C_NONE
        sta t1
        stz t1+2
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
        ldy #MO_INIT            ; (its code: not running, int 0)
        lda #$0001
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
        jsr md_bimod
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
        jsr gc_drop
        lda #1                  ; sys.path: ['/'], the disk's root (U6)
        jsr ls_new
        lda p0
        sta f:md_path
        sta p1
        lda p0+2
        sta f:md_path+2
        sta p1+2
        lda #s_root & $FFFF
        sta t1
        lda #^s_root
        sta t1+2
        jmp ls_append

; __builtins__ (md_bi): the module 'builtins', its dict holding every
; builtin a program can name (bi_names' but <...>), False, None and True,
; the exception classes and NotImplemented, for dir(), vars() and its
; attributes. A lookup never reads it (bt_get's rule is the builtins'):
; a change to it changes nothing else (a deviation). Made at boot.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
md_bimod:
        lda #s_builtins & $FFFF
        sta t1
        lda #^s_builtins
        sta t1+2
        jsr md_new
        lda p0                  ; (a root from here on)
        sta f:md_bi
        lda p0+2
        sta f:md_bi+2
        lda #0                  ; the builtins
@bi:    pha                     ; (1,s: k)
        clc
        adc #KW_N
        asl a
        tax
        lda f:nm_ent,x          ; its name's first character
        tax
        lda f:nm_text+1,x
        and #$00FF
        cmp #'<'
        beq @nbi
        lda 1,s
        asl a
        asl a
        adc #C_BUILTIN
        tax
        lda 1,s
        clc
        adc #KW_N
        jsr mb_add
@nbi:   pla
        inc a
        cmp #BI_N
        bne @bi
        lda #0                  ; the exception classes
@ex:    pha
        asl a
        asl a
        adc #C_EXC
        tax
        lda 1,s
        clc
        adc f:ex_first
        jsr mb_add
        pla
        inc a
        cmp #EX_N
        bne @ex
        ldx #C_FALSE            ; False, None, True: names 0-2
        lda #0
        jsr mb_add
        ldx #C_NONE
        lda #1
        jsr mb_add
        ldx #C_TRUE
        lda #2
        jsr mb_add
        ldx #C_NOTIMPL
        lda f:cn_first
        clc
        adc #DN_NOTIMPL
; md_bi's dict[the name A] = the cell X (a value with no object: 0 above).
mb_add: phx
        pha
        jsr gl_key              ; t2: its hash
        pla
        jsr gl_keystr           ; t0: its str (rooted by nm_str's cache)
        lda f:md_bi
        sta p2
        lda f:md_bi+2
        sta p2+2
        ldy #MO_DICT
        lda [p2],y
        sta t3
        iny
        iny
        lda [p2],y
        sta t3+2
        pla
        sta t1
        stz t1+2
        jmp ht_add_h

        .align 4                ; (cells: their low bits 00)
s_prename: NAMESTR 9, "<prelude>"
s_root: NAMESTR 1, "/"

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
; Found through the name lines first (U3c's, keyed by (name, dict) and
; gl_epoch; threadsnake-graphics U1-A): the module's dict is HT_MODNS, so
; a key added or removed moves the epoch, and a value written in place is
; read where it is. A dict made a module's at a freed one's address moves
; it too (md_flag). A line holding a builtin (a LOAD_GLOBAL's, bank ^gll)
; is no attribute: the dict is asked.
mo_getattr:
        jsr mo_dict
        jsr gll_get
        bcc @find
        lda p2+2
        cmp #^gll
        bne @val
@find:  lda err_name
        jsr gl_key
        jsr gl_findat
        bcc @no
        jsr gll_put
@val:   lda [p2]
        sta r0
        ldy #2
        lda [p2],y
        sta r0+2
        rts
@no:    lda err_a               ; (its name, for the message)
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

; Carry set when the module t0's dict has the str t1 as a key, by its
; bytes (classes.s ga_rt: a name never interned, as '__file__' is until a
; program spells it; T6a U8). t0, t1 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
mo_haskey:
        jsr mo_dict
        lda t1+2
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr md_strkey
        jsr gl_find
        pla
        sta t0
        pla
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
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
        lda #$0000
        bra fl_read
; <tryread>(path): the same, but None when it isn't there (or is a
; directory); and a 0 follows its text, for the compiler (the importer's:
; prelude <import>, U6).
bi_tryread:
        lda #$0001
fl_read:
        pha                     ; (<tryread>'s?)
        ldx #1
        ldy #1
        jsr bi_nargs
        jsr fl_wdrop            ; (a dropped writer first: T7b U8b)
        jsl pd_begin_l          ; (a disk session of its own)
        jsl vt_need_l           ; (the volume table: sys.path's '/NAME's,
        bcs @vols               ; as <findsrc>'s, lead #39)
        jsr md_volsync
@vols:  lda #$0000
        sta f:fl_keep
        jsr bi_arg0
        pla
        jmp fl_one

; <findsrc>(path1, path2): the importer's two tries, a package's
; NAME/__init__.py then a module's NAME.py, in one disk session (U8b,
; reviewer #31): the motor stays on between them and the folder's name
; map is read once (prodos.s pd_mkey). (its text, 0 or 1: which), or
; None when neither is there; <tryread>'s errors.
bi_findsrc:
        ldx #2
        ldy #2
        jsr bi_nargs
        jsr fl_wdrop            ; (a dropped writer first: T7b U8b)
        jsl pd_begin_l
        jsl vt_need_l           ; (the volume table, and sys.path's '/NAME'
        bcs @vols               ; for each other online volume: T7a U4)
        jsr md_volsync
@vols:  lda #$0001              ; the first: the motor kept on if it
        sta f:fl_keep           ; isn't there
        jsr bi_arg0
        lda #$0001
        jsr fl_one
        lda r0+2
        bne @got
        lda #$0000              ; the second
        sta f:fl_keep
        ldy #4
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        lda #$0001
        jsr fl_one
        lda r0+2
        bne @got2
        rts                     ; (None)
@got2:  lda #1<<1|1
        bra @tup
@got:   lda #0<<1|1
@tup:   pha                     ; (1,s: which, an int)
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold             ; (its text)
        lda #2
        jsr tp_new
        jsr md_held
        ldy #8
        lda t3
        sta [p0],y
        ldy #10
        lda t3+2
        sta [p0],y
        ldy #12
        pla
        sta [p0],y
        ldy #14
        lda #$0000
        sta [p0],y
        jsr gc_drop
        jmp p0_r0

; sys.path's volume entries kept in step with the drives (T7a U4, #5;
; U5b, #54), in the default list (md_path): first the '/NAME's the ROM
; put there for volumes gone or renamed come out (by identity: a
; program's own entries are never touched); then each online volume not
; yet there (prodos.s vt_sync1: not the root, not an earlier unit's
; name) gets its '/NAME', unless an equal str is there already.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, t0, t1 clobbered.
md_volsync:
        lda #$0001
@d:     pha                     ; (1,s: the unit)
        jsl vt_stale_l
        bcc @dn
        lda 1,s
        asl a
        asl a
        tax
        lda f:vt_own,x
        sta t0
        lda f:vt_own+2,x
        sta t0+2
        lda #$0000
        sta f:vt_own,x
        sta f:vt_own+2,x
        jsr md_pathout
@dn:    pla
        inc a
        cmp #VT_UNITS
        bcc @d
@l:     jsl vt_sync1_l
        cmp #$FFFF
        bne @one
        rts
@one:   pha                     ; (3,s: the unit, under the offset)
        asl a
        asl a
        asl a
        asl a
        pha                     ; (1,s: its entry's offset)
        tax
        lda f:vt_ent,x
        and #$00FF
        inc a
        jsr str_new
        jsr gc_hold
        lda #'/'
        ldy #6
        M8
        sta [p0],y
        M16
        plx
        lda f:vt_ent,x
        and #$00FF
        pha                     ; (1,s: characters left)
@c:     iny
        lda f:vt_ent+1,x
        M8
        sta [p0],y
        M16
        inx
        lda 1,s
        dec a
        sta 1,s
        bne @c
        pla
        jsr md_pathhas          ; (an equal str there already: not again)
        bcs @have
        lda 1,s                 ; ours: vt_own + 4u = p0
        asl a
        asl a
        tax
        lda p0
        sta f:vt_own,x
        sta t1
        lda p0+2
        sta f:vt_own+2,x
        sta t1+2
        lda f:md_path
        sta p1
        lda f:md_path+2
        sta p1+2
        jsr ls_append
@have:  jsr gc_drop
        pla
        brl @l

; md_path's item t0 (by identity), taken out, if it is there.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
md_pathout:
        jsr md_cells            ; (p2: the first cell; X: the length)
        ldy #$0000
@f:     txa
        beq @x
        lda [p2],y
        cmp t0
        bne @nx
        iny
        iny
        lda [p2],y
        dey
        dey
        cmp t0+2
        beq @out
@nx:    iny
        iny
        iny
        iny
        dex
        bra @f
@out:   dex                     ; (X: the cells after it)
@sh:    txa
        beq @len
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
        dex
        bra @sh
@len:   ldy #4                  ; one fewer
        lda [p1],y
        dec a
        sta [p1],y
@x:     rts

; Carry set when md_path holds a str equal to p0's.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered (p0 kept).
md_pathhas:
        jsr md_cells
        lda #$0000
@i:     pha                     ; (1,s: the cell's offset)
        txa
        bne @cell
        pla
        clc
        rts
@cell:  phx
        lda 3,s
        tay
        lda [p2],y              ; (p1: the item, scratch)
        sta p1
        iny
        iny
        lda [p2],y
        sta p1+2
        lda p1                  ; a heap object (low bits 00), a str?
        and #$0003
        bne @no
        lda [p1]
        and #$00FF
        cmp #TY_STR
        bne @no
        ldy #4                  ; its length and characters against p0's
        lda [p1],y
        cmp [p0],y
        bne @no
        clc
        adc #6
        sta f:pd_left           ; (scratch: where the characters end)
        ldy #6
@ch:    tya
        cmp f:pd_left
        bcs @yes
        lda [p1],y
        eor [p0],y
        and #$00FF
        bne @no
        iny
        bra @ch
@yes:   plx
        pla
        sec
        rts
@no:    plx
        pla
        clc
        adc #4
        dex
        bra @i

; p1 = md_path; p2 = its first cell; X = its length.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
md_cells:
        lda f:md_path
        sta p1
        sta p2
        lda f:md_path+2
        sta p1+2
        sta p2+2
        lda #TY_LIST
        jsr sq_cells
        tax
        rts

; The motor off unless fl_keep (<findsrc>'s first try, when it isn't
; there).
; Entry A16 I16; exit A16 I16. A clobbered.
fl_done:
        lda f:fl_keep
        bne @x
        jsl pd_done_l
@x:     rts

; r0 = the text of the file at the str path t0, read whole, CPython's
; newlines, a 0 after it; when it isn't there (or is a directory): None
; if A (<tryread>'s), else FileNotFoundError (IsADirectory's OSError).
; OSError for a damaged disk or a map past 8 KB; MemoryError past a
; str's size. The motor off after (fl_done).
fl_one:
        pha                     ; 1,s: <tryread>'s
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
        cmp #$0000
        beq @nf0                ; (not there: fl_keep's to keep on)
        cmp #$28
        beq @nf0
        jsl pd_done_l
        pla
        cmp #PD_EMAP
        beq @map
@eio:   ldx #e_eio & $FFFF      ; (a damaged disk or a failed read)
@raise: jmp ts_raise
@nf0:   jsr fl_done
        pla
@nf:    lda 1,s                 ; not there: <tryread>'s None
        bne @none
        ldx #e_fnf & $FFFF
        bra @raise
@none:  pla
        lda #C_NONE
        sta r0
        stz r0+2
        rts
@map:   jmp fl_bigmap
@found: lda f:pd_est            ; a directory: its own error
        cmp #$000D
        bne @file
        jsr fl_done
        lda 1,s
        bne @none
        ldx #e_isdir & $FFFF
        bra @raise
@file:  lda f:pd_eeof+2         ; (past a str: MemoryError)
        bne @big
        lda f:pd_eeof
        cmp #STR_MAX
        bcc @fits
@big:   jsl pd_done_l
        ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@fits:  inc a                   ; the str (room for a 0 after), then its
        jsr str_new             ; characters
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
@read:  jsr gc_drop             ; (the str: its length, newlines made LF,
        lda f:pd_left           ; and a 0 after)
        tay
        lda #$0000
        M8
        sta [p0],y
        M16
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
        pla
        rts

; ---- os.listdir (os-listdir, 2026-10-18) ---------------------------------------

; <listdir>(path='/'): os.listdir (prodos.s bm_os binds it), the names in
; the folder at the Python path (None and '.' are '/', the disk's root, as
; CPython's current directory), a list in the folder's own order, each as
; open() and import take it: its name map's Python name (an entry the map
; doesn't list has no name there, and the map's own file isn't listed), or
; in a folder without a map its ProDOS name (the default spelling takes it
; back). FileNotFoundError when it isn't there; OSError [Errno 20] for a
; file (CPython's NotADirectoryError: as [Errno 21], the deviations doc),
; [Errno 19] with no disk in any drive (a write's), [Errno 5] for a damaged
; disk, a map past 8 KB <fread>'s. One disk session, the motor off after.
bi_listdir:
        ldx #0
        ldy #1
        jsr bi_nargs
        jsr fl_wdrop            ; (a dropped writer first: T7b U8b)
        jsl pd_begin_l
        jsl vt_need_l           ; (the volume table and sys.path's '/NAME's,
        bcs @vols               ; as <fread>'s)
        jsr md_volsync
@vols:  lda bi_argc
        beq @root
        jsr bi_arg0
        lda t0+2
        bne @str
        lda t0
        cmp #C_NONE
        beq @root
@str:   jsr str_t0              ; (p2: it)
        bcs @dot
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_fname & $FFFF
        jmp ts_raise_fc
@dot:   ldy #4                  ; '.' is the root
        lda [p2],y
        cmp #1
        bne @path
        ldy #6
        lda [p2],y
        and #$00FF
        cmp #'.'
        bne @path
@root:  lda #s_root & $FFFF
        sta t0
        lda #^s_root
        sta t0+2
@path:  lda t0                  ; err_b: the path, for the messages; p1:
        sta err_b               ; its characters
        clc
        adc #6
        sta p1
        lda t0+2
        sta err_b+2
        sta p1+2
        ldy #4
        lda [t0],y
        beq @fail               ; ('': not there, as CPython's)
        cmp #2                  ; a trailing '/' (not the root's) left off:
        bcc @find               ; 'sub/' is 'sub', as CPython's
        tay
        dey
        lda [p1],y
        and #$00FF
        cmp #'/'
        beq @trim
        iny
@trim:  tya
@find:  pha
        lda #$0001              ; (a volume's root is a folder: storage
        sta f:pw_wdir           ; type $F, key 2, as a write's folder;
        pla                     ; repl.s ts_clear_native clears it too)
        jsl pd_find_l
        php
        pha
        lda #$0000
        sta f:pw_wdir
        pla
        plp
        bcs @found
@fail:  pha
        jsl pd_done_l
        pla
        ldx #e_fnf & $FFFF
        cmp #$0000
        beq @raise
        ldx #e_nodisk & $FFFF
        cmp #$0028
        beq @raise
        cmp #PD_EMAP
        bne @eio
        jmp fl_bigmap
@eio:   ldx #e_eio & $FFFF
@raise: jmp ts_raise
@found: lda f:pd_est            ; a folder (a volume's root: $F)?
        cmp #$000D
        beq @dir
        cmp #$000F
        beq @dir
        jsl pd_done_l
        ldx #e_notdir & $FFFF
        bra @raise
@dir:   lda f:pd_ekey
        sta f:pd_dkey
        jsl pd_loadmap_l        ; (its name map: pd_mlen, 0 for none)
        bcs @list
        lda f:pd_ferr
        pha
        jsl pd_done_l
        pla
        cmp #PD_EMAP
        bne @eio
        ldx #e_bigmap & $FFFF   ; (the folder's own: the path)
        bra @raise
@list:  lda #$0000
        jsr ls_new
        jsr gc_hold             ; (the list: md_held's)
        lda f:pd_dkey
        sta f:pd_dblk
        lda #PD_DIRMAX
        sta f:pd_nblk
        lda #$0001              ; (the key block's slot 0 is its header)
        sta f:pd_ix
@blk:   lda f:pd_dblk           ; (0: the chain's end)
        bne @rd
        brl @end
@rd:    lda f:pd_nblk           ; (a chain that loops: bounded, as
        bne @rd1                ; prodos.s pd_entry's)
@bad:   jsl pd_done_l
        ldx #e_eio & $FFFF
        jmp ts_raise
@rd1:   dec a
        sta f:pd_nblk
        jsr vm_poll             ; (KILL and Ctrl-C between blocks)
        lda f:pd_dblk
        jsl pd_blk_l
        bcs @bad
@slot:  lda f:pd_ix
        cmp #13
        bcc @ent
        lda f:PD_BUF_L+2        ; the next block
        sta f:pd_dblk
        lda #$0000
        sta f:pd_ix
        bra @blk
@ent:   asl a                   ; X: the entry, 4 + 39 * slot
        asl a
        asl a
        sta f:pd_put
        asl a
        asl a
        clc
        adc f:pd_put
        sec
        sbc f:pd_ix
        clc
        adc #4
        tax
        lda f:pd_ix
        inc a
        sta f:pd_ix
        lda f:PD_BUF_L,x        ; its storage type and name's length
        and #$00FF
        cmp #$10
        bcc @slot               ; (deleted)
        and #$000F
        sta f:pd_pn
        txa                     ; p2, pd_cp: its name, in PD_BUF
        inc a
        clc
        adc #PD_BUF_L & $FFFF
        sta p2
        sta f:pd_cp
        lda #^PD_BUF_L
        sta p2+2
        lda f:pd_mlen
        bne @own
        lda #^PD_BUF_L          ; no map: the ProDOS name
        brl @mk
@own:   lda f:pd_pn             ; the map's own file isn't listed
        cmp #7
        bne @look
        ldx #$0000
        txy
@o:     lda [p2],y
        eor f:s_pynames,x
        and #$00DF
        bne @look
        inx
        iny
        cpy #7
        bne @o
        brl @slot
@look:  ldx #PD_HEAD            ; each line, "python prodos" CR: the one
@line:  txa                     ; whose ProDOS name is the entry's (case
        cmp f:pd_mlen           ; aside, as pd_entry's)
        bcc @l0
        brl @slot               ; (none: no name here)
@l0:    sta f:pd_left           ; (the line's start)
@sp:    lda f:pd_map,x          ; past the Python name and its space
        and #$00FF
        inx
        cmp #13
        beq @line
        cmp #' '
        beq @pro
        txa
        cmp f:pd_mlen
        bcc @sp
        brl @slot
@pro:   txa
        sta f:pd_ce             ; (just past the space)
        ldy #$0000
@pc:    tya
        cmp f:pd_pn
        bcs @pend
        txa
        cmp f:pd_mlen
        bcs @skip
        lda f:pd_map,x
        eor [p2],y
        and #$00DF
        bne @skip
        inx
        iny
        bra @pc
@pend:  txa                     ; the whole of it: the line's end next
        cmp f:pd_mlen
        bcs @hit
        lda f:pd_map,x
        and #$00FF
        cmp #13
        beq @hit
@skip:  txa                     ; to the next line
        cmp f:pd_mlen
        bcc @sk
        brl @slot
@sk:    lda f:pd_map,x
        and #$00FF
        inx
        cmp #13
        bne @skip
        bra @line
@hit:   lda f:pd_ce             ; the Python name: pd_left .. pd_ce - 2
        clc
        sbc f:pd_left
        sta f:pd_pn
        lda f:pd_left
        clc
        adc #pd_map & $FFFF
        sta f:pd_cp
        lda #^pd_map
@mk:    sta f:pd_ce             ; pd_cp, pd_ce: its characters (long),
        lda f:pd_pn             ; pd_pn of them
        jsr str_new
        lda f:pd_cp             ; (p2 six before them: one Y for both)
        sec
        sbc #6
        sta p2
        lda f:pd_ce
        sta p2+2
        lda f:pd_pn
        tax
        ldy #6
        M8
@cp:    cpx #$0000
        beq @cpd
        lda [p2],y
        sta [p0],y
        iny
        dex
        bra @cp
@cpd:   M16
        lda p0                  ; onto the list
        sta t1
        lda p0+2
        sta t1+2
        jsr md_held
        lda t3
        sta p1
        lda t3+2
        sta p1+2
        jsr ls_append
        brl @slot
@end:   jsl pd_done_l
        jsr md_held
        jsr gc_drop
        lda t3
        sta r0
        lda t3+2
        sta r0+2
        rts

; OSError: the name map of a folder on the path err_b (a str) is past 8 KB
; (PD_EMAP): pd_cp's component's folder, the path before it, its '/' left
; off; or the root's. Never returns.
fl_bigmap:
        lda f:pd_cp             ; (a name map past 8 KB: its folder, the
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

; ---- writing (T7b U8) ------------------------------------------------------------

; <fw>(op, ...): open()'s writing natives, for prodos.s fl_src's class
; (one file open for writing at a time, #18: pdwrite.s's handle).
; - <fw>(0, path, mode): the Python path opened, mode 1 'w' (replaced by
;   swap, or made) or 2 'a' (appended to, or made); a new file is TXT;
; - <fw>(1, s): the str s written, each '\n' as CR (ProDOS text, #2.7);
; - <fw>(2): flush (a commit); <fw>(3): close (a commit, then closed).
; Each in a disk session of its own (the motors off after). None, or the
; ProDOS error as CPython's OSError (fw_err).
bi_fw:
        ldx #1
        ldy #3
        jsr bi_nargs
        jsr bi_arg0
        jsr bi_int
        lda m0
        bne @L1486
        brl fw_open
@L1486:
        cmp #1
        beq fw_wr
        cmp #4
        bne @f5
        jmp fw_prog
@f5:    cmp #5
        bne @f6
        jmp fw_watch
@f6:    cmp #6
        bne @fc
        jmp fw_need
@fc:
        jsl pd_begin_l
        lda #$0001              ; (the writer's lookups: strict, #104)
        sta f:pd_wchk
        lda m0
        cmp #2
        bne @close
        jsl pw_flush_l
        bra @done
@close: jsl pw_close_l
@done:  php
        pha
        jsl pd_done_l
        pla
        plp
        bcc fw_none
        jmp fw_err0
fw_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts
fw_wr:  jmp fw_write

; <fw>(4): the program buffer (run()'s source, zero-terminated at
; ts_program) as a str (T7b U9, save()).
fw_prog:
        lda #ts_program & $FFFF
        sta p1
        lda #^ts_program
        sta p1+2
        ldy #$0000              ; its length
        M8
@n:     lda [p1],y
        beq @end
        iny
        bne @n
@end:   M16
        tya
        pha
        jsr str_new             ; p0 = the str
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        pla
        jsr ts_copy
        jmp p0_r0

; save(name, source=None): prelude <save>((name, source)), a tail call
; (T7b U9; source: the agent's helpers).
bi_save:
        ldx #1
        ldy #2
        jsr bi_nargs
        lda #PL_SAVE            ; (compiled the first time: gens.s)
        jsr gn_load
        lda #2                  ; r0 = (name, source)
        jsr tp_new
        jsr bi_arg0
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        lda #C_NONE
        ldx #$0000
        ldy bi_argc
        cpy #2
        bcc @s
        ldy #4
        lda [bi_args],y
        tax
        ldy #6
        lda [bi_args],y
        sta t0
        txa
        ldx t0
@s:     ldy #12
        sta [p0],y
        iny
        iny
        txa
        sta [p0],y
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        lda f:pl_tab+PL_SAVE*4
        sta f:tc_fn
        lda f:pl_tab+PL_SAVE*4+2
        sta f:tc_fn+2
        rts

; A read, while a writer is open: a collection first, and the writer
; committed if its file object is gone (U8b, #44: CPython's refcount has
; closed it by then, so the read sees what it wrote).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fl_wdrop:
        lda f:pw_hst
        beq @x
        jsr gc_collect
        jsl pw_dropped_l
@x:     rts

; <fw>(5, f): the writer's file object, held weakly (pdwrite.s pw_obj,
; U8b: a collection that finds it unreachable has it committed).
fw_watch:
        lda f:pw_hst
        beq @x
        ldy #4
        lda [bi_args],y
        sta f:pw_obj
        ldy #6
        lda [bi_args],y
        sta f:pw_obj+2
@x:     jmp fw_none

; <fw>(6, n): the next open('w') will write n bytes (save(), U12, audit
; A5): pw_need := the blocks that takes (a seedling, or a sapling and its
; index: the buffer is 64K at most), and 2 to spare (the folder's new
; block, PYNAMES's), which pw_room checks before anything is allocated.
fw_need:
        ldy #4
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsr bi_int
        lda m0+2
        bne @big
        lda m0
        clc
        adc #511
        bcs @big
        xba                     ; / 512
        lsr a
        and #$007F
        bne @d
        inc a                   ; (an empty file: its key block)
@d:     cmp #2
        bcc @s
        inc a                   ; (the index)
@s:     clc
        adc #2
        bra @set
@big:   lda #128+1+2
@set:   sta f:pw_need
        jmp fw_none

; <fw>(0, path, mode)
fw_open:
        ldy #4                  ; the path: a str
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsr str_t0
        bcs @str
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_fname & $FFFF
        jmp ts_raise_fc
@str:   lda t0
        sta err_b               ; (its repr, for the error)
        lda t0+2
        sta err_b+2
        ldy #8                  ; the mode: 1, 2
        lda [bi_args],y
        sta t0
        ldy #10
        lda [bi_args],y
        sta t0+2
        jsr bi_int
        lda m0
        sta f:pw_pmode
        lda #$0004              ; (TXT: text mode writes text)
        sta f:pw_ctyp
        lda f:pw_hst            ; a writer open: dropped? (a collection
        beq @free               ; first: U8b, #44; the commit after it)
        jsr gc_collect
        jsl pw_dropped_l
@free:
        jsl pd_begin_l
        jsl vt_need_l           ; (sys.path's '/NAME's, as a read's)
        bcs @vols
        jsr md_volsync
@vols:  lda err_b               ; p1 = its characters
        clc
        adc #6
        sta p1
        lda err_b+2
        sta p1+2
        ldy #4
        lda #$0001              ; (the writer's lookups: strict, #104)
        sta f:pd_wchk
        lda [err_b],y
        jsl pw_openpy_l
        php
        pha
        lda #$0000              ; (fw_need's count is for this open only)
        sta f:pw_need
        jsl pd_done_l
        pla
        plp
        bcs @L1608
        brl fw_none
@L1608:
        jmp fw_err

; <fw>(1, s): s's characters, '\n' made CR, through pd_index (512 at a
; time; pdwrite.s's own scratch outside pw_crpy and pw_freeold).
fw_write:
        ldy #4
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsr str_t0
        bcs @str
        lda #C_NONE             ; (the class checked it: not reached)
        sta r0
        stz r0+2
        rts
@str:   lda t0                  ; p2: the characters; m1: how many left
        clc
        adc #6
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [t0],y
        sta m1
        jsl pd_begin_l
        lda #$0001              ; (the writer's lookups: strict, #104)
        sta f:pd_wchk
@chunk: lda m1
        bne @more
        jsl pd_done_l
        jmp fw_none
@more:  ldy #$0000              ; up to 512 into pd_index
        M8
@cp:    lda [p2],y
        cmp #10
        bne @c
        lda #13
@c:     tyx
        sta f:pd_index,x
        M16
        iny
        tya
        cmp m1
        bcs @cut
        cpy #512
        M8
        bcc @cp
        M16
@cut:   tya                     ; (Y: this chunk's length)
        sta m1+2
        lda p2
        clc
        adc m1+2
        sta p2
        bcc @p
        inc p2+2
@p:     lda m1
        sec
        sbc m1+2
        sta m1
        lda #pd_index & $FFFF
        sta f:pw_src
        lda #^pd_index
        sta f:pw_src+2
        lda p2                  ; (pw_write uses p2: kept)
        pha
        lda p2+2
        pha
        lda m1+2
        jsl pw_write_l
        ply
        sty p2+2
        ply
        sty p2
        bcc @chunk
        pha
        jsl pd_done_l
        pla
        bra fw_err0

; The ProDOS error A of a write, as CPython's (the path in err_b for
; fw_err; none for fw_err0's: a write, a flush, a close).
fw_err0:
        ldx #$0000
        bra fw_e
fw_err:
        ldx #$0001
fw_e:   and #$00FF
        sta m0
        txa
        sta m0+2                ; (1: a path to name)
        ldx #$0000
@find:  lda fw_errs,x           ; code, message with a path, without
        and #$00FF
        beq @got                ; (0: the last, EIO)
        cmp m0
        beq @got
        txa
        clc
        adc #5
        tax
        bra @find
@got:   lda m0+2
        beq @nop
        lda fw_errs+1,x
        bra @r
@nop:   lda fw_errs+3,x
@r:     tax
        jmp ts_raise
fw_errs:
        .byte $46
        .word e_fnf & $FFFF, e_wnf0 & $FFFF
        .byte $44
        .word e_fnf & $FFFF, e_wnf0 & $FFFF
        .byte $4B
        .word e_isdir & $FFFF, e_eio & $FFFF
        .byte $4E
        .word e_perm & $FFFF, e_perm0 & $FFFF
        .byte $2B
        .word e_rofs & $FFFF, e_rofs0 & $FFFF
        .byte $48
        .word e_nospc & $FFFF, e_nospc & $FFFF
        .byte $49
        .word e_nospc & $FFFF, e_nospc & $FFFF
        .byte $40
        .word e_inval & $FFFF, e_inval0 & $FFFF
        .byte $45
        .word e_wvol & $FFFF, e_wvol & $FFFF
        .byte $2E
        .word e_swap & $FFFF, e_swap & $FFFF
        .byte $50
        .word e_onew & $FFFF, e_onew & $FFFF
        .byte $43
        .word e_wclosed & $FFFF, e_wclosed & $FFFF
        .byte $28                       ; (no disk in any drive: ENODEV)
        .word e_nodisk & $FFFF, e_nodisk0 & $FFFF
        .byte 0
        .word e_eio & $FFFF, e_eio & $FFFF
e_wnf0: .byte "FileNotFoundError: [Errno 2] No such file or directory",0
e_perm: .byte "OSError: [Errno 13] Permission denied: ",7,0
e_perm0: .byte "OSError: [Errno 13] Permission denied",0
e_rofs: .byte "OSError: [Errno 30] Read-only file system: ",7,0
e_rofs0: .byte "OSError: [Errno 30] Read-only file system",0
e_nospc: .byte "OSError: [Errno 28] No space left on device",0
e_inval: .byte "OSError: [Errno 22] Invalid argument: ",7,0
e_inval0: .byte "OSError: [Errno 22] Invalid argument",0
e_wvol: .byte "OSError: a write's '/NAME' names a volume and a folder, or a volume no drive holds now",0
e_swap: .byte "OSError: the disk was changed while a file was open for writing",0
e_onew: .byte "OSError: only one file may be open for writing",0
e_wclosed: .byte "ValueError: I/O operation on closed file.",0
e_nodisk: .byte "OSError: [Errno 19] no disk in drive: ",7,0
e_nodisk0: .byte "OSError: [Errno 19] no disk in drive",0

e_fnf:  .byte "FileNotFoundError: [Errno 2] No such file or directory: ",7,0
e_eio:  .byte "OSError: [Errno 5] Input/output error",0
e_isdir: .byte "OSError: [Errno 21] Is a directory: ",7,0
e_notdir: .byte "OSError: [Errno 20] Not a directory: ",7,0
e_bigmap: .byte "OSError: the name map of folder ",7," is over 8 KB",0

; ---- import (T6a U6) ------------------------------------------------------------
; `import a.b`, `from m import x, y` and `from m import *` compile to calls
; of <imp>(name, fromlist, mode) (and <impstar>(module)): compiler.s
; cp_import. A module already in sys.modules, and done, is answered here;
; anything else is the prelude's <import> (prodos.s gl_import), a tail
; call: Python, which finds the source on the disk (<tryread>), makes the
; module (<newmod>, into sys.modules before its code runs), compiles its
; source into it (<compmod>) and runs it (exec), as CPython's importlib.

; <imp>(name, fromlist, mode): mode 0, the top module of 'a.b.c'; 1, the
; module named; 2, a tuple of fromlist's names' values.
bi_imp: ldx #3
        ldy #3
        jsr bi_nargs
        jsr im_check            ; (a cache's code can call it: #53, #93.2)
        jsr bi_arg0             ; sys.modules[name], if done
        jsr md_found
        bcs @mode
        brl @slow
@mode:  ldy #8                  ; its mode
        lda [bi_args],y
        lsr a
        bne @m12
        brl @top
@m12:   dec a
        bne @m23
        brl @x                  ; (1: the module itself)
@m23:   cmp #2
        bne @m2
        lda p0+2                ; 3 (`from m import *`): the module, unless
        pha                     ; it is a package, whose __all__ may name
        lda p0                  ; submodules to import first (the slow
        pha                     ; way: _handle_fromlist, U7b)
        sta t0
        lda p0+2
        sta t0+2
        jsr mo_dict
        lda #s_path & $FFFF
        sta t0
        lda #^s_path
        sta t0+2
        jsr md_strkey
        jsr gl_find
        pla
        sta p0
        pla
        sta p0+2
        bcs @pkg
        brl @x
@pkg:   brl @slow
@m2:
        lda p0                  ; 2: every name's value, or the slow way
        sta t0
        lda p0+2
        sta t0+2
        jsr mo_dict             ; (its dict, held; then the tuple)
        lda t3
        sta p0
        lda t3+2
        sta p0+2
        jsr gc_hold
        jsr im_list
        ldy #4
        lda [p1],y              ; (how many)
        jsr tp_new
        jsr gc_hold
        ldx #$0000
@n:     phx                     ; (1,s: the next)
        jsr im_list
        lda 1,s
        ldy #4
        cmp [p1],y
        bcs @done
        asl a
        asl a
        adc #8
        tay
        lda [p1],y              ; its name, a str
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        jsr md_held2            ; (t3: the module's dict)
        jsr md_strkey
        jsr gl_find
        bcc @miss
        jsr md_held             ; (t3: the tuple) its value
        lda 1,s
        asl a
        asl a
        adc #8
        tay
        lda r0
        sta [t3],y
        iny
        iny
        lda r0+2
        sta [t3],y
        plx
        inx
        bra @n
@miss:  plx                     ; (a name it lacks: the slow way)
        jsr gc_drop
        jsr gc_drop
        bra @slow
@done:  plx
        jsr md_held
        lda t3
        sta r0
        lda t3+2
        sta r0+2
        jsr gc_drop
        jmp gc_drop
@top:   ldy #4                  ; 0: the top module, the name's first part
        lda [t0],y              ; (dotted: the slow way)
        tax
        ldy #6
        M8
@dot:   cpx #$0000
        beq @nodot
        lda [t0],y
        cmp #'.'
        beq @dotted
        iny
        dex
        bra @dot
@dotted:
        M16
        bra @slow
@nodot: M16
@x:     lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts
@slow:  lda #PL_IMPORT          ; the prelude's <import>((name, fromlist,
        jsr gn_load             ; mode)): a tail call
        lda #3
        jsr tp_new
        ldx #$0000
@c:     txa
        tay
        lda [bi_args],y
        pha
        txa
        clc
        adc #8
        tay
        pla
        sta [p0],y
        inx
        inx
        cpx #12
        bne @c
        jsr p0_r0
        lda f:pl_tab+PL_IMPORT*4
        sta f:tc_fn
        lda f:pl_tab+PL_IMPORT*4+2
        sta f:tc_fn+2
        rts

; <imp>'s arguments as the compiler gives them, else TypeError (T7b
; U10b-1, #93.2: a cache's code can call it with anything): the name a
; str (md_found reads its bytes), the fromlist None or a tuple of strs (the
; names mode 2 reads), the mode an int 0-3.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p1, p2 clobbered.
im_check:
        jsr bi_arg0
        jsr ts_type
        cmp #TY_STR
        bne @bad
        ldy #10                 ; the mode
        lda [bi_args],y
        bne @bad
        ldy #8
        lda [bi_args],y
        lsr a
        bcc @bad
        cmp #4
        bcs @bad
        jsr im_list             ; the fromlist
        lda p1
        sta t0
        lda p1+2
        sta t0+2
        bne @tup
        lda t0
        cmp #C_NONE
        beq @x
        bra @bad
@tup:   jsr ts_type
        cmp #TY_TUPLE
        bne @bad
        ldy #4
        lda [p1],y
        asl a
        asl a
        clc
        adc #8
        sta t0                  ; (past the last item)
        ldy #8
@i:     cpy t0
        bcs @x
        phy
        lda t0
        pha
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        jsr ts_type
        tax
        pla
        sta t0
        ply
        cpx #TY_STR
        bne @bad
        iny
        iny
        iny
        iny
        bra @i
@x:     rts
@bad:   ldx #e_imparg & $FFFF
        jmp ts_raise
e_imparg: .byte "TypeError: <imp>() takes a name, a tuple of names or None, and a mode 0-3",0
e_impstar: .byte "TypeError: <impstar>() takes a module",0

; p1 = <imp>'s fromlist (its second argument).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
im_list:
        ldy #4
        lda [bi_args],y
        sta p1
        ldy #6
        lda [bi_args],y
        sta p1+2
        rts

; Carry set and p0 = sys.modules[t0] (a str), when it is there and its
; code has run (MO_INIT 0).
; Entry A16 I16; exit A16 I16. A, X, Y, t2, t3, p1, p2, m0, m1, mp, r0
; clobbered; t0 kept.
md_found:
        lda f:md_mods
        sta t3
        lda f:md_mods+2
        sta t3+2
        jsr md_strkey
        jsr gl_find
        bcc @no
        lda r0                  ; a module, done?
        sta p0
        lda r0+2
        sta p0+2
        beq @no
        lda r0
        and #$0003
        bne @no
        lda [p0]
        and #$00FF
        cmp #TY_MODULE
        bne @no
        ldy #MO_INIT
        lda [p0],y
        cmp #$0001
        bne @no
        sec
        rts
@no:    clc
        rts

; The str t0 as the key sought (gl_find's HTN_STR): gl_kp, gl_kn = its
; characters, t2 = its hash. t0 kept (the same object is found first).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1, mp clobbered.
md_strkey:
        lda t0
        clc
        adc #6
        sta f:gl_kp
        sta p2
        lda t0+2
        sta f:gl_kp+2
        sta p2+2
        ldy #4
        lda [t0],y
        sta f:gl_kn
        jsr hs_bytes
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        rts

; t3 = the hold under the newest.
md_held2:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-8,x
        sta t3
        lda f:gc_tmp-6,x
        sta t3+2
        rts

; <impstar>(module): `from m import *` into the caller's module: the names
; m's __all__ lists, else every name not starting with '_'.
bi_impstar:
        ldx #1
        ldy #1
        jsr bi_nargs
        jsr bi_arg0
        jsr ts_type             ; (a module: a cache's code can call it with
        cmp #TY_MODULE          ; anything, #93.2; mo_dict reads its +8)
        beq @mod
        ldx #e_impstar & $FFFF
        jmp ts_raise
@mod:   jsr mo_dict             ; t3: its dict, held
        lda t3
        sta p0
        lda t3+2
        sta p0+2
        jsr gc_hold
        lda #s_all & $FFFF      ; __all__?
        sta f:gl_kp
        sta p2
        lda #^s_all
        sta f:gl_kp+2
        sta p2+2
        lda #7
        sta f:gl_kn
        jsr hs_bytes
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        stz t0
        stz t0+2
        jsr gl_find
        bcs @all
        lda #$0000              ; no: every entry whose key doesn't start
@e:     pha                     ; with '_' (1,s: the next entry)
        jsr md_held
        ldy #6
        lda 1,s
        cmp [t3],y
        bcs @end
        ldy #12                 ; (the entries)
        lda [t3],y
        sta p2
        ldy #14
        lda [t3],y
        sta p2+2
        lda 1,s
        jsr ent_off
        clc
        adc #4
        tay
        lda [p2],y              ; its key
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        beq @skip               ; (deleted)
        iny
        iny
        lda [p2],y              ; its value
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        jsr str_t0
        bcc @skip
        ldy #6                  ; (p2: the key) '_'?
        lda [p2],y
        and #$00FF
        cmp #'_'
        beq @skip
        jsr is_put
@skip:  pla
        inc a
        bra @e
@end:   pla
        brl @x
@all:   lda r0                  ; __all__, read by index as 3.13 does
        sta p0                  ; (#24): a list or tuple; a str, each
        lda r0+2                ; character a name; an empty range; any
        sta p0+2                ; other a TypeError (an instance with a
        jsr gc_hold             ; __getitem__ too: a deviation)
        lda r0+2
        beq @noidx              ; (an int, None, a bool)
        lda r0
        bit #$0003
        bne @noidx
        lda [r0]
        and #$00FF
        cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        beq @seq
        cmp #TY_STR
        bne @nstr
        brl @str
@nstr:  cmp #TY_DICT
        beq @dict
        cmp #TY_RANGE
        bne @noidx
        lda r0                  ; a range: its items are ints
        sta p2
        lda r0+2
        sta p2+2
        jsr rg_len
        lda m0
        ora m0+2
        beq @aend0
        ldy #4                  ; (its first)
        lda [p2],y
        sta t0
        ldy #6
        lda [p2],y
        sta t0+2
        brl @item
@aend0: jsr gc_drop
        brl @x
@noidx: jsr md_held
        lda t3
        sta err_a
        lda t3+2
        sta err_a+2
        ldx #e_allidx & $FFFF
        jmp ts_raise
@dict:  ldx #e_alldict & $FFFF
        jmp ts_raise
@seq:   lda #$0000
@a:     pha                     ; (1,s: the next)
        jsr md_held             ; (t3: __all__)
        jsr sq_cells_t3         ; p2: its cells, A: how many
        cmp 1,s
        beq @aend
        bcc @aend
        lda 1,s
        asl a
        asl a
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        jsr str_t0
        bcs @aname
        brl @item               ; (CPython's TypeError)
@aname: jsr md_held2            ; (t3: the module's dict)
        jsr md_strkey
        jsr gl_find
        bcs @have
        brl @nope
@have:  lda r0
        sta t1
        lda r0+2
        sta t1+2
        jsr is_put
@anext: pla
        inc a
        bra @a
@aend:  pla
        jsr gc_drop
@x:     jsr gc_drop
        lda #C_NONE
        sta r0
        stz r0+2
        rts
@str:   jsr md_held             ; a str: a tuple of its characters, each a
        ldy #4                  ; str, read as one (it takes the str's
        lda [t3],y              ; hold)
        pha                     ; (1,s: how many)
        jsr tp_new
        lda 1,s
        asl a
        asl a
        clc
        adc #8
        tay
@tz:    cpy #8                  ; (None in each, before anything allocates)
        beq @th
        dey
        dey
        lda #$0000
        sta [p0],y
        dey
        dey
        lda #C_NONE
        sta [p0],y
        bra @tz
@th:    jsr gc_hold
        lda #$0000
@tc:    cmp 1,s
        bcs @tdone
        pha                     ; (1,s: which; 3,s: how many)
        jsr md_held2            ; (t3: the str)
        lda 1,s
        clc
        adc #6
        tay
        lda [t3],y
        jsr str_char
        jsr md_held             ; (t3: the tuple)
        lda 1,s
        asl a
        asl a
        clc
        adc #8
        tay
        lda r0
        sta [t3],y
        iny
        iny
        lda r0+2
        sta [t3],y
        pla
        inc a
        bra @tc
@tdone: pla
        jsr md_held             ; the tuple in the str's hold
        lda f:gc_tmpn
        tax
        lda t3
        sta f:gc_tmp-8,x
        lda t3+2
        sta f:gc_tmp-6,x
        jsr gc_drop
        brl @seq
@item:  lda t0                  ; an item that isn't a str: TypeError:
        sta err_a               ; Item in m.__all__ must be str, not int
        lda t0+2
        sta err_a+2
        jsr bi_arg0             ; (the module's name)
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #MO_NAME
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        lda t0
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        ldy #4
        lda [t0],y
        jsr ts_intern
        sta err_name
        ldx #e_allitem & $FFFF
        jmp ts_raise
@nope:  lda t0                  ; AttributeError: module 'm' has no
        clc                     ; attribute 'y' (3.13's words)
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        ldy #4
        lda [t0],y
        jsr ts_intern
        sta err_name
        jsr bi_arg0
        lda t0
        sta p2
        lda t0+2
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

; The caller's module's dict[t0] = t1 (a str key): <impstar>'s.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
is_put: jsr gl_dict             ; (the caller's code's: bi_impstar is
        lda t1+2                ; called from it)
        pha
        lda t1
        pha
        jsr md_strkey
        pla
        sta t1
        pla
        sta t1+2
; t3[t0] = t1, t0 a str (md_strkey's key: by its bytes, HTN_STR).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
md_putstr:
        lda #HTN_STR
        sta f:ht_noeq
        jsr ht_add_h
        lda #$0000
        sta f:ht_noeq
        rts

; p2 = the cells of the list or tuple t3, A = how many.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
sq_cells_t3:
        lda [t3]
        and #$00FF
        cmp #TY_LIST
        bne @tup
        ldy #8
        lda [t3],y
        sta p2
        ldy #10
        lda [t3],y
        sta p2+2
        lda p2+2
        beq @empty
        lda p2
        clc
        adc #4
        sta p2
        ldy #4
        lda [t3],y
        rts
@empty: lda #$0000
        rts
@tup:   lda t3
        clc
        adc #8
        sta p2
        lda t3+2
        sta p2+2
        ldy #4
        lda [t3],y
        rts

; <sysmods>(), <syspath>(): sys.modules, sys.path.
bi_sysmods:
        lda f:md_mods
        sta r0
        lda f:md_mods+2
        sta r0+2
        rts
bi_syspath:
        lda f:md_path
        sta r0
        lda f:md_path+2
        sta r0+2
        rts

; <newmod>(name, file, pkg): a new module, into sys.modules, its code not
; yet run (MO_INIT 1): __name__, __file__.
bi_newmod:
        ldx #3
        ldy #3
        jsr bi_nargs
        jsr bi_arg0             ; (its name: an argument, rooted)
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr md_new              ; p0: the module, t3 its dict
        jsr gc_hold
        ldy #4                  ; its file
        lda [bi_args],y
        sta t1
        ldy #6
        lda [bi_args],y
        sta t1+2
        ldy #MO_FILE
        lda t1
        sta [p0],y
        iny
        iny
        lda t1+2
        sta [p0],y
        ldy #MO_INIT
        lda #$0003
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        lda t1+2                ; dict['__file__'] = file (a built-in has
        bne @file               ; none: U8)
        lda t1
        cmp #C_NONE
        beq @nfile
@file:  lda #s_file & $FFFF
        sta t0
        lda #^s_file
        sta t0+2
        jsr md_strkey
        jsr md_putstr
@nfile:
        ldy #10                 ; a package: dict['__path__'] = [pkg] (U7)
        lda [bi_args],y
        beq @npkg
        lda #1
        jsr ls_new
        jsr gc_hold             ; (the list)
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        ldy #8
        lda [bi_args],y
        sta t1
        ldy #10
        lda [bi_args],y
        sta t1+2
        jsr ls_append
        jsr md_held2            ; (the module)
        lda t3
        sta t0
        lda t3+2
        sta t0+2
        jsr mo_dict
        jsr md_held             ; (the list: its value)
        lda t3
        sta t1
        lda t3+2
        sta t1+2
        jsr mo_dict             ; (t3: the module's dict again)
        lda #s_path & $FFFF
        sta t0
        lda #^s_path
        sta t0+2
        jsr md_strkey
        jsr md_putstr
        jsr gc_drop
@npkg:
        lda f:md_mods           ; sys.modules[name] = it
        sta t3
        lda f:md_mods+2
        sta t3+2
        jsr md_held
        lda t3
        sta t1
        lda t3+2
        sta t1+2
        lda f:md_mods
        sta t3
        lda f:md_mods+2
        sta t3+2
        jsr bi_arg0
        jsr md_strkey
        jsr md_putstr
        jsr md_held
        lda t3
        sta r0
        lda t3+2
        sta r0+2
        jmp gc_drop

; <compmod>(src, module): the code of src (a str with a 0 after it:
; <tryread>'s) compiled into the module's dict.
bi_compmod:
        ldx #2
        ldy #2
        jsr bi_nargs
        ldy #4                  ; the module's dict: the compile's
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsr mo_dict
        lda t3
        sta f:cp_gd
        lda t3+2
        sta f:cp_gd+2
        jsr bi_arg0             ; its source
        lda t0
        lsr a
        bcs @bi
        lda t0
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        lda #CU_MODULE
        jsl cp_compile_l
        jmp p0_r0
@bi:    cmp #3                  ; (iigs: from now on, vm_poll reads the
        bne @bin                ; mouse, T6b U5)
        lda f:ig_mon
        ora #IGM_MOUSE
        sta f:ig_mon
        jsl cl_reset_l          ; (and no clip: a new run imports it afresh)
        lda #3
@bin:   asl a                   ; a built-in's: its number (<bisrc>), its
        tax                     ; source in $FF compiled as the driver's
        lda f:bm_tab,x          ; is (its <names> names, its frames
        sta p1                  ; hidden, as CPython's C modules have
        lda #^bm_tab            ; none: U8)
        sta p1+2
        lda ts_flags
        ora #TSF_PRELUDE|TSF_DRIVER
        sta ts_flags
        lda #CU_MODULE
        jsl cp_compile_l
        lda ts_flags
        and #$FFFF-TSF_PRELUDE-TSF_DRIVER
        sta ts_flags
        jmp p0_r0

; <bisrc>(name): the number of the built-in module named name (prodos.s
; bm_names: 0 sys, 1 math, 3 iigs and 4 os, which the importer takes
; before sys.path; 2 string, after it), or None (U8, T6b U1).
bi_bisrc:
        ldx #1
        ldy #1
        jsr bi_nargs
        jsr bi_arg0
        jsr str_t0              ; (p2: it)
        bcc @none
        stz m1                  ; m1: which
        ldx #$0000
@n:     lda f:bm_names,x        ; its length (0: no more)
        and #$00FF
        beq @none
        sta m0
        ldy #4
        lda [p2],y
        cmp m0
        bne @next
        phx
        ldy #6
@c:     inx
        lda f:bm_names,x
        eor [p2],y
        and #$00FF
        bne @ne
        iny
        dec m0
        bne @c
        plx
        lda m1                  ; (an int)
        asl a
        ora #$0001
        sta r0
        stz r0+2
        rts
@ne:    plx
        lda f:bm_names,x
        and #$00FF
        sta m0
@next:  txa                     ; (past it)
        sec
        adc m0
        tax
        inc m1
        bra @n
@none:  lda #C_NONE
        sta r0
        stz r0+2
        rts

; <modready>(m): its code has run. <initing>(m): has it not?
bi_modready:
        jsr bi_arg0
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #MO_INIT
        lda #$0001
        sta [p2],y
        lda #C_NONE
        sta r0
        stz r0+2
        rts
bi_initing:
        jsr bi_arg0
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #MO_INIT
        lda [p2],y
        ldx #C_TRUE
        cmp #$0003
        beq @r
        ldx #C_FALSE
@r:     stx r0
        stz r0+2
        rts

        .align 4                ; (cells: their low bits 00)
s_file: NAMESTR 8, "__file__"
s_path: NAMESTR 8, "__path__"
s_all:  .byte "__all__"
        .align 4                ; (a cell: its low bits 00)
s_builtins: NAMESTR 8, "builtins"
e_allidx: .byte "TypeError: '",2,"' object does not support indexing",0
e_alldict: .byte "TypeError: dict is not a sequence",0
e_allitem: .byte "TypeError: Item in ",1,".__all__ must be str, not ",2,0

; ---- the iigs module's natives, $FE's part (T6b) --------------------------

; Text on, as at boot: iigs.s's ig_text, text()'s own (one definition,
; mailbox #30: newvideo's SHR bit off, TXTSET, MIXCLR, PAGE1, LORES).
; The REPL's traceback, ts_init and a session's end call it (mailbox #3,
; Seam 3); never ts_raise or the unwind, so a caught error, or an agent's
; EXEC that raises, leaves the picture up.
; Entry A16 I16; exit A16 I16. A clobbered.
ig_textmode:
        jsl ig_text_l
        rts

; The natives' routines are iigs.s's ($FF), argument checks and all
; (mailbox #18), their messages too (ef_*, U3b): $FE keeps each one's
; dispatch entry, a THUNK, and shr's keyword list (kw_only reads $FE).
        THUNK bi_text, igb_text_l
        THUNK bi_shr, igb_shr_l
        THUNK bi_palette, igb_palette_l
        THUNK bi_scb, igb_scb_l
        THUNK bi_clear, igb_clear_l
        THUNK bi_plot, igb_plot_l
        THUNK bi_pixel, igb_pixel_l
        THUNK bi_line, igb_line_l
        THUNK bi_rect, igb_rect_l
        THUNK bi_fill, igb_fill_l
        THUNK bi_hgr, igb_hgr_l
        THUNK bi_hplot, igb_hplot_l
        THUNK bi_hline, igb_hline_l
        THUNK bi_mouse, igb_mouse_l
        THUNK bi_tone, igb_tone_l
        THUNK bi_note, igb_note_l
        THUNK bi_instr, igb_instr_l
        THUNK bi_wavetab, igb_wavetab_l
        THUNK bi_stop, igb_stop_l
        THUNK bi_play, igb_play_l
        THUNK bi_playing, igb_playing_l
        THUNK bi_vbl, igb_vbl_l
        THUNK bi_ticks, igb_ticks_l
        THUNK bi_blit, bl_blit_l        ; (blit.s, graphics U5)
        THUNK bi_copy, sc_copy_l        ; (blit.s, graphics U6)
        THUNK bi_sprite, sp_sprite_l    ; (sprite.s, graphics U8)
        THUNK bi_draw, sp_draw_l
        THUNK bi_show3200, s3_show_l    ; (show3200.s, graphics U9)
        THUNK bi_text_at, tx_text_l     ; (text.s)
        THUNK bi_font, tx_font_l
        THUNK bi_grab, gb_grab_l
        THUNK bi_events, ev_events_l    ; (events.s)
        THUNK bi_wait, ev_wait_l        ; (input.s)
        THUNK bi_clip, cl_clip_l        ; (iigs.clip: text.s)
        THUNK bi_serial, sr_serial_l    ; (iigs.serial: serial.s)
        THUNK bi_iikey, il_key_l         ; (iigs.key: input.s)
        THUNK bi_hex, nf_hex_l          ; (numfmt.s, graphics U0)
        THUNK bi_bin, nf_bin_l
        THUNK bi_oct, nf_oct_l
        THUNK bi_bytearray, ba_new_l    ; (bytearray.s, graphics U2)
        THUNK bi_getline, il_getline_l  ; (input()'s: input.s)
        THUNK bam_append, ba_append_l   ; (its methods: U3)
        THUNK bam_extend, ba_extend_l
        THUNK bam_pop, ba_pop_l
        THUNK bam_clear, ba_clear_l
        THUNK bam_copy, ba_copy_l
ig_kwplay: .word MT_FIRST+J_V, MT_FIRST+J_LOOP, 0
ig_kwnote: .word MT_FIRST+J_FRAMES, 0
ig_kwstop: .word MT_FIRST+J_V, 0     ; stop's and playing's (#79)
ig_kwinstr: .word MT_FIRST+J_WAVE, MT_FIRST+J_VOL, 0
ig_kwshr: .word MT_FIRST+J_MODE, MT_FIRST+J_CLEAR, 0
ig_kwnone: .word 0
ig_kwblit: .word MT_FIRST+J_KEY, 0  ; (blit's: graphics U5)
ig_kwsprite: .word MT_FIRST+J_KEY, MT_FIRST+J_MASK, 0 ; (sprite's: graphics U8)
ig_kwtext: .word MT_FIRST+J_FG, MT_FIRST+J_BG, MT_FIRST+J_FONT, 0 ; (text_at's: text.s)
ig_kwrect: .word MT_FIRST+J_XOR, 0  ; (rect's xor=: xr_args, below)

; ---- iigs.clip's drawing in bank $FE (here for $FD's and $FF's room; the
; clip's state and the rest of its code: text.s) ---------------------------
        LONG cl_blit_l, cl_blit
        LONG cl_spfit_l, cl_spfit
        LONG xr_rect_l, xr_rect
        LONG xr_args_l, xr_args

; blit's (blit.s bl_core): the bitmap at (x, y)
; clipped to the clip (iigs.clip: the screen unless one is set; its byte
; columns in bl_sh's mode, the edges it cuts kept by blit.s bl_sv and
; bl_fx, cl_bset): bl_cols, bl_rows, bl_src (from p1, the data) and
; bl_dst; carry set when nothing shows.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, mp clobbered.
cl_blit:
        bra @go
@nn:    sec                     ; (nothing: in reach of the branches below)
        rts
@go:    lda f:bl_sh             ; bx = x >> shift (signed)
        tax
        lda f:ig_v
@sx:    cmp #$8000
        ror a
        dex
        bne @sx
        sta m0                  ; m0 = bx
        lda f:bl_sh             ; X: the mode's place in the clip's, + 2
        asl a
        tax
        lda m0
        clc                     ; c1 = min(bx + bw, the clip's past-last)
        adc f:bl_bw
        bvs @r160               ; (past 32767: past the edge)
        bmi @nn                 ; (still left of 0)
        cmp f:cl_b1-2,x
        bcc @c1
@r160:  lda f:cl_b1-2,x
@c1:    sta m0+2                ; m0+2 = c1
        lda m0                  ; c0 = max(bx, the clip's first)
        bmi @b0
        cmp f:cl_b0-2,x
        bcs @c0
@b0:    lda f:cl_b0-2,x
@c0:    cmp m0+2
        bcs @nn                 ; (c0 >= c1, or bx past the right)
        sta mp                  ; mp = c0
        lda m0+2
        sec
        sbc mp
        sta f:bl_cols
        lda mp                  ; the source's column: c0 - bx
        sec
        sbc m0
        clc
        adc p1
        sta f:bl_src
        lda p1+2
        sta f:bl_src+2
        lda f:ig_v+2            ; rows: r0 = max(y, top), r1 = min(y + h,
        bmi @y0                 ; bottom + 1), the clip's
        cmp f:cl_y0
        bcs @r0
@y0:    lda f:cl_y0
@r0:    sta mp+2                ; mp+2 = r0
        lda f:ig_v+2
        clc
        adc f:ig_v+6
        bvs @r200
        bmi @none               ; (y + h <= 0)
        cmp f:cl_ye
        bcc @rr
@r200:  lda f:cl_ye
@rr:    sec
        sbc mp+2
        beq @none
        bmi @none
        sta f:bl_rows
        lda mp+2                ; source rows skipped: r0 - y, times bw
        sec
        sbc f:ig_v+2
        beq @dst
        tax                     ; (r0 - y) * bw
        lda mp
        pha
        lda mp+2
        pha
        lda f:bl_bw
        jsr cl_mul
        lda mp
        tax
        pla
        sta mp+2
        pla
        sta mp
        txa
        clc
        adc f:bl_src
        sta f:bl_src
@dst:   lda mp+2                ; dst = $E1:2000 + r0 * 160 + c0
        asl a                   ; (r0 * 160 = r0 * 128 + r0 * 32)
        asl a
        asl a
        asl a
        asl a
        sta m0
        asl a
        asl a
        clc
        adc m0
        adc mp
        clc
        adc #(CL_E1 + $2000) & $FFFF
        sta f:bl_dst
        lda #^CL_E1
        sta f:bl_dst+2
        lda mp                  ; the clip's edges in these columns
        jsl cl_bset_l
        clc
        rts
@none:  sec
        rts

; mp = A * X (16 x 16 bits, unsigned; blit.s bl_mul's, for cl_blit).
; Entry A16 I16; exit A16 I16. A, X, m0 clobbered.
cl_mul: sta m0
        stz m0+2
        stz mp
        stz mp+2
        txa
@l:     beq @x
        lsr a
        tax
        bcc @n
        lda mp
        clc
        adc m0
        sta mp
        lda mp+2
        adc m0+2
        sta mp+2
@n:     asl m0
        rol m0+2
        txa
        bra @l
@x:     rts

; draw's test (sprite.s sp_draw): carry clear and A = bx when the sprite
; p2 at (ig_v, ig_v+2) is wholly in the clip, at whole bytes, on a line of
; the mode it was compiled for (its code runs); else carry set (blit's
; rows, which clip).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_spfit:
        lda f:ig_v              ; x, y >= 0, y >= the clip's top
        ora f:ig_v+2
        bmi @no
        lda f:ig_v+2
        cmp f:cl_y0
        bcc @no
        ldy #SP_H               ; y + h - 1 < its bottom + 1
        lda [p2],y
        clc
        adc f:ig_v+2
        dec a
        cmp f:cl_ye
        bcs @no
        ldy #SP_SH              ; x a whole byte
        lda [p2],y
        tax
        asl a
        dec a
        and f:ig_v
        bne @no
        txa                     ; X: the mode's place in the clip's, + 2
        asl a
        tax
        lda f:ig_v              ; bx from its first whole byte, bx + bw - 1
        lsr a                   ; before its past-last whole byte
        cpx #2
        beq @b
        lsr a
@b:     sta f:cl_sl
        cmp f:cl_w0-2,x
        bcc @no
        ldy #SP_BW
        clc
        adc [p2],y
        dec a
        cmp f:cl_w1-2,x
        bcs @no
        lda f:ig_v+2            ; line y's mode, the sprite's?
        tax
        lda f:CL_E1+$9D00,x     ; (its SCB)
        and #$0080
        beq @m3
        lda #2
        bra @m
@m3:    lda #1
@m:     ldy #SP_SH
        cmp [p2],y
        bne @no
        lda f:cl_sl
        clc
        rts
@no:    sec
        rts

; ---- rect in a clip, and rect's xor (iigs.rect) ---------------------------

; rect(x0, y0, x1, y1, c, xor=False): xor= (deck MAILBOX #13, a drag's
; outline) taken off the call: a sixth argument, or by name (no other
; name: kw_only's TypeError); true, cl_on's CL_XOR bit for ig_rect, and the
; five left for ig_box (iigs.s ig_box's slow way, rect's only). Carry
; clear: taken (ig_box again); set: none given.
; Entry A16 I16, DBR = $FE; exit A16 I16. A, X, Y, t0 clobbered.
xr_args:
        lda bi_argc
        cmp #7
        bcc @n
        ldx #5                  ; (rect expected at most 6 arguments)
        ldy #6
        jsl bi_nargs_l
@n:     lda f:bi_kwc
        beq @pos
        ldx #ig_kwrect & $FFFF  ; xor= alone
        jsl kw_only_l
        lda #MT_FIRST+J_XOR
        jsl kw_get_l            ; t0: its value
        lda bi_argc
        cmp #6
        bcc @kw
        lda #MT_FIRST+J_XOR
        sta err_n
        ldx #ed_txmulti & $FFFF
        jml ts_raise_fd_l
@kw:    lda #$0000              ; (taken: rect's five are positional)
        sta f:bi_kwc
        bra @t
@pos:   lda bi_argc             ; a sixth, positional
        cmp #6
        bne @no
        ldy #20
        lda [bi_args],y
        sta t0
        ldy #22
        lda [bi_args],y
        sta t0+2
        lda #5
        sta bi_argc
@t:     jsl ts_truth_l          ; A: 0 or 1
        beq @f
        lda f:cl_on
        ora #CL_XOR
        sta f:cl_on
@f:     clc
        rts
@no:    sec
        rts

; rect(x0, y0, x1, y1, c, xor) with a clip set or xor= true (iigs.s
; ig_rect, past its colour check): the outline in the clip, each of its
; pixels once: the top and bottom rows (one row when they're the same),
; then the sides between (one column when x0 = x1). Its pixels are
; ig_rect's; with xor each is its colour ^ c, so a second draw puts every
; byte back. A byte's pixel is (b & k) ^ v: k the bits kept (all with
; xor; else all but the pixel's), v the colour's.
; ig_x, ig_y, ig_x1, ig_y1 (t1, t1+2, t3, t3+2: iigs.s names them after
; this file) the corners, mp the colour's forms (ig_prep).
; Entry A16 I16, DBR = $FE; exit A16 I16. A, X, Y, the direct page's
; scratch clobbered.
xr_rect:
        lda f:cl_on             ; the bytes between a row's ends: keep none,
        bit #CL_XOR             ; or with xor all ($FFFF)
        beq @k
        and #$FFFF-CL_XOR       ; (xor=: this call's alone)
        sta f:cl_on
        lda #$FFFF
        bra @kk
@k:     lda #$0000
@kk:    sta f:xr_k
        lda mp+6                ; the colour's bytes (320's, 640's)
        and #$00FF
        sta f:xr_c3
        lda mp+7
        and #$00FF
        sta f:xr_c6
        lda t1                  ; the corners in order (signed)
        cmp t3
        bmi @xo
        ldx t3
        sta t3
        stx t1
@xo:    lda t1+2
        cmp t3+2
        bmi @yo
        ldx t3+2
        sta t3+2
        stx t1+2
@yo:    lda t1+2                ; the top
        jsr xr_span
        jsr xr_tick
        lda t3+2                ; the bottom, unless the same row
        cmp t1+2
        beq @s
        jsr xr_span
        jsr xr_tick
@s:     jmp xr_sides

; Row A of the outline, x0 .. x1 (t1, t3), in the clip: its end bytes
; under their pixels' bits, the bytes between whole.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, p0-p2, mp clobbered.
xr_none: rts
xr_span:
        cmp f:cl_ye             ; a row of the clip's?
        bcs xr_none
        cmp f:cl_y0
        bcc xr_none
        sta m0                  ; m0: the row
        tax                     ; X: its mode's place (0 320, 2 640)
        lda f:CL_E1+$9D00,x
        ldx #0
        bit #$0080
        beq @m
        ldx #2
@m:     lda t1                  ; m1 = first = max(x0, the clip's left)
        bmi @f0
        cmp f:cl_x0
        bcs @f
@f0:    lda f:cl_x0
@f:     sta m1
        lda f:cl_xe,x           ; m1+2 = last = min(x1, its right)
        dec a
        cmp t3
        bmi @l
        lda t3
@l:     sta m1+2
        cmp m1                  ; (none: last < first)
        bmi xr_none
        lda m1                  ; p0, p0+2: the first's and last's bytes
        jsr xr_sh
        sta p0
        lda m1+2
        jsr xr_sh
        sta p0+2
        txa                     ; p1: a byte's pixels - 1; p1+2: the masks' row
        inc a
        sta p1
        txa
        asl a
        sta p1+2
        lda m1                  ; mp: the first byte's bits from its pixel on
        and p1
        clc
        adc p1+2
        tay
        lda xr_from,y
        and #$00FF
        sta mp
        lda m1+2                ; mp+2: the last's, to its pixel
        and p1
        clc
        adc p1+2
        tay
        lda xr_to,y
        and #$00FF
        sta mp+2
        lda f:xr_c3             ; mp+4: the colour's byte
        cpx #0
        beq @c
        lda f:xr_c6
@c:     sta mp+4
        lda m0                  ; p2: the row ($E1:2000 + y * 160)
        asl a
        asl a
        asl a
        asl a
        asl a
        sta p1
        asl a
        asl a
        clc
        adc p1
        adc #$2000
        sta p2
        lda #^CL_E1
        sta p2+2
        lda p0                  ; one byte: both ends' bits
        cmp p0+2
        bne @two
        lda mp
        and mp+2
        ldy p0
        jmp xr_byte
@two:   lda mp
        ldy p0
        jsr xr_byte
        lda mp+2
        ldy p0+2
        jsr xr_byte
        lda f:xr_k              ; the bytes between: a word at a time
        sta mp+6
        lda mp+4
        xba
        ora mp+4
        sta mp+4
        lda p0+2                ; p1: the last but one
        dec a
        sta p1
        ldy p0
        iny
@w:     cpy p1
        bcs @one
        lda [p2],y
        and mp+6
        eor mp+4
        sta [p2],y
        iny
        iny
        bra @w
@one:   cpy p0+2                ; one byte left?
        bcs @x
        M8
        lda [p2],y
        and mp+6
        eor mp+4
        sta [p2],y
        M16
@x:     rts

; A byte's pixels' bits from pixel p on (xr_from) and up to pixel p
; (xr_to), by p + 4 * the mode (0 320, 1 640).
xr_from: .byte $FF, $0F, 0, 0, $FF, $3F, $0F, $03
xr_to:   .byte $F0, $FF, 0, 0, $C0, $F0, $FC, $FF

; Byte Y of the row p2: its bits A get the colour (mp+4's), or with xor
; (xr_k $FFFF) are xored with it: (b & (~A | xr_k)) ^ (c & A).
; Entry A16 I16; exit A16 I16. A, mp+6 clobbered.
xr_byte:
        pha
        and mp+4
        sta mp+6
        pla
        eor #$00FF
        ora f:xr_k
        M8
        and [p2],y
        eor mp+6
        sta [p2],y
        M16
xr_sx:  rts

; The sides: rows y0 + 1 .. y1 - 1 in the clip, x0 and x1 (when it isn't
; x0) where the clip has them, in each row's mode; a pixel at a time as
; (b & k) ^ v, a row in ~60 cycles (DBR $E1 inside: (dp),y), the clock
; sampled every 64 rows.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, m0, m1, p0, p1, mp clobbered.
XR_ROWS    = 64
xr_sides:
        lda t3+2                ; m0+2: past the last = min(y1, bottom + 1)
        bmi xr_sx
        cmp f:cl_ye
        bcc @e
        lda f:cl_ye
@e:     sta m0+2
        lda t1+2                ; m0: the first = max(y0 + 1, top)
        inc a
        bmi @t
        cmp f:cl_y0
        bcs @a
@t:     lda f:cl_y0
@a:     sta m0
        cmp m0+2
        bcs xr_sx
        ldx #0                  ; each mode's sides: p0, p0+2 320's left
        ldy #0                  ; and right; p1, p1+2 640's
        lda t1
        jsr xr_side
        ldy #1
        lda t3
        jsr xr_side
        ldx #2
        ldy #2
        lda t1
        jsr xr_side
        ldy #3
        lda t3
        jsr xr_side
        lda t3                  ; one column: its right side nothing
        cmp t1
        bne @go
        M8
        lda #$FF                ; (k: all kept, v: none)
        sta mp+1
        sta mp+3
        stz m1+1
        stz m1+3
        M16
@go:    lda m0                  ; Y: the first row's offset; X: the row
        tax
        asl a
        asl a
        asl a
        asl a
        asl a
        sta t0
        asl a
        asl a
        clc
        adc t0
        tay
        phb
        pea (^CL_E1) * $0101
        plb
        plb
@chunk: txa                     ; t0: this run's end (the clock between)
        clc
        adc #XR_ROWS
        cmp m0+2
        bcc @ce
        lda m0+2
@ce:    sta t0
        M8
@row:   lda a:$9D00,x           ; the row's SCB: its mode
        bmi @r6
        lda (p0),y              ; 320's left
        and mp
        eor m1
        sta (p0),y
        lda (p0+2),y            ; and right
        and mp+1
        eor m1+1
        sta (p0+2),y
        bra @nx
@r6:    lda (p1),y              ; 640's
        and mp+2
        eor m1+2
        sta (p1),y
        lda (p1+2),y
        and mp+3
        eor m1+3
        sta (p1+2),y
@nx:    rep #$21                ; (clc: Y + 160 never carries)
        .a16
        tya
        adc #160
        tay
        sep #$20
        .a8
        inx
        cpx t0
        bcc @row
        M16
        jsr xr_tick
        cpx m0+2
        bcc @chunk
        plb
        rts

; One side's place in one mode: x A, the mode's place X (0 320, 2 640),
; slot Y (0-3: 320's left, right, 640's left, right): its byte ($E1:2000
; + its column, at p0 + 2Y), v (m1 + Y) the colour's bits of its pixel, k
; (mp + Y) the rest; outside the clip (in that mode), $E1:2000 with v 0
; and k $FF (each row's byte rewritten as it is).
; Entry A16 I16; exit A16 I16. A, Y, t0, p2 clobbered (X kept).
xr_side:
        sta t0
        sty t0+2
        lda t0                  ; in the clip: left <= x < right + 1
        bmi @out
        cmp f:cl_x0
        bcc @out
        cmp f:cl_xe,x
        bcs @out
        txa                     ; its pixel's bits: xr_pm by (x & pixels - 1)
        inc a                   ; + 4 * the mode
        and t0
        sta p2                  ; (p2: scratch)
        txa
        asl a
        clc
        adc p2
        tay
        lda xr_pm,y
        and #$00FF
        pha
        lda f:xr_c3             ; v: the colour's of those bits
        cpx #0
        beq @c
        lda f:xr_c6
@c:     and 1,s
        phx                     ; (the mode)
        ldx t0+2
        M8
        sta m1,x
        lda 3,s                 ; k: the rest (with xor, all)
        eor #$FF
        ora f:xr_k
        sta mp,x
        M16
        plx
        pla
        lda t0                  ; its byte
        jsr xr_sh
        clc
        adc #$2000
        bra @p
@out:   phx
        ldx t0+2
        M8
        stz m1,x
        lda #$FF
        sta mp,x
        M16
        plx
        lda #$2000
@p:     phx                     ; at p0 + 2 * the slot
        pha
        lda t0+2
        asl a
        tax
        pla
        sta p0,x
        plx
        rts

; A pixel's bits in its byte, by its place + 4 * the mode (0 320, 1 640).
xr_pm:   .byte $F0, $0F, 0, 0, $C0, $30, $0C, $03

; A >> 1 (X 0: 320's bytes), >> 2 (X 2: 640's) (text.s cl_sh's).
; Entry A16 I16; exit A16 I16.
xr_sh:  lsr a
        cpx #0
        beq @x
        lsr a
@x:     rts

; A sample of the frame clock while iigs is in use (text.s tx_tick's).
; Entry A16 I16; exit A16 I16. A clobbered.
xr_tick:
        lda f:ig_mon
        beq @x
        jsl ig_gtick_l
@x:     rts
