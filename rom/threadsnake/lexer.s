; =====================================================================
; The lexer: source text to tokens, Python's way -- INDENT and DEDENT
; from leading whitespace, NEWLINE at the end of each logical line (none
; inside brackets, none for blank or comment-only lines), keywords as
; the first interned names.
; =====================================================================

; Start on the zero-terminated source at p1.
; Entry A16 I16; exit A16 I16. A clobbered.
lx_init:
        lda p1
        sta lx_pos
        lda p1+2
        sta lx_pos+2
        lda #$0001
        sta lx_bol
        sta lx_lastnl
        sta lx_line
        stz lx_paren
        stz lx_isp
        stz lx_ind
        stz lx_pend
        lda #$0000
        sta f:lx_altind
        rts

; Read the next token into tk (and tk_val).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
lx_next:
        lda lx_pend
        beq @nopend
        dec lx_pend
        lda #T_DEDENT
        sta tk
        rts
@nopend:
        lda lx_bol
        beq @scan
        jsr lx_indent
        bcc @scan
        rts
@scan:  lda [lx_pos]
        and #$00FF
        cmp #' '
        beq @skip
        cmp #9                  ; tab
        beq @skip
        cmp #13                 ; carriage return
        beq @skip
        cmp #12                 ; form feed
        beq @skip
        cmp #'#'
        bne @notcom
        jsr lx_to_eol
        bra @scan
@skip:  inc lx_pos
        bra @scan
@notcom:
        pha                     ; where this token starts (lx_mark)
        lda lx_pos
        sta f:lx_tok0
        lda lx_line
        sta f:lx_tokl
        lda lx_paren
        sta f:lx_tokp
        pla
        cmp #'\\'
        bne @notbs
        ldy #1                  ; backslash-newline joins lines
        lda [lx_pos],y
        and #$00FF
        cmp #10
        bne @other1
        inc lx_pos
        inc lx_pos
        inc lx_line
        bra @scan
@notbs: cmp #10
        bne @notnl
        inc lx_pos
        inc lx_line
        lda lx_paren
        bne @scan               ; inside brackets a newline is a space
        lda #$0001
        sta lx_bol
        sta lx_lastnl
        lda #T_NEWLINE
        sta tk
        rts
@notnl: cmp #0
        bne @token
        lda lx_paren            ; end of the source: NEWLINE, DEDENTs, EOF
        beq @closed
        ldx #ec_unclosed & $FFFF
        jml ts_raise_fc_l
@closed:
        lda lx_lastnl
        bne @eof
        lda #$0001
        sta lx_lastnl
        lda #T_NEWLINE
        sta tk
        rts
@eof:   lda lx_isp
        beq @end
        dec lx_isp
        dec lx_isp
        lda #T_DEDENT
        sta tk
        rts
@end:   lda #T_EOF
        sta tk
        rts
@other1:
        lda #'\\'
@token: stz lx_lastnl
        jsr lx_isdigit
        bcc @notdig
        jmp lx_number
@notdig:
        jsr lx_isident
        bcc @notid
        jmp lx_fname            ; (f'...': an f-string, T5 U4)
@notid: cmp #'<'                ; prelude.s's hidden names: <name>
        bne @notpl
        tax
        lda ts_flags
        and #TSF_PRELUDE
        beq @nopl
        ldy #1                  ; (< then a letter: not the operator)
        lda [lx_pos],y
        and #$00FF
        jsr lx_isident
        bcc @nopl
        jmp lx_name
@nopl:  txa
@notpl: cmp #'"'
        beq @str
        cmp #$27                ; '
        bne @op
@str:   tax                     ; (no prefix)
        lda #0
        sta f:lx_pfx
        txa
        jmp lx_string
@op:    jmp lx_operator

; The current token's place, for lx_seek to come back to: A = where it
; starts, X = its line, Y = the brackets open before it.
; Entry A16 I16; exit A16 I16.
lx_mark:
        lda f:lx_tokl
        tax
        lda f:lx_tokp
        tay
        lda f:lx_tok0
        rts

; Go back to a place lx_mark gave (A, X, Y; on the same logical line or
; one joined to it) and read the token there again.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
lx_seek:
        sta lx_pos
        stx lx_line
        sty lx_paren
        stz lx_bol
        stz lx_lastnl
        stz lx_pend
        jmp lx_next

; Skip tokens up to token A at the bracket depth of the current token:
; carry set there, or carry clear at the end of the line (or source).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
lx_skip:
        pha                     ; 3,s: the token wanted
        lda f:lx_tokp
        pha                     ; 1,s: the depth
@l:     lda tk
        cmp #T_NEWLINE
        beq @no
        cmp #T_EOF
        beq @no
        cmp 3,s
        bne @next
        lda f:lx_tokp
        cmp 1,s
        beq @yes
@next:  jsr lx_next
        bra @l
@yes:   pla
        pla
        sec
        rts
@no:    pla
        pla
        clc
        rts

; Skip to the end of the line (the newline itself stays).
; Entry A16 I16; exit A16 I16. A clobbered.
lx_to_eol:
@l:     lda [lx_pos]
        and #$00FF
        beq @x
        cmp #10
        beq @x
        inc lx_pos
        bra @l
@x:     rts

; At the start of a line: skip blank and comment-only lines, then
; compare the indentation with the open blocks. Carry set when that
; makes a token (INDENT, or DEDENTs with lx_pend holding the rest).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
lx_indent:
        stz lx_bol
@line:  ldx #$0000              ; column
        ldy #$0000
        lda #$0000              ; and the column at tab size 1 (CPython's
        sta f:lx_alt            ; altcol: TabError, T6a U10)
@ws:    lda [lx_pos],y
        and #$00FF
        cmp #' '
        bne @nsp
        inx
        iny
@alt:   lda f:lx_alt
        inc a
        sta f:lx_alt
        bra @ws
@nsp:   cmp #9                  ; tab: to the next multiple of 8
        bne @ntab
        txa
        ora #$0007
        inc a
        tax
        iny
        bra @alt
@ntab:  cmp #13
        beq @cr
        cmp #12
        bne @nff
@cr:    iny
        bra @ws
@nff:   cmp #'#'
        bne @ncom
@com:   iny                     ; a comment-only line
        lda [lx_pos],y
        and #$00FF
        beq @ncom
        cmp #10
        bne @com
@ncom:  cmp #10
        bne @nblank
        tya                     ; a blank line: skip it
        sec
        adc lx_pos
        sta lx_pos
        inc lx_line
        bra @line
@nblank:
        cmp #0
        bne @content
        tya                     ; end of the source: lx_next dedents
        clc
        adc lx_pos
        sta lx_pos
        clc
        rts
@content:
        tya
        clc
        adc lx_pos
        sta lx_pos
        txa
        cmp lx_ind
        bne @change
        lda f:lx_alt            ; the same level at tab size 1 too, or
        cmp f:lx_altind         ; TabError (as CPython's tokenizer)
        bne @tab0
        clc
        rts
@tab0:  brl @tab
@change:
        bcc @dedent
        lda f:lx_alt            ; deeper: deeper at tab size 1 too
        cmp f:lx_altind
        bcc @tab0
        beq @tab0
        txa
        ldx lx_isp              ; deeper: push the old level
        cpx #LX_MAX_INDENT*2
        bcs @toodeep
        pha
        lda lx_ind
        sta f:lx_indents,x
        lda f:lx_altind
        sta f:lx_altinds,x
        inx
        inx
        stx lx_isp
        pla
        sta lx_ind
        lda f:lx_alt
        sta f:lx_altind
        lda #T_INDENT
        sta tk
        sec
        rts
@toodeep:
        ldx #ec_toodeep & $FFFF
        jml ts_raise_fc_l
@dedent:
        sta nm_c                ; the new column
        stz lx_pend
@pop:   ldx lx_isp
        beq @bad
        dex
        dex
        stx lx_isp
        lda f:lx_indents,x
        sta lx_ind
        lda f:lx_altinds,x
        sta f:lx_altind
        inc lx_pend
        lda nm_c
        cmp lx_ind
        bcc @pop
        bne @bad
        lda f:lx_alt            ; the level it meets, at tab size 1 too
        cmp f:lx_altind
        bne @tab
        dec lx_pend             ; this one is delivered now
        lda #T_DEDENT
        sta tk
        sec
        rts
@bad:   ldx #ec_dedent & $FFFF
        jml ts_raise_fc_l
@tab:   ldx #ec_taberr & $FFFF
        jml ts_raise_fc_l

; Carry set when the character in A is a decimal digit.
; Entry A16 I16; exit A16 I16. A preserved.
lx_isdigit:
        cmp #'0'
        bcc @no
        cmp #'9'+1
        bcs @no
        sec
        rts
@no:    clc
        rts

; Carry set when A can start a name (with digits: when it can continue one).
; Entry A16 I16; exit A16 I16. A preserved.
lx_isident:
        cmp #'_'
        beq @yes
        cmp #'A'
        bcc @no
        cmp #'Z'+1
        bcc @yes
        cmp #'a'
        bcc @no
        cmp #'z'+1
        bcs @no
@yes:   sec
        rts
@no:    clc
        rts

; An integer literal: decimal, or hex after 0x. tk_val = its value,
; unsigned, at most $40000000 (so its negation is still an int).
; Entry A16 I16, A = the first character; exit A16 I16. A, X, Y clobbered.
lx_number:
        stz tk_val
        stz tk_val+2
        stz lx_e                ; set: a decimal starting with 0
        ldy #$0000
        cmp #'0'
        bne @dec
        ldy #1
        lda [lx_pos],y
        and #$00DF              ; upper case: 0x 0o 0b
        ldx #4
        cmp #'X'
        beq @pfx
        ldx #3
        cmp #'O'
        beq @pfx
        ldx #1
        cmp #'B'
        beq @pfx
        ldy #$0000
        inc lx_e
@dec:   lda [lx_pos],y
        and #$00FF
        cmp #'_'
        beq @dnext
        jsr lx_isdigit
        bcc @done
        and #$000F
        pha
        jsr lx_times10
        pla
        clc
        adc tk_val
        sta tk_val
        bcc @dchk
        inc tk_val+2
@dchk:  jsr lx_toobig
@dnext: iny
        bra @dec
@pfx:   stx lx_c                ; lx_c: bits per digit, lx_n: digits
        stz lx_n
        iny                     ; past the x, o or b
        bra @hget
@hnext: iny
@hget:  lda [lx_pos],y
        and #$00FF
        cmp #'_'
        beq @hnext
        jsr lx_isdigit
        bcs @hdig
        and #$00DF
        cmp #'A'
        bcc @hend
        cmp #'F'+1
        bcs @hend
        sbc #'A'-10-1           ; carry clear here: subtracts one more
        bra @hval
@hdig:  and #$000F
@hval:  pha                     ; a digit of this base? (16: 4 bits)
        lda #$0001
        ldx lx_c
@bl:    asl a
        dex
        bne @bl
        sta m0                  ; (the base)
        pla
        cmp m0
        bcs @hend
        inc lx_n
        ldx tk_val+2            ; room for the bits?
        cpx #$0400
        bcs lx_ovf
        ldx lx_c
@hsh:   asl tk_val
        rol tk_val+2
        dex
        bne @hsh
        ora tk_val
        sta tk_val
        jsr lx_toobig
        bra @hnext
@hend:  lda lx_n                ; 0x with no digits: not a number
        beq @bad
@done:  lda [lx_pos],y          ; a letter straight after is not a number
        and #$00FF
        jsr lx_isident
        bcs @bad
        lda lx_e                ; 0 then digits: only 0s are allowed
        beq @ok
        lda tk_val
        ora tk_val+2
        beq @ok
        ldx #ec_zeros & $FFFF
        jml ts_raise_fc_l
@ok:
        tya
        clc
        adc lx_pos
        sta lx_pos
        lda #T_INT
        sta tk
        rts
@bad:   ldx #ec_syntax & $FFFF
        jml ts_raise_fc_l

; tk_val = tk_val * 10, or OverflowError when that passes $40000000.
; Entry A16 I16; exit A16 I16. A clobbered.
lx_times10:
        lda tk_val+2            ; at most $06666666 can be multiplied
        cmp #$0666
        bcc @ok
        bne lx_ovf
        lda tk_val
        cmp #$6667
        bcs lx_ovf
@ok:    asl tk_val              ; x2
        rol tk_val+2
        lda tk_val+2
        pha
        lda tk_val
        asl tk_val              ; x8
        rol tk_val+2
        asl tk_val
        rol tk_val+2
        clc
        adc tk_val
        sta tk_val
        pla
        adc tk_val+2
        sta tk_val+2
        rts

; OverflowError when tk_val is past $40000000.
; Entry A16 I16; exit A16 I16. A clobbered.
lx_toobig:
        lda tk_val+2
        cmp #$4000
        bcc @ok
        bne lx_ovf
        lda tk_val
        bne lx_ovf
@ok:    rts
lx_ovf: ldx #ec_overflow & $FFFF
        jml ts_raise_fc_l

; A name or keyword (or, compiling the prelude, a <name> with its
; brackets: a name no program can spell).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
; A name, or f' or f" (F too): an f-string.
; Entry A16 I16, A = the first character; exit A16 I16. A, X, Y, p1, p2
; clobbered.
lx_fname:
        ldx #$0000              ; X: the prefix's LXP_F, LXP_R
        ldy #$0000
@p:     lda [lx_pos],y
        and #$00FF
        cmp #$27
        beq @q
        cmp #'"'
        beq @q
        ora #$0020
        cmp #'f'
        bne @r
        lda #LXP_F
        bra @add
@r:     cmp #'r'
        bne lx_name
        lda #LXP_R
@add:   sta lx_e                ; (each once, two at most)
        txa
        and lx_e
        bne lx_name
        txa
        ora lx_e
        tax
        iny
        cpy #3
        bcc @p
        bra lx_name
@q:     txa                     ; f, r, rf, fr: at the quote
        sta f:lx_pfx
        tya
        clc
        adc lx_pos
        sta lx_pos
        lda [lx_pos]
        and #$00FF
        cpx #LXP_R
        bne @f
        jmp lx_string
@f:     jmp lx_fstring
lx_name:
        ldy #$0000
@l:     iny
        lda [lx_pos],y
        and #$00FF
        jsr lx_isident
        bcs @l
        jsr lx_isdigit
        bcs @l
        cmp #'>'                ; <name>'s closing bracket
        bne @named
        lda [lx_pos]
        and #$00FF
        cmp #'<'
        bne @named
        iny
@named: lda lx_pos
        sta p1
        lda lx_pos+2
        sta p1+2
        tya
        clc
        adc lx_pos
        sta lx_pos
        tya
        jsl ts_intern_l
        cmp #KW_N
        bcs @name
        adc #T_KW
        sta tk
        rts
@name:  sta tk_val
        stz tk_val+2
        lda #T_NAME
        sta tk
        rts

; A string literal, quoted with the character in A: tk_val = a new str.
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
lx_string:
        sta lx_c
        jsr lx_triple
        stz lx_st
        jsr lx_strscan          ; count
        lda lx_n
        cmp #HEAP_BANK_END-16
        bcc @fits
        ldx #ec_memory & $FFFF
        jml ts_raise_fc_l
@fits:  clc
        adc #6+3
        and #$FFFC
        ldx #TY_STR
        jsl ts_alloc_l
        ldy #4
        lda lx_n
        sta [p0],y
        inc lx_st
        lda [lx_pos]            ; (the first quote again: a join changed it)
        and #$00FF
        sta lx_c
        jsr lx_strscan          ; store
        tya
        clc
        adc lx_pos
        sta lx_pos
        lda p0
        sta tk_val
        lda p0+2
        sta tk_val+2
        lda #T_STR
        sta tk
        rts

; An f-string at lx_pos (f, then its quote A): T_FSTR, tk_val = where
; its text starts, tk_val+2 = the bank | the quote << 8; the lexer goes
; on past its closing quote. Its fields are skipped here as the compiler
; reads them (compiler.s cp_fstring): an expression's brackets and
; strings (any quote: PEP 701's), then a spec's text and its own fields.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
lx_fstring:
        sta lx_c
        jsr lx_triple           ; (Y: past the quote, or the three)
        lda f:lx_pfx            ; the quote's byte | $80 raw | $40 triple
        and #LXP_R
        beq @nr
        lda #$80
@nr:    sta lx_e
        lda f:lx_pfx
        and #LXP_T
        beq @nt
        lda #$40
        tsb lx_e
@nt:    lda lx_c
        ora lx_e
        xba
        ora lx_pos+2
        sta tk_val+2
        tya
        clc
        adc lx_pos
        sta tk_val
@lit:   jsr @c                  ; the text
        cmp lx_c
        bne @nq
        lda f:lx_pfx            ; (a triple's: three)
        and #LXP_T
        beq @end
        lda lx_c
        xba
        ora lx_c
        cmp [lx_pos],y
        bne @lit
        iny
        iny
        bra @end
@nq:    cmp #'\\'
        bne @nb
        jsr @c                  ; (an escape: its character too)
        bra @lit
@nb:    cmp #'{'
        bne @lit
        jsr @c                  ; {{, else a field
        cmp #'{'
        beq @lit
        dey
        jsr @field
        bra @lit
@end:   tya
        clc
        adc lx_pos
        sta lx_pos
        lda #T_FSTR
        sta tk
        rts
@field: ldx #$0000              ; X: brackets open in its expression
@f:     jsr @c
        cmp #$27
        beq @str
        cmp #'"'
        beq @str
        cmp #'('
        beq @open
        cmp #'['
        beq @open
        cmp #'{'
        beq @open
        cmp #')'
        beq @shut
        cmp #']'
        beq @shut
        cmp #'}'
        bne @colon
        cpx #$0000
        beq @x
@shut:  dex
        bra @f
@open:  inx
        bra @f
@colon: cmp #':'
        bne @f
        cpx #$0000
        bne @f
@spec:  jsr @c                  ; the spec: text, and fields of its own
        cmp #'}'
        beq @x
        cmp #'{'
        bne @spec
        phx
        jsr @field
        plx
        bra @spec
@str:   sta lx_e                ; a string in the expression
@s:     jsr @c
        cmp #'\\'
        bne @s1
        jsr @c
        bra @s
@s1:    cmp lx_e
        bne @s
        bra @f
@x:     rts
@c:     lda [lx_pos],y          ; the next character (Y on); a newline
        iny                     ; (but a triple's) or the end is an
        and #$00FF              ; unterminated literal
        beq @unt
        cmp #10
        bne @cx
        lda f:lx_pfx
        and #LXP_T
        beq @unt
        inc lx_line
        lda #10
@cx:    rts
@unt:   lda lx_line
        sta err_n
        ldx #ec_unterminated & $FFFF
        jml ts_raise_fc_l

; A newline in a literal (Y at it): a triple's own, Y past it, A = 10,
; counted as a line when storing; else unterminated.
; Entry A16 I16; exit A16 I16.
lx_nl:  lda f:lx_pfx
        and #LXP_T
        beq @un
        iny
        lda lx_st
        beq @x
        inc lx_line
@x:     lda #10
        rts
@un:    lda lx_line
        sta err_n
        ldx #ec_unterminated & $FFFF
        jml ts_raise_fc_l

; A literal's quote lx_c at lx_pos: three of them (''' or """) set
; LXP_T in lx_pfx; Y = past the opening quote(s).
; Entry A16 I16; exit A16 I16. A clobbered.
lx_triple:
        lda lx_c
        xba
        ora lx_c
        ldy #1
        cmp [lx_pos],y
        bne @one
        lda f:lx_pfx
        ora #LXP_T
        sta f:lx_pfx
        ldy #3
        rts
@one:   rts

; Read the string literal at lx_pos (quote character lx_c), and any
; literals right after it (only spaces between, or inside brackets also
; newlines and comments), which join it: lx_n = the length after escapes;
; with lx_st set, the characters also go to [p0]+6. Returns Y = the
; offset just past the last closing quote.
; Entry A16 I16; exit A16 I16. A, X clobbered.
lx_strscan:
        stz lx_n
        ldy #1
        lda f:lx_pfx            ; (''' or """: three to start, U5b)
        and #LXP_T
        beq @l
        ldy #3
@l:     lda [lx_pos],y
        and #$00FF
        beq @ut
        cmp #10
        bne @nn
        jsr lx_nl               ; (a triple's own)
        bra @emit1
@nn:    iny
        cmp lx_c
        beq @jn
        cmp #'\\'
        beq @esc
@emit1: jsr @emit
        bra @l
@ut:    brl @unterm             ; (out of branch range)
@jn:    brl @join
@esc:   lda f:lx_pfx            ; raw: the backslash, and what follows as
        and #LXP_R              ; it is (a quote too: it doesn't end it)
        beq @cooked
        lda #'\\'
        jsr @emit
        lda [lx_pos],y
        and #$00FF
        beq @ut
        cmp #10
        bne @rk
        jsr lx_nl
        bra @emit1
@rk:    iny
        bra @emit1
@cooked:
        lda [lx_pos],y          ; an escape
        and #$00FF
        beq @ut
        iny
        cmp #10                 ; backslash-newline: nothing
        bne @hex
        lda lx_st
        beq @l
        inc lx_line
        bra @l
@hex:   cmp #'x'                ; \xNN
        bne @oct
        jsr @hexdig
        asl a
        asl a
        asl a
        asl a
        sta lx_e
        jsr @hexdig
        ora lx_e
        jsr @emit
        bra @l
@oct:   cmp #'0'                ; \N, \NN, \NNN octal
        bcc @named
        cmp #'7'+1
        bcs @named
        and #$0007
        sta lx_e
        ldx #2                  ; up to two more digits
@od:    lda [lx_pos],y
        and #$00FF
        cmp #'0'
        bcc @oend
        cmp #'7'+1
        bcs @oend
        and #$0007
        asl lx_e
        asl lx_e
        asl lx_e
        ora lx_e
        sta lx_e
        iny
        dex
        bne @od
@oend:  lda lx_e
        jsr @emit
        brl @l
@named: ldx #$0000
        sta lx_e
@e:     lda lx_esc,x
        and #$00FF
        beq @unknown
        cmp lx_e
        beq @known
        inx
        inx
        bra @e
@known: lda lx_esc+1,x
        jsr @emit
        brl @l
@unknown:                       ; kept as written, backslash and all
        lda #'\\'
        jsr @emit
        lda lx_e
        jsr @emit
        brl @l
@join:  lda f:lx_pfx            ; a triple ends at three quotes; a raw
        beq @join1              ; one is never joined to the next here
        and #LXP_T              ; (the compiler joins them: fstrings.s)
        beq @x0
        lda lx_c
        xba
        ora lx_c
        cmp [lx_pos],y
        beq @tend
        lda lx_c                ; (a quote inside)
        jsr @emit
        brl @l
@tend:  iny
        iny
@x0:    rts
@join1: phy                     ; another literal next? (Y: past the quote)
        stz lx_e                ; newlines crossed
@ws:    lda [lx_pos],y
        and #$00FF
        cmp #' '
        beq @wsn
        cmp #9
        beq @wsn
        cmp #13
        beq @wsn
        ldx lx_paren            ; inside brackets: newlines and comments too
        beq @what
        cmp #10
        bne @com
        inc lx_e
@wsn:   iny
        bra @ws
@com:   cmp #'#'
        bne @what
@cl:    iny                     ; to the newline, which @ws then takes
        lda [lx_pos],y
        and #$00FF
        beq @what
        cmp #10
        bne @cl
        bra @ws
@what:  cmp #'"'
        beq @q2
        cmp #$27
        bne @nj
@q2:    sta nm_c                ; (a triple next: not joined here)
        xba
        ora nm_c
        iny
        cmp [lx_pos],y
        beq @tri
        dey
        lda nm_c
        bra @next
@tri:   dey
@nj:    ply                     ; no: the literal ends at its quote
        rts
@next:  sta lx_c                ; yes: carry on in the next one
        pla                     ; (the saved Y is not needed)
        lda lx_st               ; count its lines once, when storing
        beq @nc
        lda lx_line
        clc
        adc lx_e
        sta lx_line
@nc:    iny
        brl @l
@unterm:
        lda lx_line
        sta err_n
        ldx #ec_unterminated & $FFFF
        jml ts_raise_fc_l
@hexdig:                        ; the next hex digit -> A (0-15)
        lda [lx_pos],y
        and #$00FF
        iny
        jsr lx_isdigit
        bcc @hl
        and #$000F
        rts
@hl:    ora #$0020              ; lower case
        cmp #'a'
        bcc @badx
        cmp #'f'+1
        bcs @badx
        sbc #'a'-10-1
        rts
@badx:  lda lx_line
        sta err_n
        ldx #ec_xescape & $FFFF
        jml ts_raise_fc_l
@emit:  and #$00FF
        ldx lx_st
        beq @count
        phy
        pha
        lda lx_n
        clc
        adc #6
        tay
        pla
        M8
        sta [p0],y
        M16
        ply
@count: inc lx_n
        rts

; escape character, its value
lx_esc: .byte 'n',10, 't',9, 'r',13, 'a',7, 'b',8, 'f',12, 'v',11
        .byte $5C,$5C, $27,$27, '"','"'
        .byte 0

; Punctuation and operators.
; Entry A16 I16, A = the first character; exit A16 I16. A, X, Y clobbered.
lx_operator:
        sta lx_c
        ldx #$0000
@find:  lda lx_ops,x            ; character, token, token with '=' after
        and #$00FF
        bne @cmp
        brl @other
@cmp:   cmp lx_c
        beq @hit
        inx
        inx
        inx
        bra @find
@hit:   inc lx_pos
        lda lx_ops+1,x
        and #$00FF
        sta tk
        lda lx_ops+2,x          ; is there a form with '=' after?
        and #$00FF
        beq @brackets
        sta nm_c
        lda [lx_pos]
        and #$00FF
        cmp #'='
        bne @brackets
        inc lx_pos
        lda nm_c
        sta tk
@brackets:
        lda tk
        cmp #T_LPAR             ; ( [ { open, ) ] } close
        beq @open
        cmp #T_LBRACK
        beq @open
        cmp #T_LBRACE
        bne @close
@open:  lda lx_paren
        cmp #200
        bcc @in
        jmp lx_nest
@in:
        inc lx_paren
        rts
@close: cmp #T_RPAR
        beq @rpar
        cmp #T_RBRACK
        beq @rpar
        cmp #T_RBRACE
        bne @slash
@rpar:
        lda lx_paren
        bne @in2
        jmp lx_unmatched
@in2:
        dec lx_paren
@x:     rts
@slash: cmp #T_STAR             ; ** **=
        beq @dbl
        cmp #T_LT                ; << <<=
        beq @dbl
        cmp #T_GT                ; >> >>=
        beq @dbl
        cmp #T_DSLASH           ; a lone '/' is not in the language
        bne @x
        lda [lx_pos]
        and #$00FF
        cmp #'/'
        bne @other1
        inc lx_pos
        lda [lx_pos]
        and #$00FF
        cmp #'='
        bne @x
        inc lx_pos
        lda #T_DSLASHEQ
        sta tk
        rts
@other1:
        lda #T_SLASH            ; (only a parameter list has one)
        sta tk
        rts
@dbl:   lda [lx_pos]            ; the same character again: the doubled
        and #$00FF              ; operator, and its augmented form
        cmp lx_c
        bne @x
        inc lx_pos
        lda tk
        ldx #T_DSTAR
        cmp #T_STAR
        beq @d1
        ldx #T_LSHIFT
        cmp #T_LT
        beq @d1
        ldx #T_RSHIFT
@d1:    stx tk
        lda [lx_pos]
        and #$00FF
        cmp #'='
        bne @x
        inc lx_pos
        lda tk
        clc
        adc #T_DSTAREQ-T_DSTAR
        sta tk
        rts
@other: inc lx_pos
        lda #T_OTHER
        sta tk
        rts
; Too many brackets open / a closing one with none open.
lx_nest:
        ldx #ec_parens & $FFFF
        jml ts_raise_fc_l
lx_unmatched:
        ldx #ec_unmatched & $FFFF
        jml ts_raise_fc_l

; character, its token, its token when '=' follows (0: none).
; '/' is half of '//', finished in lx_operator.
lx_ops: .byte '(', T_LPAR, 0
        .byte ')', T_RPAR, 0
        .byte ',', T_COMMA, 0
        .byte ':', T_COLON, 0
        .byte ';', T_SEMI, 0
        .byte '+', T_PLUS, T_PLUSEQ
        .byte '-', T_MINUS, T_MINUSEQ
        .byte '*', T_STAR, T_STAREQ
        .byte '%', T_PERCENT, T_PERCENTEQ
        .byte '/', T_DSLASH, 0
        .byte '=', T_ASSIGN, T_EQ
        .byte '<', T_LT, T_LE
        .byte '>', T_GT, T_GE
        .byte '!', T_BANG, T_NE
        .byte '[', T_LBRACK, 0
        .byte ']', T_RBRACK, 0
        .byte '{', T_LBRACE, 0
        .byte '}', T_RBRACE, 0
        .byte '.', T_DOT, 0
        .byte '&', T_AMP, T_AMPEQ
        .byte '|', T_PIPE, T_PIPEEQ
        .byte '^', T_CARET, T_CARETEQ
        .byte '~', T_TILDE, 0
        .byte '@', T_AT, 0
        .byte 0
