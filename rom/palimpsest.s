; =====================================================================
; PALIMPSEST -- a homebrew boot ROM for the schematic-derived IIgs.
;
; The schematic shows a 128K x 8 ROM on LROMSEL with ROMOE/A16 as A16,
; i.e. banks $FE-$FF. Bank $00 sees $FF:D000-$FFFF through the language
; card and $FF:C100-$CFFF as slot ROM space, so everything that runs in
; emulation mode lives at bank $FF addresses that mirror into bank $00.
;
; Runs mostly in 6502 emulation mode. Provides Apple II monitor entry
; points (COUT, HOME, RDKEY, GETLN, ...) at their customary addresses,
; a small machine-language monitor, and demos of the clock chip, the
; DOC, super hi-res, and a slot 6 disk boot.
; =====================================================================

; ---- zero page (Apple II conventions where they exist) ----
wndlft  = $20
wndwdth = $21
wndtop  = $22
wndbtm  = $23
ch      = $24
cv      = $25
bufl    = $26           ; disk boot buffer pointer
bufh    = $27
basl    = $28
bash    = $29
bas2l   = $2A
bas2h   = $2B
invflg  = $32
prompt  = $33
cswl    = $36
cswh    = $37
kswl    = $38
kswh    = $39
sector  = $3D           ; disk boot: next sector to read
savea   = $45
savex   = $46
savey   = $47
savep   = $48
kya     = $4A           ; KEYIN scratch
kyx     = $4B

; monitor / scratch ($E0-$FF)
cur     = $E0           ; 24-bit current address
endp    = $E3           ; 24-bit range end
val     = $E6           ; 24-bit value being parsed
digits  = $E9           ; hex digits seen in val
mode    = $EA           ; 0 = examine, ':' = deposit, '.' = range
cmdpos  = $EB
tmp     = $EC
tmp2    = $ED
num     = $F0           ; 32-bit dividend / quotient
den     = $F4           ; 32-bit divisor
rem     = $F8           ; 32-bit remainder
cnt     = $FC
cnt2    = $FD

inbuf   = $0200

; software type-ahead queue (src/rom.rs KEYQ_*): the driver-owned input
; path for agent KEY_INJECT. KEYIN drains it before the keyboard.
kqhead  = $03B0         ; next to read (KEYIN owns it)
kqtail  = $03B1         ; next to write (the producer owns it)
kqbuf   = $03B2         ; 16-byte ring
kq_rewait = $03C2       ; nonzero while Threadsnake's prompt hook holds KSW:
                        ; a key KEYIN drops waits again through it (setkbd
                        ; clears it; every other KSW keeps KEYIN's own wait)

; ---- I/O ----
kbd     = $C000
clr80store = $C000
clrramrd = $C002
clrramwrt = $C004
clr80col = $C00C
clraltch = $C00E
kbdstrb = $C010
rdvbl   = $C019
tbcolor = $C022
kmstatus = $C027
adbdata = $C026
newvideo = $C029
clockdata = $C033
clockctl = $C034
shadow  = $C035
cyareg  = $C036
sndctl  = $C03C
snddata = $C03D
sndadrl = $C03E
sndadrh = $C03F
intflag = $C046
clrvblint = $C047
txtset  = $C051
mixclr  = $C052
txtpage1 = $C054
lores   = $C056
an3on   = $C05F
lcrom   = $C082
iwmdata = $C0EC         ; slot 6 IWM: Q6L = read data

; =====================================================================
; Two builds (rom.rs): 256 KB, banks $FC-$FF as ROM 03's, with
; Threadsnake in $FD-$FE (rom/threadsnake/seam.s); and 128 KB, banks
; $FE-$FF as ROM 01's, without it (palimpsest_128k.s). A signature at the
; start of each bank so a memory dump shows what this is.
; =====================================================================
        .org $FE0000
        .ascii "PALIMPSEST homebrew IIgs ROM -- no Apple code inside"
        .byte 0

; =====================================================================
; Slot 6 ($FF:C600, seen at $00:C600): Disk II-compatible boot.
; Contract kept from the original card: X = slot*16 on entry to $0801,
; reading resumes at $C65C with ($26) = buffer and $3D = sector, and
; $0800 holds the count of sectors to load.
; =====================================================================
        .org $FFC600
slot6:  ldx #$20            ; Disk II signature bytes ($Cn01=$20 ...)
        ldy #$00
        ldx #$03
        stz $C031           ; the IWM's lines to slot 6, not the 3.5"
                            ; drives: C600G with $C031 poked (lead #16)
        stx $3C
        ldx #$60            ; slot 6
        stx bas2h           ; the original PROM kept slot*16 at $2B
        lda #$84
        sta cyareg          ; fast, but slow down while slot 6 motor runs
        lda $C089,x         ; motor on
        lda $C08A,x         ; drive 1
        lda $C08E,x         ; read mode (Q7 low)
        jsr a:recal
        lda #$00
        sta bufl
        sta sector
        lda #$08
        sta bufh
        jmp a:readsec
        .res $FFC65C-*, $EA
; ---- $C65C: read sector `sector` of the current track into (bufl) ----
readsec:
        ldx #$60
        jsr a:find_addr     ; returns with sector number in A
        cmp sector
        bne readsec
        jsr a:find_data
        bcs readsec
        ldy #$00            ; 86 auxiliary 2-bit groups -> $0300
        tya
@aux:   ldx iwmdata
        bpl @aux
        eor a:gcr_inv,x
        sta $0300,y
        iny
        cpy #86
        bne @aux
        ldy #$00            ; 256 six-bit main values -> buffer
@main:  ldx iwmdata
        bpl @main
        eor a:gcr_inv,x
        sta (bufl),y
        iny
        bne @main
@ck:    ldx iwmdata         ; checksum nibble brings the running XOR to 0
        bpl @ck
        eor a:gcr_inv,x
        bne readsec
        ldx #$00            ; merge the 2-bit groups back in
@merge: lda (bufl),y
        lsr $0300,x
        rol a
        lsr $0300,x
        rol a
        sta (bufl),y
        inx
        cpx #86
        bne @next
        ldx #$00
@next:  iny
        bne @merge
        inc bufh
        inc sector
        lda sector
        cmp $0800
        ldx #$60
        bcc readsec
        jmp $0801

; wait for D5 AA <third>; returns third byte in A
prologue:
@d5:    lda iwmdata
        bpl @d5
@isd5:  cmp #$D5
        bne @d5
@aa:    lda iwmdata
        bpl @aa
        cmp #$AA
        bne @isd5
@third: lda iwmdata
        bpl @third
        rts

find_addr:
        jsr a:prologue
        cmp #$96
        bne find_addr
        ldy #$04            ; skip volume, track (4-and-4 pairs)
@skip:  lda iwmdata
        bpl @skip
        dey
        bne @skip
@s1:    lda iwmdata
        bpl @s1
        sec
        rol a
        sta tmp
@s2:    lda iwmdata
        bpl @s2
        and tmp
        rts

; carry clear when a data prologue follows within a few nibbles
find_data:
        ldy #$20
@try:   dey
        beq @fail
@d5:    lda iwmdata
        bpl @d5
        cmp #$D5
        bne @try
@aa:    lda iwmdata
        bpl @aa
        cmp #$AA
        bne @try
@ad:    lda iwmdata
        bpl @ad
        cmp #$AD
        bne @try
        clc
        rts
@fail:  sec
        rts

; step the head out to track 0: two laps of descending phases
recal:  lda #80
        sta cnt
        lda #$03
        sta tmp
@step:  lda tmp
        asl a
        ora #$60
        tax
        lda $C081,x         ; phase on
        lda #$20
        jsr a:wait
        lda tmp
        asl a
        ora #$60
        tax
        lda $C080,x         ; phase off
        dec tmp
        lda tmp
        and #$03
        sta tmp
        dec cnt
        bne @step
        ldx #$60
        rts

; =====================================================================
; Tables in slot space ($FF:C800-$CFFF, readable from bank $00 only while
; no card's expansion ROM is switched in: so nothing COUT, KEYIN or the
; bridge reads may live here, only the disk boot's and the clock's).
; A guest must release $C800 ($CFFF) after each mailbox access, so these
; read ROM again (the Pythia driver does: pythia.s, mailbox #93).
; =====================================================================
        .org $FFC800
gcr_tab:
        .byte $96,$97,$9A,$9B,$9D,$9E,$9F,$A6,$A7,$AB,$AC,$AD,$AE,$AF,$B2,$B3
        .byte $B4,$B5,$B6,$B7,$B9,$BA,$BB,$BC,$BD,$BE,$BF,$CB,$CD,$CE,$CF,$D3
        .byte $D6,$D7,$D9,$DA,$DB,$DC,$DD,$DE,$DF,$E5,$E6,$E7,$E9,$EA,$EB,$EC
        .byte $ED,$EE,$EF,$F2,$F3,$F4,$F5,$F6,$F7,$F9,$FA,$FB,$FC,$FD,$FE,$FF

; Inverse GCR table, indexed by disk nibble.
        .org $FFC900
gcr_inv:
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 00
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 10
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 20
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 30
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 40
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 50
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 60
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 70
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00 ; 80
        .byte $00,$00,$00,$00,$00,$00,$00,$01,$00,$00,$02,$03,$00,$04,$05,$06 ; 90
        .byte $00,$00,$00,$00,$00,$00,$07,$08,$00,$00,$00,$09,$0A,$0B,$0C,$0D ; A0
        .byte $00,$00,$0E,$0F,$10,$11,$12,$13,$00,$14,$15,$16,$17,$18,$19,$1A ; B0
        .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$1B,$00,$1C,$1D,$1E ; C0
        .byte $00,$00,$00,$1F,$00,$00,$20,$21,$00,$22,$23,$24,$25,$26,$27,$28 ; D0
        .byte $00,$00,$00,$00,$00,$29,$2A,$2B,$00,$2C,$2D,$2E,$2F,$30,$31,$32 ; E0
        .byte $00,$00,$33,$34,$35,$36,$37,$38,$00,$39,$3A,$3B,$3C,$3D,$3E,$3F ; F0


mdays:  .byte 31,28,31,30,31,30,31,31,30,31,30,31

; =====================================================================
; Main firmware, $FF:D000-$F7FF (bank $00 $D000-$F7FF via LC ROM).
; =====================================================================
        .org $FFD000
reset:  sei
        cld
        stz $C031           ; the IWM's lines to slot 6 (not the 3.5" drives)
        ldx #$FF
        txs
        sec
        xce                 ; make sure we are in emulation mode
        lda lcrom           ; read ROM in the language card space
        sta clr80store
        sta clrramrd
        sta clrramwrt
        sta clr80col
        sta clraltch
        sta $C008           ; main zero page
        lda #$84
        sta cyareg          ; 2.8 MHz, slot 6 motor detect
        lda #$28            ; shadow text page 1 and hires, not SHR, and
        sta shadow          ; not text page 2: on ROM 03 boards (bit 5) it
                            ; is Threadsnake's direct page and stack, and
                            ; shadowing would slow every write to 1 MHz
                            ; (the emulated ROM 01 board has no bit 5)
        lda #$41
        sta newvideo        ; classic video
        lda #$F6
        sta tbcolor         ; white on medium blue
        lda clockctl
        and #$F0
        ora #$06
        sta clockctl        ; medium blue border
        sta txtset
        sta txtpage1
        sta an3on
        lda #$00
        sta kqhead          ; empty type-ahead queue
        sta kqtail
        sta $C041           ; no Mega II interrupts
        sta $C023           ; no VGC interrupts
        jsr setvid
        jsr setkbd
        jsr init
        jsr home
        jsr banner
        jsr chime
        jml ts_cold         ; Threadsnake's >>> (rom/threadsnake/repl.s)

banner: ldx #<msg_title
        ldy #>msg_title
        jsr puts
        jsr info
        ldx #<msg_hint
        ldy #>msg_hint
        jmp a:puts

; ---- text output ----------------------------------------------------
init:   lda #$00
        sta wndlft
        sta wndtop
        lda #40
        sta wndwdth
        lda #24
        sta wndbtm
        lda #$FF
        sta invflg
        rts

setvid: lda #<cout1
        sta cswl
        lda #>cout1
        sta cswh
        rts

setkbd: stz kq_rewait
        lda #<keyin
        sta kswl
        lda #>keyin
        sta kswh
        rts

; compute basl/bash for row cv
bascalc:
        ldy cv
        lda a:rowlo,y
        clc
        adc wndlft
        sta basl
        lda a:rowhi,y
        sta bash
        rts
; Text row base addresses: here, not in slot space ($C800-$CFFF), which
; a card's expansion ROM hides from bank $00 (the Pythia's mailbox page,
; while a session runs: every newline read zeros, and COUT wrote into
; the zero page).
rowlo:  .byte $00,$80,$00,$80,$00,$80,$00,$80
        .byte $28,$A8,$28,$A8,$28,$A8,$28,$A8
        .byte $50,$D0,$50,$D0,$50,$D0,$50,$D0
rowhi:  .byte $04,$04,$05,$05,$06,$06,$07,$07
        .byte $04,$04,$05,$05,$06,$06,$07,$07
        .byte $04,$04,$05,$05,$06,$06,$07,$07

cout:   jmp (cswl)

cout1:  sta savea
        sty savey
        stx savex
        cmp #$A0
        bcc @ctrl
        and invflg
        ldy ch
        sta (basl),y
        iny
        sty ch
        cpy wndwdth
        bcc @done
        jsr newline
@done:  lda savea
        ldy savey
        ldx savex
        rts
@ctrl:  cmp #$8D
        bne @notcr
        jsr newline
        jmp a:@done
@notcr: cmp #$88
        bne @notbs
        lda ch
        beq @done
        dec ch
        jmp a:@done
@notbs: cmp #$87
        bne @done
        jsr bell
        jmp a:@done

newline:
        lda #$00
        sta ch
        inc cv
        lda cv
        cmp wndbtm
        bcc @ok
        dec cv
        jsr scroll
@ok:    jmp a:bascalc

scroll: ldx wndtop
@row:   txa
        tay
        lda a:rowlo,y
        sta bas2l
        lda a:rowhi,y
        sta bas2h
        inx
        cpx wndbtm
        bcs @last
        lda a:rowlo,x
        sta basl
        lda a:rowhi,x
        sta bash
        ldy wndwdth
        dey
@copy:  lda (basl),y
        sta (bas2l),y
        dey
        bpl @copy
        jmp a:@row
@last:  lda bas2l
        sta basl
        lda bas2h
        sta bash
        lda #$00
        sta ch
        jmp a:clreol

clreol: ldy ch
        lda #$A0
@l:     cpy wndwdth
        bcs @x
        sta (basl),y
        iny
        jmp a:@l
@x:     rts

home:   lda wndtop
        sta cv
@row:   jsr bascalc
        lda #$00
        sta ch
        jsr clreol
        inc cv
        lda cv
        cmp wndbtm
        bcc @row
        lda wndtop
        sta cv
        lda #$00
        sta ch
        jmp a:bascalc

crout:  lda #$8D
        jmp a:cout

prbyte: pha
        lsr a
        lsr a
        lsr a
        lsr a
        jsr prhex
        pla
prhex:  and #$0F
        ora #$B0
        cmp #$BA
        bcc @p
        adc #$06
@p:     jmp a:cout

prspace:
        lda #$A0
        jmp a:cout

; print zero-terminated string at Y:X (ASCII, high bit added)
puts:   stx tmp
        sty tmp2
        ldy #$00
@l:     lda (tmp),y
        beq @x
        ora #$80
        jsr cout
        iny
        bne @l
        inc tmp2
        bne @l
@x:     rts

; print A (0-99) as two decimal digits
prdec2: ldx #$B0
@tens:  cmp #10
        bcc @ones
        sbc #10
        inx
        bne @tens
@ones:  pha
        txa
        jsr cout
        pla
        ora #$B0
        jmp a:cout

; print 16-bit value in num (emulation mode) in decimal, no leading zeros
prdec16:
        lda #$00
        sta cnt             ; digits pushed
@div:   jsr div16_10        ; num /= 10, A = remainder
        pha
        inc cnt
        lda num
        ora num+1
        bne @div
@out:   pla
        ora #$B0
        jsr cout
        dec cnt
        bne @out
        rts

; num(16) /= 10, remainder in A
div16_10:
        ldx #16
        lda #$00
@b:     asl num
        rol num+1
        rol a
        cmp #10
        bcc @n
        sbc #10
        inc num
@n:     dex
        bne @b
        rts

bell:   jsr tone
        rts

; ---- keyboard ---------------------------------------------------------
rdkey:  ldy ch
        lda (basl),y
        pha
        and #$3F
        ora #$40            ; flashing cursor over the character
        sta (basl),y
        pla
        jsr kswjmp
        rts
kswjmp: jmp (kswl)

; KEYIN: A = character under cursor on entry, restored before return.
; A typed-ahead key (the AI card's) is taken, then kept only if the card
; isn't KILLED; if it is, it goes and so does the rest of the queue: no
; queued key is taken after a KILL, whoever reads it (mailbox #77). Then
; the wait starts again: through KSW while Threadsnake's prompt hook
; (br_attkey, which polls the card) holds it (kq_rewait), else here.
keyin:  sta kya
@w:     lda kqhead          ; type-ahead first
        cmp kqtail
        bne @q
        lda kbd
        bpl @w
        sta kyx
        bit kbdstrb
        bra @got
@q:     phx
        tax
        lda kqbuf,x
        sta kyx
        txa
        inc a
        and #$0F
        sta kqhead
        plx
        jsr kq_killed
        bcc @got
        lda kq_rewait           ; (dropped: the wait again; through KSW
        beq @w                  ; while Threadsnake's prompt hook has it)
        lda kya
        jmp (kswl)
@got:   ldy ch
        lda kya
        sta (basl),y
        lda kyx
        ora #$80
        rts

; Carry set when slot 4 holds a Pythia (ID 'P', looked at each time: a
; card can be inserted at any moment) and it is KILLED (STATUS b0); then
; the type-ahead queue is emptied. Slot 4 is selected only for the look.
; A clobbered; X, Y kept.
kq_killed:
        lda $C02D
        pha
        ora #$10
        sta $C02D
        lda $C0CF
        cmp #'P'
        clc
        bne @x
        lda $C0C0
        lsr a
@x:     pla
        sta $C02D           ; (carry kept)
        bcc @r
        lda kqtail
        sta kqhead
@r:     rts

; GETLN: read a line into inbuf, prompt char in `prompt`; X = length
getln:  lda prompt
        jsr cout
getln1: ldx #$00
@key:   jsr rdkey
        cmp #$FF            ; delete
        beq @bs
        cmp #$88            ; backspace / left arrow
        beq @bs
        cmp #$8D
        beq @cr
        cmp #$A0
        bcc @key
        sta inbuf,x
        jsr cout
        inx
        cpx #$FE
        bcc @key
@cr:    lda #$8D
        sta inbuf,x
        jsr cout
        rts
@bs:    cpx #$00
        beq @key
        dex
        lda #$88
        jsr cout
        lda #$A0
        jsr cout
        lda #$88
        jsr cout
        jmp a:@key

; =====================================================================
; Machine-language monitor
;   ADDR          show 8 bytes          ADDR.END   dump range
;   ADDR:B B ..   deposit               :B B ..    continue deposit
;   ADDR G        call (RTS/RTL ok)     ? help, I info, K clock,
;   S super hi-res demo, T tone, P boot slot 6 disk, Y Threadsnake
; Addresses are up to 6 hex digits (bank + address).
; =====================================================================
monitor:
        ldx #$FF
        txs
        jsr setvid
        jsr setkbd
@line:  lda #$AA            ; '*'
        sta prompt
        jsr getln
        stx tmp
        jsr parse
        jmp a:@line

parse:  ldy #$00
        sty mode
        sty digits
        jsr clrval
        lda inbuf
        jsr upcase
        cmp #'?'|$80
        beq cmd_help
        cmp #'H'|$80
        beq cmd_help
        cmp #'I'|$80
        bne @c1
        jmp a:info
@c1:    cmp #'K'|$80
        bne @c2
        jmp a:clock
@c2:    cmp #'S'|$80
        bne @c3
        jmp a:shrdemo
@c3:    cmp #'T'|$80
        bne @c4
        jmp a:tone
@c4:    cmp #'P'|$80
        bne @c5
        jmp a:slot6
@c5:    cmp #'Y'|$80
        bne @scan
        jml ts_enter        ; Threadsnake (rom/threadsnake/repl.s)
@scan:  lda inbuf,y
        jsr upcase
        sty cmdpos
        jsr hexval
        bcs @nothex
        jsr pushdigit
        jmp a:@nextc
@nothex:
        cmp #'.'|$80
        bne @n1
        lda digits
        beq @rng
        jsr val2cur         ; range start
@rng:   lda #'.'
        sta mode
        jmp a:@nextc
@n1:    cmp #':'|$80
        bne @n2
        lda digits
        beq @dep
        jsr val2cur
@dep:   lda #':'
        sta mode
        jmp a:@nextc
@n2:    cmp #'G'|$80
        bne @n3
        jmp a:go
@n3:    pha                 ; space or Return ends a number
        jsr endvalue
        pla
        cmp #$8D
        beq @eol
@nextc: ldy cmdpos
        iny
        bne @scan
@eol:   rts

cmd_help:
        ldx #<msg_help
        ldy #>msg_help
        jmp a:puts

upcase: cmp #$E0
        bcc @x
        and #$DF
@x:     rts

; carry clear + A = 0-15 when A is a hex digit
hexval: cmp #'0'|$80
        bcc @no
        cmp #('9'|$80)+1
        bcc @dig
        cmp #'A'|$80
        bcc @no
        cmp #('F'|$80)+1
        bcs @no
        sbc #('A'|$80)-10-1
        clc
        rts
@dig:   and #$0F
        clc
        rts
@no:    sec
        rts

clrval: lda #$00
        sta val
        sta val+1
        sta val+2
        sta digits
        rts

pushdigit:
        ldx #4
@s:     asl val
        rol val+1
        rol val+2
        dex
        bne @s
        ora val
        sta val
        inc digits
        rts

val2cur:
        lda val
        sta cur
        lda val+1
        sta cur+1
        lda val+2
        sta cur+2
        jmp a:clrval

; a number just ended: act on it according to mode
endvalue:
        lda digits
        bne @have
        lda mode
        cmp #':'
        beq @x
        rts
@have:  lda mode
        cmp #':'
        bne @notdep
        lda val             ; deposit one byte, advance
        ldy #$00
        sta [cur],y
        jsr inccur
        jmp a:clrval
@notdep:
        cmp #'.'
        bne @exam
        lda val             ; dump cur..val
        sta endp
        lda val+1
        sta endp+1
        lda val+2
        sta endp+2
        jsr dump
        lda #$00
        sta mode
        jmp a:clrval
@exam:  jsr val2cur
        lda cur
        ora #$07            ; to the end of the 8-byte row
        sta endp
        lda cur+1
        sta endp+1
        lda cur+2
        sta endp+2
        jmp a:dump
@x:     rts

inccur: inc cur
        bne @x
        inc cur+1
        bne @x
        inc cur+2
@x:     rts

; dump bytes from cur through endp, 8 per line
dump:
@line:  lda cur+2
        jsr prbyte
        lda #'/'|$80
        jsr cout
        lda cur+1
        jsr prbyte
        lda cur
        jsr prbyte
        lda #'-'|$80
        jsr cout
@byte:  jsr prspace
        ldy #$00
        lda [cur],y
        jsr prbyte
        jsr lastq
        bcs @done
        jsr inccur
        lda cur
        and #$07
        bne @byte
        jsr crout
        lda kbd             ; any key stops a long dump
        bpl @line
        bit kbdstrb
        rts
@done:  jsr inccur
        jmp a:crout

; carry set when cur == endp (or past it)
lastq:  lda cur+2
        cmp endp+2
        bne @c
        lda cur+1
        cmp endp+1
        bne @c
        lda cur
        cmp endp
@c:     rts

; ADDR G: call cur (or val) -- bank 0 targets get JSR, others JSL
go:     lda digits
        beq @usecur
        jsr val2cur
@usecur:
        lda cur+2
        bne @long
        jsr @jcur
        jmp a:crout
@jcur:  jmp (cur)
@long:  phk                 ; RTL frame: bank, then return address - 1
        pea @back-1
        jml [cur]
@back:  jmp a:crout

; ---- system information ---------------------------------------------
info:   ldx #<msg_ram
        ldy #>msg_ram
        jsr puts
        jsr ramsize         ; num = KB
        jsr prdec16
        ldx #<msg_kb
        ldy #>msg_kb
        jsr puts
        ldx #<msg_adb
        ldy #>msg_adb
        jsr puts
        jsr adbversion
        jsr prbyte
        jsr crout
        ldx #<msg_time
        ldy #>msg_time
        jsr puts
        jsr clock
        rts

; count fast RAM: banks $00-$01 plus every expansion bank that holds data
; (each probed byte is put back: Threadsnake keeps its program there)
ramsize:
        lda #$02
        sta cnt
@probe: lda cnt
        sta cur+2
        lda #$00
        sta cur
        sta cur+1
        ldy #$00
        lda [cur],y
        pha                 ; what was there
        lda #$A5
        sta [cur],y
        lda [cur],y
        cmp #$A5
        bne @gone
        lda #$5A
        sta [cur],y
        lda [cur],y
        cmp #$5A
        bne @gone
        pla
        sta [cur],y
        inc cnt
        lda cnt
        cmp #$80
        bcc @probe
        bcs @end
@gone:  pla
        sta [cur],y
@end:   lda cnt             ; KB = banks * 64
        sta num
        lda #$00
        sta num+1
        ldx #6
@mul:   asl num
        rol num+1
        dex
        bne @mul
        rts

; ADB micro firmware version (command $0D)
adbversion:
        lda #$0D
        sta adbdata
@w:     lda kmstatus
        and #$20
        beq @w
        lda adbdata
        rts

; ---- clock chip ------------------------------------------------------
; one byte transfer: A = byte to send (write) or C set = read; result in A
; control bits: 7 start, 6 read, 5 chip enable (low between transactions)
rtc_send:
        sta clockdata
        lda clockctl
        and #$0F
        ora #$A0
        sta clockctl
        rts
rtc_recv:
        lda clockctl
        and #$0F
        ora #$E0
        sta clockctl
        lda clockdata
        rts
rtc_done:
        lda clockctl
        and #$0F
        sta clockctl
        rts

; read the 32-bit seconds counter into num
rtc_seconds:
        ldx #$00
@b:     txa
        asl a
        asl a
        ora #$81
        jsr rtc_send
        jsr rtc_recv
        sta num,x
        jsr rtc_done
        inx
        cpx #$04
        bne @b
        rts

; print date and time (seconds since 1904-01-01, UTC here)
clock:  jsr rtc_seconds
        clc
        xce
        rep #$30
        .a16
        .i16
        lda #86400 & $FFFF  ; den = 86400
        sta den
        lda #86400 >> 16
        sta den+2
        jsr div32           ; num = days, rem = second of day
        lda rem
        pha
        lda rem+2
        pha
        ; year
        lda #1904
        sta cnt
@year:  lda #365
        tax
        lda cnt
        and #$0003
        bne @ny
        inx
@ny:    stx tmp
        lda num
        cmp tmp
        bcc @month
        sec
        sbc tmp
        sta num
        inc cnt
        bra @year
@month: ldx #$0000
@m:     lda a:mdays,x
        and #$00FF
        cpx #$0001
        bne @nf
        pha
        lda cnt
        and #$0003
        tay
        pla
        cpy #$0000
        bne @nf
        inc a
@nf:    sta tmp
        lda num
        cmp tmp
        bcc @day
        sec
        sbc tmp
        sta num
        inx
        bra @m
@day:   inc num             ; 1-based day of month
        inx                 ; 1-based month
        stx rem             ; stash month
        sep #$30
        .a8
        .i8
        lda num
        sta rem+2           ; stash day
        ; print YYYY-MM-DD
        lda cnt
        sta tmp
        lda cnt+1
        sta tmp2
        jsr prdec_year
        lda #'-'|$80
        jsr cout
        lda rem
        jsr prdec2
        lda #'-'|$80
        jsr cout
        lda rem+2
        jsr prdec2
        lda #' '|$80
        jsr cout
        rep #$30
        .a16
        .i16
        pla                 ; second of day -> num
        sta num+2
        pla
        sta num
        lda #3600
        sta den
        stz den+2
        jsr div32           ; num = hours, rem = seconds in hour
        lda num
        pha
        lda rem
        sta num
        stz num+2
        lda #60
        sta den
        jsr div32           ; num = minutes, rem = seconds
        sep #$30
        .a8
        .i8
        pla                 ; hours (low byte); high byte left on stack
        plx
        jsr prdec2
        lda #':'|$80
        jsr cout
        lda num
        jsr prdec2
        lda #':'|$80
        jsr cout
        lda rem
        jsr prdec2
        sec
        xce
        jmp a:crout

; year in tmp/tmp2 (16-bit) -> 4 digits, emulation-safe (called with 8-bit regs)
prdec_year:
        lda tmp
        sta num
        lda tmp2
        sta num+1
        jmp a:prdec16

; 32/32 unsigned divide, native 16-bit: num /= den, rem = num % den
        .a16
        .i16
div32:  stz rem
        stz rem+2
        ldx #32
@b:     asl num
        rol num+2
        rol rem
        rol rem+2
        lda rem
        sec
        sbc den
        tay
        lda rem+2
        sbc den+2
        bcc @n
        sta rem+2
        sty rem
        inc num
@n:     dex
        bne @b
        rts
        .a8
        .i8

; ---- DOC tone ------------------------------------------------------------
; load a triangle wave into wave RAM page 0 and play it on oscillator 0
tone:   lda #$6F            ; RAM access, auto-increment, volume 15
        sta sndctl
        lda #$00
        sta sndadrl
        sta sndadrh
        ldx #$00
@w:     txa
        bmi @down
        asl a
        ora #$01
        bne @put
@down:  eor #$FF
        asl a
        ora #$01
@put:   sta snddata
        inx
        bne @w
        lda #$0F            ; DOC registers, no auto-increment
        sta sndctl
        lda #$E1
        ldx #$02            ; two oscillators
        jsr docw
        lda #$80
        ldx #$00            ; table pointer: page 0
        jsr docw
        lda #$C0
        ldx #$00            ; 256-byte table, resolution 0
        jsr docw
        lda #$40
        ldx #$C0            ; volume
        jsr docw
        lda #$00
        ldx #$02            ; freq $0102 ~ 440 Hz with 2 oscillators
        jsr docw
        lda #$20
        ldx #$01
        jsr docw
        lda #$A0
        ldx #$00            ; run, free-running
        jsr docw
        lda #12
        jsr frames
        lda #$A0
        ldx #$01            ; halt
        jmp a:docw

; DOC register A <- X
docw:   sta sndadrl
        stx snddata
        rts

; two-note boot chime
chime:  jsr tone
        lda #$0F
        sta sndctl
        lda #$00
        ldx #$83            ; up a fifth
        jsr docw
        lda #$20
        ldx #$01
        jsr docw
        lda #$A0
        ldx #$00
        jsr docw
        lda #20
        jsr frames
        lda #$A0
        ldx #$01
        jmp a:docw

; wait A video frames (rising edges of VBL)
frames: tax
@f:     lda rdvbl
        bmi @f
@v:     lda rdvbl
        bpl @v
        dex
        bne @f
        rts

; short delay: A * ~256 cycles
wait:   tay
@o:     ldx #$00
@i:     dex
        bne @i
        dey
        bne @o
        rts

; ---- super hi-res demo ------------------------------------------------
; 16 palettes of gradients, a band of palette per 8 lines, 16 stripes;
; colors cycle every frame until a key is pressed.
shrdemo:
        clc
        xce
        rep #$30
        .a16
        .i16
        ldx #$0000          ; palettes: entry i -> R = i&15, G = i>>4, B = 15-(i&15)
@pal:   txa
        lsr a
        and #$000F
        sta tmp
        xba                 ; R in bits 8-11
        sta cnt
        txa
        lsr a
        and #$00F0          ; G in bits 4-7
        ora cnt
        sta cnt
        lda #$000F
        sec
        sbc tmp
        ora cnt
        sta f:$E19E00,x
        inx
        inx
        cpx #$0200
        bne @pal
        sep #$20
        .a8
        ldx #$0000          ; SCBs: palette (line/8) & 15, 320 mode
@scb:   txa
        lsr a
        lsr a
        lsr a
        and #$0F
        sta f:$E19D00,x
        inx
        cpx #200
        bne @scb
        ldx #$0000          ; pixels: 16 stripes of 10 bytes per line
@line:  lda #$00
@stripe:
        ldy #10
@b:     sta f:$E12000,x
        inx
        dey
        bne @b
        clc
        adc #$11
        bcc @stripe         ; 16 stripes, then $FF+$11 carries out
        cpx #32000
        bcc @line
        sep #$30
        .a8
        .i8
        lda #$C1
        sta newvideo        ; super hi-res on
@cycle: lda #1
        jsr frames_n
        jsr rotate
        lda kbd
        bpl @cycle
        bit kbdstrb
        lda #$41
        sta newvideo
        sec
        xce
        jmp a:crout

; frames wrapper usable from native 8-bit mode
frames_n:
        tax
@f:     lda rdvbl
        bmi @f
@v:     lda rdvbl
        bpl @v
        dex
        bne @f
        rts

; rotate colors 1-15 of every palette by one slot (native, 8-bit on entry)
rotate: rep #$30
        .a16
        .i16
        ldx #$0000
@p:     lda f:$E19E02,x     ; save color 1
        sta tmp
        ldy #14
@c:     lda f:$E19E04,x
        sta f:$E19E02,x
        inx
        inx
        dey
        bne @c
        lda tmp
        sta f:$E19E02,x
        txa
        clc
        adc #$0004          ; skip color 0 of the next palette
        tax
        cpx #$0200
        bcc @p
        sep #$30
        .a8
        .i8
        rts

; ---- interrupts ------------------------------------------------------------
irq:    sta savea
        pla
        pha
        and #$10
        bne brk_e
        ; This clear shares the Mega II's VBL latch ($C046 bit 3) with
        ; Threadsnake's frame clock (iigs.s fr_latch, accelerators U9),
        ; and loses no frame only because the VM runs with I set (its
        ; native IRQs go to brk_e). Anyone who enables interrupts under
        ; the VM must count the frame here: fr_n += 1 when bit 3 was set.
        sta clrvblint       ; hardware IRQ: acknowledge what we know about
        lda #$00
        sta $C032
        lda savea
        rti

brk_e:  ldx #<msg_brk
        ldy #>msg_brk
        jsr puts
        tsx
        lda $0103,x         ; stacked PC high
        sta cur+1
        lda $0102,x
        sec
        sbc #$02
        sta cur
        bcs @h
        dec cur+1
@h:     lda cur+1
        jsr prbyte
        lda cur
        jsr prbyte
        jsr crout
        jmp a:monitor

native_brk:
native_irq:
nmi:    sec
        xce
        jmp a:brk_e

; ---- strings -------------------------------------------------------------
msg_title:
        .byte "  APPLE IIGS  (SCHEMATIC EMULATION)",13
        .byte "  PALIMPSEST ROM 1.0 -- HOMEBREW",13,13,0
msg_help:
        .byte "ADDR        SHOW 8 BYTES (6 HEX DIGITS",13
        .byte "            = BANK+ADDRESS)",13
        .byte "ADDR.END    DUMP A RANGE",13
        .byte "ADDR:B B .. DEPOSIT BYTES",13
        .byte "ADDR G      CALL (RTS OR RTL)",13
        .byte "I  INFO     K  CLOCK    T  TONE",13
        .byte "S  SUPER HI-RES DEMO (ANY KEY EXITS)",13
        .byte "P  BOOT SLOT 6 DISK",13
        .byte "Y  THREADSNAKE (>>>)",13,0
msg_ram:
        .byte "RAM:   ",0
msg_kb:
        .byte "K",13,0
msg_adb:
        .byte "ADB:   FIRMWARE $",0
msg_time:
        .byte "CLOCK: ",0
msg_brk:
        .byte 13,"BRK AT ",0
fw_end:                     ; bridge.s starts above this

; =====================================================================
; Apple II monitor entry points at their customary addresses.
; =====================================================================
        .org $FFFB2F
        jmp a:init
        .org $FFFC58
        jmp a:home
        .org $FFFC9C
        jmp a:clreol
        .org $FFFD0C
        jmp a:rdkey
        .org $FFFD1B
        jmp a:keyin
        .org $FFFD6A
        jmp a:getln
        .org $FFFD8E
        jmp a:crout
        .org $FFFDDA
        jmp a:prbyte
        .org $FFFDE3
        jmp a:prhex
        .org $FFFDED
        jmp a:cout
        .org $FFFDF0
        jmp a:cout1
        .org $FFFE89
        jmp a:setkbd
        .org $FFFE93
        jmp a:setvid
        .org $FFFF3A
        jmp a:bell
        .org $FFFF59
        jmp a:monitor
        .org $FFFF69
        jmp a:monitor

; ---- vectors ----
        .org $FFFFE4
        .word nmi           ; COP
        .word native_brk    ; BRK
        .word nmi           ; ABORT
        .word nmi           ; NMI
        .word 0
        .word native_irq    ; IRQ
        .org $FFFFFA
        .word nmi           ; NMI
        .word reset         ; RESET
        .word irq           ; IRQ/BRK
