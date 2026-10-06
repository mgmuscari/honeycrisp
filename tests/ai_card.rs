//! Pythia, the inference + agent slot card (docs/inquiry/ai-card.md).
//! Each test is one Grounding criterion of the inquiry.

use iigs::machine::{normalize_rom, Machine};
use iigs::slot::pythia::backend::{Echo, Event};
use iigs::slot::pythia::{Action, AuditEntry, Pythia, Verdict};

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

/// Driver that vets agent proposals against a resident allowlist (address
/// ranges; deny by default), performs allowed SOFT_SWITCH actions and
/// answers every proposal with a RESULT. Stops after `stop_after` proposals.
fn agent_driver(stop_after: u8) -> String {
    format!(r#"
pseq  = $10     ; 2 bytes
ptr   = $12     ; 2 bytes
rw    = $14
wval  = $15
verdict = $16
value = $17
        .org $FFE000
reset:  sei
        clc
        xce
        sep #$30
        .a8
        .i8
        ldx #$1F
@clr:   stz $00,x
        dex
        bpl @clr
        lda #$10
        sta $C02D
        lda $C050           ; graphics: the agent will ask for text
        lda #$80
        sta CONTROL
        cli
@wait:  lda done
        cmp #{stop_after}
        bne @wait
        stp

irq:    pha
        phx
        phy
        inc nirq
        lda STATUS
        bpl @out
        lda CAUSE
        sta cause
        and #$02            ; agent proposal
        beq @ack
        jsr vet
@ack:   lda cause
        sta CAUSE
@out:   ply
        plx
        pla
        rti

vet:    lda $C400
        lda #1
        sta PAGE
        lda $C800
        sta pseq
        lda $C801
        sta pseq+1
        lda #1              ; verdict: denied unless allowed below
        sta verdict
        stz value
        lda $C808
        cmp #3              ; only SOFT_SWITCH is ever performed here
        bne @reply
        lda $C809
        sta ptr
        lda $C80A
        sta ptr+1
        lda $C80B
        sta rw
        lda $C80C
        sta wval
        ldx #0
@rng:   rep #$20
        .a16
        lda f:allow,x
        beq @den
        lda ptr
        cmp f:allow,x
        bcc @next
        lda f:allow+2,x
        cmp ptr
        bcc @next
        sep #$20
        .a8
        bra @ok
@next:  .a16
        inx
        inx
        inx
        inx
        bra @rng
@den:   sep #$20
        .a8
        bra @reply
@ok:    lda rw
        beq @rd
        lda wval
        sta (ptr)
        bra @exe
@rd:    lda (ptr)
        sta value
@exe:   stz verdict
@reply: lda $C400
        stz PAGE
        lda pseq
        sta $C808
        lda pseq+1
        sta $C809
        lda verdict
        sta $C80A
        lda value
        sta $C80B
        lda #4
        sta len
        lda #4              ; RESULT
        sta op
        jsr send
        inc done
        rts

allow:  .word $C050, $C057  ; video mode switches
        .word 0
{common}
        .org $FFFFEE
        .word irq
        .org $FFFFFC
        .word reset
        .word irq
"#, common = DRIVER_COMMON)
}

/// Criterion 5: the driver performs an allowed SOFT_SWITCH $C051 (text on),
/// refuses SOFT_SWITCH $C0E9 (disk motor on): the refusal is audited and
/// $C0E9 never reaches the bus.
#[test]
fn c5_mediated_agent_allows_c051_and_never_touches_c0e9() {
    let card = Pythia::with_backend(4, Box::new(Echo::scripted([
        Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None }),
        Event::Propose(Action::SoftSwitch { addr: 0xC0E9, write: None }),
    ])));
    let audit = card.audit();
    let mut m = driver_machine(&agent_driver(2), card);
    m.sys.io_log = Some(vec![]);
    run_until_stopped(&mut m, 120);
    assert!(m.sys.video.text, "allowed $C051 performed");
    let log = m.sys.io_log.take().unwrap();
    assert!(log.iter().any(|e| e.0 == 0xC051));
    assert!(!log.iter().any(|e| e.0 == 0xC0E9), "denied $C0E9 reached the bus");
    assert!(!m.sys.iwm.motor_on());
    let a = audit.entries();
    assert_eq!(a, vec![
        AuditEntry::Proposed { seq: 1, action: Action::SoftSwitch { addr: 0xC051, write: None } },
        AuditEntry::Verdict { seq: 1, verdict: Verdict::Executed, value: 0 },
        AuditEntry::Proposed { seq: 2, action: Action::SoftSwitch { addr: 0xC0E9, write: None } },
        AuditEntry::Verdict { seq: 2, verdict: Verdict::Denied, value: 0 },
    ]);
}

/// Criterion 7: KILL $A5 drops /IRQ by the end of the writing instruction,
/// drops queued proposals, and refuses work until /RST.
#[test]
fn c7_kill_deasserts_irq_drops_queue_refuses_until_reset() {
    use iigs::cpu::Bus;
    let src = r#"
        .org $FFE000
reset:  sei                 ; IRQs masked: the card holds /IRQ low meanwhile
        clc
        xce
        sep #$30
        lda #$10
        sta $C02D
        lda #$80
        sta $C0C1           ; IRQ enable
@w:     lda $C0C0
        and #$10            ; proposal waiting
        beq @w
        lda #$A5
kill:   sta $C0C9
        stp
        .org $FFFFFC
        .word reset
    "#;
    let img = iigs::asm::assemble(src, 0xFE_0000, 0x2_0000, 0).unwrap();
    let kill_pc = img.symbols["kill"] as u16;
    let echo = Echo::scripted((0..3).map(|k| Event::Propose(Action::KeyInject(b'1' + k))));
    let card = Pythia::with_backend(4, Box::new(echo));
    let audit = card.audit();
    let mut m = Machine::new(img.bytes, 2);
    m.sys.insert_card(4, Box::new(card));
    m.reset();
    let mut n = 0;
    while m.cpu.pc != kill_pc {
        m.cpu.step(&mut m.sys);
        n += 1;
        assert!(n < 1_000_000, "never saw a proposal");
    }
    assert!(m.sys.irq_line(), "proposal pending, IRQ enabled: /IRQ asserted");
    m.cpu.step(&mut m.sys);
    assert!(!m.sys.irq_line(), "still asserted after the KILL write");
    for _ in 0..5 { m.run_frame(); }
    assert!(!m.sys.irq_line());
    assert_eq!(m.sys.read(0xC0C0) & 0x01, 0x01, "STATUS.killed");
    assert_eq!(m.sys.read(0xC0C4), 0, "no causes");
    let proposed = audit.entries().iter().filter(|e| matches!(e, AuditEntry::Proposed { .. })).count();
    assert_eq!(proposed, 1, "queued proposals were dropped, not posted");
    assert!(audit.entries().contains(&AuditEntry::Killed));

    // Refused: unmasking and re-enabling gets nothing; neither does GENERATE.
    m.sys.write(0xC0C1, 0x80);
    m.sys.write(0xC0C2, 0x02);
    for _ in 0..5 { m.run_frame(); }
    assert!(!m.sys.irq_line());
    assert_eq!(m.sys.read(0xC0C4), 0);

    // /RST revives it.
    m.reset();
    m.sys.write(0xC02D, 0x10);
    assert_eq!(m.sys.read(0xC0C0) & 0x01, 0, "killed cleared by reset");
}
