; =====================================================================
; Objects: the heap, names, integers, and how values print.
; =====================================================================

; ---- names --------------------------------------------------------------

; Forget every name, then intern the keywords and builtins (so keyword k
; has index k). (The builtins are found by name, modules.s bt_get.)
; Entry A16 I16; exit A16 I16. A, X, Y, p1 clobbered.
nm_init:
        phb                     ; (the buckets, 8 KB: cleared with DBR on
        pea $0303               ; their bank, 8 to a pass, boot's cost)
        .assert ^nm_heads = $03, "nm_init's bank"
        plb
        plb
        ldx #(NM_HASH+1)*2-16
        lda #$0000
@clr:   sta a:nm_heads & $FFFF,x
        sta a:(nm_heads & $FFFF)+2,x
        sta a:(nm_heads & $FFFF)+4,x
        sta a:(nm_heads & $FFFF)+6,x
        sta a:(nm_heads & $FFFF)+8,x
        sta a:(nm_heads & $FFFF)+10,x
        sta a:(nm_heads & $FFFF)+12,x
        sta a:(nm_heads & $FFFF)+14,x
        txa
        sec
        sbc #16
        tax
        lda #$0000
        bcs @clr
        plb
        stz nm_count
        lda #nm_text & $FFFF
        sta nm_tp
        lda #kw_names & $FFFF
        sta p1
        lda #^kw_names
        sta p1+2
@next:  lda [p1]                ; length byte, 0 ends the list
        and #$00FF
        bne @one
        jsr mt_init             ; (the methods' table, by name)
        lda #s_xname & $FFFF    ; and "__name__" (a function's)
        sta p1
        lda #^s_xname
        sta p1+2
        lda #8
        jsr ts_intern
        sta f:nm_xname
        lda #s_lambda & $FFFF   ; and "<lambda>" (no program can spell it)
        sta p1
        lda #8
        jsr ts_intern
        sta f:nm_lambda
        lda #s_genexpr & $FFFF  ; and "<genexpr>" (likewise)
        sta p1
        lda #9
        jsr ts_intern
        sta f:nm_genexpr
        jsr ex_intern
        jmp cn_intern
@one:   inc p1
        jsr ts_intern
        dec p1
        lda [p1]
        and #$00FF
        sec                     ; + 1 for the length byte
        adc p1
        sta p1
        bra @next
; Intern the exception classes' names (exc.s), one after another from
; ex_first, and the names of their attributes (ex_anames).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ex_intern:
        lda nm_count            ; the exception classes (exc.s), one after
        sta f:ex_first          ; another from ex_first
        lda #^ex_cname
        sta p1+2
        ldx #$0000
@ex:    phx
        lda ex_cname,x          ; (zero-terminated)
        sta p1
        ldy #$0000
@el:    lda [p1],y
        and #$00FF
        beq @eln
        iny
        bra @el
@eln:   tya
        jsr ts_intern
        plx
        inx
        inx
        cpx #EX_N*2
        bne @ex
        lda #ea_names & $FFFF   ; and the names of their attributes (EA_*)
        sta p1
        ldx #$0000
@ea:    phx
        lda [p1]
        and #$00FF
        pha                     ; (its length)
        inc p1
        jsr ts_intern
        ply
        plx
        sta f:ex_anames,x
        tya
        clc
        adc p1
        sta p1
        inx
        inx
        cpx #EA_N*2
        bne @ea
        rts

; Intern the names classes use (CN_*), then the dunders' (DN_*), one
; after another from cn_first (none is a name before: a keyword's, a
; builtin's, a method's), from their strs in ROM (dunders.s cn_strs:
; NS_SIZE bytes each, the length at +4, the characters at +6).
; Entry A16 I16; exit A16 I16. A, X, Y, p1 clobbered.
cn_intern:
        lda nm_count
        sta f:cn_first
        lda #cn_strs & $FFFF
        sta p1
        lda #^cn_strs
        sta p1+2
        lda #CN_N+DN_N
@n:     pha                     ; (names left)
        ldy #4
        lda [p1],y              ; its length
        tax
        lda p1
        clc
        adc #6
        sta p1
        txa
        jsr ts_intern
        lda p1
        clc
        adc #NS_SIZE-6
        sta p1
        pla
        dec a
        bne @n
        rts

; The name of A bytes at [p1] -> A = its index, interned if new. The
; names live in their own banks (T6a U1): nm_ent (per name, where its
; text is in nm_text's bank: a length byte, then the characters) and
; nm_next (its bucket's chain); NM_HASH+1 buckets (nm_heads, bank $03).
; Entry A16 I16; exit A16 I16. X, Y, p2 clobbered.
ts_intern:
        cmp #NM_LEN_MAX+1       ; (a name's length is a byte: #11, U1b)
        bcc @len
        ldx #ec_namelong & $FFFF
        jmp ts_raise_fc
@len:   jsr nm_hash             ; (classes.s nm_find: the same source)
        lda #^nm_text
        sta p2+2
        lda nm_h
        asl a
        tax
        lda f:nm_heads,x
@chain: beq @new                ; index + 1, 0 = the end
        dec a
        sta nm_i
        asl a
        tax
        lda f:nm_ent,x          ; its text: the length, then the characters
        tax
        lda f:nm_text,x
        and #$00FF
        cmp nm_len
        bne @nextc
        txa
        inc a
        sta p2
        ldy #$0000
        M8
@cmp:   lda [p1],y
        cmp [p2],y
        bne @ne
        iny
        cpy nm_len
        bne @cmp
        M16
        lda nm_i
        rts
@ne:    M16
@nextc: lda nm_i
        asl a
        tax
        lda f:nm_next,x
        bra @chain
@new:   lda nm_count            ; room: an index, and the length byte and
        cmp #NM_MAX             ; the characters in nm_text's bank
        bcs @full
        lda nm_tp
        sec
        adc nm_len
        bcs @full
        lda nm_count
        sta nm_i
        asl a
        tax
        lda nm_tp
        sta f:nm_ent,x
        sta p2
        lda nm_h                ; link in at the head of the bucket
        asl a
        tax
        lda f:nm_heads,x
        pha
        lda nm_i
        inc a
        sta f:nm_heads,x
        asl a
        tax
        pla
        sta f:nm_next-2,x
        M8
        lda nm_len              ; the length, then the characters
        sta [p2]
        M16
        inc p2
        ldy #$0000
        M8
@cp:    lda [p1],y
        sta [p2],y
        iny
        cpy nm_len
        bne @cp
        M16
        lda nm_tp
        sec
        adc nm_len
        sta nm_tp
        inc nm_count
        lda nm_i
        rts
@full:  ldx #ec_names & $FFFF
        jmp ts_raise_fc

; A = the hash of the A bytes at [p1] (defs.s LEAF_NM_HASH; classes.s
; fc_nm_hash is its twin, checked byte for byte).
nm_hash: LEAF_NM_HASH

; Print the name with index A (an iigs native's, <text>, without its
; brackets: defs.s IG_N).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ts_putname:
        tay
        asl a
        tax
        lda f:nm_ent,x          ; its text: the length, then the characters
        tax
        inc a
        sta p2
        lda #^nm_text
        sta p2+2
        lda f:nm_text,x
        and #$00FF
        tax
        cpy #KW_N+BI_N
        bcc @all
        cpy #KW_N+BI_END
        bcs @all
        inc p2                  ; (a name never ends at a bank's end)
        dex
        dex
@all:   ldy #$0000
@l:     cpx #$0000
        beq @x
        lda [p2],y
        jsr ts_putc
        iny
        dex
        bra @l
@x:     rts

; A = the index of iigs native A's public name (A: BI_N .. BI_END-1;
; its ig_names entry without the brackets), interned on first use.
; Entry A16 I16; exit A16 I16. X, Y, p2 clobbered (p1 kept).
ig_pubname:
        clc
        adc #KW_N
        asl a
        tax
        lda p1+2
        pha
        lda p1
        pha
        lda f:nm_ent,x
        tax
        inc a                   ; past the length byte and the '<'
        inc a
        sta p1
        lda #^nm_text
        sta p1+2
        lda f:nm_text,x
        and #$00FF
        dec a
        dec a
        jsr ts_intern
        tax
        pla
        sta p1
        pla
        sta p1+2
        txa
        rts

s_xname: .byte "__name__"
s_lambda: .byte "<lambda>"
s_genexpr: .byte "<genexpr>"

; Keywords, then builtins: length-prefixed, a 0 ends the list.
kw_names:
        .byte 5,"False", 4,"None", 4,"True", 3,"and", 5,"break"
        .byte 8,"continue", 3,"def", 4,"elif", 4,"else", 2,"if", 3,"not"
        .byte 2,"or", 4,"pass", 6,"return", 5,"while", 6,"global"
        .byte 3,"for", 2,"in", 2,"is", 6,"lambda", 5,"class", 6,"import"
        .byte 4,"from", 3,"try", 6,"except", 7,"finally", 5,"raise"
        .byte 4,"with", 2,"as", 6,"assert", 3,"del", 5,"yield"
        .byte 8,"nonlocal", 5,"async", 5,"await"
bi_names:
        .byte 5,"print", 3,"len", 3,"str", 4,"peek", 4,"poke", 3,"run"
        .byte 7,"monitor", 5,"range", 4,"list", 5,"tuple", 5,"slice", 4,"dict"
        .byte 3,"set", 9,"frozenset", 4,"hash", 6,"sorted", 8,"reversed"
        .byte 9,"enumerate", 3,"zip", 3,"min", 3,"max", 3,"sum", 3,"any"
        .byte 3,"all", 3,"abs", 10,"isinstance", 4,"repr", 3,"ord", 3,"chr"
        .byte 2,"id", 3,"int", 4,"bool"
        .byte 9,"<keysort>", 9,"<mmempty>", 9,"<prelude>", 8,"<detach>"
        .byte 4,"iter", 4,"next", 4,"type", 10,"<fromkeys>" ; (prelude.s's: no program can spell them)
        .byte 4,"exec", 4,"eval", 7,"compile", 6,"pythia", 4,"<py>" ; (pythia.s)
        .byte 6,"<orig>", 7,"<isgen>", 11,"<unpackerr>", 8,"<ziperr>" ; (gens.s)
        .byte 3,"map", 6,"filter", 10,"breakpoint"
        .byte 6,"object", 9,"<mkclass>", 10,"issubclass" ; (classes.s)
        .byte 7,"getattr", 7,"hasattr", 7,"setattr", 7,"delattr"
        .byte 5,"super", 9,"<objinit>"
        .byte 12,"staticmethod", 11,"classmethod", 8,"property"
        .byte 9,"<pgetter>", 9,"<psetter>", 10,"<pdeleter>"
        .byte 4,"vars"
        .byte 7,"<objeq>", 7,"<objne>", 9,"<objrepr>", 8,"<objstr>"
        .byte 6,"<rset>", 8,"callable", 4,"<ht>", 9,"<objhash>"
        .byte 9,"<excinit>", 8,"<excstr>"
        .byte 8,"<keystr>", 6,"format", 5,"ascii"
        .byte 8,"<objfmt>", 5,"<asc>", 5,"<pmm>", 8,"<fsplit>"
        .byte 7,"globals"
        .byte 4,"open", 7,"<fread>", 10,"<filecode>" ; (T6a U5)
        .byte 5,"<imp>", 9,"<impstar>", 9,"<sysmods>", 9,"<syspath>" ; (T6a U6)
        .byte 9,"<tryread>", 8,"<newmod>", 9,"<compmod>", 10,"<modready>", 9,"<initing>"
        .byte 7,"<bisrc>", 9,"<findsrc>" ; (T6a U8, U8b)
        .byte 4,"<fw>", 4,"save"        ; (T7b U8, U9)
        .byte 3,"dir", 4,"help", 6,"locals", 5,"<sig>" ; (the agent's helpers: pause.s)
        .byte 3,"hex", 3,"bin", 3,"oct" ; (numfmt.s, graphics U0)
        .byte 9,"bytearray"             ; (bytearray.s, graphics U2)
        .byte 5,"input", 9,"<getline>"  ; (gens.s, input.s)
; ...then the iigs module's natives, builtins BI_N on (T6b, mailbox #8), in
; the same run, so builtin k is still name KW_N + k...
ig_names:
        .byte 6,"<text>", 5,"<shr>", 9,"<palette>", 5,"<scb>", 7,"<clear>"
        .byte 6,"<plot>", 7,"<pixel>", 6,"<line>", 6,"<rect>", 6,"<fill>"
        .byte 5,"<hgr>", 7,"<hplot>", 7,"<hline>", 7,"<mouse>", 6,"<tone>"
        .byte 6,"<note>", 12,"<instrument>", 11,"<wavetable>", 6,"<stop>"
        .byte 6,"<play>", 9,"<playing>"
        .byte 5,"<vbl>", 7,"<ticks>"  ; (threadsnake-graphics U6)
        .byte 6,"<blit>", 6,"<copy>"    ; (graphics U5, U6)
        .byte 8,"<sprite>", 6,"<draw>"  ; (graphics U8)
        .byte 10,"<show3200>"           ; (graphics U9)
        .byte 9,"<listdir>"             ; (the os module: modules.s bi_listdir)
        .byte 9,"<text_at>", 6,"<font>", 6,"<grab>" ; (text.s)
        .byte 8,"<events>", 6,"<wait>"  ; (events.s)
        .byte 6,"<clip>"                ; (iigs.clip: text.s)
        .byte 8,"<serial>"              ; (iigs.serial: serial.s)
        .byte 5,"<key>"                 ; (iigs.key: input.s)
; ...then the names of methods and of the attributes and keyword arguments
; builtins know (methods.s: MT_FIRST + j is the j-th).
mt_names:
        .byte 6,"append", 6,"extend", 6,"insert", 3,"pop", 6,"remove"
        .byte 5,"index", 5,"count", 7,"reverse", 4,"sort", 4,"copy"
        .byte 5,"clear", 4,"keys", 6,"values", 5,"items", 3,"get"
        .byte 10,"setdefault", 6,"update", 7,"popitem", 3,"add", 7,"discard"
        .byte 5,"union", 12,"intersection", 10,"difference"
        .byte 20,"symmetric_difference", 8,"issubset", 10,"issuperset"
        .byte 10,"isdisjoint", 5,"split", 4,"join", 5,"strip", 6,"lstrip"
        .byte 6,"rstrip", 10,"startswith", 8,"endswith", 4,"find", 5,"rfind"
        .byte 7,"replace", 5,"upper", 5,"lower", 7,"isdigit", 7,"isalpha"
        .byte 7,"isspace", 7,"isalnum", 7,"isupper", 7,"islower"
        .byte 10,"splitlines", 9,"partition", 10,"rpartition", 5,"zfill"
        .byte 5,"ljust", 5,"rjust", 6,"center", 10,"capitalize", 5,"title"
        .byte 6,"rindex"
        .byte 5,"start", 4,"stop", 4,"step", 3,"sep", 3,"end", 3,"key"
        .byte 7,"default", 8,"maxsplit", 5,"flush"
        .byte 4,"real", 4,"imag", 9,"numerator", 11,"denominator"
        .byte 19,"intersection_update", 17,"difference_update"
        .byte 27,"symmetric_difference_update"
        .byte 6,"strict", 4,"base", 6,"rsplit", 8,"fromkeys"
        .byte 4,"send", 5,"close", 5,"throw"
        .byte 8,"<format>"      ; (str.format's place: its name is the builtin's, T5 U3)
        .byte 4,"mode"          ; (iigs.shr's keyword, T6b U2)
        .byte 6,"frames", 4,"wave", 3,"vol" ; (iigs.note's, instrument's: U6a)
        .byte 1,"v", 4,"loop"   ; (iigs.play's: U6b)
        .byte 4,"mask"          ; (iigs.sprite's: graphics U8)
        .byte 2,"fg", 2,"bg", 4,"font" ; (iigs.text_at's: text.s)
        .byte 3,"xor"                   ; (iigs.rect's: modules.s xr_args)
; ...then the names gens.s's helpers use (compiled on first use, prelude.s
; gl_src), interned at boot so a program's names can't crowd them out
; (mailbox #87)
        .byte 5,"<all>", 5,"<any>", 8,"<callit>", 11,"<enumerate>", 8,"<filter>", 4,"<in>"
        .byte 6,"<list>", 5,"<map>", 7,"<notin>", 8,"<unpack>", 5,"<via>", 5,"<zip>"
        .byte 5,"<mro>", 10,"<getattr3>", 9,"<hasattr>", 7,"<callp>"
        .byte 6,"<open>", 8,"<import>"
        .byte 4,"args", 1,"f", 1,"i", 3,"its", 1,"j", 1,"n"
        .byte 3,"out", 3,"row", 1,"s", 1,"v"
        .byte 0

; ---- integers -------------------------------------------------------------

; m0 = the int cell in t0, untagged (arithmetic shift right).
; Entry A16 I16; exit A16 I16. A clobbered.
int_untag0:
        lda t0
        sta m0
        lda t0+2
        cmp #$8000              ; carry = sign
        ror a
        sta m0+2
        ror m0
        rts

; m1 = the int cell in t1, untagged.
; Entry A16 I16; exit A16 I16. A clobbered.
int_untag1:
        lda t1
        sta m1
        lda t1+2
        cmp #$8000
        ror a
        sta m1+2
        ror m1
        rts

; r0 = m0 as an int cell; OverflowError past 31 bits.
; Entry A16 I16; exit A16 I16. A clobbered.
int_tag:
        lda m0+2                ; must be -2^30 .. 2^30-1: bits 31 and 30 agree
        asl a
        eor m0+2
        bmi @ovf
        lda m0
        sec
        rol a
        sta r0
        lda m0+2
        rol a
        sta r0+2
        rts
@ovf:   ldx #ec_overflow & $FFFF
        jmp ts_raise_fc

; m0 = -m0 (32 bits).
; Entry A16 I16; exit A16 I16. A clobbered.
int_neg:
        lda #$0000
        sec
        sbc m0
        sta m0
        lda #$0000
        sbc m0+2
        sta m0+2
        rts

; m0 = |m0|, m1 = |m1|; m_sign = 1 when exactly one of them was
; negative, X = 1 when m1 was (modulo takes the divisor's sign).
; Entry A16 I16; exit A16 I16. A clobbered.
int_abs2:
        stz m_sign
        ldx #$0000
        lda m1+2
        bpl @a
        inx
        inc m_sign
        lda #$0000
        sec
        sbc m1
        sta m1
        lda #$0000
        sbc m1+2
        sta m1+2
@a:     lda m0+2
        bpl @x
        lda m_sign
        eor #$0001
        sta m_sign
        jsr int_neg
@x:     rts

; mp (64 bits) = m0 * m1, unsigned.
; Entry A16 I16; exit A16 I16. A, X clobbered.
umul32:
        stz mp+4
        stz mp+6
        lda m1
        sta mp
        lda m1+2
        sta mp+2
        ldx #32
@l:     lda mp
        lsr a
        bcc @sh                 ; carry clear: nothing to add
        lda mp+4
        clc
        adc m0
        sta mp+4
        lda mp+6
        adc m0+2
        sta mp+6
@sh:    ror mp+6
        ror mp+4
        ror mp+2
        ror mp
        dex
        bne @l
        rts

; m0 = m0 / m1, mp = m0 % m1 (32 bits), unsigned.
; m1 must not be 0.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
udiv32:
        stz mp
        stz mp+2
        ldx #32
@b:     asl m0
        rol m0+2
        rol mp
        rol mp+2
        lda mp
        sec
        sbc m1
        tay
        lda mp+2
        sbc m1+2
        bcc @n
        sta mp+2
        sty mp
        inc m0
@n:     dex
        bne @b
        rts

; dec_buf/dec_n = the decimal digits of the int cell t0, with a '-'.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, mp, m_sign clobbered.
int_dec:
        jsr int_untag0
        ldy #$0000              ; Y = characters written
        lda m0+2
        bpl @pos
        jsr int_neg
        lda #'-'
        jsr @put
@pos:   ldx #$0000              ; X = power of ten (byte offset)
        stz m_sign              ; nonzero once a digit is written
@pow:   lda #'0'
        sta mp                  ; this digit
@sub:   lda m0
        sec
        sbc pow10,x
        sta mp+2
        lda m0+2
        sbc pow10+2,x
        bcc @digit
        sta m0+2
        lda mp+2
        sta m0
        inc mp
        bra @sub
@digit: lda mp
        cmp #'0'
        bne @emit
        lda m_sign
        beq @skip
@emit:  inc m_sign
        lda mp
        jsr @put
@skip:  inx
        inx
        inx
        inx
        cpx #9*4
        bne @pow
        lda m0                  ; the units
        clc
        adc #'0'
        jsr @put
        sty dec_n
        rts
@put:   phx
        tyx
        M8
        sta f:dec_buf,x
        M16
        plx
        iny
        rts

pow10:  .dword 1000000000, 100000000, 10000000, 1000000, 100000
        .dword 10000, 1000, 100, 10

; Print the int cell t0 in decimal.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
int_print:
        jsr int_dec
        ldx #$0000
@l:     lda f:dec_buf,x
        and #$00FF
        jsr ts_putc
        inx
        cpx dec_n
        bne @l
        rts

; Copy A bytes (rounded up to even) from [p1] to [p2].
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ts_copy:
        inc a
        and #$FFFE
        beq @x
        sta cp_cn
        ldy #$0000
@l:     lda [p1],y
        sta [p2],y
        iny
        iny
        cpy cp_cn
        bne @l
@x:     rts

; ---- operators --------------------------------------------------------------

; r0 = t0 <operation A> t1, A = B_*. Raises TypeError, ZeroDivisionError
; or OverflowError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_binary:
        tax                     ; two ints: straight to the operation (int
        lda t0                  ; errors name no operand)
        and t1
        lsr a
        bcc @slow
        txa
        and #B_INPLACE-1
        asl a
        tax
        jmp (int_ops,x)
@slow:  txa
        cmp #B_INPLACE          ; augmented: noted for += in messages, and
        bcc @plain              ; a list's += and *= work in place
        sbc #B_INPLACE
        sta err_op
        lda #$0001
        bra @inpl
@plain: sta err_op
        lda #$0000
@inpl:  sta f:bin_inpl
        lda t0                  ; the operands as given, for messages
        sta err_a
        lda t0+2
        sta err_a+2
        lda t1
        sta err_b
        lda t1+2
        sta err_b+2
        lda err_op              ; is, in: their own handlers, before a
        cmp #B_IS               ; bool becomes an int
        bcc @arith
        cmp #B_NOTIN+1
        bcs @bits
        asl a
        tax
        jmp (int_ops,x)
@bits:  cmp #B_AND              ; & ^ | of two bools: a bool
        bcc @arith
        jsr bool_bits
@arith: jsr ts_bool2int
        lda t0
        and t1
        lsr a
        bcc @notints
        lda err_op              ; (a bool and an int)
        asl a
        tax
        jmp (int_ops,x)
@notints:
        jsr sb_try              ; (a set's, a view's or a dict's: no return)
        jsr str_t0
        bcc @t0notstr
        jsr str_t1
        bcc @strother
        lda err_op              ; str and str
        asl a
        tax
        jmp (str_ops,x)
@strother:                      ; str and something else
        lda err_op
        cmp #B_ADD
        bne @smul
        ldx #ec_concat & $FFFF
        jmp ts_raise_fc
@smul:  cmp #B_MUL
        beq @smul2
        brl @generic
@smul2:
        lda t1
        lsr a
        bcc @nonint
        jmp str_repeat          ; str * int
@t0notstr:
        lda err_op              ; ** << >> & ^ | of anything else: no
        cmp #B_POW
        bcc @nbits
        jmp bin_err
@nbits: jsr ts_type             ; a list or tuple
        cmp #TY_BYTES
        bne @nba
        jsl ba_binary_l         ; (bytearray.s: carry set, r0 the result)
        bcc @gen1
        rts
@gen1:  brl @generic
@nba:   cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        bne @t1str
@seq:   jmp seq_binary
@t1str: jsr str_t1
        bcc @t1seq
        lda err_op              ; something else and str
        cmp #B_MUL
        bne @generic
        lda t0
        lsr a
        bcc @nonint0
        jsr ts_swap01           ; int * str
        jmp str_repeat
@nonint0:
        jsr ts_swap_err         ; the message names the non-int
@nonint:
        jmp bin_mulseq
@t1seq: lda err_op              ; int * list, int * tuple
        cmp #B_MUL
        bne @generic
        jsr ts_type1
        cmp #TY_LIST
        beq @rep
        cmp #TY_BYTES
        bne @nbrep
        jsr ts_swap01           ; n * bytearray: as bytearray * n
        jsr ts_swap_err
        jsl ba_binary_l
        bcc @generic
        rts
@nbrep: cmp #TY_TUPLE
        bne @generic
@rep:   lda t0
        lsr a
        bcs @int1
        lda t0+2                ; an object * a list: CPython's message
        beq @generic            ; names the object (T4 U7)
        bra @nonint0
@int1:  jsr ts_swap01
        jmp seq_repeat
@generic:
        lda err_op
        cmp #B_EQ
        beq @eq
        cmp #B_NE
        beq @ne
        cmp #B_GE+1
        bcs @noop
        cmp #B_LT
        bcs @cmperr
@noop:  jmp bin_err
@cmperr:
        jsl dn_cmpother_l       ; (an instance's __lt__ ...: a frame, U12)
        ldx #ec_compare & $FFFF
        jmp ts_raise_fc
@eq:    jsr ts_eq
        jmp ret_bool
@ne:    jsr ts_eq
        jmp ret_notbool

; TypeError: unsupported operand type(s).
bin_err:
        jsl dn_arother_l        ; (an instance's __add__ ...: a frame, U13)
        ldx #ec_binop & $FFFF
        jmp ts_raise_fc
; TypeError: can't multiply sequence by non-int (err_b's type).
bin_mulseq:
        ldx #ec_mulseq & $FFFF
        jmp ts_raise_fc

str_ops: .word str_concat & $FFFF, bin_err & $FFFF, bin_mulseq & $FFFF
        .word bin_err & $FFFF, bin_err & $FFFF, str_eq & $FFFF
        .word str_ne & $FFFF, str_lt & $FFFF, str_le & $FFFF
        .word str_gt & $FFFF, str_ge & $FFFF
        .word bin_err & $FFFF, bin_err & $FFFF, bin_err & $FFFF
        .word bin_err & $FFFF, bin_err & $FFFF, bin_err & $FFFF
        .word bin_err & $FFFF, bin_err & $FFFF, bin_err & $FFFF
        .word bin_err & $FFFF
        .assert * - str_ops = (B_OR+1) * 2, "a str operation without a routine"

int_ops: .word int_add & $FFFF, int_sub & $FFFF, int_mul & $FFFF
        .word int_floordiv & $FFFF, int_mod & $FFFF, int_eq & $FFFF
        .word int_ne & $FFFF, int_lt & $FFFF, int_le & $FFFF
        .word int_gt & $FFFF, int_ge & $FFFF
        .word bin_is & $FFFF, bin_isnot & $FFFF, bin_in & $FFFF
        .word bin_notin & $FFFF, int_pow & $FFFF, int_lshift & $FFFF
        .word int_rshift & $FFFF, int_and & $FFFF, int_xor & $FFFF
        .word int_or & $FFFF
        .assert * - int_ops = (B_OR+1) * 2, "a binary operation without a routine"

; & ^ | of two bools is a bool (CPython's bool_and and the rest): when
; t0 and t1 are both True/False, r0 = the result and the caller of
; ts_binary gets it (the return address under this one is dropped);
; otherwise back, nothing changed. A = err_op (B_AND..B_OR).
; Entry A16 I16; exit A16 I16. A, X clobbered.
bool_bits:
        tax
        lda t0+2
        ora t1+2
        bne @no
        lda t0
        jsr bb_bit
        bcs @no
        sta m0
        lda t1
        jsr bb_bit
        bcs @no
        cpx #B_AND
        bne @n1
        and m0
        bra @r
@n1:    cpx #B_XOR
        bne @n2
        eor m0
        bra @r
@n2:    ora m0
@r:     lsr a                   ; carry = the bit
        pla                     ; (ts_binary's caller gets it)
        jmp ret_bool
@no:    rts
; A = 1 for C_TRUE, 0 for C_FALSE, carry clear; carry set otherwise.
bb_bit: cmp #C_TRUE
        beq @t
        cmp #C_FALSE
        bne @n
        lda #$0000
        clc
        rts
@t:     lda #$0001
        clc
        rts
@n:     sec
        rts

; Two int cells (2a + 1) combine bit by bit as a and b do.
; Entry A16 I16; exit A16 I16. A clobbered.
int_and:
        lda t0
        and t1
        sta r0
        lda t0+2
        and t1+2
        sta r0+2
        rts
int_or:
        lda t0
        ora t1
        sta r0
        lda t0+2
        ora t1+2
        sta r0+2
        rts
int_xor:
        lda t0
        eor t1
        ora #$0001
        sta r0
        lda t0+2
        eor t1+2
        sta r0+2
        rts

; a << n: ValueError for a negative n, OverflowError past 31 bits
; (0 << n is 0 for any n).
; Entry A16 I16; exit A16 I16. A, X clobbered.
int_lshift:
        jsr int_shiftn          ; X = n (0-31 here), m0 = a
        lda m0
        ora m0+2
        beq @z
        cpx #31
        bcs @ovf
@l:     txa
        beq @x
        lda m0+2                ; bits 31 and 30 must agree before each
        asl a
        eor m0+2
        bmi @ovf
        asl m0
        rol m0+2
        dex
        bra @l
@x:     jmp int_tag
@z:     lda #$0001
        sta r0
        stz r0+2
        rts
@ovf:   jmp int_ovf

; a >> n: ValueError for a negative n; arithmetic (rounds down).
; Entry A16 I16; exit A16 I16. A, X clobbered.
int_rshift:
        jsr int_shiftn
        cpx #31
        bcc @l
        ldx #31                 ; (all the bits gone: 0 or -1)
@l:     txa
        beq @x
        lda m0+2
        cmp #$8000
        ror m0+2
        ror m0
        dex
        bra @l
@x:     jmp int_tag

; m0 = the int t0; X = the int t1, a shift count: ValueError when
; negative, 31 for anything past 30.
; Entry A16 I16; exit A16 I16. A clobbered.
int_shiftn:
        lda t1+2
        bmi @neg
        bne @big
        lda t1
        lsr a
        cmp #31
        bcc @n
@big:   lda #31
@n:     tax
        jmp int_untag0
@neg:   ldx #ec_negshift & $FFFF
        jmp ts_raise_fc

; a ** n by squaring, each product through int_mul (OverflowError past
; 31 bits). A negative n would give a float: a pinned deviation.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
int_pow:
        lda t1+2
        bpl @ok
        ldx #ec_negpow & $FFFF
        jmp ts_raise_fc
@ok:    pha                     ; 7,s 5,s: n (an int cell, halved each step)
        lda t1
        pha
        lda t0+2                ; 3,s 1,s: the base
        pha
        lda t0
        pha
        lda #$0003              ; r0: the result, 1
        sta r0
        stz r0+2
@l:     lda 5,s                 ; n = 0 (cell 1): done
        cmp #$0001
        bne @bit
        lda 7,s
        beq @x
@bit:   lda 5,s                 ; the low bit of n: bit 1 of its cell
        and #$0002
        beq @sq
        lda r0                  ; result *= base
        sta t0
        lda r0+2
        sta t0+2
        lda 1,s
        sta t1
        lda 3,s
        sta t1+2
        jsr int_mul
@sq:    lda 7,s                 ; n >>= 1 (as a cell: (c >> 1) | 1)
        cmp #$8000
        ror a
        sta 7,s
        lda 5,s
        ror a
        ora #$0001
        sta 5,s
        cmp #$0001
        bne @s2
        lda 7,s
        beq @x                  ; no more bits: the base is not needed
@s2:    lda r0+2                ; base *= base
        pha
        lda r0
        pha
        lda 5,s
        sta t0
        sta t1
        lda 7,s
        sta t0+2
        sta t1+2
        jsr int_mul
        lda r0
        sta 5,s
        lda r0+2
        sta 7,s
        pla
        sta r0
        pla
        sta r0+2
        bra @l
@x:     pla
        pla
        pla
        pla
        rts

; r0 = ~t0: an int's (a bool's) -x - 1; TypeError for anything else.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ts_invert:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr ts_bool2int
        lda t0
        lsr a
        bcc @err
        lda t0                  ; ~(2a + 1) = 2(-a - 1) + 1 - ... : flip
        eor #$FFFE              ; every bit but the tag
        sta r0
        lda t0+2
        eor #$FFFF
        sta r0+2
        rts
@err:   ldx #ec_invert & $FFFF
        jmp ts_raise_fc

; True/False in t0 and t1 become the ints 1/0 (bool is an int subclass).
; Entry A16 I16; exit A16 I16. A clobbered.
ts_bool2int:
        lda t1+2
        bne @t0
        lda t1
        cmp #C_TRUE
        bne @f1
        lda #$0003
        sta t1
        bra @t0
@f1:    cmp #C_FALSE
        bne @t0
        lda #$0001
        sta t1
@t0:    lda t0+2
        bne @x
        lda t0
        cmp #C_TRUE
        bne @f0
        lda #$0003
        sta t0
        rts
@f0:    cmp #C_FALSE
        bne @x
        lda #$0001
        sta t0
@x:     rts

; r0 = True when carry is set, else False.
; Entry A16 I16; exit A16 I16. A clobbered.
ret_bool: LEAF_RET_BOOL
; r0 = False when carry is set, else True.
ret_notbool:
        lda #C_FALSE
        bcs ret_a
        lda #C_TRUE
ret_a:  sta r0
        stz r0+2
        rts

int_add:
        lda t1
        and #$FFFE
        clc
        adc t0
        sta r0
        lda t1+2
        adc t0+2
        bvs int_ovf
        sta r0+2
        rts
int_ovf:
        ldx #ec_overflow & $FFFF
        jmp ts_raise_fc

int_sub:
        lda t1
        and #$FFFE
        sta m0
        lda t0
        sec
        sbc m0
        sta r0
        lda t0+2
        sbc t1+2
        bvs int_ovf
        sta r0+2
        rts

int_mul:
        jsr int_untag0
        jsr int_untag1
        jsr int_abs2
        jsr umul32
        lda mp+4
        ora mp+6
        bne int_ovf
        lda mp+2
        bmi int_ovf
        sta m0+2
        lda mp
        sta m0
        lda m_sign
        beq @pos
        jsr int_neg
@pos:   jmp int_tag

int_floordiv:
        ldx #e_zdiv & $FFFF
        jsr int_divmod
        jmp int_tag

int_mod:
        ldx #e_zmod & $FFFF
        jsr int_divmod
        lda mp
        sta m0
        lda mp+2
        sta m0+2
        jmp int_tag

; Python's // and % of t0 by t1: m0 = the quotient (floored), mp = the
; remainder (with the divisor's sign). X = the message if t1 is 0.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
int_divmod:
        lda t1+2
        bne @nz
        lda t1
        cmp #$0001
        bne @nz
        jmp ts_raise
@nz:    jsr int_untag0
        jsr int_untag1
        jsr int_abs2
        phx                     ; 1 when the divisor is negative
        jsr udiv32
        lda m_sign
        beq @signs
        jsr int_neg             ; signs differ: -q, and floor
        lda mp
        ora mp+2
        beq @signs
        lda m0
        sec
        sbc #1
        sta m0
        lda m0+2
        sbc #0
        sta m0+2
        lda m1
        sec
        sbc mp
        sta mp
        lda m1+2
        sbc mp+2
        sta mp+2
@signs: pla
        beq @x
        lda #$0000              ; a negative divisor: so is the remainder
        sec
        sbc mp
        sta mp
        lda #$0000
        sbc mp+2
        sta mp+2
@x:     rts

; A = how t0 compares with t1 (ints): 0 greater, 1 less, 2 equal.
; Entry A16 I16; exit A16 I16.
int_cmp:
        lda t0+2
        cmp t1+2
        bne @hi
        lda t0
        cmp t1
        beq @eq
        bcc @lt
@gt:    lda #$0000
        rts
@hi:    sec
        sbc t1+2
        bvc @nv
        eor #$8000
@nv:    bpl @gt
@lt:    lda #$0001
        rts
@eq:    lda #$0002
        rts

; r0 = True when Z is set (ret_eq) / clear (ret_ne).
ret_eq: beq ret_true
        bra ret_false
ret_ne: bne ret_true
        bra ret_false

int_eq: jsr int_cmp
        cmp #2
        beq ret_true
        bra ret_false
int_ne: jsr int_cmp
        cmp #2
        bne ret_true
        bra ret_false
int_lt: jsr int_cmp
        cmp #1
        beq ret_true
        bra ret_false
int_le: jsr int_cmp
        cmp #0
        bne ret_true
        bra ret_false
int_gt: jsr int_cmp
        cmp #0
        beq ret_true
        bra ret_false
int_ge: jsr int_cmp
        cmp #1
        bne ret_true
ret_false:
        clc
        jmp ret_bool
ret_true:
        sec
        jmp ret_bool

; r0 = -t0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ts_neg:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr ts_bool2int
        lda t0
        lsr a
        bcc @err
        lda #$0002              ; -(2a+1) + 2 = 2(-a)+1
        sec
        sbc t0
        sta r0
        lda #$0000
        sbc t0+2
        bvc @ok
        jmp int_ovf
@ok:
        sta r0+2
        rts
@err:   ldx #ec_neg & $FFFF
        jmp ts_raise_fc

; r0 = +t0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ts_pos:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jsr ts_bool2int
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda t0
        lsr a
        bcs @x
        ldx #ec_pos & $FFFF
        jmp ts_raise_fc
@x:     rts

; ---- strings -----------------------------------------------------------------

; Carry set when t0 (str_t0) / t1 (str_t1) is a str.
; Entry A16 I16; exit A16 I16. A clobbered (p2 = the object when it is).
str_t0: lda t0
        sta p2
        lda t0+2
        bra str_tp2
str_t1: lda t1
        sta p2
        lda t1+2
str_tp2: LEAF_STR_TP2

; Swap t0 and t1, and err_a and err_b.
; Entry A16 I16; exit A16 I16. A clobbered.
ts_swap01:
        lda t0
        ldx t1
        sta t1
        stx t0
        lda t0+2
        ldx t1+2
        sta t1+2
        stx t0+2
ts_swap_err:
        lda err_a
        ldx err_b
        sta err_b
        stx err_a
        lda err_a+2
        ldx err_b+2
        sta err_b+2
        stx err_a+2
        rts

; p0 = a new str of A characters (not filled in); A <= STR_MAX.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
STR_MAX = HEAP_BANK_END - 16
str_new:
        cmp #STR_MAX+1
        bcc @ok
        ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@ok:    pha
        clc
        adc #6+3
        and #$FFFC
        ldx #TY_STR
        jsr ts_alloc
        pla
        ldy #4
        sta [p0],y
        rts

; Copy the characters of the str at [p1] into [p0], at offset A (in the
; characters).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
str_put:
        clc
        adc p0
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        ldy #4
        lda [p1],y
        tax                     ; X = the count
        lda p1
        clc
        adc #6
        sta p1
        ldy #$0000
        M8
@l:     cpx #$0000
        beq @x
        lda [p1],y
        sta [p2],y
        iny
        dex
        bra @l
@x:     M16
        rts

; r0 = t0 + t1, both str.
; Entry A16 I16; exit A16 I16.
str_concat:
        jsr str_lens
        lda m0
        clc
        adc m1
        bcs @big
        jsr str_new
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        lda #$0000
        jsr str_put
        lda t1
        sta p1
        lda t1+2
        sta p1+2
        lda m0
        jsr str_put
        bra str_r0
@big:   lda #$FFFF              ; (too long: str_new says so)
        jsr str_new

; r0 = p0.
; Entry A16 I16; exit A16 I16. A clobbered.
str_r0: lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; m0, m1 = the lengths of the strs t0, t1 (high words 0).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
str_lens:
        ldy #4
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        lda [p2],y
        sta m0
        lda t1
        sta p2
        lda t1+2
        sta p2+2
        lda [p2],y
        sta m1
        stz m0+2
        stz m1+2
        rts

; r0 = t0 * t1, the str t0 repeated (int t1) times.
; Entry A16 I16; exit A16 I16.
str_repeat:
        jsr int_untag1          ; m1 = the count
        lda m1+2
        bmi @empty
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta m0
        stz m0+2
        jsr umul32              ; mp = length * count
        lda mp+2
        ora mp+4
        ora mp+6
        beq @fits
        lda #$FFFF
        jsr str_new             ; too long: MemoryError
@fits:  lda mp
        jsr str_new
        stz cp_n                ; where the next copy goes
@rep:   lda cp_n
        cmp mp
        bcs str_r0
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        lda cp_n
        jsr str_put
        lda cp_n
        clc
        adc m0
        sta cp_n
        bra @rep
@empty: lda #$0000
        jsr str_new
        bra str_r0

; A = how the str t0 compares with the str t1: 0 greater, 1 less, 2 equal.
; Entry A16 I16; exit A16 I16. X, Y, p1, p2 clobbered.
str_cmp:
        jsr str_lens
        lda t0
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        lda t1
        clc
        adc #6
        sta p2
        lda t1+2
        sta p2+2
        ldx m0                  ; X = the shorter length
        cpx m1
        bcc @n
        ldx m1
@n:     ldy #$0000
        M8
@l:     cpx #$0000
        beq @len
        lda [p1],y
        cmp [p2],y
        bne @diff
        iny
        dex
        bra @l
@diff:  M16
        bcc @lt
@gt:    lda #$0000
        rts
@len:   M16                     ; a prefix of the other: the lengths decide
        lda m0
        cmp m1
        beq @eq
        bcs @gt
@lt:    lda #$0001
        rts
@eq:    lda #$0002
        rts

str_eq: jsr str_cmp
        cmp #2
        jmp ret_eq
str_ne: jsr str_cmp
        cmp #2
        jmp ret_ne
str_lt: jsr str_cmp
        cmp #1
        jmp ret_eq
str_le: jsr str_cmp
        cmp #0
        jmp ret_ne
str_gt: jsr str_cmp
        cmp #0
        jmp ret_eq
str_ge: jsr str_cmp
        cmp #1
        jmp ret_ne

; ---- values ---------------------------------------------------------------

; Python truthiness of the cell in t0: Z clear (bne) when true.
; Entry A16 I16; exit A16 I16, flags as said. A, X, Y, p2, m0, m1, mp
; clobbered.
ts_truth:
        lda t0
        lsr a
        bcc @notint
        lda t0+2                ; an int: false only for 0 (cell $00000001)
        bne @true
        lda t0
        cmp #$0001
        rts                     ; Z set iff 0
@notint:
        lda t0+2
        bne @obj
        lda t0                  ; immediates: None, False -> false
        cmp #C_NONE
        beq @false
        cmp #C_FALSE
        beq @false
@true:  lda #$0001
        rts
@false: lda #$0000
        rts
@obj:   jsr ts_type             ; an instance: its __bool__ or __len__
        jsr ty_inst             ; (dunders.s: a frame, or true), U11
        bne @len
        jsl dn_truth_l
        tax                     ; (Z: the veneer's plb took it)
        rts
@len:   jsr ts_len              ; heap object: false when its len() is 0
        bcc @true
        lda m0
        ora m0+2
        rts

; X = the address (bank $FE) of the type name of the cell in t0.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ts_typename:
        lda t0
        lsr a
        bcc @notint
        ldx #ty_int & $FFFF
        rts
@notint:
        lda t0+2
        bne @obj
        lda t0
        ldx #ty_none & $FFFF
        cmp #C_NONE
        beq @x
        ldx #ty_bool & $FFFF
        cmp #C_FALSE
        beq @x
        cmp #C_TRUE
        beq @x
        ldx #ty_notimpl & $FFFF
        cmp #C_NOTIMPL
        beq @x
        ldx #ty_desc & $FFFF    ; a method
        cmp #C_TYPEX
        bcs @type
        cmp #C_METHOD
        bcs @x
        jsr ty_is_type
        ldx #ty_builtin & $FFFF
        bcc @x
@type:  ldx #ty_type & $FFFF
@x:     rts
@obj:   lda t0
        sta p2
        lda t0+2
        sta p2+2
        lda [p2]
        and #$00FF
        cmp #TY_ITER
        beq @iter
        cmp #TY_GEN
        beq @iter
        cmp #TY_VIEW
        beq @view
        cmp #TY_EXC
        beq @exc
        cmp #TY_BOUND           ; (a Python function's: method)
        bne @heap
        ldy #6
        lda [p2],y
        beq @bi
        ldx #ty_method & $FFFF
        rts
@bi:    lda #TY_BOUND
@heap:  asl a
        tax
        lda ty_heap,x
        tax
        rts
@exc:   ldy #EX_CLASS+2         ; an exception: its class's (a class's
        lda [p2],y              ; own: as an instance's, U15)
        bne @inst
        ldy #EX_CLASS
        lda [p2],y
        jmp ex_name_x
@inst:  ldx #ty_object & $FFFF
        rts
@iter:  ldy #4                  ; an iterator: by its kind
        lda [p2],y
        asl a
        tax
        lda it_names,x
        tax
        rts
@view:  ldy #4                  ; a dict's view: by its kind (an int cell)
        lda [p2],y
        and #$FFFE
        tax
        lda vw_names,x
        tax
        rts

; X = the name ($FE) of the exception class A (a C_EXC cell).
; Entry A16 I16; exit A16 I16. A clobbered.
ex_name_x:
        sec
        sbc #C_EXC
        lsr a
        tax
        lda ex_cname,x
        tax
        rts

ty_heap: .word ty_free & $FFFF, ty_str & $FFFF, ty_code & $FFFF
        .word ty_function & $FFFF, ty_frame & $FFFF, ty_range & $FFFF
        .word 0, ty_list & $FFFF, ty_cells & $FFFF, ty_tuple & $FFFF
        .word ty_slice & $FFFF, ty_dict & $FFFF, ty_set & $FFFF
        .word ty_frozenset & $FFFF, ty_htab & $FFFF, ty_builtin & $FFFF
        .word 0, ty_cell & $FFFF, 0, 0, ty_type & $FFFF
        .word ty_object & $FFFF ; (an instance: its class's name, ts_raise)
        .word ty_super & $FFFF
        .word ty_property & $FFFF ; (a descriptor: by its kind, ts_raise)
        .word ty_module & $FFFF
        .word ty_bytes & $FFFF
        .word ty_sprite & $FFFF
        .assert * - ty_heap = TY_N * 2, "a heap type without a name"
ty_bytes: .byte "bytearray",0
ty_sprite: .byte "sprite",0
ty_cell: .byte "cell",0
ty_object: .byte "object",0
ty_super: .byte "super",0
ty_module: .byte "module",0
ty_property: .byte "property",0
vw_names: .word ty_dkeys & $FFFF, ty_dvalues & $FFFF, ty_ditems & $FFFF
ty_dkeys: .byte "dict_keys",0
ty_dvalues: .byte "dict_values",0
ty_ditems: .byte "dict_items",0
ty_dict: .byte "dict",0
ty_set:  .byte "set",0
ty_frozenset: .byte "frozenset",0
ty_htab: .byte "htab",0
ty_int:  .byte "int",0
ty_none: .byte "NoneType",0
ty_bool: .byte "bool",0
ty_builtin: .byte "builtin_function_or_method",0
ty_type: .byte "type",0

; r0 = a new str of the zero-terminated text at $FE:X.
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
str_cstr:
        phx
        ldy #$0000              ; its length
@n:     lda a:0,x
        and #$00FF
        beq @len
        inx
        iny
        bra @n
@len:   tya
        pha
        jsr str_new
        ply                     ; (the length)
        plx
        phy
        ldy #6
@c:     lda 1,s
        beq @x
        dec a
        sta 1,s
        lda a:0,x
        M8
        sta [p0],y
        M16
        inx
        iny
        bra @c
@x:     pla
        jmp str_r0

; Print the immediate cell t0 that is not None, True or False: a type,
; <class 'NAME'>; a builtin, <built-in function NAME>; a method,
; <method 'NAME' of 'TYPE' objects>.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
pr_immediate:
        lda t0
        cmp #C_EXC
        bcs @exc
        cmp #C_TYPEX
        bcs @tx
        cmp #C_METHOD
        bcs @meth
        jsr ty_is_type
        bcs @bt
        ldx #s_builtin & $FFFF  ; <built-in function NAME>
        jsr ts_puts
        jsr pr_biname
        lda #'>'
        jmp ts_putc
@bt:    jsr pr_class0
        jsr pr_biname
        bra @close
@tx:    jsr pr_class0
        lda t0
        sec
        sbc #C_TYPEX
        lsr a
        lsr a
        jsr tx_name
        jsr ts_puts
@close: ldx #s_class1 & $FFFF
        jmp ts_puts
@exc:   jsr pr_class0           ; an exception class
        lda t0
        jsr ex_name_x
        jsr ts_puts
        bra @close
@meth:  ldx #s_method0 & $FFFF  ; <method 'lower' of 'str' objects>
        jsr ts_puts
        lda t0
        sec
        sbc #C_METHOD
        tax                     ; (entry k * 4: mt_tab's)
        phx
        jsr mu_name
        plx
        lda mt_tab,x
        and #$007F
        asl a
        tax
        lda mr_names,x
        pha
        ldx #s_method1 & $FFFF
        jsr ts_puts
        plx
        jsr ts_puts
        ldx #s_method2 & $FFFF
        jmp ts_puts
pr_class0:
        ldx #s_class0 & $FFFF
        jmp ts_puts
pr_biname:
        lda t0
        sec
        sbc #C_BUILTIN
        lsr a
        lsr a
        clc
        adc #KW_N
        jmp ts_putname
s_class0: .byte "<class '",0
s_class1: .byte "'>",0
s_method0: .byte "<method '",0
s_method1: .byte "' of '",0
s_method2: .byte "' objects>",0
ty_free: .byte "free",0
ty_str:  .byte "str",0
ty_code: .byte "code",0
ty_function: .byte "function",0
ty_frame: .byte "frame",0
ty_range: .byte "range",0
ty_list: .byte "list",0
ty_cells: .byte "cells",0
ty_tuple: .byte "tuple",0
ty_slice: .byte "slice",0

; Print str(v) for the cell in t0.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ts_print_value:
        lda t0
        lsr a
        bcc @notint
        jmp int_print
@notint:
        lda t0+2
        bne @obj
        lda t0
        ldx #s_none & $FFFF
        cmp #C_NONE
        beq @puts
        ldx #s_false & $FFFF
        cmp #C_FALSE
        beq @puts
        ldx #s_true & $FFFF
        cmp #C_TRUE
        beq @puts
        cmp #C_NOTIMPL          ; NotImplemented: its name (T4 U7)
        bne @nni
        lda f:cn_first
        clc
        adc #DN_NOTIMPL
        jmp ts_putname
@nni:   jmp pr_immediate
@puts:  jmp ts_puts
@obj:   lda t0
        sta p2
        lda t0+2
        sta p2+2
        lda [p2]
        and #$00FF
        cmp #TY_STR
        bne @other
        ldy #4                  ; the characters
        lda [p2],y
        tax
        ldy #6
@c:     cpx #$0000
        beq @x
        lda [p2],y
        jsr ts_putc
        iny
        dex
        bra @c
@x:     rts
@other: cmp #TY_RANGE
        bne @nrange
        jmp rg_print
@nrange:
        cmp #TY_SLICE
        bne @nslice
        jmp sl_print
@nslice:
        cmp #TY_BOUND
        bne @nview
        jmp mt_print_bound
@nview: cmp #TY_VIEW
        bne @nbound
        jmp vw_print
@nbound:
        cmp #TY_DICT
        bcc @nht
        cmp #TY_FROZENSET+1
        bcs @nht
        jmp ht_print
@nht:   cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        bne @nseq
@seq:   jmp seq_print
@nseq:
        cmp #TY_GEN
        bne @nexc
        jmp gen_print           ; (gens.s)
@nexc:  cmp #TY_EXC
        bne @ncls
        jsl ex_pval_l           ; (exc.s)
        rts
@ncls:  cmp #TY_INST
        beq @inst
        cmp #TY_SUPER
        bne @ncls2
@inst:  jsl cl_print_inst_l     ; (classes.s: and super's)
        rts
@ncls2: cmp #TY_CLASS
        bne @ngen
        lda t0+2                ; <class '__main__.QUALNAME'> (t0 kept)
        pha
        lda t0
        pha
        jsr pr_class0
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        jsl cl_putmod_l         ; (its __module__, '.')
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #CL_QUAL
        lda [p2],y
        sta t0
        ldy #CL_QUAL+2
        lda [p2],y
        sta t0+2
        jsr ts_print_value
        pla
        sta t0
        pla
        sta t0+2
        ldx #s_class1 & $FFFF
        jmp ts_puts
@ngen:  cmp #TY_FUNC
        bne @nfn
        ldx #s_function & $FFFF ; <function QUALNAME>
        jsr ts_puts
        lda p1+2
        pha
        lda p1
        pha
        ldy #FN_CODE
        lda [p2],y
        sta p1
        ldy #FN_CODE+2
        lda [p2],y
        sta p1+2
        jsr fn_qual
        pla
        sta p1
        pla
        sta p1+2
        lda #'>'
        jmp ts_putc
@nfn:   cmp #TY_MODULE
        bne @nmod
        jmp mo_print
@nmod:  cmp #TY_BYTES
        bne @gen
        jsl ba_print_l          ; (bytearray.s, $FD)
        rts
@gen:   lda #'<'                ; <TYPE object>
        jsr ts_putc
        jsr ts_typename
        jsr ts_puts
        ldx #s_object & $FFFF
        jmp ts_puts

; Print repr(v) for the cell in t0: as str(v), but a str is quoted. The
; one routine for an element's repr (T4: an instance's __repr__ leaves
; through ts_frame_needed).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
ts_print_repr:
        jsr str_t0
        bcs @str
        jsr ts_type
        cmp #TY_EXC
        beq @exc
        jmp ts_print_value
@exc:   jsl ex_prval_l          ; (exc.s)
        rts
@str:   ldy #4                  ; which quotes does it hold?
        lda [p2],y
        sta m0+2                ; the length
        stz m0                  ; bit 0: has ', bit 1: has "
        ldy #6
        ldx m0+2
@scan:  cpx #$0000
        beq @pick
        lda [p2],y
        and #$00FF
        cmp #$27
        bne @dq
        lda #1
        tsb m0
@dq:    cmp #'"'
        bne @sn
        lda #2
        tsb m0
@sn:    iny
        dex
        bra @scan
@pick:  lda #$27                ; ' unless it holds ' and not "
        ldx m0
        cpx #1
        bne @q
        lda #'"'
@q:     sta m0                  ; the quote
        jsr ts_putc
        ldy #6
        ldx m0+2
@c:     cpx #$0000
        beq @end
        lda [p2],y
        and #$00FF
        jsr ts_putc_repr
        iny
        dex
        bra @c
@end:   lda m0
        jmp ts_putc

; Print the character A as it appears inside a repr quoted with m0.
; Entry A16 I16; exit A16 I16. A clobbered.
ts_putc_repr:
        cmp #$5C
        beq @esc
        cmp m0
        beq @esc
        cmp #10
        bne @r
        lda #'n'
        bra @esc
@r:     cmp #13
        bne @t
        lda #'r'
        bra @esc
@t:     cmp #9
        bne @ctl
        lda #'t'
@esc:   pha
        lda #$5C
        jsr ts_putc
        pla
        jmp ts_putc
@ctl:   cmp #' '
        bcc @hex
        cmp #$7F
        bcs @hex
        jmp ts_putc
@hex:   pha                     ; \xNN
        lda #$5C
        jsr ts_putc
        lda #'x'
        jsr ts_putc
        lda 1,s
        lsr a
        lsr a
        lsr a
        lsr a
        jsr @nib
        pla
@nib:   and #$000F
        cmp #10
        bcc @d
        adc #'a'-'0'-10-1
@d:     adc #'0'
        jmp ts_putc

s_none:  .byte "None",0
s_false: .byte "False",0
s_true:  .byte "True",0
s_builtin: .byte "<built-in function ",0
s_function: .byte "<function ",0
s_object: .byte " object>",0
