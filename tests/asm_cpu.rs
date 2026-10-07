//! Cross-check the assembler's opcode table against the independently verified
//! CPU core: for each of the 256 opcodes, a hand-written source line must
//! assemble to that opcode, and the CPU must consume exactly the assembled
//! length (highest program-stream address it reads, +1). For non-control-flow
//! instructions PC must also advance by exactly that length.

use honeycrisp::asm::assemble;
use honeycrisp::cpu::{flag, Bus, Cpu};

const ORG: u32 = 0x02_8000;

struct Ram {
    mem: Vec<u8>,
    reads: Vec<u32>,
    writes: Vec<u32>,
}

impl Bus for Ram {
    fn read(&mut self, addr: u32) -> u8 {
        self.reads.push(addr);
        self.mem[addr as usize]
    }
    fn write(&mut self, addr: u32, val: u8) {
        self.writes.push(addr);
        self.mem[addr as usize] = val;
    }
    fn idle(&mut self, _addr: u32) {}
}

/// (opcode, source line, control flow?)
#[rustfmt::skip]
const LINES: &[(u8, &str, bool)] = &[
    (0x00, "brk", true),           (0x01, "ora ($12,x)", false),   (0x02, "cop $12", true),        (0x03, "ora $12,s", false),
    (0x04, "tsb $12", false),      (0x05, "ora $12", false),       (0x06, "asl $12", false),       (0x07, "ora [$12]", false),
    (0x08, "php", false),          (0x09, "ora #$12", false),      (0x0A, "asl a", false),         (0x0B, "phd", false),
    (0x0C, "tsb $1234", false),    (0x0D, "ora $1234", false),     (0x0E, "asl $1234", false),     (0x0F, "ora $123456", false),
    (0x10, "bpl *+2", true),       (0x11, "ora ($12),y", false),   (0x12, "ora ($12)", false),     (0x13, "ora ($12,s),y", false),
    (0x14, "trb $12", false),      (0x15, "ora $12,x", false),     (0x16, "asl $12,x", false),     (0x17, "ora [$12],y", false),
    (0x18, "clc", false),          (0x19, "ora $1234,y", false),   (0x1A, "inc a", false),         (0x1B, "tcs", false),
    (0x1C, "trb $1234", false),    (0x1D, "ora $1234,x", false),   (0x1E, "asl $1234,x", false),   (0x1F, "ora $123456,x", false),
    (0x20, "jsr $1234", true),     (0x21, "and ($12,x)", false),   (0x22, "jsl $123456", true),    (0x23, "and $12,s", false),
    (0x24, "bit $12", false),      (0x25, "and $12", false),       (0x26, "rol $12", false),       (0x27, "and [$12]", false),
    (0x28, "plp", false),          (0x29, "and #$12", false),      (0x2A, "rol", false),           (0x2B, "pld", false),
    (0x2C, "bit $1234", false),    (0x2D, "and $1234", false),     (0x2E, "rol $1234", false),     (0x2F, "and $123456", false),
    (0x30, "bmi *+2", true),       (0x31, "and ($12),y", false),   (0x32, "and ($12)", false),     (0x33, "and ($12,s),y", false),
    (0x34, "bit $12,x", false),    (0x35, "and $12,x", false),     (0x36, "rol $12,x", false),     (0x37, "and [$12],y", false),
    (0x38, "sec", false),          (0x39, "and $1234,y", false),   (0x3A, "dec", false),           (0x3B, "tsc", false),
    (0x3C, "bit $1234,x", false),  (0x3D, "and $1234,x", false),   (0x3E, "rol $1234,x", false),   (0x3F, "and $123456,x", false),
    (0x40, "rti", true),           (0x41, "eor ($12,x)", false),   (0x42, "wdm $12", false),       (0x43, "eor $12,s", false),
    (0x44, "mvp $12,$34", false),  (0x45, "eor $12", false),       (0x46, "lsr $12", false),       (0x47, "eor [$12]", false),
    (0x48, "pha", false),          (0x49, "eor #$12", false),      (0x4A, "lsr a", false),         (0x4B, "phk", false),
    (0x4C, "jmp $1234", true),     (0x4D, "eor $1234", false),     (0x4E, "lsr $1234", false),     (0x4F, "eor $123456", false),
    (0x50, "bvc *+2", true),       (0x51, "eor ($12),y", false),   (0x52, "eor ($12)", false),     (0x53, "eor ($12,s),y", false),
    (0x54, "mvn $12,$34", false),  (0x55, "eor $12,x", false),     (0x56, "lsr $12,x", false),     (0x57, "eor [$12],y", false),
    (0x58, "cli", false),          (0x59, "eor $1234,y", false),   (0x5A, "phy", false),           (0x5B, "tcd", false),
    (0x5C, "jml $123456", true),   (0x5D, "eor $1234,x", false),   (0x5E, "lsr $1234,x", false),   (0x5F, "eor $123456,x", false),
    (0x60, "rts", true),           (0x61, "adc ($12,x)", false),   (0x62, "per *+$1234", false),   (0x63, "adc $12,s", false),
    (0x64, "stz $12", false),      (0x65, "adc $12", false),       (0x66, "ror $12", false),       (0x67, "adc [$12]", false),
    (0x68, "pla", false),          (0x69, "adc #$12", false),      (0x6A, "ror a", false),         (0x6B, "rtl", true),
    (0x6C, "jmp ($1234)", true),   (0x6D, "adc $1234", false),     (0x6E, "ror $1234", false),     (0x6F, "adc $123456", false),
    (0x70, "bvs *+2", true),       (0x71, "adc ($12),y", false),   (0x72, "adc ($12)", false),     (0x73, "adc ($12,s),y", false),
    (0x74, "stz $12,x", false),    (0x75, "adc $12,x", false),     (0x76, "ror $12,x", false),     (0x77, "adc [$12],y", false),
    (0x78, "sei", false),          (0x79, "adc $1234,y", false),   (0x7A, "ply", false),           (0x7B, "tdc", false),
    (0x7C, "jmp ($1234,x)", true), (0x7D, "adc $1234,x", false),   (0x7E, "ror $1234,x", false),   (0x7F, "adc $123456,x", false),
    (0x80, "bra *+2", true),       (0x81, "sta ($12,x)", false),   (0x82, "brl *+$1234", true),    (0x83, "sta $12,s", false),
    (0x84, "sty $12", false),      (0x85, "sta $12", false),       (0x86, "stx $12", false),       (0x87, "sta [$12]", false),
    (0x88, "dey", false),          (0x89, "bit #$12", false),      (0x8A, "txa", false),           (0x8B, "phb", false),
    (0x8C, "sty $1234", false),    (0x8D, "sta $1234", false),     (0x8E, "stx $1234", false),     (0x8F, "sta $123456", false),
    (0x90, "bcc *+2", true),       (0x91, "sta ($12),y", false),   (0x92, "sta ($12)", false),     (0x93, "sta ($12,s),y", false),
    (0x94, "sty $12,x", false),    (0x95, "sta $12,x", false),     (0x96, "stx $12,y", false),     (0x97, "sta [$12],y", false),
    (0x98, "tya", false),          (0x99, "sta $1234,y", false),   (0x9A, "txs", false),           (0x9B, "txy", false),
    (0x9C, "stz $1234", false),    (0x9D, "sta $1234,x", false),   (0x9E, "stz $1234,x", false),   (0x9F, "sta $123456,x", false),
    (0xA0, "ldy #$12", false),     (0xA1, "lda ($12,x)", false),   (0xA2, "ldx #$12", false),      (0xA3, "lda $12,s", false),
    (0xA4, "ldy $12", false),      (0xA5, "lda $12", false),       (0xA6, "ldx $12", false),       (0xA7, "lda [$12]", false),
    (0xA8, "tay", false),          (0xA9, "lda #$12", false),      (0xAA, "tax", false),           (0xAB, "plb", false),
    (0xAC, "ldy $1234", false),    (0xAD, "lda $1234", false),     (0xAE, "ldx $1234", false),     (0xAF, "lda $123456", false),
    (0xB0, "bcs *+2", true),       (0xB1, "lda ($12),y", false),   (0xB2, "lda ($12)", false),     (0xB3, "lda ($12,s),y", false),
    (0xB4, "ldy $12,x", false),    (0xB5, "lda $12,x", false),     (0xB6, "ldx $12,y", false),     (0xB7, "lda [$12],y", false),
    (0xB8, "clv", false),          (0xB9, "lda $1234,y", false),   (0xBA, "tsx", false),           (0xBB, "tyx", false),
    (0xBC, "ldy $1234,x", false),  (0xBD, "lda $1234,x", false),   (0xBE, "ldx $1234,y", false),   (0xBF, "lda $123456,x", false),
    (0xC0, "cpy #$12", false),     (0xC1, "cmp ($12,x)", false),   (0xC2, "rep #$00", false),      (0xC3, "cmp $12,s", false),
    (0xC4, "cpy $12", false),      (0xC5, "cmp $12", false),       (0xC6, "dec $12", false),       (0xC7, "cmp [$12]", false),
    (0xC8, "iny", false),          (0xC9, "cmp #$12", false),      (0xCA, "dex", false),           (0xCB, "wai", false),
    (0xCC, "cpy $1234", false),    (0xCD, "cmp $1234", false),     (0xCE, "dec $1234", false),     (0xCF, "cmp $123456", false),
    (0xD0, "bne *+2", true),       (0xD1, "cmp ($12),y", false),   (0xD2, "cmp ($12)", false),     (0xD3, "cmp ($12,s),y", false),
    (0xD4, "pei ($12)", false),    (0xD5, "cmp $12,x", false),     (0xD6, "dec $12,x", false),     (0xD7, "cmp [$12],y", false),
    (0xD8, "cld", false),          (0xD9, "cmp $1234,y", false),   (0xDA, "phx", false),           (0xDB, "stp", false),
    (0xDC, "jml [$1234]", true),   (0xDD, "cmp $1234,x", false),   (0xDE, "dec $1234,x", false),   (0xDF, "cmp $123456,x", false),
    (0xE0, "cpx #$12", false),     (0xE1, "sbc ($12,x)", false),   (0xE2, "sep #$00", false),      (0xE3, "sbc $12,s", false),
    (0xE4, "cpx $12", false),      (0xE5, "sbc $12", false),       (0xE6, "inc $12", false),       (0xE7, "sbc [$12]", false),
    (0xE8, "inx", false),          (0xE9, "sbc #$12", false),      (0xEA, "nop", false),           (0xEB, "xba", false),
    (0xEC, "cpx $1234", false),    (0xED, "sbc $1234", false),     (0xEE, "inc $1234", false),     (0xEF, "sbc $123456", false),
    (0xF0, "beq *+2", true),       (0xF1, "sbc ($12),y", false),   (0xF2, "sbc ($12)", false),     (0xF3, "sbc ($12,s),y", false),
    (0xF4, "pea $1234", false),    (0xF5, "sbc $12,x", false),     (0xF6, "inc $12,x", false),     (0xF7, "sbc [$12],y", false),
    (0xF8, "sed", false),          (0xF9, "sbc $1234,y", false),   (0xFA, "plx", false),           (0xFB, "xce", false),
    (0xFC, "jsr ($1234,x)", true), (0xFD, "sbc $1234,x", false),   (0xFE, "inc $1234,x", false),   (0xFF, "sbc $123456,x", false),
];

/// Assemble `line` at ORG with the given immediate widths, run one CPU step
/// with P.M/P.X to match, and return (assembled bytes, CPU-consumed length, PC delta).
fn run(ram: &mut Ram, line: &str, m16: bool, x16: bool) -> (Vec<u8>, usize, u16) {
    let dirs = format!("{}\n{}\n", if m16 { ".a16" } else { ".a8" }, if x16 { ".i16" } else { ".i8" });
    let src = format!(" .org ${ORG:X}\n{dirs} {line}\nend:\n");
    let img = assemble(&src, ORG, 16, 0).unwrap_or_else(|e| panic!("{line}: {:?}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>()));
    let len = (img.symbols["end"] - ORG) as usize;
    let code = img.bytes[..len].to_vec();
    for a in std::mem::take(&mut ram.writes) {
        ram.mem[a as usize] = 0;
    }
    ram.mem[ORG as usize..ORG as usize + 16].copy_from_slice(&img.bytes);
    ram.reads.clear();
    let mut cpu = Cpu {
        e: false,
        p: (if m16 { 0 } else { flag::M }) | (if x16 { 0 } else { flag::X }),
        s: 0x1FF0,
        pbr: (ORG >> 16) as u8,
        pc: ORG as u16,
        ..Cpu::default()
    };
    cpu.step(ram);
    let consumed = ram
        .reads
        .iter()
        .filter(|&&a| (ORG..ORG + 16).contains(&a))
        .map(|&a| (a - ORG) as usize + 1)
        .max()
        .unwrap_or(0);
    (code, consumed, cpu.pc.wrapping_sub(ORG as u16))
}

#[test]
fn table_covers_all_256_opcodes_in_order() {
    assert_eq!(LINES.len(), 256);
    for (i, &(op, _, _)) in LINES.iter().enumerate() {
        assert_eq!(op as usize, i);
    }
}

#[test]
fn every_opcode_matches_cpu_length() {
    let mut ram = Ram { mem: vec![0; 1 << 24], reads: Vec::new(), writes: Vec::new() };
    let mut failures = Vec::new();
    for &(op, line, control) in LINES {
        for (m16, x16) in [(false, false), (true, true), (true, false), (false, true)] {
            let (code, consumed, pc_delta) = run(&mut ram, line, m16, x16);
            if code.first() != Some(&op) {
                failures.push(format!("{op:02X} `{line}`: assembled {code:02X?}"));
                continue;
            }
            // WDM's signature byte is skipped by an internal cycle, never read;
            // its length is pinned by the PC-advance check below instead.
            let consumed = if op == 0x42 { consumed + 1 } else { consumed };
            if consumed != code.len() {
                failures.push(format!("{op:02X} `{line}` m16={m16} x16={x16}: assembled {} bytes, CPU consumed {consumed}", code.len()));
            }
            if !control && pc_delta as usize != code.len() {
                failures.push(format!("{op:02X} `{line}` m16={m16} x16={x16}: PC advanced {pc_delta}, assembled {}", code.len()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Branch/jump targets resolve to where the CPU actually goes.
#[test]
fn control_flow_targets_match_cpu() {
    let mut ram = Ram { mem: vec![0; 1 << 24], reads: Vec::new(), writes: Vec::new() };
    for (line, want) in [
        ("bra *+$10", 0x8010u16),
        ("bra *-$10", 0x7FF0),
        ("brl *+$1234", 0x9234),
        ("brl *-$100", 0x7F00),
        ("jmp $9ABC", 0x9ABC),
        ("jml $029ABC", 0x9ABC),
        ("jsr $4321", 0x4321),
        ("jsl $024321", 0x4321),
    ] {
        let (_, _, delta) = run(&mut ram, line, false, false);
        assert_eq!(delta.wrapping_add(ORG as u16), want, "{line}");
    }
}
