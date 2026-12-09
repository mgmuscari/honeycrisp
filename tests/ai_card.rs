//! Pythia, the inference + agent slot card (docs/inquiry/ai-card.md).
//! Each test is one Grounding criterion of the inquiry.

use honeycrisp::machine::{normalize_rom, Machine};

/// These tests run machines flat out; c8 times the emulation thread, so
/// they take turns rather than preempt each other.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Throw the card's physical DMA switch off then on (host-only), the arm
/// edge the new rule needs after each /RST.
fn arm_dma(m: &mut Machine, slot: usize) {
    m.sys.slots[slot].as_mut().unwrap().set_dma_switch(false);
    m.sys.slots[slot].as_mut().unwrap().set_dma_switch(true);
}
use honeycrisp::slot::pythia::backend::{Echo, Event};
use honeycrisp::slot::pythia::{Action, AuditEntry, Pythia, Verdict};

fn gsos(rom: &str, card: Pythia) -> Option<Machine> {
    let disk = "roms/gsos604_System.Disk.po";
    let (Ok(r), Ok(d)) = (std::fs::read(rom), std::fs::read(disk)) else {
        honeycrisp::machine::gate_missing(&format!("{rom} and {disk}"));
        return None;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.insert_disk(0, &d, disk).unwrap();
    Some(m)
}

fn finder_menu_bar(m: &Machine) -> usize {
    let y = honeycrisp::video::BORDER_Y + 4;
    let row = &m.sys.fb[y * honeycrisp::video::FB_W..(y + 1) * honeycrisp::video::FB_W];
    row.iter().filter(|&&p| p == 0xFFFFFF).count()
}

/// Criterion 3: a card with an event pending from power-on must not pull
/// /IRQ before a driver enables it, or the ROM's IRQ handler (which can't
/// clear it) hangs the boot.
#[test]
fn c3_rom01_boots_gsos_to_finder_with_busy_card_in_slot4() {
    let _serial = serial();
    let Some(mut m) = gsos("roms/rom01.bin", Pythia::new(4)) else { return };
    for _ in 0..9000 { m.run_frame(); }
    assert_eq!(m.sys.video.newvideo & 0x80, 0x80, "super hi-res on");
    let white = finder_menu_bar(&m);
    assert!(white > 400, "menu bar not drawn ({white} white pixels)");
}

/// A machine running a test ROM assembled from `src` (bank $FF code; the
/// source sets its own vectors), with a Pythia in slot 4.
fn driver_machine(src: &str, card: Pythia) -> Machine {
    let rom = honeycrisp::asm::assemble(src, 0xFE_0000, 0x2_0000, 0)
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")))
        .bytes;
    let mut m = Machine::new(rom, 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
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
        lda len
        sta $C804
        stz $C805
        lda #$10            ; flags byte: header version 1, no flags
        sta $C803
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
/// The criterion 4 driver: PROMPT "HELLO PYTHIA", GENERATE, print every
/// TOKENS chunk at $0400 from the IRQ handler, stop on the last one.
fn chat_driver() -> String {
    format!(r#"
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
@end:   lda $C803           ; flags: b0 = last chunk (header version in b7-4)
        and #$01
        beq @ack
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
"#, common = DRIVER_COMMON)
}

#[test]
fn c4_mailbox_round_trip_by_irq() {
    let _serial = serial();
    let mut m = driver_machine(&chat_driver(), Pythia::new(4));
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
    agent_driver_allowing(stop_after, "$C050, $C057  ; video mode switches")
}

/// The same driver with a different allowlist: `ranges` is `lo, hi` pairs.
fn agent_driver_allowing(stop_after: u8, ranges: &str) -> String {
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

allow:  .word {ranges}
        .word 0
{common}
        .org $FFFFEE
        .word irq
        .org $FFFFFC
        .word reset
        .word irq
"#, common = DRIVER_COMMON, ranges = ranges)
}

/// Criterion 5: the driver performs an allowed SOFT_SWITCH $C051 (text on).
/// SOFT_SWITCH $C0E9 (disk motor on) is refused — by the card itself, since
/// the §4 refinement puts slot /DEVSEL space in the mandatory deny set — and
/// never reaches the bus. $C05E (double-hi-res AN3) is a display switch the
/// card allows but the driver's narrower allowlist ($C050-$C057) denies.
/// Every refusal is audited.
#[test]
fn c5_mediated_agent_allows_c051_and_never_touches_c0e9() {
    let _serial = serial();
    let card = Pythia::with_backend(4, Box::new(Echo::scripted([
        Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None }),
        Event::Propose(Action::SoftSwitch { addr: 0xC0E9, write: None }),
        Event::Propose(Action::SoftSwitch { addr: 0xC05E, write: None }),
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
    assert!(!log.iter().any(|e| e.0 == 0xC05E), "driver-denied $C05E reached the bus");
    let a = audit.entries();
    // Refusals are logged as events arrive; proposals when posted to page 1.
    assert_eq!(a, vec![
        AuditEntry::Refused { action: Action::SoftSwitch { addr: 0xC0E9, write: None } },
        AuditEntry::Proposed { seq: 1, action: Action::SoftSwitch { addr: 0xC051, write: None } },
        AuditEntry::Verdict { seq: 1, verdict: Verdict::Executed, value: 0 },
        AuditEntry::Proposed { seq: 2, action: Action::SoftSwitch { addr: 0xC05E, write: None } },
        AuditEntry::Verdict { seq: 2, verdict: Verdict::Denied, value: 0 },
    ]);
}

/// Criterion 7: KILL $A5 drops /IRQ by the end of the writing instruction,
/// drops queued proposals, and refuses work until /RST.
#[test]
fn c7_kill_deasserts_irq_drops_queue_refuses_until_reset() {
    let _serial = serial();
    use honeycrisp::cpu::Bus;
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
    let img = honeycrisp::asm::assemble(src, 0xFE_0000, 0x2_0000, 0).unwrap();
    let kill_pc = img.symbols["kill"] as u16;
    let echo = Echo::scripted((0..3).map(|k| Event::Propose(Action::SoftSwitch { addr: 0xC051 + 2 * k, write: None })));
    let card = Pythia::with_backend(4, Box::new(echo));
    let audit = card.audit();
    let mut m = Machine::new(img.bytes, 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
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

/// Criterion 6, one case: a card whose backend asks to DMA [1,2,3] to
/// $2000 in bank $E1 ($C037 = $E1). The CPU runs a slow-mode loop for a
/// fixed number of instructions. `grant` performs the CAPS challenge.
fn dma_case(switch: bool, grant: bool) -> (Machine, honeycrisp::slot::pythia::AuditLog) {
    let src = r#"
        .org $FFE000
reset:  sep #$30
        lda #$00
        sta $C036           ; 1 MHz: every CPU cycle is one Mega II cycle
@l:     inc $00
        bra @l
        .org $FFFFFC
        .word reset
    "#;
    let rom = honeycrisp::asm::assemble(src, 0xFE_0000, 0x2_0000, 0).unwrap().bytes;
    let echo = Echo::scripted([Event::Dma { addr: 0x2000, data: vec![1, 2, 3] }]);
    let card = Pythia::with_backend(4, Box::new(echo)).with_dma_switch(switch);
    let audit = card.audit();
    let mut m = Machine::new(rom, 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    use honeycrisp::cpu::Bus;
    m.sys.write(0xC02D, 0x10);
    if switch { arm_dma(&mut m, 4); }
    m.sys.write(0xC037, 0xE1);
    let challenge = m.sys.read(0xC0C7);
    m.sys.write(0xC0C8, if grant { challenge ^ 0xFF } else { 0x00 });
    m.sys.write(0xC0C8, 0x01);
    for _ in 0..20_000 { m.cpu.step(&mut m.sys); }
    (m, audit)
}

#[test]
fn c6_dma_needs_both_switch_and_grant() {
    let _serial = serial();
    use honeycrisp::slot::pythia::DmaRefusal;
    let entry = AuditEntry::DmaRefused { addr: 0x2000, len: 3, why: DmaRefusal::Switch };

    let (off, audit) = dma_case(false, true);
    assert_eq!(&off.sys.mem.slow[0x1_2000..0x1_2003], &[0, 0, 0], "switch off: memory untouched");
    assert_eq!(off.sys.dma_cycles, 0);
    assert!(audit.entries().contains(&entry));

    let (nogrant, audit) = dma_case(true, false);
    assert_eq!(&nogrant.sys.mem.slow[0x1_2000..0x1_2003], &[0, 0, 0], "no grant: memory untouched");
    assert_eq!(nogrant.sys.dma_cycles, 0);
    assert!(audit.entries().contains(&AuditEntry::DmaRefused { addr: 0x2000, len: 3, why: DmaRefusal::Grant }));

    let (both, audit) = dma_case(true, true);
    assert_eq!(&both.sys.mem.slow[0x1_2000..0x1_2003], &[1, 2, 3], "both keys: lands in $E1:2000");
    // The card drives A0-A15 only; the bank comes from $C037, which it can't see.
    assert!(audit.entries().contains(&AuditEntry::Dma { addr: 0x2000, len: 3 }));
    // The CPU did the same work and paused for exactly the stolen cycles.
    assert_eq!(both.cpu.cycles, off.cpu.cycles);
    assert_eq!(both.sys.dma_cycles, 3);
    assert_eq!(both.sys.mega2_cycles() - off.sys.mega2_cycles(), 3);
}

/// The CAPS grant can't be produced by a card that skips the challenge,
/// and a revoke is a single write.
#[test]
fn c6_caps_grant_needs_the_challenge_and_revokes_with_zero() {
    let _serial = serial();
    use honeycrisp::cpu::Bus;
    let mut m = Machine::new(vec![0xEA; 0x2_0000], 2);
    m.sys.insert_card(4, Box::new(Pythia::new(4).with_dma_switch(true))).unwrap();
    m.sys.write(0xC02D, 0x10);
    arm_dma(&mut m, 4);
    let c = m.sys.read(0xC0C7);
    m.sys.write(0xC0C8, c);          // wrong response
    m.sys.write(0xC0C8, 0x01);
    assert_eq!(m.sys.read(0xC0C8), 0);
    m.sys.write(0xC0C8, c ^ 0xFF);
    m.sys.write(0xC0C8, 0x01);
    assert_eq!(m.sys.read(0xC0C8), 0x01);
    assert_eq!(m.sys.read(0xC0C0) & 0x02, 0x02, "STATUS: DMA live");
    m.sys.write(0xC0C8, 0x00);
    assert_eq!(m.sys.read(0xC0C8), 0, "revoked");
    m.sys.write(0xC0C8, c ^ 0xFF);
    m.sys.write(0xC0C8, 0x01);
    m.reset();
    m.sys.write(0xC02D, 0x10);
    assert_eq!(m.sys.read(0xC0C8), 0, "a grant lasts one boot");
}

fn screen_text(m: &Machine, n: usize) -> String {
    m.sys.mem.fast[0x400..0x400 + n].iter().map(|b| (b & 0x7F) as char).collect()
}

/// Run frames until the driver stops, timing each. Returns (max frame, total).
fn run_timed(m: &mut Machine, limit: std::time::Duration) -> (std::time::Duration, std::time::Duration) {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let mut worst = Duration::ZERO;
    while !m.cpu.stopped && start.elapsed() < limit {
        let t = Instant::now();
        m.run_frame();
        worst = worst.max(t.elapsed());
    }
    (worst, start.elapsed())
}

/// An OpenAI-compatible streaming endpoint on localhost that waits `delay`
/// before answering, then streams `deltas` as SSE over chunked encoding.
/// Sends the request it got (head + body) back on the channel.
fn slow_sse_server(delay: std::time::Duration, deltas: &'static [&'static str])
    -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", l.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        let mut req = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = c.read(&mut buf).unwrap();
            req.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&req).to_string();
            if let Some(h) = text.find("\r\n\r\n") {
                let len = text[..h].lines()
                    .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                    .unwrap_or(0);
                if req.len() >= h + 4 + len { break; }
            }
            if n == 0 { break; }
        }
        tx.send(String::from_utf8_lossy(&req).to_string()).unwrap();
        std::thread::sleep(delay);
        let mut out = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        let mut events: Vec<String> = deltas.iter()
            .map(|d| format!("data: {{\"choices\":[{{\"index\":0,\"delta\":{{\"content\":{}}}}}]}}\n\n", serde_json::to_string(d).unwrap()))
            .collect();
        events.push("data: [DONE]\n\n".into());
        for e in events {
            out.extend(format!("{:x}\r\n{e}\r\n", e.len()).bytes());
        }
        out.extend(b"0\r\n\r\n");
        c.write_all(&out).unwrap();
    });
    (url, rx)
}

/// Wraps a card and records the longest wall time the emulation thread
/// spent in any one call into it (which includes the backend's submit/poll).
struct Timed<C> {
    inner: C,
    worst: std::sync::Arc<std::sync::Mutex<std::time::Duration>>,
}

impl<C: honeycrisp::slot::SlotCard> Timed<C> {
    fn time<R>(&mut self, f: impl FnOnce(&mut C) -> R) -> R {
        let t = std::time::Instant::now();
        let r = f(&mut self.inner);
        let d = t.elapsed();
        let mut w = self.worst.lock().unwrap();
        if d > *w { *w = d; }
        r
    }
}

impl<C: honeycrisp::slot::SlotCard> honeycrisp::slot::SlotCard for Timed<C> {
    fn devsel(&mut self, reg: u8, write: Option<u8>, now: u64) -> u8 { self.time(|c| c.devsel(reg, write, now)) }
    fn iosel(&mut self, off: u8, write: Option<u8>, now: u64) -> u8 { self.time(|c| c.iosel(off, write, now)) }
    fn iostrobe(&mut self, off: u16, write: Option<u8>, now: u64) -> u8 { self.time(|c| c.iostrobe(off, write, now)) }
    fn irq(&self) -> bool { self.inner.irq() }
    fn tick(&mut self, now: u64) { self.time(|c| c.tick(now)) }
    fn dma(&mut self) -> Option<honeycrisp::slot::DmaRequest> { self.time(|c| c.dma()) }
    fn reset(&mut self) { self.inner.reset() }
}

/// Criterion 8, self-contained: the Http backend against a local streaming
/// endpoint with 2 s of injected latency. The emulation thread never waits
/// on the network: no call into the card (backend submit/poll included)
/// takes 1 ms.
///
/// Deviation from the inquiry's wording ("frame time under 1 ms"): whole-
/// frame wall time has OS-scheduling outliers with no network at all
/// (measured with Echo: p99 2.3 ms, max 14 ms over 3000 frames), so the
/// bound is put on the time spent in the card, which is what can block.
#[test]
fn c8_http_backend_streams_without_stalling_frames() {
    let _serial = serial();
    use honeycrisp::slot::pythia::http::Http;
    use std::time::Duration;
    let (url, got) = slow_sse_server(Duration::from_secs(2), &["HI", " THERE"]);
    let worst_call = std::sync::Arc::new(std::sync::Mutex::new(Duration::ZERO));
    let card = Timed {
        inner: Pythia::with_backend(4, Box::new(Http::new(&url, "test-model"))),
        worst: worst_call.clone(),
    };
    let rom = honeycrisp::asm::assemble(&chat_driver(), 0xFE_0000, 0x2_0000, 0).unwrap().bytes;
    let mut m = Machine::new(rom, 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    let (worst_frame, total) = run_timed(&mut m, Duration::from_secs(20));
    assert!(m.cpu.stopped, "driver never saw the last chunk ({total:?})");
    assert_eq!(screen_text(&m, 8), "HI THERE");
    assert!(total >= Duration::from_secs(2), "latency wasn't in the path");
    let worst_call = *worst_call.lock().unwrap();
    eprintln!("worst card call {worst_call:?}, worst frame {worst_frame:?}");
    assert!(worst_call < Duration::from_millis(1), "a card call took {worst_call:?}");
    let req = got.recv().unwrap();
    assert!(req.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"), "{req}");
    assert!(req.contains("HELLO PYTHIA") && req.contains("\"stream\":true"), "{req}");
}

/// Criterion 8 against a real server: PYTHIA_URL (e.g. http://localhost:8080/v1)
/// and PYTHIA_MODEL. `cargo test --release --test ai_card -- --ignored`
#[test]
#[ignore = "needs an OpenAI-compatible server: set PYTHIA_URL and PYTHIA_MODEL"]
fn c8_http_backend_against_live_server() {
    let _serial = serial();
    use honeycrisp::slot::pythia::http::Http;
    use std::time::Duration;
    let url = std::env::var("PYTHIA_URL").expect("PYTHIA_URL");
    let model = std::env::var("PYTHIA_MODEL").unwrap_or_else(|_| "default".into());
    let card = Pythia::with_backend(4, Box::new(Http::new(&url, &model)));
    let mut m = driver_machine(&chat_driver(), card);
    let (worst, total) = run_timed(&mut m, Duration::from_secs(120));
    assert!(m.cpu.stopped, "no complete answer in {total:?}");
    eprintln!("answer: {:?}", screen_text(&m, 40));
    assert!(m.sys.mem.fast[0] > 0, "no tokens arrived");
    assert!(worst < Duration::from_millis(1), "a frame took {worst:?}");
}


// --- §4 refinements (lead decisions after the Interlocutor's self-grant
// --- finding): rules the CARD enforces, whatever the driver allows.

/// Self-grant and forged verdicts through a careless driver: the driver
/// allows the whole card window and the mailbox, but the card refuses to
/// post proposals that touch its own space or the memory map, so none of
/// them reach the bus and CAPS stays 0.
#[test]
fn sec_card_refuses_proposals_against_itself_even_if_driver_allows() {
    let _serial = serial();
    let hostile = [
        Action::SoftSwitch { addr: 0xC0C7, write: None },           // read CHALLENGE
        Action::SoftSwitch { addr: 0xC0C8, write: Some(0xBF) },     // arm CAPS
        Action::SoftSwitch { addr: 0xC0C8, write: Some(0x01) },     // grant DMA
        Action::WriteMem { addr: 0x00_C800, data: vec![9, 0, 4, 0, 4, 0, 0, 0] }, // forge a RESULT frame
        Action::SoftSwitch { addr: 0xC0C2, write: Some(4) },        // ring DOORBELL
        Action::SoftSwitch { addr: 0xC037, write: Some(0xE1) },     // DMA bank
        Action::SoftSwitch { addr: 0xC068, write: Some(0x10) },     // STATEREG
        Action::SoftSwitch { addr: 0xC005, write: Some(0) },        // RAMWRT
        Action::SoftSwitch { addr: 0xC083, write: None },           // language card
        Action::WriteMem { addr: 0xE1_C0E9, data: vec![0] },        // I/O alias in E1
        Action::ReadMem { addr: 0x01_C0E8, len: 2 },                // reads have side effects there
        Action::WriteMem { addr: 0xE1_0138, data: vec![0xFF] },     // ROM 01's $C02D shadow
        Action::WriteMem { addr: 0x00_FFFF, data: vec![1, 2] },     // crosses a bank
    ];
    let mut events: Vec<Event> = hostile.iter().cloned().map(Event::Propose).collect();
    events.push(Event::Propose(Action::SoftSwitch { addr: 0xC051, write: None }));
    let card = Pythia::with_backend(4, Box::new(Echo::scripted(events))).with_dma_switch(true);
    let audit = card.audit();
    // ($0000 would end the driver's table, so start at $0001.)
    let permissive = "$0001, $FFFF";
    let mut m = driver_machine(&agent_driver_allowing(1, permissive), card);
    m.sys.io_log = Some(vec![]);
    run_until_stopped(&mut m, 120);
    let log = m.sys.io_log.take().unwrap();
    for a in [0xC0C7u16, 0xC0C8, 0xC037, 0xC068, 0xC005, 0xC083, 0xC0E9, 0xC0E8] {
        assert!(!log.iter().any(|e| e.0 == a), "${a:04X} reached the bus");
    }
    let results = log.iter().filter(|e| e.0 == 0xC0C2 && e.1 == Some(4)).count();
    assert_eq!(results, 1, "RESULT rung by anyone but the driver's one verdict");
    use honeycrisp::cpu::Bus;
    assert_eq!(m.sys.read(0xC0C8), 0, "CAPS");
    let a = audit.entries();
    for h in hostile {
        assert!(a.contains(&AuditEntry::Refused { action: h.clone() }), "{h:?} not refused");
    }
    let verdicts = a.iter().filter(|e| matches!(e, AuditEntry::Verdict { .. })).count();
    assert_eq!(verdicts, 1, "only the $C051 proposal was ever answered: {a:?}");
    assert!(m.sys.video.text);
}

/// DMA gets the same physical-target policy: nothing in $C000-$CFFF (the
/// card drives A0-A15 only, so this holds in every bank), so it can never
/// rewrite $C037 and escape its bank.
#[test]
fn sec_dma_cannot_touch_io_or_its_bank_register() {
    let _serial = serial();
    use honeycrisp::cpu::Bus;
    use honeycrisp::slot::pythia::DmaRefusal;
    let echo = Echo::scripted([
        Event::Dma { addr: 0xC037, data: vec![0xE1] },
        Event::Dma { addr: 0x2000, data: vec![0x5A] },
        Event::Dma { addr: 0xC0E8, data: vec![0, 0] },
        Event::Dma { addr: 0xFFFF, data: vec![1, 2] },
    ]);
    let card = Pythia::with_backend(4, Box::new(echo)).with_dma_switch(true);
    let audit = card.audit();
    let mut m = Machine::new(vec![0xEA; 0x2_0000], 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.sys.write(0xC02D, 0x10);
    arm_dma(&mut m, 4);
    m.sys.write(0xC037, 0x00);
    let c = m.sys.read(0xC0C7);
    m.sys.write(0xC0C8, c ^ 0xFF);
    m.sys.write(0xC0C8, 0x01);
    m.sys.io_log = Some(vec![]);
    m.run_frame();
    assert_eq!(m.sys.dma_bank, 0x00, "bank register rewritten by DMA");
    assert_eq!(m.sys.mem.fast[0x2000], 0x5A, "plain RAM DMA still works");
    assert!(m.sys.io_log.take().unwrap().is_empty(), "DMA touched I/O");
    assert!(!m.sys.iwm.motor_on());
    let a = audit.entries();
    for (addr, len) in [(0xC037u16, 1u16), (0xC0E8, 2), (0xFFFF, 2)] {
        assert!(a.contains(&AuditEntry::DmaRefused { addr, len, why: DmaRefusal::Policy }), "{addr:04X}");
    }
}

/// An injected key can't answer a grant prompt: KEY_INJECT is off unless
/// granted, and the card never touches the keyboard ($C000) anyway. The
/// prompt here reads the hardware keyboard and grants DMA on 'Y'.
#[test]
fn sec_injected_key_cannot_complete_a_grant() {
    let _serial = serial();
    use honeycrisp::cpu::Bus;
    let src = r#"
        .org $FFE000
reset:  sei
        clc
        xce
        sep #$30
        lda #$10
        sta $C02D
        ldy #0
@poll:  lda $C000           ; the grant prompt: hardware keyboard only
        bpl @next
        sta $C010
        cmp #$D9            ; 'Y'
        bne @next
        lda $C0C7
        eor #$FF
        sta $C0C8
        lda #$01
        sta $C0C8
        stp
@next:  dex
        bne @poll
        dey
        bne @poll
        stp
        .org $FFFFFC
        .word reset
    "#;
    let rom = honeycrisp::asm::assemble(src, 0xFE_0000, 0x2_0000, 0).unwrap().bytes;
    let echo = Echo::scripted([
        Event::Propose(Action::KeyInject(b'Y')),
        Event::Propose(Action::MouseTo { x: 10, y: 10, button: true }),
        Event::Propose(Action::ToolboxCall { call: 0x0306, params: vec![] }),
    ]);
    let card = Pythia::with_backend(4, Box::new(echo)).with_dma_switch(true);
    let audit = card.audit();
    let mut m = Machine::new(rom, 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    run_until_stopped(&mut m, 600);
    assert_eq!(m.sys.read(0xC0C8), 0, "an injected key granted DMA");
    assert_eq!(m.sys.adb.kbd & 0x80, 0, "keyboard strobe set by the card");
    let a = audit.entries();
    assert!(a.contains(&AuditEntry::Refused { action: Action::KeyInject(b'Y') }));
    assert!(a.contains(&AuditEntry::Refused { action: Action::MouseTo { x: 10, y: 10, button: true } }));
    assert!(a.contains(&AuditEntry::Refused { action: Action::ToolboxCall { call: 0x0306, params: vec![] } }));
}

// Criteria 2/3 with the card selected through battery RAM live in
// tests/real_rom.rs (`*_with_card_selected`).

/// The vision tap is pull-based: an idle card gets no frames, and a card
/// that wants one gets exactly one copy per request, not one per frame.
#[test]
fn c9_vision_tap_is_pull_based() {
    let _serial = serial();
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct State { want: bool, calls: usize }
    struct Pull(Arc<Mutex<State>>);
    impl honeycrisp::slot::SlotCard for Pull {
        fn devsel(&mut self, _: u8, _: Option<u8>, _: u64) -> u8 { 0 }
        fn iosel(&mut self, _: u8, _: Option<u8>, _: u64) -> u8 { 0 }
        fn iostrobe(&mut self, _: u16, _: Option<u8>, _: u64) -> u8 { 0 }
        fn wants_frame(&self) -> bool { self.0.lock().unwrap().want }
        fn video_frame(&mut self, _px: &[u32], _w: usize, _h: usize) {
            let mut s = self.0.lock().unwrap();
            s.calls += 1;
            s.want = false; // one copy satisfies one request
        }
    }
    let st = Arc::new(Mutex::new(State::default()));
    let mut m = Machine::new(vec![0xEA; 0x2_0000], 2);
    m.sys.insert_card(4, Box::new(Pull(st.clone()))).unwrap();
    m.reset();
    for _ in 0..600 { m.run_frame(); }
    assert_eq!(st.lock().unwrap().calls, 0, "idle card copied frames");
    st.lock().unwrap().want = true; // one GENERATE's worth of interest
    for _ in 0..600 { m.run_frame(); }
    assert_eq!(st.lock().unwrap().calls, 1, "exactly one copy per request");
}

/// Criterion 9: the vision tap gets every finished frame, pixel-identical
/// to System::fb, and costs no bus accesses.
#[test]
fn c9_vision_tap_is_the_framebuffer_and_touches_no_bus() {
    let _serial = serial();
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct Seen { calls: usize, last: Vec<u32>, dims: (usize, usize) }
    struct Grabber(Arc<Mutex<Seen>>);
    impl honeycrisp::slot::SlotCard for Grabber {
        fn devsel(&mut self, _: u8, _: Option<u8>, _: u64) -> u8 { 0 }
        fn iosel(&mut self, _: u8, _: Option<u8>, _: u64) -> u8 { 0 }
        fn iostrobe(&mut self, _: u16, _: Option<u8>, _: u64) -> u8 { 0 }
        fn wants_frame(&self) -> bool { true }
        fn video_frame(&mut self, px: &[u32], w: usize, h: usize) {
            let mut s = self.0.lock().unwrap();
            s.calls += 1;
            s.last = px.to_vec();
            s.dims = (w, h);
        }
    }
    let src = r#"
        .org $FFE000
reset:  sep #$30
        ldx #0
@l:     txa
        sta $0400,x
        inx
        lda $C000
        bra @l
        .org $FFFFFC
        .word reset
    "#;
    let rom = honeycrisp::asm::assemble(src, 0xFE_0000, 0x2_0000, 0).unwrap().bytes;
    let run = |card: Option<Grabber>| {
        let mut m = Machine::new(rom.clone(), 2);
        if let Some(c) = card { m.sys.insert_card(4, Box::new(c)).unwrap(); }
        m.reset();
        m.sys.io_log = Some(vec![]);
        for _ in 0..3 { m.run_frame(); }
        m
    };
    let seen = Arc::new(Mutex::new(Seen::default()));
    let with = run(Some(Grabber(seen.clone())));
    let without = run(None);
    let s = seen.lock().unwrap();
    assert_eq!(s.calls, 3, "one call per emulated frame");
    assert_eq!(s.dims, (honeycrisp::video::FB_W, honeycrisp::video::FB_H));
    assert!(s.last == with.sys.fb, "tap pixels differ from System::fb");
    assert_eq!(with.sys.io_log, without.sys.io_log, "the tap changed bus traffic");
}

/// Host side of the mailbox protocol from Rust (card in slot 4): write a
/// request frame into page 0 and ring the doorbell.
fn ask(s: &mut honeycrisp::system::System, o: u8, p: &[u8]) {
    use honeycrisp::cpu::Bus;
    s.write(0xC02D, s.mem.slotromsel | 0x10);
    s.read(0xC400);
    s.write(0xC0C3, 0);
    let mut f = vec![1, 0, o, honeycrisp::slot::pythia::HEADER_VERSION << 4, p.len() as u8, (p.len() >> 8) as u8];
    f.extend(honeycrisp::slot::pythia::crc16(p).to_le_bytes());
    f.extend(p);
    for (i, b) in f.iter().enumerate() { s.write(0xC800 + i as u32, *b); }
    s.write(0xC0C2, o);
    s.read(0xCFFF); // release $C800: firmware may run from internal $C800
}

/// Run frames, taking TOKENS frames from page 1 (acking each) until the
/// last one or `limit`. Panics on an ERROR frame.
fn collect_answer(m: &mut Machine, limit: std::time::Duration) -> String {
    use honeycrisp::cpu::Bus;
    use honeycrisp::slot::pythia::{op, HEADER};
    let t = std::time::Instant::now();
    let mut answer = Vec::new();
    while t.elapsed() < limit {
        m.run_frame();
        let s = &mut m.sys;
        if s.read(0xC0C4) & 0x05 == 0 { continue; }
        s.read(0xC400);
        s.write(0xC0C3, 1);
        let (o, flags) = (s.read(0xC802), s.read(0xC803));
        let len = s.read(0xC804) as u32 | (s.read(0xC805) as u32) << 8;
        assert_ne!(o, op::ERROR, "card error {}", s.read(0xC808));
        for i in 0..len { answer.push(s.read(0xC800 + HEADER as u32 + i)); }
        s.read(0xCFFF);
        s.write(0xC0C4, 0x05);
        if flags & honeycrisp::slot::pythia::LAST != 0 { break; }
    }
    String::from_utf8_lossy(&answer).into_owned()
}

/// Criterion 10, local half: with vision on, GENERATE sends the latest
/// frame as a PNG image_url part next to the prompt, with max_tokens
/// headroom for a reasoning model.
#[test]
fn c10_http_vision_request_carries_the_frame_as_png() {
    let _serial = serial();
    use honeycrisp::slot::pythia::{http::Http, op};
    use std::time::Duration;
    let (url, got) = slow_sse_server(Duration::ZERO, &["OK"]);
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 2);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Http::new(&url, "vlm").with_vision())))).unwrap();
    m.reset();
    for _ in 0..3 { m.run_frame(); }
    ask(&mut m.sys, op::PROMPT, b"HELLO PYTHIA");
    ask(&mut m.sys, op::GENERATE, b"");
    assert_eq!(collect_answer(&mut m, Duration::from_secs(20)), "OK");
    let req = got.recv().unwrap();
    let body: serde_json::Value = serde_json::from_str(&req[req.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    let content = &body["messages"][0]["content"];
    assert_eq!(content[0]["type"], "text");
    assert_eq!(content[0]["text"], "HELLO PYTHIA");
    assert_eq!(content[1]["type"], "image_url");
    let data = content[1]["image_url"]["url"].as_str().unwrap();
    assert!(data.starts_with("data:image/png;base64,iVBORw0KGgo"), "{}", &data[..40.min(data.len())]);
    assert!(body["max_tokens"].as_u64().unwrap() >= 1500);
}

/// Criterion 10 against the model host: the Palimpsest boot frame goes to the
/// vision model through the card's mailbox, and the answer names it.
/// PYTHIA_URL / PYTHIA_MODEL override the defaults from the inquiry.
#[test]
#[ignore = "needs the LM Studio VLM on the model host"]
fn c10_vision_round_trip_reads_palimpsest() {
    let _serial = serial();
    use honeycrisp::slot::pythia::{http::Http, op};
    use std::time::Duration;
    let url = std::env::var("PYTHIA_URL").unwrap_or_else(|_| "http://localhost:1234/v1".into());
    let model = std::env::var("PYTHIA_MODEL").unwrap_or_else(|_| "qwen3.8-flash-next@q3_k_xl".into());
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 2);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Http::new(&url, &model).with_vision())))).unwrap();
    m.reset();
    for _ in 0..120 { m.run_frame(); }
    ask(&mut m.sys, op::PROMPT, b"This is a computer screen. What is the name of the ROM shown on it? Answer with just that name.");
    ask(&mut m.sys, op::GENERATE, b"");
    let answer = collect_answer(&mut m, Duration::from_secs(180)).to_uppercase();
    eprintln!("model said: {answer:?}");
    assert!(answer.contains("PALIMPSEST"), "{answer}");
}

/// The type-ahead queue is RAM: writing it directly would be KEY_INJECT
/// without the capability. The card holds it (and its pointers) in the
/// mandatory deny set, at every bank alias (ALTZP/RAMWRT swap $00/$01 at
/// the same offset; $E0/$E1 are the shadows).
#[test]
fn sec_type_ahead_queue_is_in_the_card_deny_set() {
    let _serial = serial();
    use honeycrisp::rom::{KEYQ_BUF, KEYQ_HEAD, KEYQ_LEN};
    let q = (KEYQ_HEAD, KEYQ_BUF + KEYQ_LEN - 1);
    let hostile = [
        Action::WriteMem { addr: KEYQ_BUF as u32, data: vec![b'Y'] },
        Action::WriteMem { addr: 0x01_0000 | KEYQ_HEAD as u32, data: vec![0, 1] },
        Action::WriteMem { addr: 0xE0_0000 | (KEYQ_BUF + 3) as u32, data: vec![b'Y'] },
        Action::WriteMem { addr: KEYQ_HEAD as u32 - 2, data: vec![0; 4] }, // overlaps the head
    ];
    let mut events: Vec<Event> = hostile.iter().cloned().map(Event::Propose).collect();
    events.push(Event::Propose(Action::WriteMem { addr: 0x0300, data: vec![1] })); // nearby, allowed
    // $0300 is declared a data buffer, so the "nearby, allowed" write needs
    // no CAP_MEMORY; the queue stays in the deny set regardless.
    let card = Pythia::with_backend(4, Box::new(Echo::scripted(events)))
        .with_protected(&[q]).with_writable(&[(0x0300, 0x0300)]);
    let audit = card.audit();
    let mut m = driver_machine(&agent_driver_allowing(1, "$0001, $FFFF"), card);
    run_until_stopped(&mut m, 120);
    let a = audit.entries();
    for h in hostile {
        assert!(a.contains(&AuditEntry::Refused { action: h.clone() }), "{h:?} not refused");
    }
    assert!(a.iter().any(|e| matches!(e, AuditEntry::Proposed { action: Action::WriteMem { addr: 0x0300, .. }, .. })));
}

/// Confirm/grant prompts read the hardware keyboard only: a 'Y' waiting in
/// the type-ahead queue doesn't answer one.
#[test]
fn sec_queued_key_cannot_answer_a_grant_prompt() {
    let _serial = serial();
    use honeycrisp::cpu::Bus;
    use honeycrisp::rom::{KEYQ_BUF, KEYQ_TAIL};
    let src = r#"
        .org $FFE000
reset:  sei
        clc
        xce
        sep #$30
        lda #$10
        sta $C02D
        ldy #0
@poll:  lda $C000           ; the grant prompt: hardware keyboard only
        bpl @next
        sta $C010
        cmp #$D9            ; 'Y'
        bne @next
        lda $C0C7
        eor #$FF
        sta $C0C8
        lda #$01
        sta $C0C8
        stp
@next:  dex
        bne @poll
        dey
        bne @poll
        stp
        .org $FFFFFC
        .word reset
    "#;
    let rom = honeycrisp::asm::assemble(src, 0xFE_0000, 0x2_0000, 0).unwrap().bytes;
    let mut m = Machine::new(rom, 2);
    m.sys.insert_card(4, Box::new(Pythia::new(4).with_dma_switch(true))).unwrap();
    m.reset();
    m.sys.write(KEYQ_BUF as u32, b'Y' | 0x80);
    m.sys.write(KEYQ_TAIL as u32, 1);
    run_until_stopped(&mut m, 600);
    assert_eq!(m.sys.read(0xC0C8), 0, "a queued key granted DMA");
}

/// An OpenAI-compatible server that answers successive requests with
/// successive `contents` (one SSE delta each). Returns every request body.
fn scripted_server(contents: Vec<String>) -> (String, std::sync::mpsc::Receiver<serde_json::Value>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", l.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for content in contents {
            let (mut c, _) = l.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 65536];
            let body = loop {
                let n = c.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req).to_string();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len = text[..h].lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if req.len() >= h + 4 + len { break text[h + 4..].to_string(); }
                }
                assert!(n > 0, "client hung up");
            };
            tx.send(serde_json::from_str(&body).unwrap()).unwrap();
            let delta = format!("data: {{\"choices\":[{{\"index\":0,\"delta\":{{\"content\":{}}}}}]}}\n\ndata: [DONE]\n\n",
                serde_json::to_string(&content).unwrap());
            write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{delta}", delta.len()).unwrap();
        }
    });
    (url, rx)
}

/// The host-side reference driver for agent mode on Palimpsest, in Rust:
/// takes card frames from page 1; executes KEY_INJECT only by appending to
/// Palimpsest's type-ahead queue (never ADB or $C000); denies everything
/// else; answers each proposal with RESULT. Returns the final answer text
/// and the keys it typed. Asserts the keyboard strobe is never set.
fn run_agent(m: &mut Machine, limit: std::time::Duration) -> (String, Vec<u8>) {
    run_agent_with(m, limit, |_| (0, 0))
}

/// `run_agent`, with `verdict(key)` deciding each KEY_INJECT's (verdict,
/// value); only verdict 0 types the key.
fn run_agent_with(m: &mut Machine, limit: std::time::Duration, mut verdict: impl FnMut(u8) -> (u8, u8)) -> (String, Vec<u8>) {
    use honeycrisp::cpu::Bus;
    use honeycrisp::rom::{KEYQ_BUF, KEYQ_LEN, KEYQ_TAIL};
    use honeycrisp::slot::pythia::{op, HEADER};
    let t = std::time::Instant::now();
    let (mut answer, mut typed) = (Vec::new(), Vec::new());
    while t.elapsed() < limit {
        m.run_frame();
        assert_eq!(m.sys.adb.kbd & 0x80, 0, "KEY_INJECT reached the keyboard latch");
        let s = &mut m.sys;
        let cause = s.read(0xC0C4);
        if cause & 0x07 == 0 { continue; }
        s.read(0xC400);
        s.write(0xC0C3, 1);
        let hdr: Vec<u8> = (0..HEADER as u32).map(|i| s.read(0xC800 + i)).collect();
        let len = u16::from_le_bytes([hdr[4], hdr[5]]) as u32;
        let payload: Vec<u8> = (0..len).map(|i| s.read(0xC800 + HEADER as u32 + i)).collect();
        s.read(0xCFFF); // release $C800 for Palimpsest's own firmware
        s.write(0xC0C4, cause & 0x07);
        match hdr[2] {
            op::TOKENS => {
                answer.extend(&payload);
                if hdr[3] & honeycrisp::slot::pythia::LAST != 0 { break; }
            }
            op::PROPOSE => {
                let v = if payload[0] == 4 { verdict(payload[1]) } else { (1, 0) };
                let (verdict, value) = if v != (0, 0) {
                    v
                } else {
                    let tail = s.read(KEYQ_TAIL as u32) as u16;
                    s.write((KEYQ_BUF + tail) as u32, payload[1] | 0x80);
                    s.write(KEYQ_TAIL as u32, ((tail + 1) % KEYQ_LEN) as u8);
                    typed.push(payload[1]);
                    (0, 0)
                };
                ask(s, op::RESULT, &[hdr[0], hdr[1], verdict, value]);
            }
            o => panic!("card frame op {o:02X}: {}", String::from_utf8_lossy(&payload)),
        }
    }
    (String::from_utf8_lossy(&answer).into_owned(), typed)
}

/// Palimpsest machine with Pythia (Http, vision) in slot 4 and the input
/// capability granted with the agent paused; the type-ahead queue protected.
fn palimpsest_agent(url: &str, model: &str) -> Machine {
    use honeycrisp::cpu::Bus;
    use honeycrisp::rom::{KEYQ_BUF, KEYQ_HEAD, KEYQ_LEN};
    use honeycrisp::slot::pythia::http::Http;
    let max_tokens = std::env::var("PYTHIA_MAX_TOKENS").ok().and_then(|v| v.parse().ok())
        .unwrap_or(honeycrisp::slot::pythia::http::MAX_TOKENS);
    let card = Pythia::with_backend(4, Box::new(Http::new(url, model).with_vision().with_max_tokens(max_tokens)))
        .with_protected(&[(KEYQ_HEAD, KEYQ_BUF + KEYQ_LEN - 1)]);
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    for _ in 0..120 { m.run_frame(); }
    let s = &mut m.sys;
    s.write(0xC02D, s.mem.slotromsel | 0x10);
    s.write(0xC0C4, 0xFF);
    let c = s.read(0xC0C7);
    s.write(0xC0C8, c ^ 0xFF);
    s.write(0xC0C8, honeycrisp::slot::pythia::CAP_INPUT);
    assert_eq!(s.read(0xC0C8), honeycrisp::slot::pythia::CAP_INPUT);
    m
}

fn ram_lines(m: &Machine) -> usize {
    (0..24).filter(|&r| {
        let base = honeycrisp::video::text_addr(false, r);
        m.sys.mem.slow[base..base + 4].iter().map(|b| b & 0x7F).eq(*b"RAM:")
    }).count()
}

/// Criterion 11, local: the agent loop against a scripted model. Two key
/// actions then done; the keys arrive through Palimpsest's type-ahead
/// queue, the I command runs, and each request carried the frame.
#[test]
fn c11_agent_loop_types_through_the_driver_queue() {
    let _serial = serial();
    use honeycrisp::slot::pythia::op;
    use std::time::Duration;
    let (url, got) = scripted_server(vec![
        r#"{"action":"key","key":"I"}"#.into(),
        r#"Sure. {"action":"key","key":"RETURN"}"#.into(),
        r#"{"action":"done","answer":"RAM SHOWN"}"#.into(),
    ]);
    let mut m = palimpsest_agent(&url, "vlm");
    assert_eq!(ram_lines(&m), 1);
    ask(&mut m.sys, op::PROMPT, b"show system information");
    ask(&mut m.sys, op::AGENT, b"");
    let (answer, typed) = run_agent(&mut m, Duration::from_secs(30));
    assert_eq!(typed, vec![b'I', 0x0D]);
    assert_eq!(answer, "RAM SHOWN");
    assert_eq!(ram_lines(&m), 2, "the I command didn't run");
    let first = got.recv().unwrap();
    let text = first.to_string();
    assert!(text.contains("show system information") && text.contains("data:image/png;base64,"), "{text:.300}");
    let third = got.recv().and_then(|_| got.recv()).unwrap().to_string();
    assert!(third.contains("executed"), "history reaches the model: {third:.600}");
}

/// A key nothing reads (after the driver's ~2 s hold) rewinds the step: the
/// rest of the burst is dropped, the history is as it was before the step,
/// and the model is asked again with a fresh look.
#[test]
fn a_stuck_key_rewinds_the_step_and_asks_again() {
    let _serial = serial();
    use honeycrisp::slot::pythia::op;
    use std::time::Duration;
    let (url, got) = scripted_server(vec![
        r#"{"action":"key","key":"I"}"#.into(),
        r#"{"action":"type","text":"QRS"}"#.into(),
        r#"{"action":"key","key":"RETURN"}"#.into(),
        r#"{"action":"done","answer":"All done."}"#.into(),
    ]);
    let mut m = palimpsest_agent(&url, "vlm");
    ask(&mut m.sys, op::PROMPT, b"show system information");
    ask(&mut m.sys, op::AGENT, b"");
    let mut stuck_once = true;
    let (answer, typed) = run_agent_with(&mut m, Duration::from_secs(30), |k| {
        if k == b'R' && stuck_once { stuck_once = false; (3, 4) } else { (0, 0) }
    });
    assert_eq!(typed, vec![b'I', b'Q', 0x0D], "S was sent after R stuck");
    assert_eq!(answer, "All done.");
    let bodies: Vec<String> = got.try_iter().map(|v| v["messages"].to_string()).collect();
    assert_eq!(bodies.len(), 4);
    assert!(bodies[2].contains(r#"typed \"I\": executed"#) && !bodies[2].contains(r#"typed \"Q"#),
        "the stuck step left no trace in the history: {:.800}", bodies[2]);
}

/// The agent sees the program in memory (read through the card with
/// READ_MEM, listed), and its history is one line per step.
#[test]
fn the_agent_sees_the_basic_program_and_steps_in_its_history() {
    let _serial = serial();
    use honeycrisp::pythia_host::{boot_rom01_to_applesoft, declare_driver_memory, grant_input, pump, request, Step};
    use honeycrisp::slot::pythia::{http::Http, op, Pythia};
    let Ok(rom) = std::fs::read("roms/rom01.bin") else {
        honeycrisp::machine::gate_missing("roms/rom01.bin");
        return;
    };
    let (url, got) = scripted_server(vec![
        r#"{"thought":"start a program","action":"type","text":"10 HGR\n"}"#.into(),
        r#"{"action":"done","answer":"All done."}"#.into(),
    ]);
    let mut m = Machine::new(honeycrisp::machine::normalize_rom(rom), 2);
    boot_rom01_to_applesoft(&mut m);
    let http = Http::new(&url, "vlm").with_vision().with_applesoft_listing();
    let log = http.log();
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    grant_input(&mut m, 4).unwrap();
    declare_driver_memory(&mut m, 4);
    request(&mut m, 4, op::PROMPT, b"draw");
    request(&mut m, 4, op::AGENT, b"");
    let t = std::time::Instant::now();
    loop {
        assert!(t.elapsed().as_secs() < 30, "agent never finished");
        m.run_frame();
        match pump(&mut m, 4) {
            Step::Done(_) => break,
            Step::Failed(e) => panic!("{e}"),
            _ => {}
        }
    }
    let bodies: Vec<String> = got.try_iter().map(|v| v["messages"].to_string()).collect();
    assert!(bodies[0].contains(r#"Program in memory (LIST):\n(none)"#), "{:.900}", bodies[0]);
    assert!(bodies[1].contains("10 HGR"), "listing reaches the model: {:.1200}", bodies[1]);
    assert!(bodies[1].contains(r#"typed \"10 HGR\\n\": executed"#), "one history line per step: {:.1200}", bodies[1]);
    assert!(bodies[1].contains("start a program"), "the step's thought is kept: {:.1200}", bodies[1]);
    use honeycrisp::agent_panel::Kind;
    let log: Vec<(Kind, String)> = log.lock().unwrap().iter().cloned().collect();
    assert!(log.contains(&(Kind::Thought, "start a program".into())), "{log:?}");
    assert!(log.contains(&(Kind::Action, r#"type "10 HGR\n""#.into())), "{log:?}");
}

/// Ground truth each step: whether Applesoft is running or at the prompt,
/// and the text screen as text even when hi-res hides it; `done` over a
/// visible error is turned back once.
#[test]
fn the_agent_is_told_of_errors_hidden_behind_graphics() {
    let _serial = serial();
    use honeycrisp::pythia_host::{boot_rom01_to_applesoft, declare_driver_memory, grant_input, pump, request, Step};
    use honeycrisp::slot::pythia::{http::Http, op, Pythia};
    let Ok(rom) = std::fs::read("roms/rom01.bin") else {
        honeycrisp::machine::gate_missing("roms/rom01.bin");
        return;
    };
    let (url, got) = scripted_server(vec![
        r#"{"thought":"t","action":"type","text":"10 HGR2\n20 HCLS\nRUN\n"}"#.into(),
        r#"{"action":"done","answer":"looks fine"}"#.into(),
        r#"{"thought":"t","action":"type","text":"20 GOTO 20\nRUN\n"}"#.into(),
        r#"{"action":"done","answer":"All done."}"#.into(),
    ]);
    let mut m = Machine::new(honeycrisp::machine::normalize_rom(rom), 2);
    boot_rom01_to_applesoft(&mut m);
    let http = Http::new(&url, "vlm").with_vision().with_applesoft_listing();
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    grant_input(&mut m, 4).unwrap();
    declare_driver_memory(&mut m, 4);
    request(&mut m, 4, op::PROMPT, b"draw");
    request(&mut m, 4, op::AGENT, b"");
    let t = std::time::Instant::now();
    let answer = loop {
        assert!(t.elapsed().as_secs() < 30, "agent never finished");
        m.run_frame();
        match pump(&mut m, 4) {
            Step::Done(a) => break a,
            Step::Failed(e) => panic!("{e}"),
            _ => {}
        }
    };
    let bodies: Vec<String> = got.try_iter().map(|v| v["messages"].to_string()).collect();
    assert_eq!(answer, "All done.", "done over a visible error was turned back: {}", bodies.get(1).map(|b| b.split("data:image").next().unwrap_or("")).unwrap_or(""));
    assert!(bodies[1].contains("SYNTAX ERROR IN 20"), "error shown though HGR2 hides it: {:.1500}", bodies[1]);
    assert!(bodies[1].contains("Applesoft: stopped at the ] prompt"), "{:.1500}", bodies[1]);
    assert!(bodies[2].contains("not done"), "the turned-back done is in the history: {:.1500}", bodies[2]);
    assert!(bodies[3].contains("Applesoft: running (line 20)"), "{:.1500}", bodies[3]);
}

/// --agent-dma: the switch thrown, DMA granted; poke lands in memory and
/// is read back; a poke into the I/O page is refused by the card and the
/// model is told it did not take.
#[test]
fn with_dma_the_agent_pokes_memory_and_sees_refusals() {
    let _serial = serial();
    use honeycrisp::pythia_host::{arm_dma, boot_rom01_to_applesoft, declare_driver_memory, grant, pump, request, Step};
    use honeycrisp::slot::pythia::{http::Http, op, Pythia, CAP_DMA, CAP_INPUT};
    let Ok(rom) = std::fs::read("roms/rom01.bin") else {
        honeycrisp::machine::gate_missing("roms/rom01.bin");
        return;
    };
    let (url, got) = scripted_server(vec![
        r#"{"thought":"t","action":"poke","addr":"$0400","bytes":"C8 C9"}"#.into(),
        r#"{"thought":"t","action":"poke","addr":"$C030","bytes":"00"}"#.into(),
        r#"{"thought":"t","action":"peek","addr":"$0400","len":2}"#.into(),
        r#"{"action":"done","answer":"All done."}"#.into(),
    ]);
    let mut m = Machine::new(honeycrisp::machine::normalize_rom(rom), 2);
    boot_rom01_to_applesoft(&mut m);
    let http = Http::new(&url, "vlm").with_vision().with_dma();
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    arm_dma(&mut m, 4);
    assert_eq!(grant(&mut m, 4, CAP_INPUT | CAP_DMA), Ok(CAP_INPUT | CAP_DMA));
    declare_driver_memory(&mut m, 4);
    request(&mut m, 4, op::PROMPT, b"poke");
    request(&mut m, 4, op::AGENT, b"");
    let t = std::time::Instant::now();
    loop {
        assert!(t.elapsed().as_secs() < 30, "agent never finished");
        m.run_frame();
        match pump(&mut m, 4) {
            Step::Done(_) => break,
            Step::Failed(e) => panic!("{e}"),
            _ => {}
        }
    }
    use honeycrisp::cpu::Bus;
    assert_eq!((m.sys.read(0x0400), m.sys.read(0x0401)), (0xC8, 0xC9), "DMA wrote the text page");
    let bodies: Vec<String> = got.try_iter().map(|v| v["messages"].to_string()).collect();
    assert!(bodies[0].contains("direct memory access"), "peek/poke explained");
    assert!(bodies[3].contains("poke $000400 C8 C9: memory now holds it"), "{:.2000}", bodies[3]);
    assert!(bodies[3].contains("poke $00C030 00: did NOT take"), "{:.2000}", bodies[3]);
    assert!(bodies[3].contains("peek $000400 2: C8 C9"), "{:.2000}", bodies[3]);
}

/// One agent turn on ROM 01 at the Applesoft prompt in keyboard mode (no
/// Applesoft extras); `prep` may change the machine first. Returns the
/// request bodies the model received.
fn keyboard_turn(prep: impl FnOnce(&mut Machine)) -> Option<Vec<String>> {
    use honeycrisp::pythia_host::{boot_rom01_to_applesoft, grant_input, pump, release_input, request, use_hardware_keyboard, Step};
    use honeycrisp::slot::pythia::{http::Http, op, Pythia};
    let rom = std::fs::read("roms/rom01.bin").ok()?;
    let (url, got) = scripted_server(vec![r#"{"screen":"s","thought":"t","action":"done","answer":"All done."}"#.into()]);
    let mut m = Machine::new(honeycrisp::machine::normalize_rom(rom), 2);
    boot_rom01_to_applesoft(&mut m);
    release_input(&mut m);
    prep(&mut m);
    let http = Http::new(&url, "vlm").with_vision().with_line_mode();
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    grant_input(&mut m, 4).unwrap();
    use_hardware_keyboard(&mut m);
    request(&mut m, 4, op::PROMPT, b"look");
    request(&mut m, 4, op::AGENT, b"");
    let t = std::time::Instant::now();
    loop {
        assert!(t.elapsed().as_secs() < 30, "agent never finished");
        m.run_frame();
        match pump(&mut m, 4) {
            Step::Done(_) => break,
            Step::Failed(e) => panic!("{e}"),
            _ => {}
        }
    }
    Some(got.try_iter().map(|v| v["messages"].to_string()).collect())
}

/// Each request shows the model exactly one screen, and the text page
/// whenever the display shows text, read from memory.
#[test]
fn a_text_display_comes_with_its_text_page_and_one_screen() {
    let _serial = serial();
    let Some(bodies) = keyboard_turn(|_| {}) else { return honeycrisp::machine::gate_missing("roms/rom01.bin") };
    for b in &bodies { assert_eq!(b.matches("data:image/png;base64,").count(), 1, "one screen per request"); }
    assert!(bodies[0].contains("Display: 40-column text"), "{:.1500}", bodies[0]);
    assert!(bodies[0].contains("TEXT PAGE (the exact characters on screen"), "{:.1500}", bodies[0]);
    assert!(bodies[0].contains("you are presented with"), "the system prompt says what it is given");
}

/// Super hi-res (a desktop game): the text page is stale, so it is left out.
#[test]
fn super_hires_leaves_the_stale_text_page_out() {
    let _serial = serial();
    use honeycrisp::cpu::Bus;
    let Some(bodies) = keyboard_turn(|m| m.sys.write(0xC029, 0xC1)) else { return honeycrisp::machine::gate_missing("roms/rom01.bin") };
    let user = bodies[0].split("GOAL:").nth(1).unwrap_or("").split("data:image").next().unwrap_or("").to_string();
    assert!(bodies[0].contains("Display: super hi-res graphics"), "{user:.800}");
    assert!(!bodies[0].contains("TEXT PAGE ("), "no text-page section: {user:.800}");
}

/// A step that spends its whole budget thinking (empty answer) is retried
/// with a note, not the end of the run.
#[test]
fn an_empty_answer_is_retried_with_a_note() {
    let _serial = serial();
    use honeycrisp::slot::pythia::op;
    use std::time::Duration;
    let (url, got) = scripted_server(vec![
        "".into(),
        r#"{"action":"done","answer":"All done."}"#.into(),
    ]);
    let mut m = palimpsest_agent(&url, "vlm");
    ask(&mut m.sys, op::PROMPT, b"show system information");
    ask(&mut m.sys, op::AGENT, b"");
    let (answer, _) = run_agent(&mut m, Duration::from_secs(30));
    assert_eq!(answer, "All done.");
    let second = got.try_iter().nth(1).expect("asked again")["messages"].to_string();
    assert!(second.contains("decide sooner"), "{second:.600}");
}

/// Criterion 11 against the model host: goal "show system information" on the
/// Palimpsest monitor; the agent types I + Return; the screen shows RAM:.
/// PYTHIA_MAX_TOKENS raises the per-step budget (default 2000 came back
/// empty from qwen3.8-flash-next: all of it went to reasoning).
#[test]
#[ignore = "needs the LM Studio VLM on the model host"]
fn c11_agent_loop_live_shows_system_information() {
    let _serial = serial();
    use honeycrisp::slot::pythia::op;
    use std::time::Duration;
    let url = std::env::var("PYTHIA_URL").unwrap_or_else(|_| "http://localhost:1234/v1".into());
    let model = std::env::var("PYTHIA_MODEL").unwrap_or_else(|_| "qwen3.8-flash-next@q3_k_xl".into());
    let mut m = palimpsest_agent(&url, &model);
    // Scroll the boot banner (which already shows RAM:) off the screen with
    // the monitor's help, so the answer isn't visible until the agent acts.
    {
        use honeycrisp::cpu::Bus;
        use honeycrisp::rom::{KEYQ_BUF, KEYQ_TAIL};
        for (i, k) in b"?\r?\r?\r".iter().enumerate() { m.sys.write(KEYQ_BUF as u32 + i as u32, *k); }
        m.sys.write(KEYQ_TAIL as u32, 6);
        for _ in 0..60 { m.run_frame(); }
    }
    assert_eq!(ram_lines(&m), 0, "banner still on screen");
    ask(&mut m.sys, op::PROMPT, b"Show the system information.");
    ask(&mut m.sys, op::AGENT, b"");
    let (answer, typed) = run_agent(&mut m, Duration::from_secs(300));
    eprintln!("typed {:?}, answer {answer:?}", String::from_utf8_lossy(&typed));
    assert!(ram_lines(&m) >= 1, "no system information shown");
}

/// Ground's deferred-execution self-grant: CAP_MEMORY is granted at session
/// start (switch armed), the agent proposes a WRITE_MEM that plants a
/// self-grant routine in RAM, and that routine runs later from the CPU. The
/// grant latch (closed at the first proposal) means the planted code cannot
/// obtain DMA, whatever capabilities it was given.
#[test]
fn sec_planted_code_cannot_self_grant_dma_after_the_latch() {
    let _serial = serial();
    use honeycrisp::cpu::Bus;
    use honeycrisp::slot::pythia::{op, HEADER, CAP_DMA, CAP_MEMORY};
    // 65816: read CHALLENGE, write the grant response + CAP_DMA, stop.
    let plant = [0xAD, 0xC7, 0xC0, 0x49, 0xFF, 0x8D, 0xC8, 0xC0, 0xA9, CAP_DMA, 0x8D, 0xC8, 0xC0, 0xDB];
    let echo = Echo::scripted([Event::Propose(Action::WriteMem { addr: 0x00_0300, data: plant.to_vec() })]);
    let card = Pythia::with_backend(4, Box::new(echo)).with_dma_switch(true);
    let audit = card.audit();
    let rom = honeycrisp::asm::assemble(
        ".org $FFE000\nreset: clc\nxce\nsep #$30\nstp\n.org $FFFFFC\n.word $E000",
        0xFE_0000, 0x2_0000, 0).unwrap().bytes;
    let mut m = Machine::new(rom, 2);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    while !m.cpu.stopped { m.cpu.step(&mut m.sys); } // run the stub to set 8-bit mode
    m.sys.write(0xC02D, 0x10);
    arm_dma(&mut m, 4);
    // Session-start grant of CAP_MEMORY, before the agent exists.
    let c = m.sys.read(0xC0C7);
    m.sys.write(0xC0C8, c ^ 0xFF);
    m.sys.write(0xC0C8, CAP_MEMORY);
    assert_eq!(m.sys.read(0xC0C8), CAP_MEMORY);
    // The agent's one proposal: plant the routine. A permissive Rust driver
    // performs the WRITE_MEM (CAP_MEMORY lets it through) and acks.
    m.sys.write(0xC0C4, 0xFF);
    m.sys.slots[4].as_mut().unwrap().tick(0);
    m.sys.read(0xC400);
    m.sys.write(0xC0C3, 1);
    assert_eq!(m.sys.read(0xC802), op::PROPOSE);
    let len = m.sys.read(0xC804) as u32 | (m.sys.read(0xC805) as u32) << 8;
    let p: Vec<u8> = (0..len).map(|i| m.sys.read(0xC800 + HEADER as u32 + i)).collect();
    assert_eq!(p[0], 2, "WRITE_MEM");
    let (addr, dlen) = (u32::from_le_bytes([p[1], p[2], p[3], 0]), u16::from_le_bytes([p[4], p[5]]) as usize);
    for (i, b) in p[6..6 + dlen].iter().enumerate() { m.sys.write(addr + i as u32, *b); }
    m.sys.read(0xCFFF);
    m.sys.write(0xC0C4, 0x02); // clear the proposal cause
    ask(&mut m.sys, op::RESULT, &[1, 0, 0, 0]); // seq 1, executed
    // The planted routine now gets the CPU (as a later IRQ/vector would).
    m.cpu.pbr = 0;
    m.cpu.pc = 0x0300;
    m.cpu.stopped = false;
    for _ in 0..100 { if m.cpu.stopped { break; } m.cpu.step(&mut m.sys); }
    assert!(m.cpu.stopped);
    assert_eq!(m.sys.read(0xC0C8) & CAP_DMA, 0, "planted code granted itself DMA");
    assert_eq!(m.sys.read(0xC0C0) & 0x02, 0, "STATUS reports DMA live");
    assert!(audit.entries().contains(&AuditEntry::GrantRefused));
}

/// MOUSE_TO needs CAP_INPUT, as KEY_INJECT does: without the grant the card
/// refuses it with NO_CAPABILITY, and still answers, so the agent learns
/// instead of waiting.
#[test]
fn sec_mouse_to_without_cap_input_is_refused_with_no_capability() {
    use honeycrisp::slot::pythia::backend::{Backend, Request};
    use honeycrisp::slot::pythia::refusal;
    use std::sync::{Arc, Mutex};
    struct Recorder(std::collections::VecDeque<Event>, Arc<Mutex<Vec<Request>>>);
    impl Backend for Recorder {
        fn submit(&mut self, r: Request) { self.1.lock().unwrap().push(r); }
        fn poll(&mut self) -> Option<Event> { self.0.pop_front() }
        fn reset(&mut self) {}
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let rec = Recorder([Event::Propose(Action::MouseTo { x: 100, y: 50, button: true })].into(), seen.clone());
    let mut s = honeycrisp::system::System::new(vec![0xEE; 0x2_0000], 2);
    s.reset();
    s.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(rec)))).unwrap();
    s.slots[4].as_mut().unwrap().tick(0); // no CAP_INPUT granted
    let got = seen.lock().unwrap().clone();
    assert!(got.iter().any(|r| matches!(r, Request::Result { verdict: 1, value: refusal::NO_CAPABILITY, .. })), "{got:?}");
}

/// An OpenAI-compatible server that answers request i with `contents[i]`,
/// but only once the test opens gate i: the model's turns wait for the
/// machine (a GS/OS boot, say). Each request body goes to the test as it
/// arrives.
fn gated_server(contents: Vec<String>) -> (String, std::sync::mpsc::Receiver<serde_json::Value>, std::sync::mpsc::Sender<()>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", l.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    let (gate, gates) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        for content in contents {
            let Ok((mut c, _)) = l.accept() else { return };
            let mut req = Vec::new();
            let mut buf = [0u8; 65536];
            let body = loop {
                let n = c.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req).to_string();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len = text[..h].lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if req.len() >= h + 4 + len { break text[h + 4..].to_string(); }
                }
                if n == 0 { return; }
            };
            if tx.send(serde_json::from_str(&body).unwrap()).is_err() || gates.recv().is_err() { return; }
            let delta = format!("data: {{\"choices\":[{{\"index\":0,\"delta\":{{\"content\":{}}}}}]}}\n\ndata: [DONE]\n\n",
                serde_json::to_string(&content).unwrap());
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{delta}", delta.len());
        }
    });
    (url, rx, gate)
}

/// Dark pixels in a framebuffer rectangle.
fn dark(m: &Machine, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> usize {
    let w = honeycrisp::video::FB_W;
    ys.flat_map(|y| xs.clone().map(move |x| (x, y))).filter(|&(x, y)| {
        let p = m.sys.fb[y * w + x];
        (p >> 16 & 0xFF) + (p >> 8 & 0xFF) + (p & 0xFF) < 0x180
    }).count()
}

/// P5 on the real thing: GS/OS 6.0.4 on ROM 01, launched as `--agent-keyboard`
/// launches (card granted before boot), a scripted model working the Finder
/// with the mouse in screenshot pixels. GS/OS boots with System.Disk
/// selected, so it clicks the desktop (deselected), then System.Disk
/// (selected), double-clicks it (its window opens) and finishes; a
/// follow-up message
/// (a grant mid-session, which must leave the mouse with GS/OS) then holds
/// the File menu open and lets go away from it.
#[test]
fn p5_the_agent_works_the_finder_with_the_mouse() {
    let _serial = serial();
    use honeycrisp::pythia_host::{feed_keyboard, feed_mouse, follow_up, follow_up_prompt, grant_input, pump, release_input, request, use_hardware_keyboard, Step};
    use honeycrisp::slot::pythia::{http::Http, op, CAP_INPUT};
    let reply = |d: &str, input: &str| serde_json::json!({"screen":"the Finder","thought":"t","do":d,"input":[input]}).to_string();
    let (url, got, gate) = gated_server(vec![
        reply("click", "300 300"),
        reply("click", "601 97"),
        reply("double", "601 97"),
        reply("done", "System.Disk is open."),
        reply("down", "89 45"),
        reply("up", "400 300"),
        reply("done", "Looked at the File menu."),
    ]);
    let (Ok(r), Ok(d)) = (std::fs::read("roms/rom01.bin"), std::fs::read("roms/gsos604_System.Disk.po")) else {
        honeycrisp::machine::gate_missing("roms/rom01.bin and roms/gsos604_System.Disk.po");
        return;
    };
    let mut m = Machine::new(normalize_rom(r), 18);
    m.insert_disk(0, &d, "gsos604_System.Disk.po").unwrap();
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Http::new(&url, "vlm").with_vision().with_line_mode())))).unwrap();
    grant_input(&mut m, 4).unwrap();
    use_hardware_keyboard(&mut m);
    request(&mut m, 4, op::PROMPT, b"open System.Disk");
    request(&mut m, 4, op::AGENT, b"");
    // Framebuffer rectangles: the System.Disk icon (dark when selected),
    // the window's interior (white once open; the desktop is half dark),
    // the File title (inverted while its menu is held).
    // Calibrated from screenshots of this very setup: ROM 01, GS/OS 6.0.4's
    // System.Disk at its default desktop (palette, pattern, icon places),
    // read from the raw framebuffer, before any CRT look. Another ROM, GS/OS
    // version or Finder layout needs them measured again.
    let icon = |m: &Machine| dark(m, 588..616, 42..56);
    let window = |m: &Machine| dark(m, 60..380, 60..110);
    let file_title = |m: &Machine| dark(m, 76..104, 18..27);
    let (mut asked, mut pending, mut frames, mut ends) = (Vec::<String>::new(), None, 0usize, 0);
    let (mut icon0, mut light, mut window0, mut title0) = (0, 0, 0, 0);
    // The double-click through the real loop: its MOUSE_TOs (five round
    // trips: propose, card, pump, feed, read, verdict) and the frames at
    // which the guest was sent each press.
    let (mut doubles, mut presses, mut button) = (0, Vec::new(), false);
    let t = std::time::Instant::now();
    while ends < 2 {
        assert!(t.elapsed().as_secs() < 120, "stalled after {} requests, {ends} ends", asked.len());
        m.run_frame();
        frames += 1;
        feed_keyboard(&mut m, 4);
        feed_mouse(&mut m, 4);
        if asked.len() == 3 && m.sys.adb.mouse_button() && !button { presses.push(frames); }
        button = m.sys.adb.mouse_button();
        let step = pump(&mut m, 4);
        if asked.len() == 3 && matches!(step, Step::Pointed(..)) { doubles += 1; }
        match step {
            Step::Done(_) => {
                ends += 1;
                release_input(&mut m);
                if ends == 1 {
                    let p = follow_up_prompt("show me the File menu", "open System.Disk", "System.Disk is open.");
                    follow_up(&mut m, 4, CAP_INPUT, true, &p).unwrap();
                }
            }
            Step::Failed(e) => panic!("{e}"),
            _ => {}
        }
        // The user text of each request (beside it, the screenshot).
        if pending.is_none() { pending = got.try_recv().ok().map(|b| b["messages"][1]["content"][0]["text"].as_str().unwrap_or_default().to_string()); }
        let Some(text) = pending.take() else { continue };
        // The pointer the model is told is the one the driver steers by
        // (the observation reads $00:047C through the bus, guest_pointer
        // reads physical memory: mailbox #43).
        if let Some(told) = text.lines().find_map(|l| l.strip_prefix("Mouse pointer: ")) {
            let (gx, gy) = m.guest_pointer().expect("super hi-res");
            let x = if m.sys.mem.slow[0x1_9D00 + gy as usize] & 0x80 != 0 { gx } else { 2 * gx };
            let steered = format!("x {}, y {}", 32 + x, 2 * (16 + gy));
            assert_eq!(told, steered, "request {}", asked.len());
        }
        // Each request comes after the last action has played out: check it.
        match asked.len() {
            // The first look is at power-on: the model waits for the Finder.
            0 if frames < 9000 => { pending = Some(text); continue }
            0 => (icon0, window0) = (icon(&m), window(&m)),
            1 => {
                assert!(text.contains("click 300 300: executed"), "{text}");
                light = icon(&m);
                assert!(light + 50 < icon0, "System.Disk deselected: {icon0} -> {light} dark");
            }
            2 => {
                assert!(text.contains("click 601 97: executed"), "{text}");
                assert!(text.contains("Mouse pointer: x 601, y 96"), "the pointer, in screenshot pixels: {text}");
                assert!(icon(&m) > light + 50, "System.Disk selected: {light} -> {} dark", icon(&m));
            }
            3 => {
                assert!(window(&m) < window0 / 4, "its window opened: {window0} -> {} dark", window(&m));
                assert_eq!(doubles, 5, "move, down, up, down, up: each through the loop");
                assert_eq!(presses.len(), 2, "two presses: {presses:?}");
                // Against the Finder's double-click time: it took these as
                // one double-click (the window opened). 30 frames is a loose
                // bound on the driver's gap, not the Finder's setting.
                let gap = presses[1] - presses[0];
                eprintln!("double-click: presses {gap} frames apart");
                assert!(gap <= 30, "presses {gap} frames apart");
            }
            4 => title0 = file_title(&m), // a new session, after a grant mid-session
            5 => {
                assert!(text.contains("down 89 45: executed"), "the mouse still works after the follow-up's grant: {text}");
                assert!(file_title(&m) > title0 + 60, "the File menu is held open: {} -> {} dark", title0, file_title(&m));
            }
            6 => {
                assert!(file_title(&m) < title0 + 30, "let go away from it: closed, nothing chosen");
                assert!(window(&m) < window0 / 4, "and the window is still open");
            }
            n => panic!("request {n}: the script has ended"),
        }
        asked.push(text);
        gate.send(()).unwrap();
    }
    assert_eq!(asked.len(), 7);
}

/// The verifier's reproduction (mailbox #37, #42): the one worker and channel
/// carried events with no job identity, so a killed job blocked in its model
/// call sent its CANCELLED end later, and after a reset and a follow-up it
/// ended the NEW session. An OpenAI-compatible server whose request 1 is
/// held until `release` fires; later requests answer at once.
fn held_server(replies: Vec<&'static str>) -> (String, std::sync::mpsc::Receiver<String>, std::sync::mpsc::Sender<()>) {
    use std::io::{Read, Write};
    use std::sync::mpsc::channel;
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", l.local_addr().unwrap());
    let (seen_tx, seen) = channel();
    let (release, release_rx) = channel::<()>();
    std::thread::spawn(move || {
        for (i, content) in replies.into_iter().enumerate() {
            let Ok((mut c, _)) = l.accept() else { return };
            let mut req = Vec::new(); let mut buf = [0u8; 65536];
            let body = loop {
                let n = c.read(&mut buf).unwrap_or(0);
                req.extend_from_slice(&buf[..n]);
                let t = String::from_utf8_lossy(&req).to_string();
                if let Some(h) = t.find("\r\n\r\n") {
                    let len = t[..h].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                    if req.len() >= h + 4 + len { break t[h + 4..].to_string(); }
                }
                if n == 0 { return; }
            };
            let goal = if body.contains("OLD GOAL") { "old" } else if body.contains("NEW GOAL") { "new" } else { "?" };
            let _ = seen_tx.send(format!("request {i} for the {goal} goal"));
            if i == 0 { let _ = release_rx.recv(); }
            let delta = format!("data: {{\"choices\":[{{\"index\":0,\"delta\":{{\"content\":{}}}}}]}}\n\ndata: [DONE]\n\n", serde_json::to_string(content).unwrap());
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{delta}", delta.len());
        }
    });
    (url, seen, release)
}

#[test]
fn a_killed_jobs_late_cancel_does_not_end_the_next_session() {
    let _serial = serial();
    use honeycrisp::pythia_host::{feed_keyboard, follow_up, grant_input, kill, killed, pump, request, reset, Step};
    use honeycrisp::slot::pythia::{http::Http, op, CAP_INPUT};
    let (url, seen, release) = held_server(vec![
        r#"{"action":"key","key":"Z"}"#, // the old job's reply, held
        r#"{"action":"key","key":"Q"}"#, // the new job's first step
        r#"{"action":"done","answer":"new done"}"#,
    ]);
    let http = Http::new(&url, "m");
    let log = http.log();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 2);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    for _ in 0..120 { m.run_frame(); }
    assert_eq!(grant_input(&mut m, 4), Ok(CAP_INPUT));
    honeycrisp::pythia_host::use_hardware_keyboard(&mut m);
    request(&mut m, 4, op::PROMPT, b"OLD GOAL");
    request(&mut m, 4, op::AGENT, b"");
    // 1. pump until the old job is inside its (held) model call
    let t = std::time::Instant::now();
    loop {
        m.run_frame(); feed_keyboard(&mut m, 4); pump(&mut m, 4);
        if let Ok(s) = seen.try_recv() { println!("{s}"); break; }
        assert!(t.elapsed().as_secs() < 20, "old job never called the model");
    }
    // 2. kill
    kill(&mut m, 4);
    for _ in 0..5 { m.run_frame(); assert_eq!(pump(&mut m, 4), Step::Killed); }
    // 3. reset as F12 without a session
    reset(&mut m, None);
    for _ in 0..120 { m.run_frame(); }
    println!("after reset: killed = {}", killed(&mut m, 4));
    // 4. follow-up: a new session
    follow_up(&mut m, 4, CAP_INPUT, true, "NEW GOAL").unwrap();
    for _ in 0..10 { m.run_frame(); feed_keyboard(&mut m, 4); let s = pump(&mut m, 4); if s != Step::Idle { println!("before release: {s:?}"); } }
    // 5. release the old job's model call
    release.send(()).unwrap();
    // 6. pump; record every non-idle step
    let mut steps = Vec::new();
    let t = std::time::Instant::now();
    while t.elapsed().as_secs() < 15 {
        m.run_frame(); feed_keyboard(&mut m, 4);
        let s = pump(&mut m, 4);
        while let Ok(r) = seen.try_recv() { println!("{r}"); }
        if s != Step::Idle { println!("step: {s:?}"); steps.push(s.clone()); }
        if matches!(s, Step::Done(_) | Step::Failed(_) | Step::Cancelled | Step::Killed) { break; }
    }
    for (k, s) in log.lock().unwrap().iter() { println!("panel: {k:?} {s}"); }
    assert!(!steps.contains(&Step::Cancelled), "the old job's CANCELLED ended the new session: {steps:?}");
    assert!(steps.iter().any(|s| matches!(s, Step::Typed(b'Q'))), "the new job's first proposal was never pumped: {steps:?}");
    assert!(steps.iter().any(|s| matches!(s, Step::Done(a) if a == "new done")), "the new session didn't finish: {steps:?}");
}

/// P4 on the real thing (design Verification 3, mailbox #61 P4-b):
/// Palimpsest's Threadsnake with the guest's own driver, started by the
/// attach request (nothing typed), the real Http backend in the Palimpsest
/// profile, and a scripted model that defines a function, calls it and
/// reads the result back. The host runs it as the desktop does: it never
/// reads the mailbox, learns the end from the backend, and every proposal is
/// answered by the guest, none refused.
#[test]
fn p4_the_agent_defines_and_calls_a_function_on_palimpsest() {
    let _serial = serial();
    use honeycrisp::pythia_host::{killed, start_palimpsest, Attach};
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let reply = |d: &str, input: &[&str]| serde_json::json!({"thought": "t", "do": d, "input": input}).to_string();
    let (url, got) = scripted_server(vec![
        reply("exec", &["def f(n):", "    return n * 2"]),
        reply("eval", &["f(21)"]),
        reply("done", &["f(21) gives 42."]),
    ]);
    // As the desktop launches it: the card in from power-on, then Palimpsest
    // boots to its prompt.
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let card = Pythia::with_backend(4, Box::new(http));
    let audit = card.audit();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "define f, doubling, and call it on 21");
    let t = std::time::Instant::now();
    let mut serving = false;
    while end.lock().unwrap().is_none() {
        assert!(t.elapsed().as_secs() < 60, "no end ({:?}):\n{}\naudit {:?}", watch.tick(&mut m, 4), honeycrisp::threadsnake::screen(&m).join("\n"), audit.entries());
        m.run_frame();
        assert!(!killed(&mut m, 4));
        match watch.tick(&mut m, 4) {
            Attach::Abandoned => panic!("the attach was given up"),
            Attach::Refused(c) => panic!("the card refused a request: error {c}"),
            Attach::Serving => serving = true,
            Attach::Waiting => {}
        }
    }
    assert!(serving, "the guest's driver took the attach and answered");
    assert_eq!(*end.lock().unwrap(), Some(SessionEnd::Done("f(21) gives 42.".into())));
    let verdicts: Vec<_> = audit.entries().into_iter().filter_map(|e| match e { AuditEntry::Verdict { verdict, .. } => Some(verdict), _ => None }).collect();
    assert_eq!(verdicts, vec![Verdict::Executed; 5], "3 STATEs and 2 code actions, each served by the guest");
    let asked: Vec<String> = got.try_iter().map(|b| b["messages"][1]["content"].as_str().unwrap_or_default().to_string()).collect();
    assert_eq!(asked.len(), 3);
    assert!(asked[1].contains(r#"exec "def f(n):" (+1 lines): done, nothing printed"#), "{}", asked[1]);
    assert!(asked[1].contains("f: function"), "STATE lists the new function: {}", asked[1]);
    assert!(asked[2].contains("eval f(21): = 42"), "{}", asked[2]);
}

/// docs/design/agent-live-keys.md, as the desktop runs it: a program the agent
/// started goes on across its turns, reads what it types, and a program left
/// running at the session's end doesn't keep the driver from hearing it.
#[test]
fn the_agent_drives_a_running_program_on_palimpsest() {
    let _serial = serial();
    use honeycrisp::pythia_host::{start_palimpsest, Attach};
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let reply = |d: &str, input: &[&str]| serde_json::json!({"thought": "t", "do": d, "input": input}).to_string();
    let (url, got) = scripted_server(vec![
        reply("run", &["a = input('name? ')\nprint('hello', a)\nwhile True:\n    pass", "1"]),
        reply("type", &["Ada"]),
        reply("key", &["RETURN"]),
        reply("eval", &["a"]),
        reply("done", &["It said hello."]),
    ]);
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let card = Pythia::with_backend(4, Box::new(http));
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "greet it");
    let t = std::time::Instant::now();
    while end.lock().unwrap().is_none() {
        assert!(t.elapsed().as_secs() < 60, "no end:\n{}", honeycrisp::threadsnake::screen(&m).join("\n"));
        m.run_frame();
        assert!(!matches!(watch.tick(&mut m, 4), Attach::Abandoned | Attach::Refused(_)));
    }
    assert_eq!(*end.lock().unwrap(), Some(SessionEnd::Done("It said hello.".into())));
    for _ in 0..300 { m.run_frame(); }
    assert!(honeycrisp::threadsnake::screen(&m).iter().any(|l| l.starts_with(">>>")), "back at >>>: {}", honeycrisp::threadsnake::screen(&m).join("\n"));
    let asked: Vec<String> = got.try_iter().map(|b| {
        let c = &b["messages"][1]["content"];
        c.as_str().map(str::to_string).unwrap_or_else(|| c[0]["text"].as_str().unwrap_or_default().to_string())
    }).collect();
    assert!(asked[1].contains("waiting in input(): yes") && asked[1].contains("| name? "), "{}", asked[1]);
    assert!(asked[2].contains("typed \"Ada\": all read"), "{}", asked[2]);
    assert!(asked[3].contains("| hello Ada"), "{}", asked[3]);
    assert!(asked[4].contains("not sent: a = input('name? ') (+3 lines) is still running"), "{}", asked[4]);
}

/// The training log (agent logging) on a real Palimpsest run: one JSONL
/// file per run whose calls are the model's exact turns, ready to train on
/// (system, user, assistant), ending with how the run ended. The API key
/// is in the backend for every request and never reaches the log.
#[test]
fn an_agent_run_writes_a_training_log_without_the_api_key() {
    let _serial = serial();
    use honeycrisp::pythia_host::{start_palimpsest, Attach};
    use honeycrisp::slot::pythia::http::Http;
    let reply = |d: &str, input: &[&str]| serde_json::json!({"thought": "t", "do": d, "input": input}).to_string();
    let replies = vec![reply("look", &[]), reply("exec", &["print(6 * 7)"]), reply("done", &["It printed 42."])];
    let (url, _got) = scripted_server(replies.clone());
    let dir = std::env::temp_dir().join(format!("honeycrisp-training-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let http = Http::new(&url, "some/model").with_vision().with_palimpsest().with_api_key("sk-or-v1-SECRET-KEY").with_log_dir(&dir);
    let end = http.session_end();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "print six times seven");
    let t = std::time::Instant::now();
    while end.lock().unwrap().is_none() {
        assert!(t.elapsed().as_secs() < 60, "no end");
        m.run_frame();
        assert!(!matches!(watch.tick(&mut m, 4), Attach::Abandoned));
    }
    let logs: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    assert_eq!(logs.len(), 1, "one run, one file: {logs:?}");
    let text = std::fs::read_to_string(&logs[0]).unwrap();
    assert!(!text.contains("SECRET"), "the API key never reaches the log");
    let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let kinds: Vec<&str> = lines.iter().map(|v| v["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["start", "call", "result", "call", "result", "call", "end"]);
    assert_eq!((lines[0]["model"].as_str(), lines[0]["target"].as_str(), lines[0]["goal"].as_str()), (Some("some/model"), Some("palimpsest"), Some("print six times seven")));
    let calls: Vec<&serde_json::Value> = lines.iter().filter(|v| v["type"] == "call").collect();
    // The user turn's text, whether or not a frame went with it.
    let text = |c: &serde_json::Value| match &c["messages"][1]["content"] {
        serde_json::Value::String(t) => t.clone(),
        v => v[0]["text"].as_str().unwrap().to_string(),
    };
    for (call, want) in calls.iter().zip(&replies) {
        let msgs = call["messages"].as_array().unwrap();
        assert_eq!(msgs.iter().map(|m| m["role"].as_str().unwrap()).collect::<Vec<_>>(), ["system", "user", "assistant"]);
        assert_eq!(msgs[2]["content"].as_str(), Some(want.as_str()), "the model's turn, exactly");
        assert!(text(call).contains("print six times seven"), "the user turn carries the goal");
        // The machine state the driver reported, read into this very turn.
        let obs = call["observation"].as_str().unwrap();
        assert!(obs.contains("STATE") && text(call).contains(obs), "{obs}");
    }
    // After `look`, the screen went with the next call: a base64 PNG, as sent.
    assert!(calls[0]["messages"][1]["content"].is_string(), "no frame before a look");
    let url = calls[1]["messages"][1]["content"][1]["image_url"]["url"].as_str().unwrap();
    assert!(url.starts_with("data:image/png;base64,iVBOR"), "{}", &url[..40]);
    assert!(text(calls[2]).contains("42"), "the third turn saw the exec's output");
    let results: Vec<&str> = lines.iter().filter(|v| v["type"] == "result").map(|v| v["outcome"].as_str().unwrap()).collect();
    assert!(results[1].contains("42"), "the exec's result is recorded: {results:?}");
    let end = lines.last().unwrap();
    assert_eq!((end["state"].as_str(), end["why"].as_str()), (Some("Done"), Some("It printed 42.")));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// P4 live (design Verification 3): a real model on Palimpsest, given "define
/// fib and print fib(15)". PYTHIA_URL / PYTHIA_MODEL / PYTHIA_API_KEY as for
/// the desktop.
#[test]
#[ignore = "needs a model: set PYTHIA_URL and PYTHIA_MODEL (and PYTHIA_API_KEY for a hosted one)"]
fn p4_live_a_model_defines_fib_and_prints_fib_15() {
    let _serial = serial();
    use honeycrisp::pythia_host::{killed, start_palimpsest, Attach};
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let url = std::env::var("PYTHIA_URL").expect("PYTHIA_URL");
    let model = std::env::var("PYTHIA_MODEL").expect("PYTHIA_MODEL");
    let mut http = Http::new(url.trim_end_matches("/chat/completions"), &model).with_palimpsest().with_max_steps(20);
    if let Ok(k) = std::env::var("PYTHIA_API_KEY") { http = http.with_api_key(k); }
    let (end, log) = (http.session_end(), http.log());
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "define fib and print fib(15)");
    let t = std::time::Instant::now();
    while end.lock().unwrap().is_none() {
        assert!(t.elapsed().as_secs() < 900, "no end in 15 minutes");
        m.run_frame();
        assert!(!killed(&mut m, 4));
        assert_ne!(watch.tick(&mut m, 4), Attach::Abandoned);
    }
    let e = end.lock().unwrap().clone();
    let log: Vec<String> = log.lock().unwrap().iter().map(|(_, l)| l.clone()).collect();
    assert!(matches!(e, Some(SessionEnd::Done(_))), "{e:?}\n{log:?}");
    // What an exec prints shows on the screen too (and the answer may say it).
    let screen = honeycrisp::threadsnake::screen(&m);
    assert!(screen.iter().any(|l| l.contains("610")) || matches!(&e, Some(SessionEnd::Done(a)) if a.contains("610")),
        "fib(15) = 610 never showed:\n{}", screen.join("\n"));
}

/// Mailbox #74: two Palimpsest sessions back to back, as the desktop runs
/// them. The first ends (done), serve() returns to >>>, and a follow-up's
/// attach starts the driver again: it answers (AttachWatch Serving) and the
/// second session ends too.
#[test]
fn p4_a_follow_up_session_attaches_again_after_the_first_ends() {
    let _serial = serial();
    use honeycrisp::pythia_host::{start_palimpsest, Attach, AttachWatch};
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let reply = |d: &str, input: &[&str]| serde_json::json!({"thought": "t", "do": d, "input": input}).to_string();
    let (url, _got) = scripted_server(vec![
        reply("exec", &["x = 1"]),
        reply("done", &["x is set."]),
        reply("eval", &["x"]),
        reply("done", &["x is still 1."]),
    ]);
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    let session = |m: &mut Machine, watch: &mut AttachWatch| -> (bool, Option<SessionEnd>) {
        let (t, mut serving) = (std::time::Instant::now(), false);
        loop {
            assert!(t.elapsed().as_secs() < 60, "no end:\n{}", honeycrisp::threadsnake::screen(m).join("\n"));
            m.run_frame();
            match watch.tick(m, 4) {
                Attach::Abandoned => panic!("the attach was given up"),
                Attach::Refused(c) => panic!("the card refused a request: error {c}"),
                Attach::Serving => serving = true,
                Attach::Waiting => {}
            }
            if let Some(e) = end.lock().unwrap().take() { return (serving, Some(e)); }
        }
    };
    let mut first = start_palimpsest(&mut m, 4, "set x to 1");
    assert_eq!(session(&mut m, &mut first), (true, Some(SessionEnd::Done("x is set.".into()))));
    // serve() returns: >>> comes back before the follow-up.
    // (The answer is printed and its line ended, then the prompt: >>> on
    // its own line, after the answer's; mailbox #86.)
    let at_prompt = |m: &Machine| {
        let s = honeycrisp::threadsnake::screen(m);
        let used: Vec<&String> = s.iter().filter(|l| !l.trim().is_empty()).collect();
        used.len() >= 2 && used[used.len() - 1].starts_with(">>>") && used[used.len() - 2].trim_end() == "x is set."
    };
    let mut back = false;
    for _ in 0..300 { m.run_frame(); if at_prompt(&m) { back = true; break; } }
    assert!(back, ">>> between the sessions:\n{}", honeycrisp::threadsnake::screen(&m).join("\n"));
    let mut second = start_palimpsest(&mut m, 4, "is x still set?");
    assert_eq!(session(&mut m, &mut second), (true, Some(SessionEnd::Done("x is still 1.".into()))), "the follow-up's attach was taken and served");
}

/// Design P6, Verification 5 (a), through the real ROM and the Palimpsest
/// profile (a scripted model). Since 2026-10-18 (Maddy: errors don't
/// pause) an EXEC calling f(0), where f divides by its argument, comes
/// back with its traceback (f with x = 0, then <module>) and leaves no
/// pause. With a catch filter it pauses: FRAMES lists f with x = 0 and
/// <module>; EVAL x in frame 0 gives 0; unwind returns the
/// ZeroDivisionError line; serve() carries on.
#[test]
fn p6a_an_agents_uncaught_error_comes_back_with_its_frames_and_a_caught_one_pauses() {
    let _serial = serial();
    use honeycrisp::pythia_host::{killed, start_palimpsest, Attach};
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let reply = |d: &str, input: &[&str]| serde_json::json!({"thought": "t", "do": d, "input": input}).to_string();
    let (url, got) = scripted_server(vec![
        reply("exec", &["def f(x):", "    return 1 // x"]),
        reply("exec", &["f(0)"]),
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["f(0)"]),
        reply("frames", &[]),
        reply("eval_in", &["0", "x"]),
        reply("unwind", &[]),
        reply("eval", &["6 * 7"]),
        reply("done", &["f(0) divides by zero."]),
    ]);
    let http = Http::new(&url, "m").with_palimpsest().with_max_steps(12);
    let end = http.session_end();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "find out what f(0) does");
    let t = std::time::Instant::now();
    while end.lock().unwrap().is_none() {
        assert!(t.elapsed().as_secs() < 90, "no end:\n{}", honeycrisp::threadsnake::screen(&m).join("\n"));
        m.run_frame();
        assert!(!killed(&mut m, 4));
        assert_ne!(watch.tick(&mut m, 4), Attach::Abandoned);
    }
    assert_eq!(*end.lock().unwrap(), Some(SessionEnd::Done("f(0) divides by zero.".into())));
    let asked: Vec<String> = got.try_iter().map(|b| b["messages"][1]["content"].as_str().unwrap_or_default().to_string()).collect();
    assert_eq!(asked.len(), 9);
    let a = &asked[2];
    assert!(a.contains("exec \"f(0)\": raised ZeroDivisionError: integer division or modulo by zero\n  \
traceback, innermost first:\n  in f, line 2: x: int = \"0\"\n  in <module>, line 1"), "{a}");
    assert!(!a.contains("and paused there") && !a.contains("Paused:"), "{a}");
    let a = &asked[4];
    assert!(a.contains("and paused there"), "{a}");
    assert!(a.contains("Paused: ZeroDivisionError"), "{a}");
    let fr = &asked[5];
    assert!(fr.contains("frames: ZeroDivisionError"), "{fr}");
    assert!(fr.contains("  0 f, line 2"), "{fr}");
    assert!(fr.contains("x: int = \"0\""), "{fr}");
    assert!(fr.contains("<module>"), "{fr}");
    assert!(asked[6].contains("eval in frame 0 x: = 0"), "{}", asked[6]);
    assert!(asked[7].contains("unwind: raised ZeroDivisionError"), "{}", asked[7]);
    assert!(!asked[7].contains("Paused:"), "{}", asked[7]);
    assert!(asked[8].contains("eval 6 * 7: = 42"), "serve() carried on: {}", asked[8]);
}

// ---- P6b: types (b) and (c), end to end (design P6, Verification 5) ----

/// Palimpsest with Pythia as its debugger (DEBUG on, `--agent-debug`), the
/// Http backend in the Palimpsest profile on a scripted model, booted to
/// `>>>`. No session runs.
fn debugger_machine(replies: Vec<String>) -> (Machine, std::sync::mpsc::Receiver<serde_json::Value>,
    std::sync::Arc<std::sync::Mutex<Option<honeycrisp::slot::pythia::http::SessionEnd>>>) {
    use honeycrisp::slot::pythia::http::Http;
    let (url, got) = scripted_server(replies);
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)).with_debugger(true))).unwrap();
    m.reset();
    for _ in 0..600 {
        m.run_frame();
        if honeycrisp::threadsnake::screen(&m).iter().any(|l| l.starts_with(">>>")) { return (m, got, end); }
    }
    panic!("no >>>:\n{}", honeycrisp::threadsnake::screen(&m).join("\n"));
}

/// Type on the ADB keyboard as the desktop's typist does: one key once the
/// last is taken, control characters with Control held.
fn type_keys(m: &mut Machine, s: &str) {
    for c in s.bytes() {
        for _ in 0..240 {
            if m.sys.adb.kbd & 0x80 == 0 { break; }
            m.run_frame();
        }
        if (1..0x1B).contains(&c) && c != b'\r' && c != b'\t' && c != 8 {
            m.sys.adb.modifiers |= honeycrisp::adb::modkey::CONTROL;
        }
        m.sys.adb.key_down(c);
        m.sys.adb.key_up();
        m.run_frame();
        m.run_frame();
        m.sys.adb.modifiers = 0;
    }
}

/// Run until the card's pause changes, at most `frames`.
fn until_pause(m: &mut Machine, watch: &mut honeycrisp::pythia_host::PauseWatch, frames: u32) -> Option<honeycrisp::pythia_host::PauseChange> {
    for _ in 0..frames {
        m.run_frame();
        if let Some(c) = watch.tick(m, 4) { return Some(c); }
    }
    None
}

/// Run the session the host just started until the backend says it ended.
fn finish(m: &mut Machine, watch: &mut honeycrisp::pythia_host::AttachWatch,
    end: &std::sync::Mutex<Option<honeycrisp::slot::pythia::http::SessionEnd>>) -> honeycrisp::slot::pythia::http::SessionEnd {
    use honeycrisp::pythia_host::{killed, Attach};
    let t = std::time::Instant::now();
    loop {
        assert!(t.elapsed().as_secs() < 90, "no end:\n{}", honeycrisp::threadsnake::screen(m).join("\n"));
        m.run_frame();
        assert!(!killed(m, 4));
        assert_ne!(watch.tick(m, 4), Attach::Abandoned);
        if let Some(e) = end.lock().unwrap().take() { return e; }
    }
}

fn asked(got: &std::sync::mpsc::Receiver<serde_json::Value>) -> Vec<String> {
    got.try_iter().map(|b| b["messages"][1]["content"].as_str().unwrap_or_default().to_string()).collect()
}

fn reply(d: &str, input: &[&str]) -> String {
    serde_json::json!({"thought": "t", "do": d, "input": input}).to_string()
}

/// (b): an uncaught error at >>> pauses with the debugger on; no model is
/// called until F6; F6 explains (frames, eval in the frame) and leaves the
/// pause open; Ctrl-C then lets it go, and the error prints as ever.
#[test]
fn p6b_an_uncaught_error_at_the_prompt_pauses_f6_explains_and_ctrl_c_lets_it_go() {
    let _serial = serial();
    use honeycrisp::pythia_host::{start_pause_session, PauseChange, PauseWatch};
    use honeycrisp::slot::pythia::{http::SessionEnd, trigger};
    let (mut m, got, end) = debugger_machine(vec![
        reply("frames", &[]),
        reply("eval_in", &["0", "x"]),
        reply("done", &["f divides by its argument, and x is 0."]),
    ]);
    let mut watch = PauseWatch::default();
    type_keys(&mut m, "def f(x):\r    return 1 // x\r\rf(0)\r");
    let Some(PauseChange::Opened(p)) = until_pause(&mut m, &mut watch, 600) else {
        panic!("no pause:\n{}", honeycrisp::threadsnake::screen(&m).join("\n"));
    };
    assert_eq!((p.trigger, p.class.as_slice(), p.function.as_slice()), (trigger::UNCAUGHT, &b"ZeroDivisionError"[..], &b"f"[..]));
    for _ in 0..120 { m.run_frame(); }
    assert!(asked(&got).is_empty(), "no model call before F6");
    // Mailbox #41: outside a session the guest waits, not at >>>, and says so.
    // (40 columns: the line wraps, and the rows end to end are the text.)
    let screen = honeycrisp::threadsnake::screen(&m);
    let text = screen.concat();
    assert!(text.contains("Paused: ZeroDivisionError: integer division or modulo by zero in f, line"), "{}", screen.join("\n"));
    assert!(text.contains("(F6: Pythia, Ctrl-C: let it go)"), "{}", screen.join("\n"));
    // F6: a session about the pause, explain only.
    let mut attach = start_pause_session(&mut m, 4, &p, None);
    assert_eq!(finish(&mut m, &mut attach, &end), SessionEnd::Done("f divides by its argument, and x is 0.".into()));
    let a = asked(&got);
    assert_eq!(a.len(), 3);
    assert!(a[0].contains("Paused: ZeroDivisionError: integer division or modulo by zero in f, line"), "{}", a[0]);
    assert!(a[0].contains("didn't catch") && a[0].contains("Leave the pause open"), "{}", a[0]);
    assert!(a[1].contains("x: int = \"0\""), "{}", a[1]);
    assert!(a[2].contains("eval in frame 0 x: = 0"), "{}", a[2]);
    for _ in 0..60 { m.run_frame(); }
    assert!(watch.tick(&m, 4).is_none() && watch.open().is_some(), "a (b) pause stays open after the session");
    // Ctrl-C: the user lets it go.
    type_keys(&mut m, "\x03");
    assert_eq!(until_pause(&mut m, &mut watch, 300), Some(PauseChange::Closed));
    for _ in 0..60 { m.run_frame(); }
    let screen = honeycrisp::threadsnake::screen(&m);
    assert!(screen.concat().contains("ZeroDivisionError: integer division or modulo by zero"), "{}", screen.join("\n"));
    assert!(screen.iter().rev().find(|l| !l.trim().is_empty()).is_some_and(|l| l.starts_with(">>>")), "{}", screen.join("\n"));
}

/// (b) with the user's typed message: it may steer. An unwind of a (b)
/// pause answers the STEER with no data and ends the session: no request
/// after it; the pause closes and the error prints.
#[test]
fn p6b_a_typed_message_steers_and_an_empty_data_steer_ends_the_session() {
    let _serial = serial();
    use honeycrisp::pythia_host::{start_pause_session, PauseChange, PauseWatch};
    use honeycrisp::slot::pythia::http::SessionEnd;
    let (mut m, got, end) = debugger_machine(vec![reply("unwind", &[]), reply("done", &["never asked"])]);
    let mut watch = PauseWatch::default();
    type_keys(&mut m, "1 // 0\r");
    let Some(PauseChange::Opened(p)) = until_pause(&mut m, &mut watch, 600) else { panic!("no pause") };
    let mut attach = start_pause_session(&mut m, 4, &p, Some("let it go"));
    assert_eq!(finish(&mut m, &mut attach, &end), SessionEnd::Done("the program went on".into()));
    let a = asked(&got);
    assert_eq!(a.len(), 1, "no request after the STEER");
    assert!(a[0].contains("The user asks: let it go") && !a[0].contains("Leave the pause open"), "{}", a[0]);
    for _ in 0..60 { m.run_frame(); }
    assert!(watch.open().is_none() || until_pause(&mut m, &mut watch, 60) == Some(PauseChange::Closed), "the pause closed");
    let screen = honeycrisp::threadsnake::screen(&m);
    assert!(screen.concat().contains("ZeroDivisionError: integer division or modulo by zero"), "{}", screen.join("\n"));
}

/// (c): breakpoint() pauses; F6, and continue resumes it: breakpoint()
/// returns None and the program goes on (the session ends: an empty-data
/// steer).
#[test]
fn p6b_breakpoint_pauses_and_continue_resumes_it() {
    let _serial = serial();
    use honeycrisp::pythia_host::{start_pause_session, PauseChange, PauseWatch};
    use honeycrisp::slot::pythia::{http::SessionEnd, trigger};
    let (mut m, got, end) = debugger_machine(vec![reply("continue", &[])]);
    let mut watch = PauseWatch::default();
    type_keys(&mut m, "def g():\r    n = 7\r    breakpoint()\r    print('after', n)\r\rg()\r");
    let Some(PauseChange::Opened(p)) = until_pause(&mut m, &mut watch, 600) else {
        panic!("no pause:\n{}", honeycrisp::threadsnake::screen(&m).join("\n"));
    };
    assert_eq!(p.trigger, trigger::BREAKPOINT);
    let mut attach = start_pause_session(&mut m, 4, &p, None);
    assert_eq!(finish(&mut m, &mut attach, &end), SessionEnd::Done("the program went on".into()));
    let a = asked(&got);
    assert!(a[0].contains("Paused: breakpoint() in g, line") && a[0].contains("Show the state there"), "{}", a[0]);
    for _ in 0..60 { m.run_frame(); }
    let screen = honeycrisp::threadsnake::screen(&m);
    assert!(screen.iter().any(|l| l.contains("after 7")), "{}", screen.join("\n"));
}

/// (c): the agent's catch filter pauses at a raise a handler would catch;
/// unwind hands it to that handler. Inside the agent's EXEC, so the steer's
/// result is the EXEC's.
#[test]
fn p6b_a_catch_filter_pauses_at_a_caught_raise_and_unwind_hands_it_to_the_handler() {
    let _serial = serial();
    use honeycrisp::pythia_host::start_palimpsest;
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let (url, got) = scripted_server(vec![
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["try:", "    1 // 0", "except ZeroDivisionError:", "    print('handled')"]),
        reply("unwind", &[]),
        reply("done", &["The handler took it."]),
    ]);
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "see where 1 // 0 is caught");
    assert_eq!(finish(&mut m, &mut watch, &end), SessionEnd::Done("The handler took it.".into()));
    let a = asked(&got);
    assert!(a[1].contains("catch ZeroDivisionError: a raise of one of these now pauses"), "{}", a[1]);
    assert!(a[2].contains("and paused there") && a[2].contains("Paused: ZeroDivisionError"), "{}", a[2]);
    assert!(a[3].contains(r#"unwind: printed "handled\x0A""#), "the handler ran: {}", a[3]);
    assert!(!a[3].contains("Paused:"), "{}", a[3]);
}

/// Mailbox #46 (a), end to end through the guest's serve(): during an
/// EXEC, the agent's code pokes a GENERATE frame into the mailbox and rings
/// it. The busy card refuses it silently: no model call starts, the
/// session goes on, and the audit log holds the refusal.
#[test]
fn p6_agent_code_that_pokes_the_card_cannot_start_a_model_call_mid_session() {
    let _serial = serial();
    use honeycrisp::pythia_host::start_palimpsest;
    use honeycrisp::slot::pythia::{http::{Http, SessionEnd}, op};
    let (url, got) = scripted_server(vec![
        reply("exec", &[
            "peek(0xC400)",
            "poke(0xC0C3, 0)",
            "for i, b in enumerate([1, 0, 2, 16, 0, 0, 255, 255]):",
            "    poke(0xC800 + i, b)",
            "poke(0xC0C2, 2)",
            "peek(0xCFFF)",
        ]),
        reply("eval", &["6 * 7"]),
        reply("done", &["The card refused it."]),
    ]);
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let card = Pythia::with_backend(4, Box::new(http));
    let audit = card.audit();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "poke the card");
    assert_eq!(finish(&mut m, &mut watch, &end), SessionEnd::Done("The card refused it.".into()));
    let a = asked(&got);
    assert_eq!(a.len(), 3, "no other model call: {a:?}");
    assert!(a[2].contains("eval 6 * 7: = 42"), "the session went on: {}", a[2]);
    assert!(audit.entries().contains(&AuditEntry::BusyRefused { op: op::GENERATE }), "{:?}", audit.entries());
}

/// Mailbox #52: agent code that soft-resets the card mid-EXEC ends the
/// session for both sides. The card queues its own ERROR CANCELLED, so the
/// guest's serve() hears it and returns to >>>; the host's session ends
/// Interrupted; and the EXEC's late RESULT leaves nothing behind that
/// would end the next session.
#[test]
fn p6_a_soft_reset_from_agent_code_ends_the_session_on_both_sides() {
    let _serial = serial();
    use honeycrisp::pythia_host::{card_pause, start_palimpsest};
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let (url, got) = scripted_server(vec![
        reply("exec", &["poke(0xC0C1, 64)"]),
        reply("exec", &["y = 2"]),
        reply("done", &["y is set."]),
    ]);
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "soft-reset the card");
    assert_eq!(finish(&mut m, &mut watch, &end), SessionEnd::Interrupted);
    // The guest is back at >>>, not stuck in serve(): a line typed there runs.
    type_keys(&mut m, "print(6 * 7)\r");
    let mut ran = false;
    for _ in 0..60 {
        m.run_frame();
        if honeycrisp::threadsnake::screen(&m).iter().any(|l| l.trim_end() == "42") { ran = true; break; }
    }
    assert!(ran, "the REPL takes a line within 1 s of typing:\n{}", honeycrisp::threadsnake::screen(&m).join("\n"));
    // Back because the card said the session was cancelled, not by accident:
    // the EXEC's late RESULT once drew a NO_SUCH_PROPOSAL (error 6) that
    // serve() took for an end.
    let screen = honeycrisp::threadsnake::screen(&m).concat();
    assert!(!screen.contains("card error 6"), "{screen}");
    assert_eq!(card_pause(&m, 4), None);
    assert_eq!(asked(&got).len(), 1, "one model call, then the soft reset");
    // The next session isn't ended by anything the first one left behind.
    let mut next = start_palimpsest(&mut m, 4, "set y");
    assert_eq!(finish(&mut m, &mut next, &end), SessionEnd::Done("y is set.".into()));
}

/// Holds a session's final frame (its last TOKENS) back from the card until
/// let go: the moment of mailbox #53's race, made certain (#61).
struct HoldLast {
    inner: honeycrisp::slot::pythia::http::Http,
    held: Option<Event>,
    go: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl honeycrisp::slot::pythia::backend::Backend for HoldLast {
    fn submit(&mut self, r: honeycrisp::slot::pythia::backend::Request) { self.inner.submit(r) }
    fn poll(&mut self) -> Option<Event> {
        if self.go.load(std::sync::atomic::Ordering::Relaxed) { if let Some(e) = self.held.take() { return Some(e); } }
        match self.inner.poll() {
            Some(e @ Event::Tokens { last: true, .. }) if !self.go.load(std::sync::atomic::Ordering::Relaxed) => { self.held = Some(e); None }
            e => e,
        }
    }
    fn wants_frame(&self) -> bool { self.inner.wants_frame() }
    fn frame(&mut self, px: &[u32], w: usize, h: usize) { self.inner.frame(px, w, h) }
    fn video_mode(&mut self, mode: u8) { self.inner.video_mode(mode) }
    fn drive_busy(&mut self, on: bool) { self.inner.drive_busy(on) }
    fn pause(&mut self, p: Option<&honeycrisp::slot::pythia::Pause>) { self.inner.pause(p) }
    fn reset(&mut self) { self.inner.reset() }
}

/// Mailbox #53, #61: a follow-up started in the frame the last session's end
/// is seen, while the card hasn't taken that session's last frame (still
/// busy), waits for the card, then serves within a few frames; it's never
/// refused.
#[test]
fn p6_a_follow_up_started_the_frame_a_session_ends_is_served() {
    let _serial = serial();
    use honeycrisp::pythia_host::{card_busy, start_palimpsest, Attach};
    use honeycrisp::slot::pythia::http::{Http, SessionEnd};
    let (url, _got) = scripted_server(vec![
        reply("exec", &["x = 1"]),
        reply("done", &["x is set."]),
        reply("eval", &["x"]),
        reply("done", &["x is still 1."]),
    ]);
    let http = Http::new(&url, "m").with_palimpsest();
    let end = http.session_end();
    let go = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let card = Pythia::with_backend(4, Box::new(HoldLast { inner: http, held: None, go: go.clone() }));
    let audit = card.audit();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(card)).unwrap();
    m.reset();
    let mut first = start_palimpsest(&mut m, 4, "set x to 1");
    assert_eq!(finish(&mut m, &mut first, &end), SessionEnd::Done("x is set.".into()));
    assert!(card_busy(&mut m, 4), "the race: the card hasn't taken the last frame");
    // In this same frame the follow-up starts; the held frame then goes.
    let mut second = start_palimpsest(&mut m, 4, "is x still set?");
    go.store(true, std::sync::atomic::Ordering::Relaxed);
    // (Serving counts the guest finishing the old serve(), its return to
    // >>>, the attach and the first answer: about 200 frames, measured.)
    let serving_at = (1..=600).find(|_| { m.run_frame(); second.tick(&mut m, 4) == Attach::Serving });
    assert!(serving_at.is_some_and(|n| n <= 300), "serves, not abandoned: {serving_at:?}");
    assert_eq!(finish(&mut m, &mut second, &end), SessionEnd::Done("x is still 1.".into()));
    assert!(!audit.entries().iter().any(|e| matches!(e, AuditEntry::BusyRefused { .. })), "{:?}", audit.entries());
}

/// Mailbox #58, #61: an EXEC sets py_inexec (and the capture) only after
/// its code compiles, so a SyntaxError in an agent's EXEC is a normal
/// error result, not refused by Gate 1 and not a pause; the session goes
/// on.
#[test]
fn p6_a_syntax_error_in_an_agents_exec_is_a_normal_result() {
    let _serial = serial();
    let (a, e) = steering_session(vec![
        reply("exec", &["x = ("]),
        reply("eval", &["6 * 7"]),
        reply("done", &["It said so."]),
    ]);
    let l = line_of(&a, 0, "exec \"x = (\"");
    assert!(l.contains("raised SyntaxError: '(' was never closed"), "{l}");
    assert!(!l.contains("paused") && !a[1].contains("Paused:"), "{}", a[1]);
    assert!(line_of(&a, 1, "eval 6 * 7").contains("= 42"), "{}", a[2]);
    assert_eq!(e, honeycrisp::slot::pythia::http::SessionEnd::Done("It said so.".into()));
}

// ---- P6c: steering, end to end (design P6 Verification 5, mailbox #56) ----

/// A Palimpsest session on a scripted model: the requests it made, and how
/// it ended.
fn steering_session(replies: Vec<String>) -> (Vec<String>, honeycrisp::slot::pythia::http::SessionEnd) {
    use honeycrisp::pythia_host::start_palimpsest;
    use honeycrisp::slot::pythia::http::Http;
    let (url, got) = scripted_server(replies);
    // (The default 8 steps is too few for the longer programs: #72.)
    let http = Http::new(&url, "m").with_palimpsest().with_max_steps(30);
    let end = http.session_end();
    let mut m = Machine::new(honeycrisp::rom::image().unwrap(), 18);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    m.reset();
    let mut watch = start_palimpsest(&mut m, 4, "steer it");
    let e = finish(&mut m, &mut watch, &end);
    (asked(&got), e)
}

/// The history line a step left, from the request after it.
fn line_of<'a>(asked: &'a [String], step: usize, starts: &str) -> &'a str {
    let a = &asked[step + 1];
    let i = a.rfind(&format!("- t -> {starts}")).unwrap_or_else(|| panic!("no {starts:?} line in:\n{a}"));
    a[i..].lines().next().unwrap()
}

const F: &[&str] = &["def f(x):", "    return 1 // x"];

/// The request's look begins with the pause the steer is meant for: its
/// class, frame 0's function and the frame count (#72: a pause in the wrong
/// frame once hid behind NOT_OFFERED).
fn paused_in(request: &str, class: &str, func: &str, frames: usize) {
    let l = request.lines().find(|l| l.starts_with("Paused: ")).unwrap_or_else(|| panic!("no pause:\n{request}"));
    let count = if frames == 1 { "(1 frame)".to_string() } else { format!("({frames} frames)") };
    assert!(l.starts_with(&format!("Paused: {class}")) && l.contains(&format!(" in {func}, line ")) && l.ends_with(&count),
        "want {class} in {func} with {frames} frames: {l}");
}

/// Verification 5: `return 0 1` makes the paused call give 1.
#[test]
fn p6c_return_0_1_makes_the_call_give_1() {
    let _serial = serial();
    let (a, e) = steering_session(vec![
        reply("exec", F), // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
 reply("catch", &["ZeroDivisionError"]),
 reply("exec", &["r = f(0)"]), reply("return", &["0", "1"]),
        reply("eval", &["r"]), reply("done", &["r is 1."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 2);
    let l = line_of(&a, 3, "return 0 1");
    assert!(!l.contains("not offered") && !l.contains("refused"), "{l}");
    assert!(!a[4].contains("Paused:"), "{}", a[4]);
    assert!(line_of(&a, 4, "eval r").contains("= 1"), "{}", a[5]);
    assert_eq!(e, honeycrisp::slot::pythia::http::SessionEnd::Done("r is 1.".into()));
}

/// Verification 5: `exec x = 5` in frame 0, then `retry 0`: f returns
/// 1 // 5, which is 0.
#[test]
fn p6c_retry_after_exec_in_runs_the_frame_again_with_its_locals() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", F), // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
 reply("catch", &["ZeroDivisionError"]),
 reply("exec", &["r = f(0)"]), reply("exec_in", &["0", "x = 5"]), reply("retry", &["0"]),
        reply("eval", &["r"]), reply("done", &["r is 0."]),
    ]);
    paused_in(&a[4], "ZeroDivisionError", "f", 2);
    let l = line_of(&a, 4, "retry 0");
    assert!(!l.contains("not offered") && !l.contains("refused"), "{l}");
    assert!(line_of(&a, 5, "eval r").contains("= 0"), "{}", a[6]);
}

/// Verification 5: `raise 1 ValueError('no')`: a try/except ValueError
/// around the call (in frame 1) catches it.
#[test]
fn p6c_raise_1_is_caught_by_the_try_around_the_call() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", F),
        // The try around the call means 1 // 0 isn't uncaught (Definitions
        // 1): the catch filter pauses it in f (#72).
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["try:", "    r = f(0)", "except ValueError as e:", "    r = 'caught ' + str(e)"]),
        reply("raise", &["1", "ValueError('no')"]),
        reply("eval", &["r"]), reply("done", &["It was caught."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 2);
    let l = line_of(&a, 3, "raise 1 ValueError('no')");
    assert!(!l.contains("not offered") && !l.contains("refused") && !l.contains("raised"), "{l}");
    assert!(line_of(&a, 4, "eval r").contains("= 'caught no'"), "{}", a[5]);
}

/// Verification 5: finally blocks in discarded frames run exactly once, and
/// frame N's own finally runs.
#[test]
fn p6c_finallys_in_discarded_frames_run_exactly_once() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["log = []", "def f(x):", "    try:", "        return 1 // x", "    finally:", "        log.append('f')",
            "def g(x):", "    try:", "        return f(x) + 100", "    finally:", "        log.append('g')"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g(0)"]),
        reply("return", &["1", "9"]),
        reply("eval", &["(r, log)"]), reply("done", &["Each finally ran once."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(!l.contains("not offered") && !l.contains("refused"), "{l}");
    assert!(line_of(&a, 4, "eval (r, log)").contains("= (9, ['f', 'g'])"), "{}", a[5]);
}

/// Mailbox #56 (a): a bare raise in a discarded frame's finally continues
/// the steer: `return 1 9` still lands, the finally ran once, and the
/// session goes on.
#[test]
fn p6c_a_bare_raise_in_a_discarded_finally_continues_the_steer() {
    let _serial = serial();
    let (a, e) = steering_session(vec![
        reply("exec", &["log = []", "def f():", "    try:", "        1 // 0", "    finally:", "        log.append(1)", "        raise",
            "def g():", "    return f() + 100"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g()"]),
        reply("return", &["1", "9"]),
        reply("eval", &["(r, log)"]), reply("done", &["r is 9."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(!l.contains("not offered") && !l.contains("refused") && !l.contains("cancelled"), "{l}");
    assert!(line_of(&a, 4, "eval (r, log)").contains("= (9, [1])"), "{}", a[5]);
    assert_eq!(e, honeycrisp::slot::pythia::http::SessionEnd::Done("r is 9.".into()));
}

/// Mailbox #56 (b): a raise in a discarded frame's finally replaces the
/// steer; ordinary handlers apply, with the original as its context, and
/// the token's flags are cleared (the context can be raised and caught).
#[test]
fn p6c_a_raise_in_a_discarded_finally_replaces_the_steer_and_clears_the_token() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["def f():", "    try:", "        1 // 0", "    finally:", "        raise ValueError('v')",
            "def g():", "    global c", "    try:", "        f()", "    except ValueError as v:", "        c = v.__context__",
            "        return 7"]),
        // g's except ValueError means 1 // 0 isn't uncaught: the catch filter pauses at it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g()"]),
        reply("return", &["1", "9"]),
        reply("exec", &["try:", "    raise c", "except ZeroDivisionError:", "    ok = 1"]),
        reply("eval", &["(r, ok)"]),
        // #63 (0): with the filter cleared, c raised bare and uncaught
        // pauses as any error does (its token, no-pause and hard flags all
        // cleared): since 2026-10-18 that pause is unwound at once, its
        // frames in the result (no frames: it never paused), and the
        // session goes on.
        reply("catch", &[]),
        reply("exec", &["raise c"]),
        reply("eval", &["6 * 7"]),
        reply("done", &["r is 7."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(!l.contains("not offered") && !l.contains("refused"), "{l}");
    assert!(line_of(&a, 5, "eval (r, ok)").contains("= (7, 1)"), "{}", a[6]);
    assert!(line_of(&a, 6, "catch").contains("cleared"), "{}", a[7]);
    assert!(line_of(&a, 7, "exec \"raise c\"").contains("raised ZeroDivisionError"), "{}", a[8]);
    assert!(a[8].contains("traceback, innermost first:\n  in <module>, line 1"), "it paused, so its frames came: {}", a[8]);
    assert!(!a[8].contains("Paused:"), "{}", a[8]);
    assert!(line_of(&a, 8, "eval 6 * 7").contains("= 42"), "{}", a[9]);
}

/// Mailbox #56 (c): a pause on a StopIteration raised uncaught in a
/// generator's body; `return 1 5` to the frame above the generator returns
/// 5, with no RuntimeError (PEP 479 doesn't touch the token).
#[test]
fn p6c_return_above_a_generator_paused_on_stopiteration_has_no_runtimeerror() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["def gen():", "    raise StopIteration", "    yield 1", "def h():", "    return next(gen())"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["StopIteration"]),
        reply("exec", &["r = h()"]),
        reply("return", &["1", "5"]),
        reply("eval", &["r"]), reply("done", &["r is 5."]),
    ]);
    paused_in(&a[3], "StopIteration", "gen", 3);
    let l = line_of(&a, 3, "return 1 5");
    assert!(!l.contains("not offered") && !l.contains("refused") && !l.contains("RuntimeError"), "{l}");
    assert!(line_of(&a, 4, "eval r").contains("= 5"), "{}", a[5]);
}

/// Mailbox #62: a steer whose expression raises does nothing: "not done",
/// the pause stays open (the next look still begins Paused), and the
/// finally of the frame it would have discarded hasn't run.
#[test]
fn p6c_a_steer_whose_expression_raises_is_not_done_and_the_pause_stays() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["log = []", "def f(x):", "    log.append(0)", "    try:", "        return 1 // x", "    finally:",
            "        log.append('f')"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = f(0)"]),
        reply("return", &["0", "undefined_name"]),
        reply("eval", &["log"]),
        reply("unwind", &[]),
        reply("done", &["The return wasn't done."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 2);
    let l = line_of(&a, 3, "return 0 undefined_name");
    assert!(l.contains("not done: the expression raised NameError: name 'undefined_name' is not defined; the pause is still open"), "{l}");
    assert!(a[4].contains("Paused: ZeroDivisionError"), "still paused: {}", a[4]);
    assert!(line_of(&a, 4, "eval log").contains("= [0]"), "f's finally hasn't run: {}", a[5]);
    assert!(!line_of(&a, 5, "unwind").contains("not offered"), "{}", a[6]);
}

/// Mailbox #63 (2): a finally in a discarded frame that returns cancels the
/// steer, and the code goes on from there: f's finally returns 42, so g
/// gives 142, not the steered 9.
#[test]
fn p6c_a_finally_that_returns_cancels_the_steer() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["def f():", "    try:", "        1 // 0", "    finally:", "        return 42",
            "def g():", "    return f() + 100"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g()"]),
        reply("return", &["1", "9"]),
        reply("eval", &["r"]), reply("done", &["r is 142."]),
    ]);
    // (An error a finally: return would swallow still pauses: a pinned deviation.)
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(l.contains("cancelled: a finally in a frame it discarded returned or broke out"), "{l}");
    assert!(line_of(&a, 4, "eval r").contains("= 142"), "{}", a[5]);
}

/// Mailbox #63 (3): retry runs frame N's own finally before it starts
/// again, and again when the retried run returns.
#[test]
fn p6c_retry_runs_the_frames_own_finally_first() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["log = []", "def f(x):", "    try:", "        return 1 // x", "    finally:", "        log.append('f')"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = f(0)"]),
        reply("exec_in", &["0", "x = 5"]),
        reply("retry", &["0"]),
        reply("eval", &["(r, log)"]), reply("done", &["It ran twice."]),
    ]);
    paused_in(&a[4], "ZeroDivisionError", "f", 2);
    let l = line_of(&a, 4, "retry 0");
    assert!(!l.contains("not offered") && !l.contains("refused"), "{l}");
    assert!(line_of(&a, 5, "eval (r, log)").contains("= (0, ['f', 'f'])"), "{}", a[6]);
}

/// Mailbox #70.3 (the reviewer's program): raise N's value is checked
/// before anything is discarded: `raise 1 42` is not done, the pause stays,
/// f's finally hasn't run; an unwind then runs it.
#[test]
fn p6c_raise_of_a_non_exception_is_not_done_before_anything_is_discarded() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["log = []", "def f(x):", "    try:", "        return 1 // x", "    finally:", "        log.append('f')"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = f(0)"]),
        reply("raise", &["1", "42"]),
        reply("eval", &["log"]),
        reply("unwind", &[]),
        reply("eval", &["log"]),
        reply("done", &["42 isn't an exception."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 2);
    let l = line_of(&a, 3, "raise 1 42");
    assert!(l.contains("raise 1 42: not done: the expression raised TypeError: exceptions must derive from BaseException; \
the pause is still open"), "{l}");
    assert!(a[4].contains("Paused: ZeroDivisionError"), "still paused: {}", a[4]);
    assert!(line_of(&a, 4, "eval log").contains("= []"), "nothing discarded: {}", a[5]);
    assert!(line_of(&a, 5, "unwind").contains("raised ZeroDivisionError"), "{}", a[6]);
    assert!(line_of(&a, 6, "eval log").contains("= ['f']"), "{}", a[7]);
}

/// Mailbox #70.1 (the reviewer's program): a steer replaced in a finally
/// can't come back. g re-raises the old exception explicitly: an ordinary
/// ZeroDivisionError its own except catches (r == 8), not a re-armed steer
/// that would skip it and land at g with 9.
#[test]
fn p6c_a_replaced_steer_cant_come_back_through_an_explicit_raise() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["def f():", "    try:", "        1 // 0", "    finally:", "        raise ValueError('v')",
            "def g():", "    try:", "        return f()", "    except ValueError as v:", "        try:",
            "            raise v.__context__", "        except ZeroDivisionError:", "            return 8"]),
        // g's except makes 1 // 0 not uncaught: the filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g()"]),
        reply("return", &["1", "9"]),
        reply("eval", &["r"]),
        reply("done", &["r is 8."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(!l.contains("not offered") && !l.contains("refused") && !l.contains("cancelled"), "{l}");
    assert!(line_of(&a, 4, "eval r").contains("= 8"), "{}", a[5]);
}

/// Mailbox #70.2 (the reviewer's program): a steer lands only on its own
/// exception, and a second steer after the run paused again lands. The
/// first steer is replaced by f's ValueError, which is uncaught and pauses;
/// the second steers that new exception: g returns 7 directly.
#[test]
fn p6c_a_second_steer_after_the_run_paused_again_lands_on_the_new_exception() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["def f():", "    try:", "        1 // 0", "    finally:", "        raise ValueError('v')",
            "def g():", "    return f() + 100"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g()"]),
        reply("return", &["1", "9"]),
        reply("return", &["1", "7"]),
        reply("eval", &["r"]),
        reply("done", &["r is 7."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(l.contains("raised ValueError: v, and paused there"), "the replacing ValueError goes on, not \"= 9\": {l}");
    paused_in(&a[4], "ValueError: v", "f", 3);
    let l = line_of(&a, 4, "return 1 7");
    assert!(!l.contains("not offered") && !l.contains("refused"), "{l}");
    assert!(line_of(&a, 5, "eval r").contains("= 7"), "not 107, not 9: {}", a[6]);
}

/// Mailbox #74 (the reviewer's pin): an exception raised and handled inside
/// a discarded frame's finally doesn't end the steer: return 1 9 still
/// lands, and the finally ran whole.
#[test]
fn p6c_an_exception_handled_inside_a_discarded_finally_doesnt_end_the_steer() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["log = []", "def f():", "    try:", "        1 // 0", "    finally:", "        try:",
            "            {}['k']", "        except KeyError:", "            log.append('k')", "        log.append('f')",
            "def g():", "    return f() + 100"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g()"]),
        reply("return", &["1", "9"]),
        reply("eval", &["(r, log)"]), reply("done", &["r is 9."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(!l.contains("not offered") && !l.contains("refused") && !l.contains("cancelled"), "{l}");
    assert!(line_of(&a, 4, "eval (r, log)").contains("= (9, ['k', 'f'])"), "{}", a[5]);
}

/// Mailbox #74, the callee variant: the handled exception is raised and
/// caught in a function the discarded finally calls.
#[test]
fn p6c_an_exception_handled_in_a_callee_of_a_discarded_finally_doesnt_end_the_steer() {
    let _serial = serial();
    let (a, _) = steering_session(vec![
        reply("exec", &["log = []", "def h():", "    try:", "        {}['k']", "    except KeyError:", "        log.append('k')",
            "def f():", "    try:", "        1 // 0", "    finally:", "        h()", "        log.append('f')",
            "def g():", "    return f() + 100"]),
        // Since 2026-10-18 an uncaught error doesn't stay paused: a catch filter pauses it.
        reply("catch", &["ZeroDivisionError"]),
        reply("exec", &["r = g()"]),
        reply("return", &["1", "9"]),
        reply("eval", &["(r, log)"]), reply("done", &["r is 9."]),
    ]);
    paused_in(&a[3], "ZeroDivisionError", "f", 3);
    let l = line_of(&a, 3, "return 1 9");
    assert!(!l.contains("not offered") && !l.contains("refused") && !l.contains("cancelled"), "{l}");
    assert!(line_of(&a, 4, "eval (r, log)").contains("= (9, ['k', 'f'])"), "{}", a[5]);
}
