//! Pythia, the inference + agent slot card (docs/inquiry/ai-card.md).
//! Each test is one Grounding criterion of the inquiry.

use iigs::machine::{normalize_rom, Machine};
use iigs::slot::pythia::Pythia;

fn gsos(rom: &str, card: Pythia) -> Option<Machine> {
    let disk = "roms/gsos604_System.Disk.po";
    let (Ok(r), Ok(d)) = (std::fs::read(rom), std::fs::read(disk)) else {
        eprintln!("skipped: needs {rom} and {disk}");
        return None;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    m.sys.insert_card(4, Box::new(card));
    m.insert_disk(0, &d, disk).unwrap();
    Some(m)
}

fn finder_menu_bar(m: &Machine) -> usize {
    let y = iigs::video::BORDER_Y + 4;
    let row = &m.sys.fb[y * iigs::video::FB_W..(y + 1) * iigs::video::FB_W];
    row.iter().filter(|&&p| p == 0xFFFFFF).count()
}

/// Criterion 3: a card with an event pending from power-on must not pull
/// /IRQ before a driver enables it, or the ROM's IRQ handler (which can't
/// clear it) hangs the boot.
#[test]
fn c3_rom01_boots_gsos_to_finder_with_busy_card_in_slot4() {
    let Some(mut m) = gsos("roms/rom01.bin", Pythia::new(4)) else { return };
    for _ in 0..9000 { m.run_frame(); }
    assert_eq!(m.sys.video.newvideo & 0x80, 0x80, "super hi-res on");
    let white = finder_menu_bar(&m);
    assert!(white > 400, "menu bar not drawn ({white} white pixels)");
}

/// A machine running a test ROM assembled from `src` (bank $FF code; the
/// source sets its own vectors), with a Pythia in slot 4.
fn driver_machine(src: &str, card: Pythia) -> Machine {
    let rom = iigs::asm::assemble(src, 0xFE_0000, 0x2_0000, 0)
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")))
        .bytes;
    let mut m = Machine::new(rom, 2);
    m.sys.insert_card(4, Box::new(card));
    m.reset();
    m
}

fn run_until_stopped(m: &mut Machine, frames: usize) {
    for _ in 0..frames {
        if m.cpu.stopped { return; }
        m.run_frame();
    }
    assert!(m.cpu.stopped, "driver did not finish in {frames} frames");
}

/// Shared pieces of the test driver: zero-page variables, the request
/// sender (CRC-16/CCITT over the payload) and the IRQ handler's frame copy.
/// Card in slot 4: registers $C0C0-$C0CF, mailbox at $C800.
const DRIVER_COMMON: &str = r#"
cur   = $00     ; text screen cursor
done  = $01
nirq  = $02
cause = $03
len   = $04
crcv  = $06     ; 2 bytes
seq   = $08
op    = $09
STATUS = $C0C0
CONTROL = $C0C1
DOORBELL = $C0C2
PAGE = $C0C3
CAUSE = $C0C4

; send: request `op` with `len` payload bytes already at $C808.
send:
        .a8
        .i8
        lda $C400           ; claim the $C800 window
        stz PAGE
        inc seq
        lda seq
        sta $C800
        stz $C801
        lda op
        sta $C802
        stz $C803
        lda len
        sta $C804
        stz $C805
        rep #$20
        .a16
        lda #$FFFF
        sta crcv
        sep #$20
        .a8
        ldx #0
@byte:  cpx len
        beq @crcdone
        rep #$20
        .a16
        lda $C808,x
        and #$00FF
        xba
        eor crcv
        ldy #8
@bit:   asl a
        bcc @nx
        eor #$1021
@nx:    dey
        bne @bit
        sta crcv
        sep #$20
        .a8
        inx
        bra @byte
@crcdone:
        lda crcv
        sta $C806
        lda crcv+1
        sta $C807
        lda op
        sta DOORBELL
        rts
"#;

/// Criterion 4: PROMPT + GENERATE from 65816 code; the Echo backend's
/// response chunks arrive by IRQ and the handler puts them on the screen.
#[test]
fn c4_mailbox_round_trip_by_irq() {
    let src = format!(r#"
        .org $FFE000
reset:  sei
        clc
        xce
        sep #$30
        .a8
        .i8
        stz cur
        stz done
        stz nirq
        stz seq
        lda #$10
        sta $C02D           ; slot 4: the card, not the mouse port
        lda $C400           ; claim the $C800 window
        stz PAGE
        ldx #0
@msg:   lda f:msg,x
        sta $C808,x
        inx
        cpx #msgend-msg
        bne @msg
        stx len
        lda #$01            ; PROMPT
        sta op
        jsr send
        stz len
        lda #$02            ; GENERATE
        sta op
        jsr send
        lda #$80            ; IRQ enable
        sta CONTROL
        cli
@wait:  lda done
        beq @wait
        stp
msg:    .byte "HELLO PYTHIA"
msgend:

irq:    pha
        phx
        phy
        inc nirq
        lda STATUS
        bpl @out
        lda CAUSE
        sta cause
        and #$01            ; response chunk
        beq @ack
        lda $C400
        lda #1
        sta PAGE
        ldx #0
@cp:    cpx $C804
        beq @end
        lda $C808,x
        ora #$80
        ldy cur
        sta $0400,y
        inc cur
        inx
        bra @cp
@end:   lda $C803           ; flags: b7 = last chunk
        bpl @ack
        lda #1
        sta done
@ack:   lda cause
        sta CAUSE           ; write-1-to-clear what we saw
@out:   ply
        plx
        pla
        rti
{common}
        .org $FFFFEE
        .word irq           ; native IRQ
        .org $FFFFFC
        .word reset
        .word irq           ; emulation IRQ/BRK
"#, common = DRIVER_COMMON);
    let mut m = driver_machine(&src, Pythia::new(4));
    run_until_stopped(&mut m, 120);
    let screen: Vec<u8> = m.sys.mem.fast[0x400..0x40C].iter().map(|b| b & 0x7F).collect();
    assert_eq!(String::from_utf8_lossy(&screen), "HELLO PYTHIA");
    assert!(m.sys.mem.fast[2] >= 2, "chunks came by IRQ ({} IRQs)", m.sys.mem.fast[2]);
    assert!(!m.sys.irq_line(), "everything acknowledged");
}
