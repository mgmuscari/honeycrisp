; =====================================================================
; Calls to Python functions with more than positional arguments:
; defaults, keyword arguments, keyword-only parameters, *args, **kwargs
; (vm_bind), and calls with *x and **x at the call site (CALL_EX).
;
; A frame's locals start with the parameters, as CPython lays them out:
; the CO_NARGS positional ones, the CO_KWONLY keyword-only ones, *args
; (CF_VARARGS), **kwargs (CF_VARKW). A function (FN_*) holds the
; positional defaults as a tuple for its last parameters, and the
; keyword-only ones as a tuple with a cell per keyword-only parameter,
; 0 where it has none.
; =====================================================================

; ---- binding -----------------------------------------------------------

; The arguments for the code p1 into the new frame p0 (all its locals
; unbound): bi_argc positional ones at [bi_args], bi_kwc keyword values
; after them named by bi_kwt, the function at [bi_base]. As CPython's
; initialize_locals (ceval.c), and in its order: **kwargs' dict, the
; positional arguments, *args' tuple, the keywords, then "takes N
; positional arguments", then the positional defaults (or "missing"),
; then the keyword-only ones'.
; Entry A16 I16; exit A16 I16. p0, p1, t2 kept; everything else but the
; VM registers clobbered.
vm_bind:
        lda t2+2
        pha
        lda t2
        pha
        lda p1+2
        pha
        lda p1
        pha
        lda f:gc_tmpn
        pha                     ; 1,s: the holds before (all go at the end)
        lda p0
        sta f:vb_fr
        lda p0+2
        sta f:vb_fr+2
        jsr gc_hold             ; (a frame's cells are marked only on the
        ldy #CO_NARGS           ; vm_fp chain: what it gets is held too)
        lda [p1],y
        and #$00FF
        sta f:vb_n
        ldy #CO_KWONLY
        lda [p1],y
        and #$00FF
        clc
        adc f:vb_n
        sta f:vb_tot
        lda [p1],y
        xba
        and #$00FF
        sta f:vb_fl
        and #CF_VARKW           ; **kwargs: a new dict
        beq @pos
        lda #TY_DICT
        jsr ht_new
        jsr vb_hold_r0
        jsr vb_kwslot
        jsr vb_set
@pos:   ldx #$0000              ; the positional arguments
@p:     cpx bi_argc
        bcs @star
        txa
        cmp f:vb_n
        bcs @star
        phx
        jsr vb_arg
        pla
        pha
        jsr vb_set
        plx
        inx
        bra @p
@star:  lda f:vb_fl             ; *args: the rest of them, a tuple
        and #CF_VARARGS
        beq @kw
        lda bi_argc
        sec
        sbc f:vb_n
        bcs @cnt
        lda #$0000
@cnt:   pha
        jsr tp_new
        lda f:vb_n              ; (from argument n on)
        asl a
        asl a
        tax
        ldy #8
@c:     lda 1,s
        beq @cx
        dec a
        sta 1,s
        phy
        txy
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        ply
        iny
        iny
        sta [p0],y
        dey
        dey
        lda t0
        sta [p0],y
        iny
        iny
        iny
        iny
        inx
        inx
        inx
        inx
        bra @c
@cx:    pla
        jsr p0_r0
        jsr vb_hold_r0
        lda f:vb_tot
        jsr vb_set
@kw:    lda #$0000              ; the keywords
        sta f:vb_i
@k:     lda f:vb_i
        cmp f:bi_kwc
        bcc @k1
        brl @many
@k1:    asl a                   ; err_n = its name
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
        sta err_n
        jsr vb_findp            ; one of the parameters?
        bcc @unk
        pha
        jsr vb_bound_a
        beq @k2
        jmp vb_multi
@k2:    lda f:vb_i              ; its value
        clc
        adc bi_argc
        jsr vb_arg
        pla
        jsr vb_set
        bra @knext
@unk:   lda f:vb_fl             ; no: **kwargs takes it, as a str
        and #CF_VARKW
        bne @tokw
        jmp vb_posonly          ; (or the error)
@tokw:  lda err_n
        jsr nm_str
        jsr vb_hold_r0
        lda f:vb_i
        clc
        adc bi_argc
        jsr vb_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr vb_kwslot
        jsr vb_get
        lda r0
        sta t3
        lda r0+2
        sta t3+2
        jsr ht_add
        jsr gc_drop
@knext: lda f:vb_i
        inc a
        sta f:vb_i
        brl @k
@many:  lda f:vb_n              ; too many positional arguments?
        cmp bi_argc
        bcs @defs
        lda f:vb_fl
        and #CF_VARARGS
        bne @defs
        jmp vb_toomany
@defs:  lda bi_argc             ; the positional defaults
        cmp f:vb_n
        bcs @kwo
        jsr vb_defaults         ; t1 = the tuple, A = how many
        eor #$FFFF
        sec
        adc f:vb_n
        sta m1                  ; m: the first with a default
        lda bi_argc             ; missing: those before m not given
        sta f:vb_i
@mis:   lda f:vb_i
        cmp m1
        bcs @fill
        jsr vb_bound
        bne @mnext
        lda #$0000              ; one is: name them all
        ldx m1
        ldy #$0000
        jmp vb_missing
@mnext: lda f:vb_i
        inc a
        sta f:vb_i
        bra @mis
@fill:  lda f:vb_i              ; the rest unbound: their defaults
        cmp f:vb_n
        bcs @kwo
        jsr vb_bound
        bne @fnext
        lda f:vb_i
        sec
        sbc m1
        asl a
        asl a
        adc #8
        tay
        lda [t1],y
        sta t0
        iny
        iny
        lda [t1],y
        sta t0+2
        lda f:vb_i
        jsr vb_set
@fnext: lda f:vb_i
        inc a
        sta f:vb_i
        bra @fill
@kwo:   lda f:vb_n              ; the keyword-only ones: defaults, or
        sta f:vb_i              ; "missing"
        stz m1                  ; (missing ones)
@ko:    lda f:vb_i
        cmp f:vb_tot
        bcs @kodone
        jsr vb_bound
        bne @konext
        jsr vb_func
        ldy #FN_KWDEFAULTS+2
        lda [p2],y
        beq @komiss
        sta t1+2
        dey
        dey
        lda [p2],y
        sta t1
        lda f:vb_i
        sec
        sbc f:vb_n
        asl a
        asl a
        adc #8
        tay
        lda [t1],y
        sta t0
        iny
        iny
        lda [t1],y
        sta t0+2
        ora t0
        beq @komiss             ; (0: that one has none)
        lda f:vb_i
        jsr vb_set
        bra @konext
@komiss:
        inc m1
@konext:
        lda f:vb_i
        inc a
        sta f:vb_i
        bra @ko
@kodone:
        lda m1
        beq @done
        lda f:vb_tot
        tax
        lda f:vb_n
        ldy #$0001
        jmp vb_missing
@done:  pla                     ; the holds go
        sta f:gc_tmpn
        pla
        sta p1
        pla
        sta p1+2
        pla
        sta t2
        pla
        sta t2+2
        lda f:vb_fr
        sta p0
        lda f:vb_fr+2
        sta p0+2
        rts

; Hold r0 (a root while the frame is built), and t0 = it.
; Entry A16 I16; exit A16 I16. A, X clobbered.
vb_hold_r0:
        lda r0
        sta t0
        sta p0
        lda r0+2
        sta t0+2
        sta p0+2
        jmp gc_hold

; A = the slot of **kwargs.
; Entry A16 I16; exit A16 I16.
vb_kwslot:
        lda f:vb_fl
        and #CF_VARARGS
        clc
        adc f:vb_tot
        rts

; p2 = the frame, Y = local A's offset in it.
; Entry A16 I16; exit A16 I16. A clobbered.
vb_slot:
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda f:vb_fr
        sta p2
        lda f:vb_fr+2
        sta p2+2
        rts

; Local A = t0.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
vb_set: jsr vb_slot
        lda t0
        sta [p2],y
        iny
        iny
        lda t0+2
        sta [p2],y
        rts

; r0 = local A.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
vb_get: jsr vb_slot
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts

; Z clear when local vb_i (vb_bound: local A) is bound.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
vb_bound:
        lda f:vb_i
vb_bound_a:
        jsr vb_slot
        lda [p2],y
        iny
        iny
        ora [p2],y
        rts

; t0 = argument A (positional, then the keyword values).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
vb_arg: asl a
        asl a
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        rts

; p2 = the function being called; p1 = its code.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
vb_func:
        lda f:bi_base
        sta p2
        lda f:bi_base+2
        sta p2+2
        ldy #2
        lda [p2],y
        tax
        lda [p2]
        sta p2
        stx p2+2
        ldy #FN_CODE
        lda [p2],y
        sta p1
        iny
        iny
        lda [p2],y
        sta p1+2
        rts

; t1 = the function's positional defaults, A = how many (0: none).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
vb_defaults:
        jsr vb_func
        ldy #FN_DEFAULTS+2
        lda [p2],y
        beq @x
        sta t1+2
        dey
        dey
        lda [p2],y
        sta t1
        ldy #4
        lda [t1],y
@x:     rts

; Carry set when parameter err_n is a positional or keyword-only one
; that a keyword can name (not positional-only): A = its slot.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
vb_findp:
        jsr vb_func
        jsr vb_names            ; Y: the first local's name
        phy
        ldy #CO_POSONLY
        lda [p1],y
        and #$00FF
        tax
        asl a
        clc
        adc 1,s
        tay
        pla
@l:     txa
        cmp f:vb_tot
        bcs @no
        lda [p1],y
        cmp err_n
        beq @yes
        iny
        iny
        inx
        bra @l
@yes:   txa
        sec
        rts
@no:    clc
        rts

; Y = the offset of the code p1's local names.
; Entry A16 I16; exit A16 I16. A clobbered.
vb_names:
        ldy #CO_NCONSTS
        lda [p1],y
        asl a
        asl a
        adc #CO_CONSTS
        tay
        rts

; ---- binding's errors, in CPython's words ---------------------------------

; "TypeError: QUAL() ": the start of each.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
vb_head:
        jsr ts_err_begin
        ldx #s_typeerror & $FFFF
        jsr ts_puts
        jsr vb_func
        jsr fn_qual
        ldx #s_parens & $FFFF
        jmp ts_puts

; f() got multiple values for argument 'x' (err_n). Never returns.
vb_multi:
        jsr vb_head
        ldx #s_multi & $FFFF
        bra vb_qname
; f() got an unexpected keyword argument 'x' (err_n). Never returns.
vb_unexpected:
        jsr vb_head
        ldx #s_unexp & $FFFF
vb_qname:
        jsr ts_puts
        lda #$27
        jsr ts_putc
        lda err_n
        jsr ts_putname
        lda #$27
        jsr ts_putc
        jmp ts_err_end
s_multi: .byte "got multiple values for argument ",0
s_unexp: .byte "got an unexpected keyword argument ",0

; A keyword names no parameter it may: "f() got some positional-only
; arguments passed as keyword arguments: 'a, b'" when any keyword names a
; positional-only one (all such, in order), else "got an unexpected
; keyword argument". Never returns.
vb_posonly:
        lda #$0000              ; vb_k: such keywords seen
        sta f:vb_k
        sta f:vb_i
@k:     lda f:vb_i
        cmp f:bi_kwc
        bcs @end
        jsr vb_kwname
        jsr vb_isposonly
        bcc @n
        lda f:vb_k
        bne @more
        jsr vb_head             ; the first: the message's start
        ldx #s_posonly & $FFFF
        jsr ts_puts
        lda #$27
        jsr ts_putc
        bra @name
@more:  ldx #s_comma & $FFFF     ; (containers.s's ", ")
        jsr ts_puts
@name:  jsr vb_kwname
        jsr ts_putname
        lda f:vb_k
        inc a
        sta f:vb_k
@n:     lda f:vb_i
        inc a
        sta f:vb_i
        bra @k
@end:   lda f:vb_k
        bne @close
        jmp vb_unexpected       ; (err_n: the keyword that matched nothing)
@close: lda #$27
        jsr ts_putc
        jmp ts_err_end
s_posonly: .byte "got some positional-only arguments passed as keyword arguments: ",0

; A = the name of keyword vb_i.
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
vb_kwname:
        lda f:vb_i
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
        rts

; Carry set when name A is a positional-only parameter.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
vb_isposonly:
        pha
        jsr vb_func
        jsr vb_names
        ldy #CO_POSONLY
        lda [p1],y
        and #$00FF
        tax
        jsr vb_names
@l:     txa
        beq @no
        dex
        lda [p1],y
        cmp 1,s
        beq @yes
        iny
        iny
        bra @l
@yes:   pla
        sec
        rts
@no:    pla
        clc
        rts

; f() takes 2 positional arguments but 3 were given, as CPython's
; too_many_positional: "from 1 to 2" with defaults, and the keyword-only
; arguments given counted too. Never returns.
vb_toomany:
        lda #$0000              ; vb_k: the keyword-only ones given
        sta f:vb_k
        lda f:vb_n
        sta f:vb_i
@kg:    lda f:vb_i
        cmp f:vb_tot
        bcs @head
        jsr vb_bound
        beq @kn
        lda f:vb_k
        inc a
        sta f:vb_k
@kn:    lda f:vb_i
        inc a
        sta f:vb_i
        bra @kg
@head:  jsr vb_head
        ldx #s_takes & $FFFF
        jsr ts_puts
        jsr vb_defaults
        sta f:vb_m
        tax
        beq @plain
        ldx #s_from & $FFFF     ; from N - d to N
        jsr ts_puts
        lda f:vb_m
        eor #$FFFF
        sec
        adc f:vb_n
        jsr ts_putdec
        ldx #s_to & $FFFF
        jsr ts_puts
        lda f:vb_n
        jsr ts_putdec
        ldx #s_posarg & $FFFF
        jsr ts_puts
        lda #2
        bra @pl
@plain: lda f:vb_n
        jsr ts_putdec
        ldx #s_posarg & $FFFF
        jsr ts_puts
        lda f:vb_n
@pl:    jsr ts_plural
        ldx #s_but & $FFFF
        jsr ts_puts
        lda bi_argc
        jsr ts_putdec
        lda f:vb_k
        beq @verb
        ldx #s_posarg & $FFFF   ; " positional arguments (and 1
        jsr ts_puts             ; keyword-only argument)"
        lda bi_argc
        jsr ts_plural
        ldx #s_andk & $FFFF
        jsr ts_puts
        lda f:vb_k
        jsr ts_putdec
        ldx #s_kwoarg & $FFFF
        jsr ts_puts
        lda f:vb_k
        jsr ts_plural
        lda #')'
        jsr ts_putc
        ldx #s_were & $FFFF
        bra @w
@verb:  ldx #s_were & $FFFF
        lda bi_argc
        cmp #1
        bne @w
        ldx #s_was & $FFFF
@w:     jsr ts_puts
        jmp ts_err_end
s_from: .byte "from ",0
s_to:   .byte " to ",0
s_andk: .byte " (and ",0
s_kwoarg: .byte " keyword-only argument",0

; f() missing 2 required positional arguments: 'a' and 'b': the unbound
; locals from A up to X (Y = 1: keyword-only ones). Never returns.
vb_missing:
        pha
        tya
        sta f:vb_cx
        pla
        sta f:vb_s
        sta f:vb_i
        txa
        sta f:vb_e
        lda #$0000
        sta f:vb_m
@cnt:   lda f:vb_i
        cmp f:vb_e
        bcs @head
        jsr vb_bound
        bne @b
        lda f:vb_m
        inc a
        sta f:vb_m
@b:     lda f:vb_i
        inc a
        sta f:vb_i
        bra @cnt
@head:  jsr vb_head
        ldx #s_missing & $FFFF
        jsr ts_puts
        lda f:vb_m
        jsr ts_putdec
        ldx #s_reqpos & $FFFF
        lda f:vb_cx
        beq @pos
        ldx #s_reqkwo & $FFFF
@pos:   jsr ts_puts
        lda f:vb_m
        jsr ts_plural
        lda #':'
        jsr ts_putc
        lda #$0000
        sta f:vb_k              ; names so far
        lda f:vb_s
        sta f:vb_i
@n:     lda f:vb_i
        cmp f:vb_e
        bcs @x
        jsr vb_bound
        bne @nn
        lda f:vb_k              ; separators: ", " / " and " / ", and "
        beq @sp
        lda f:vb_m
        cmp #3
        bcc @sp
        lda #','
        jsr ts_putc
@sp:    lda #' '
        jsr ts_putc
        lda f:vb_k
        beq @q
        inc a
        cmp f:vb_m
        bne @q
        ldx #s_and & $FFFF
        jsr ts_puts
@q:     lda #$27
        jsr ts_putc
        jsr vb_func
        jsr vb_names
        tya
        clc
        adc f:vb_i
        adc f:vb_i
        tay
        lda [p1],y
        jsr ts_putname
        lda #$27
        jsr ts_putc
        lda f:vb_k
        inc a
        sta f:vb_k
@nn:    lda f:vb_i
        inc a
        sta f:vb_i
        bra @n
@x:     jmp ts_err_end
s_reqpos: .byte " required positional argument",0
s_reqkwo: .byte " required keyword-only argument",0

; Print the code p1's __qualname__: the functions and classes around
; it, each then ".<locals>." (a class: "."), then its name.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered (p1 kept).
fn_qual:
        ldy #CO_NQUAL
        lda [p1],y
        and #$00FF
        pha                     ; 3,s: how many
        ldy #CO_NLOCALS         ; 1,s: where they are, after the local names
        lda [p1],y
        and #$00FF
        pha
        jsr vb_names
        tya
        clc
        adc 1,s
        adc 1,s
        sta 1,s
@l:     lda 3,s
        beq @x
        dec a
        sta 3,s
        lda 1,s
        tay
        clc
        adc #2
        sta 1,s
        lda [p1],y
        pha
        and #$3FFF
        jsr ts_putname
        ldx #s_locals & $FFFF
        pla
        bpl @f
        ldx #s_dot & $FFFF      ; (a class around it: C.f)
@f:     jsr ts_puts
        bra @l
@x:     pla
        pla
        ldy #CO_NAME
        lda [p1],y
        lsr a
        lsr a
        jmp ts_putname
s_locals: .byte ".<locals>.",0
s_dot:  .byte ".",0

; Print what CPython calls the callee t0 in "f() argument after ...":
; a function's __module__.__qualname__ (__main__.f), a builtin's name, a
; bound method's type.name (a method alone: its name), or "TYPE object".
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p1, p2 clobbered.
fn_desc:
        lda t0+2
        bne @obj
        lda t0
        cmp #C_TYPEX
        bcs @other
        cmp #C_METHOD
        bcs @mname
        sec
        sbc #C_BUILTIN
        bcc @other
        lsr a
        lsr a
        cmp #BI_N
        bcs @other
        adc #KW_N
        jmp ts_putname
@obj:   jsr ts_type
        cmp #TY_FUNC
        bne @nf
        ldx #s_main & $FFFF
        jsr ts_puts
        ldy #FN_CODE
        lda [t0],y
        sta p1
        iny
        iny
        lda [t0],y
        sta p1+2
        jmp fn_qual
@nf:    cmp #TY_BOUND
        bne @other
        ldy #4                  ; self's type, '.', the method
        lda [t0],y
        pha
        ldy #8
        lda [t0],y
        tax
        ldy #10
        lda [t0],y
        sta t0+2
        stx t0
        jsr ts_typename
        jsr ts_puts
        lda #'.'
        jsr ts_putc
        pla
        sta t0
@mname: lda t0
        sec
        sbc #C_METHOD
        and #$FFFC
        tax
        lda mt_tab+1,x
        and #$00FF
        clc
        adc #MT_FIRST
        jmp ts_putname
@other: jsr ts_typename
        jsr ts_puts
        ldx #s_object & $FFFF
        jmp ts_puts
s_main: .byte "__main__.",0

; ---- calls with *x and **x ------------------------------------------------

; [f list] or [f list dict] (CX_DICT); with CX_METHOD, [m self list
; ...] as LOAD_METHOD left them (self 0: none). The arguments go into
; one new tuple (a bound method's self first), the dict's keys into a
; tuple of names: then it is any call (vm_call_t0), with bi_args in the
; tuple and bi_base the callee's slot.
op_call_ex:
        ldy #1
        lda [vm_ip],y
        and #$00FF
        sta f:vb_fl             ; (CX_*)
        lsr a                   ; p1 = the list, t3 = the dict (or 0)
        lda #$0000
        sta t3
        sta t3+2
        bcc @nd
        jsr vm_pop_t0
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        lda vm_sp               ; (left on the stack: a root)
        clc
        adc #4
        sta vm_sp
@nd:    lda f:vb_fl
        and #CX_DICT
        asl a
        asl a
        eor #$FFFF
        sec
        adc vm_sp
        sec
        sbc #4
        sta p2                  ; the list's slot
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta p1
        ldy #2
        lda [p2],y
        sta p1+2
        lda p2                  ; bi_base: the callee's slot
        sec
        sbc #4
        sta f:bi_base
        lda vm_sp+2
        sta f:bi_base+2
        lda #$0000              ; t2: self (0: none)
        sta t2
        sta t2+2
        lda f:vb_fl
        and #CX_METHOD
        beq @plain
        lda f:bi_base           ; [m self list]: self below the list
        sta p2
        lda [p2]
        sta t2
        ldy #2
        lda [p2],y
        sta t2+2
        ora t2
        bne @self
        lda p2                  ; self 0: [f 0 list], the callee is f
        sec
        sbc #4
        sta f:bi_base
        bra @callee
@self:  lda p2                  ; the method's slot
        sec
        sbc #4
        sta f:bi_base
        bra @callee
@plain:
@callee:
        lda [p1]                ; run again (a builtin it called redirected
        and #$00FF              ; to the prelude, dunders.s, U9b): the list
        cmp #TY_TUPLE           ; is already the arguments' tuple, the
        bne @first              ; dict the names' (CALL_EX made them; the
                                ; compiler only ever puts a list there,
                                ; compiler.s cp_call_op, #46.2)
        lda p1
        clc
        adc #8
        sta bi_args
        lda p1+2
        sta bi_args+2
        lda #$0000
        sta f:bi_kwc
        lda t3+2
        beq @nk
        sta f:bi_kwt+2
        lda t3
        sta f:bi_kwt
        ldy #4
        lda [t3],y
        sta f:bi_kwc
@nk:    ldy #4
        lda [p1],y
        sec
        sbc f:bi_kwc
        sta bi_argc
        lda f:bi_base
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        jmp vm_call_t0
@first: lda f:bi_base           ; t0 = the callee
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        lda t2+2                ; a bound method: its method, self first
        ora t2
        bne @count
        jsr ts_type
        cmp #TY_BOUND
        beq @bnd
        jsr ty_inst             ; an instance: its __call__, it first (U11)
        bne @count
        jsl dn_callfn_l
        bcc @count
        lda t0
        sta t2
        lda t0+2
        sta t2+2
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        bra @count
@bnd:   ldy #8
        lda [t0],y
        sta t2
        iny
        iny
        lda [t0],y
        sta t2+2
        ldy #6                  ; (its method goes in the callee's slot
        lda [t0],y              ; at the end: the bound method holds self
        tax                     ; until the tuple does; a method cell, or
        ldy #4                  ; a Python function, T4)
        lda [t0],y
        sta t0
        stx t0+2
@count: lda t0
        sta f:vb_cx
        lda t0+2
        sta f:vb_cx+2
        ldy #4                  ; how many: self, the list's, the dict's
        lda [p1],y
        sta f:vb_n
        sta bi_argc

        lda t2
        ora t2+2
        beq @ns
        inc bi_argc
@ns:    lda #$0000
        sta f:bi_kwc
        lda t3+2
        beq @nkw
        ldy #4
        lda [t3],y
        sta f:bi_kwc
@nkw:   lda bi_argc
        clc
        adc f:bi_kwc
        jsr tp_new              ; p0: the arguments (filled before any
        ldy #8                  ; more allocation)
        lda t2
        ora t2+2
        beq @items
        lda t2
        sta [p0],y
        iny
        iny
        lda t2+2
        sta [p0],y
        iny
        iny
@items: phy                     ; the list's items
        lda p1
        sta p2
        lda p1+2
        sta p2+2
        ldy #8
        lda [p2],y
        tax
        ldy #10
        lda [p2],y
        sta p2+2
        stx p2
        ply
        ldx #4                  ; (its cells: +4 on)
@li:    lda f:vb_n
        beq @vals
        dec a
        sta f:vb_n
        phy
        txy
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        ply
        lda t1
        sta [p0],y
        iny
        iny
        lda t1+2
        sta [p0],y
        iny
        iny
        inx
        inx
        inx
        inx
        bra @li
@vals:  lda t3+2                ; the dict's values, in order
        beq @put
        lda #$FFFF
        jsr cx_entries
@put:   lda f:bi_base           ; the tuple replaces the list (a root)
        clc
        adc #4
        sta p2
        lda f:vb_fl
        and #CX_METHOD
        beq @p1
        lda p2
        clc
        adc #4
        sta p2
@p1:    lda f:bi_base+2
        sta p2+2
        lda p0
        sta [p2]
        sta bi_args
        lda p0+2
        ldy #2
        sta [p2],y
        sta bi_args+2
        lda bi_args
        clc
        adc #8
        sta bi_args
        lda t3+2                ; the keywords' names, in the dict's slot
        beq @go
        lda f:bi_kwc
        jsr tp_new
        lda #$0000
        jsr cx_entries
        lda p0
        sta f:bi_kwt
        lda p0+2
        sta f:bi_kwt+2
        lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda p0
        sta [p2]
        lda p0+2
        ldy #2
        sta [p2],y
@go:    lda f:bi_base           ; the callee, in its slot
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda f:vb_cx
        sta t0
        sta [p2]
        lda f:vb_cx+2
        sta t0+2
        ldy #2
        sta [p2],y
        jmp vm_call_t0

; The live entries of the dict t3, in order, into the tuple p0 from
; offset Y: A = $FFFF their values, or 0 their keys as name cells
; (interned; from offset 8).
; Entry A16 I16; exit A16 I16. A, X, Y, t1, p1, p2 clobbered.
cx_entries:
        sta m0                  ; (values?)
        bne @y
        ldy #8
@y:     sty m1                  ; m1: where the next goes
        ldy #6
        lda [t3],y
        sta m0+2                ; fill: the entries to look at
        ldy #12
        lda [t3],y
        sta p2
        iny
        iny
        lda [t3],y
        sta p2+2
        ldx #4                  ; entry 0: +4 (hash, key, value)
@e:     lda m0+2
        beq @x
        dec m0+2
        txy
        iny
        iny
        iny
        iny
        lda [p2],y              ; its key: 0 when deleted
        iny
        iny
        ora [p2],y
        beq @next
        lda m0
        bne @val
        dey                     ; the key's name: intern its str
        dey
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        phx
        lda p2+2
        pha
        lda p2
        pha
        jsr cx_name             ; A: the name cell
        ply
        sty p2
        ply
        sty p2+2
        ldy m1
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        plx
        bra @adv
@val:   iny                     ; its value
        iny
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        ldy m1
        iny
        iny
        sta [p0],y
        dey
        dey
        lda t1
        sta [p0],y
@adv:   lda m1
        clc
        adc #4
        sta m1
@next:  txa
        clc
        adc #12
        tax
        bra @e
@x:     rts

; A = the name cell of the str t1 (interned).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cx_name:
        lda t1
        clc
        adc #6
        sta p1
        lda t1+2
        sta p1+2
        ldy #4
        lda [t1],y
        jsr ts_intern
        asl a
        asl a
        ora #$0002
        rts

; [f list x] -> [f list]: list += x, for f(*x) (u8: CX_METHOD when
; [m self list x]). "f() argument after * must be an iterable" else.
op_star_extend:
        jsr vm_peek_t0
        jsr gen_t0              ; a generator: <list>(it) in its place, and
        bcc @ng                 ; this again (gens.s)
        lda #FRK_REDO2          ; (STAR_EXTEND: 2, #42)
        sta f:fr_knext
        lda #PL_LIST
        ldx #1
        jmp gen_opcall          ; (1 spare cell: the function)
@ng:    jsr vm_peek_t0
        jsr ts_iterable
        bcs @ok
        lda t0                  ; the message names the callee
        sta err_a
        lda t0+2
        sta err_a+2
        jsr cx_head
        ldx #s_afterstar & $FFFF
        jsr ts_puts
        bra cx_not
@ok:    lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda vm_sp               ; p1 = the list
        sec
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta p1
        ldy #2
        lda [p2],y
        sta p1+2
        jsr ls_extend
        jsr vm_drop
        jmp vm_next2
; ", not TYPE" (err_a), and the end. Never returns.
cx_not: ldx #s_not & $FFFF
        jsr ts_puts
        lda err_a
        sta t0
        lda err_a+2
        sta t0+2
        jsr ts_typename
        jsr ts_puts
        jmp ts_err_end
s_afterstar: .byte "argument after * must be an iterable",0
s_afterdstar: .byte "argument after ** must be a mapping",0
s_not:  .byte ", not ",0
s_kwstr: .byte "TypeError: keywords must be strings",0
s_kwmulti: .byte "got multiple values for keyword argument ",0

; "TypeError: f() " for the call being built: the callee 2 cells (with
; CX_METHOD, 3) under the list, which is A cells under the top.
; Entry A16 I16; exit A16 I16.
cx_head:
        jsr ts_err_begin
        ldx #s_typeerror & $FFFF
        jsr ts_puts
        ldy #1                  ; the list's depth: 1 (STAR_EXTEND) or 2
        lda [vm_ip],y
        and #$00FF
        sta m1
        lda [vm_ip]
        and #$00FF
        cmp #OP_STAR_EXTEND
        beq @d1
        lda #3                  ; DICT_MERGE: [list dict x], or [.. k v]
        ldx m1
        cpx #CX_PAIR
        bcc @d
        inc a
        bra @d
@d1:    lda #2
@d:     tax
        lda m1
        and #CX_METHOD
        beq @nm
        inx
@nm:    txa                     ; the callee: X + 1 cells down... (X: cells
        inc a                   ; down to the list's slot, inclusive)
        asl a
        asl a
        eor #$FFFF
        sec
        adc vm_sp
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        bne @desc
        lda m1                  ; a method's call: TYPE.name, its self's
        and #CX_METHOD
        beq @desc
        lda t0
        cmp #C_METHOD
        bcc @desc
        cmp #C_TYPEX
        bcs @desc
        pha
        ldy #4
        lda [p2],y
        tax
        ldy #6
        lda [p2],y
        sta t0+2
        stx t0
        ora t0
        beq @noself
        jsr ts_typename
        jsr ts_puts
        lda #'.'
        jsr ts_putc
@noself:
        pla
        sta t0
        stz t0+2
@desc:  jsr fn_desc
        ldx #s_parens & $FFFF
        jmp ts_puts

; [f list dict x] -> [f list dict]: the mapping x merged in (u8 CX_METHOD
; as above); CX_PAIR: [.. dict k v], one keyword (k a str). Each key a
; str, and not there yet ("got multiple values"), as CPython's
; DICT_MERGE.
op_dict_merge:
        ldy #1
        lda [vm_ip],y
        and #CX_PAIR
        beq @map
        lda vm_sp               ; k=v: t3 = the dict, t0 = k, t1 = v
        sec
        sbc #12
        jsr cx_three
        jsr cx_add
        jsr vm_drop
        jsr vm_drop
        jmp vm_next2
@map:   jsr vm_peek_t0          ; **x: a dict
        jsr ts_type
        cmp #TY_DICT
        beq @dict
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr cx_head
        ldx #s_afterdstar & $FFFF
        jsr ts_puts
        jmp cx_not
@dict:  ldy #6                  ; 3,s: its entries left to look at
        lda [t0],y
        pha
        lda #4
        pha                     ; 1,s: the next one's offset
@e:     lda 3,s
        beq @done
        dec a
        sta 3,s
        lda vm_sp               ; t3 = the dict being built (under x)
        sec
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t3
        ldy #2
        lda [p2],y
        sta t3+2
        jsr vm_peek_t0          ; x's entries (again: an add allocates)
        ldy #12
        lda [t0],y
        sta p1
        iny
        iny
        lda [t0],y
        sta p1+2
        lda 1,s
        clc
        adc #4
        tay
        lda [p1],y              ; the key (0: deleted)
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        ora t0
        beq @next
        iny
        iny
        lda [p1],y
        sta t1
        iny
        iny
        lda [p1],y
        sta t1+2
        jsr cx_add
@next:  lda 1,s
        clc
        adc #12
        sta 1,s
        bra @e
@done:  pla
        pla
        jsr vm_drop
        jmp vm_next2

; t3, t0, t1 = the cells at A, A + 4, A + 8 (on the VM stack).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
cx_three:
        sta p2
        lda vm_sp+2
        sta p2+2
        ldy #0
        lda [p2],y
        sta t3
        ldy #2
        lda [p2],y
        sta t3+2
        ldy #4
        lda [p2],y
        sta t0
        ldy #6
        lda [p2],y
        sta t0+2
        ldy #8
        lda [p2],y
        sta t1
        ldy #10
        lda [p2],y
        sta t1+2
        rts

; Keyword t0 = t1 into the dict t3 (all rooted): a str, given once.
; Entry A16 I16; exit A16 I16. Everything but t0, t1, t3 and the VM
; registers clobbered.
cx_add: jsr str_t0
        bcs @str
        jsr ts_err_begin
        ldx #s_kwstr & $FFFF
        jsr ts_puts
        jmp ts_err_end
@str:   ldy #10                 ; there already?
        lda [t3],y
        beq @add
        jsr ts_hash
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr ht_find
        bcc @add
        lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        lda #0                  ; (the callee: as for **x)
        jsr cx_head
        ldx #s_kwmulti & $FFFF
        jsr ts_puts
        lda err_b
        sta t0
        lda err_b+2
        sta t0+2
        jsr ts_print_repr
        jmp ts_err_end
@add:   jmp ht_add

; Carry set when t0 can be iterated: ts_iter would take it, or it is an
; instance whose class has __iter__ or __getitem__ (map(), filter(): their
; prelude functions iterate it in bytecode, U16b).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ts_iterable:
        jsr ts_type
        cmp #TY_ITER
        beq @yes
        cmp #TY_GEN
        beq @yes
        cmp #TY_RANGE
        beq @yes
        cmp #TY_LIST
        beq @yes
        cmp #TY_TUPLE
        beq @yes
        cmp #TY_STR
        beq @yes
        cmp #TY_DICT
        beq @yes
        cmp #TY_SET
        beq @yes
        cmp #TY_FROZENSET
        beq @yes
        cmp #TY_VIEW
        beq @yes
        jsl dn_isiter_l         ; an instance with __iter__ or __getitem__
        rts                     ; (dunders.s; its consumer is bytecode, U16b)
@yes:   sec
        rts

; ---- closures -------------------------------------------------------------
;
; A local that a nested function uses is a cell (TY_CELL) in its frame's
; slot, from the frame's start (CO_NCELL's list) or, for a
; comprehension's variable, from MAKE_CELLS where the comprehension
; starts (each run of it its own). A function's free variables are cells
; too: MAKE_FUNCTION takes them from the frame it runs in (each one's
; slot in the code's free table) into a tuple, FN_CLOSURE, and a frame
; of the function gets them after its locals. LOAD_DEREF and the others
; reach the value through the cell.

; Y = the offset of the code p1's free table (CO_NFREE entries).
; Entry A16 I16; exit A16 I16. A clobbered.
co_ftab:
        jsr vb_names            ; after the local names
        tya
        pha
        ldy #CO_NLOCALS
        lda [p1],y
        and #$00FF
        pha
        ldy #CO_NQUAL           ; and the qualname's
        lda [p1],y
        and #$00FF
        clc
        adc 1,s
        asl a
        adc 3,s
        tay
        pla
        pla
        rts

; The new frame p0 of the code p1 (its arguments bound): its cells, then
; its free variables' cells from the function at [bi_base].
; Entry A16 I16; exit A16 I16. p0, p1, t2 kept; A, X, Y, t0, p2 clobbered.
vm_cells:
        lda t2+2
        pha
        lda t2
        pha
        jsr gc_hold             ; (the frame: its slots are its contents)
        ldy #CO_NCELL
        lda [p1],y
        and #$00FF
        beq @free
        pha                     ; 3,s: cells to make
        jsr co_ftab             ; their slots: after the free table
        ldy #CO_NFREE
        lda [p1],y
        and #$00FF
        asl a
        asl a
        sta t0
        jsr co_ftab
        tya
        clc
        adc t0
        pha                     ; 1,s: the next slot's offset
@cell:  lda 3,s
        beq @cx
        dec a
        sta 3,s
        lda 1,s
        tay
        inc a
        inc a
        sta 1,s
        lda [p1],y              ; slot -> its offset in the frame
        asl a
        asl a
        adc #FR_LOCALS
        pha
        lda #8
        ldx #TY_CELL
        jsr ts_alloc            ; p0: the cell (the frame: held)
        jsr gc_tmp_top          ; p2: the frame
        ply
        lda [p2],y              ; its value so far (an argument, or 0)
        sta t0
        lda p0
        sta [p2],y
        iny
        iny
        lda [p2],y
        pha
        lda p0+2
        sta [p2],y
        ldy #4
        lda t0
        sta [p0],y
        iny
        iny
        pla
        sta [p0],y
        bra @cell
@cx:    pla
        pla
        jsr gc_tmp_top          ; p0 = the frame again
        lda p2
        sta p0
        lda p2+2
        sta p0+2
@free:  ldy #CO_NFREE           ; the closure's cells, after the locals
        lda [p1],y
        and #$00FF
        beq @x
        sta t0                  ; t0: how many
        lda f:bi_base           ; the function's closure
        sta p2
        lda f:bi_base+2
        sta p2+2
        ldy #2
        lda [p2],y
        tax
        lda [p2]
        sta p2
        stx p2+2
        ldy #FN_CLOSURE+2
        lda [p2],y
        beq @x
        tax
        dey
        dey
        lda [p2],y
        sta p2
        stx p2+2
        ldy #CO_NLOCALS         ; t0+2: the first free slot's offset
        lda [p1],y
        and #$00FF
        asl a
        asl a
        adc #FR_LOCALS
        sta t0+2
        ldx #8
@c:     lda t0
        beq @x
        dec t0
        txy
        lda [p2],y
        pha
        iny
        iny
        lda [p2],y
        ldy t0+2
        iny
        iny
        sta [p0],y
        dey
        dey
        pla
        sta [p0],y
        lda t0+2
        clc
        adc #4
        sta t0+2
        inx
        inx
        inx
        inx
        bra @c
@x:     jsr gc_drop
        pla
        sta t2
        pla
        sta t2+2
        rts

; p2 = the newest object held (gc_tmp).
; Entry A16 I16; exit A16 I16. A, X clobbered.
gc_tmp_top:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p2
        lda f:gc_tmp-2,x
        sta p2+2
        rts

; Make the function p0's closure, when its code has free variables: per
; one, the cell in the running frame's slot its free table names (0 for
; $FFFF: a global after all).
; Entry A16 I16; exit A16 I16, p0 kept. A, X, Y, t0, t1, p1, p2 clobbered.
mf_closure:
        ldy #FN_CODE
        lda [p0],y
        sta p1
        iny
        iny
        lda [p0],y
        sta p1+2
        ldy #CO_NFREE
        lda [p1],y
        and #$00FF
        beq @x
        pha                     ; 1,s: how many
        lda p0                  ; t1: the function
        sta t1
        lda p0+2
        sta t1+2
        jsr gc_hold
        lda 1,s
        jsr tp_new              ; p0: the tuple (filled before more allocation)
        jsr co_ftab
        ldx #8
@e:     lda 1,s
        beq @put
        dec a
        sta 1,s
        iny                     ; the slot it comes from
        iny
        lda [p1],y
        iny
        iny
        phy
        cmp #$FFFF
        beq @zero
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda [vm_fp],y
        sta t0
        iny
        iny
        lda [vm_fp],y
        sta t0+2
        bra @put1
@zero:  stz t0
        stz t0+2
@put1:  txy
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        ply
        inx
        inx
        inx
        inx
        bra @e
@put:   pla
        ldy #FN_CLOSURE
        lda p0
        sta [t1],y
        iny
        iny
        lda p0+2
        sta [t1],y
        jsr gc_drop
        lda t1
        sta p0
        lda t1+2
        sta p0+2
@x:     rts

; p2 = the cell in slot A of the running frame (Y: 4).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
dr_cell:
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda [vm_fp],y
        sta p2
        iny
        iny
        lda [vm_fp],y
        sta p2+2
        ldy #4
        rts

; [] -> [the value in the cell in slot u16].
op_load_deref:
        ldy #1
        lda [vm_ip],y
        jsr dr_cell
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        ora r0
        beq dr_unbound
        jmp vm_push_r0_3
; The variable in slot u16 has no value: UnboundLocalError for a local,
; NameError for a free variable, as CPython's.
dr_unbound:
        lda vm_co
        sta p1
        lda vm_co+2
        sta p1+2
        ldy #1
        lda [vm_ip],y
        pha
        ldy #CO_NLOCALS
        lda [p1],y
        and #$00FF
        sta t0
        pla
        sec
        sbc t0
        bcs @free
        adc t0                  ; a local: its name
        asl a
        sta t0
        jsr vb_names
        tya
        clc
        adc t0
        tay
        lda [p1],y
        sta err_name
        ldx #ec_unbound & $FFFF
        jmp ts_raise_fc
@free:  asl a                   ; a free variable: its name in the table
        asl a
        sta t0
        jsr co_ftab
        tya
        clc
        adc t0
        tay
        lda [p1],y
        and #$3FFF
        sta err_name
        ldx #ec_freeunb & $FFFF
        jmp ts_raise_fc

; [v] -> [], v into the cell in slot u16.
op_store_deref:
        jsr vm_pop_t0
        ldy #1
        lda [vm_ip],y
        jsr dr_cell
        lda t0
        sta [p2],y
        iny
        iny
        lda t0+2
        sta [p2],y
        jmp vm_next3

; del of the variable in slot u16's cell (unbound: as LOAD_DEREF).
op_delete_deref:
        ldy #1
        lda [vm_ip],y
        jsr dr_cell
        lda [p2],y
        iny
        iny
        ora [p2],y
        beq dr_unbound
        lda #$0000
        sta [p2],y
        dey
        dey
        sta [p2],y
        jmp vm_next3

; u16 = a constant: a tuple of the slots that get new, empty cells (a
; comprehension's variables that functions inside it use); $FFFF: none.
op_make_cells:
        ldy #1
        lda [vm_ip],y
        cmp #$FFFF
        beq @x
        asl a
        asl a
        tay
        lda [vm_k],y            ; p1: the tuple (a constant: rooted)
        sta p1
        iny
        iny
        lda [vm_k],y
        sta p1+2
        ldy #4
        lda [p1],y
        pha                     ; 3,s: how many
        lda #8
        pha                     ; 1,s: the next one's offset
@c:     lda 3,s
        beq @done
        dec a
        sta 3,s
        lda #8
        ldx #TY_CELL
        jsr ts_alloc
        lda #$0000
        ldy #4
        sta [p0],y
        iny
        iny
        sta [p0],y
        lda 1,s
        tay
        clc
        adc #4
        sta 1,s
        lda [p1],y              ; the slot (an int cell)
        lsr a
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda p0
        sta [vm_fp],y
        iny
        iny
        lda p0+2
        sta [vm_fp],y
        bra @c
@done:  pla
        pla
@x:     jmp vm_next3

; ---- a bounded repr: STATE's (pythia.s <py>(PY_REPR), mailbox #63) ---------

BREPR_MAX = 60

; r0 = repr(t0), stopped at BREPR_MAX characters (then its first
; BREPR_MAX-3 and "..."). The capture starts BREPR_MAX short of its end,
; so ts_putc's full capture is the stop: it comes to br_cut, which drops
; what the printers left on the native stack, held, and in rp_head. So a
; deep list costs BREPR_MAX levels at most, never a RecursionError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_brepr:
        tsc
        sta f:py_brs
        lda f:gc_tmpn
        sta f:py_brg
        lda f:rp_head
        sta f:py_brh
        lda #CAP_END-BREPR_MAX
        sta cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        lda #$0001
        sta f:py_brep
        jsr ts_print_repr
        lda #$0000              ; (whole)
        bra br_end
br_cut: lda f:py_brs            ; (ts_putc: the stop)
        tcs
        lda f:py_brg
        sta f:gc_tmpn
        lda f:py_brh
        sta f:rp_head
        lda #$0001              ; (cut)
br_end: pha
        lda #$0000
        sta f:py_brep
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        lda cap_n
        sec
        sbc #CAP_END-BREPR_MAX
        pha                     ; the length
        jsr str_new
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        lda #(cap_buf+CAP_END-BREPR_MAX) & $FFFF
        sta p1
        lda #^cap_buf
        sta p1+2
        pla
        jsr ts_copy
        stz cap_n
        pla
        beq @x
        lda #'.'|('.'<<8)       ; "..." over the last three
        ldy #6+BREPR_MAX-3
        sta [p0],y
        iny
        sta [p0],y
@x:     jmp str_r0

; ---- pythia.s's messages (it runs in $FC; ts_raise reads $FE) ---------------

e_execarg1: .byte "TypeError: exec() arg 1 must be a string, bytes or code object",0
e_evalarg1: .byte "TypeError: eval() arg 1 must be a string, bytes or code object",0
e_execnone: .byte "TypeError: exec() takes at least 1 positional argument (0 given)",0
e_evalnone: .byte "TypeError: eval() takes at least 1 positional argument (0 given)",0
e_compfile: .byte "TypeError: compile() missing required argument 'filename' (pos 2)",0
e_compmode: .byte "TypeError: compile() missing required argument 'mode' (pos 3)",0
e_comparg1: .byte "TypeError: compile() arg 1 must be a string, bytes or AST object",0
