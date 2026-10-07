//! Assembler: macros, and assembling a real program that the CPU then runs.

use honeycrisp::asm::assemble;
use honeycrisp::cpu::{Bus, Cpu};

fn img(src: &str) -> Vec<u8> {
    match assemble(&format!(" .org $1000\n{src}"), 0x1000, 0x40, 0xEE) {
        Ok(i) => i.bytes,
        Err(e) => panic!("{:?}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>()),
    }
}

#[test]
fn macro_with_params() {
    let src = "
.macro store16 val, addr
  lda #<val
  sta addr
  lda #>val
  sta addr+1
.endmacro
  store16 $1234, $20
";
    assert_eq!(&img(src)[..8], &[0xA9, 0x34, 0x85, 0x20, 0xA9, 0x12, 0x85, 0x21]);
}

#[test]
fn macro_whole_word_substitution_only() {
    // `a` must not touch `.a16`, `lda`, `ab`, the string, or `$a`.
    let src = "
.macro m a
  .byte a, ab, $a
  .ascii \"a\"
.endmacro
ab = 7
  m 3
";
    assert_eq!(&img(src)[..4], &[3, 7, 0x0A, b'a']);
}

#[test]
fn macro_label_on_invocation_and_nesting() {
    let src = "
.macro inc16 addr
  inc addr
  bne @skip
  inc addr+1
@skip:
.endmacro
.macro twice addr
  inc16 addr
.endmacro
start: twice $10
  .word start
";
    assert_eq!(&img(src)[..8], &[0xE6, 0x10, 0xD0, 0x02, 0xE6, 0x11, 0x00, 0x10]);
}

#[test]
fn macro_no_params_and_errors() {
    assert_eq!(&img(".macro nada\n nop\n.endmacro\n nada\n nada")[..2], &[0xEA, 0xEA]);
    let e = assemble(".macro m x\n.byte x\n.endmacro\n m 1,2\n", 0, 1, 0).unwrap_err();
    assert_eq!(e[0].line, 4);
    let e = assemble("\n.macro m x\n.byte x\n", 0, 1, 0).unwrap_err();
    assert_eq!(e[0].line, 2);
    // errors inside an expansion report the invocation line
    let e = assemble(".macro m x\n.byte x\n.endmacro\n\n m nope\n", 0, 1, 0).unwrap_err();
    assert_eq!(e[0].line, 5);
}

struct Ram(Vec<u8>);
impl Bus for Ram {
    fn read(&mut self, a: u32) -> u8 {
        self.0[a as usize]
    }
    fn write(&mut self, a: u32, v: u8) {
        self.0[a as usize] = v;
    }
    fn idle(&mut self, _: u32) {}
}

/// A boot-ROM-shaped program in bank $FF: reset vector, native mode, 16-bit
/// loop, long store into another bank, subroutine, local labels, STP.
#[test]
fn program_runs_on_cpu() {
    let src = r#"
        .org $FF0000
count   = $10           ; dp variable
dest    = $012000
reset:  clc
        xce             ; native
        rep #$30
        .a16
        .i16
        lda #0
        ldx #10
@loop:  jsr add_x
        dex
        bne @loop
        sta f:dest      ; long store: 55 = $37
        sep #$20
        .a8
        lda #'!'|$80
        sta dest+2
        stp
add_x:  stx count
        clc
        adc count
        rts
        .res $FFFFFC-*, $EA
        .word reset, 0
        .assert * = $1000000, "vectors end the bank"
"#;
    let image = assemble(src, 0xFF0000, 0x10000, 0).unwrap_or_else(|e| panic!("{:?}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>()));
    let mut ram = Ram(vec![0; 1 << 24]);
    ram.0[0xFF0000..].copy_from_slice(&image.bytes);
    // Reset vector is read from bank 0: mirror the ROM's last page there.
    ram.0[0xFF00..0x10000].copy_from_slice(&image.bytes[0xFF00..]);
    let mut cpu = Cpu::new();
    cpu.reset(&mut ram);
    cpu.pbr = 0xFF;
    assert_eq!(cpu.pc as u32, image.symbols["reset"] & 0xFFFF);
    for _ in 0..500 {
        if cpu.stopped {
            break;
        }
        cpu.step(&mut ram);
    }
    assert!(cpu.stopped);
    assert_eq!(&ram.0[0x012000..0x012003], &[55, 0, 0xA1]);
}
