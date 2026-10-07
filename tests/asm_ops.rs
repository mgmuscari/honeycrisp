//! Assembler: instruction encoding, addressing modes, sizing, branches.

use honeycrisp::asm::{assemble, AsmError};

fn at(src: &str, base: u32) -> Vec<u8> {
    match assemble(&format!(" .org ${base:X}\n{src}"), base, 0x100, 0xEE) {
        Ok(i) => i.bytes,
        Err(e) => panic!("{src}: {:?}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>()),
    }
}


fn errs(src: &str) -> Vec<AsmError> {
    match assemble(&format!(" .org $1000\n{src}"), 0x1000, 0x100, 0xEE) {
        Ok(_) => panic!("expected error: {src}"),
        Err(e) => e,
    }
}

/// Assert a single line encodes to exactly `want` (followed by fill).
fn enc(src: &str, want: &[u8]) {
    let got = at(src, 0x1000);
    assert_eq!(&got[..want.len()], want, "{src}");
    assert_eq!(got[want.len()], 0xEE, "{src}: too long");
}

#[test]
fn implied_and_accumulator() {
    enc("nop", &[0xEA]);
    enc("NOP", &[0xEA]);
    enc("xce", &[0xFB]);
    enc("asl", &[0x0A]);
    enc("asl a", &[0x0A]);
    enc("ROL A", &[0x2A]);
    enc("inc", &[0x1A]);
    enc("inc a", &[0x1A]);
    enc("dec A", &[0x3A]);
}

#[test]
fn immediates_follow_width_directives() {
    enc("lda #$12", &[0xA9, 0x12]);
    enc(".a16\nlda #$1234", &[0xA9, 0x34, 0x12]);
    enc(".a16\nldx #$12", &[0xA2, 0x12]);
    enc(".i16\nldx #$1234", &[0xA2, 0x34, 0x12]);
    enc(".i16\n.a8\nldy #1\nlda #2", &[0xA0, 1, 0, 0xA9, 2]);
    enc(".a16\n.a8\nand #$7F", &[0x29, 0x7F]);
    enc(".a16\nbit #$8000", &[0x89, 0x00, 0x80]);
    enc(".a16\n.i16\nrep #$30\nsep #$20", &[0xC2, 0x30, 0xE2, 0x20]);
    enc("lda #<$1234\nlda #>$1234\nlda #^$123456", &[0xA9, 0x34, 0xA9, 0x12, 0xA9, 0x12]);
    enc("lda #'A'|$80", &[0xA9, 0xC1]);
    enc("lda #-1", &[0xA9, 0xFF]);
}

#[test]
fn immediate_too_wide_is_error() {
    assert_eq!(errs("nop\nlda #$1234")[0].line, 3);
}

#[test]
fn direct_absolute_long_autosize() {
    enc("lda $12", &[0xA5, 0x12]);
    enc("lda $1234", &[0xAD, 0x34, 0x12]);
    enc("lda $123456", &[0xAF, 0x56, 0x34, 0x12]);
    enc("lda $12,x", &[0xB5, 0x12]);
    enc("lda $1234,X", &[0xBD, 0x34, 0x12]);
    enc("lda $123456,x", &[0xBF, 0x56, 0x34, 0x12]);
    enc("lda $12,y", &[0xB9, 0x12, 0x00]); // no dp,y for LDA
    enc("lda $123456,y", &[0xB9, 0x56, 0x34]); // no long,y: bank ignored
    enc("ldx $12,y", &[0xB6, 0x12]);
    enc("stx $12,y", &[0x96, 0x12]);
    enc("ldx $1234,y", &[0xBE, 0x34, 0x12]);
    enc("sta $00", &[0x85, 0x00]);
    enc("stz $1234", &[0x9C, 0x34, 0x12]);
    enc("stz $12,x", &[0x74, 0x12]);
    enc("ldy $12,x", &[0xB4, 0x12]);
    enc("inc $12", &[0xE6, 0x12]);
    enc("asl $1234,x", &[0x1E, 0x34, 0x12]);
    enc("tsb $12\ntrb $1234", &[0x04, 0x12, 0x1C, 0x34, 0x12]);
    enc("stx $123456", &[0x8E, 0x56, 0x34]); // no long: absolute, bank bits ignored
}

#[test]
fn size_forcing() {
    enc("lda a:$12", &[0xAD, 0x12, 0x00]);
    enc("lda f:$12", &[0xAF, 0x12, 0x00, 0x00]);
    enc("lda z:$1234", &[0xA5, 0x34]);
    enc("lda A:$12,x", &[0xBD, 0x12, 0x00]);
    enc("lda f:$12,x", &[0xBF, 0x12, 0x00, 0x00]);
    enc("sta z:$12", &[0x85, 0x12]);
    enc("jmp f:$1234", &[0x5C, 0x34, 0x12, 0x00]);
}

#[test]
fn indirect_modes() {
    enc("lda ($12)", &[0xB2, 0x12]);
    enc("lda ($12,x)", &[0xA1, 0x12]);
    enc("lda ($12),y", &[0xB1, 0x12]);
    enc("lda ($12, X) ", &[0xA1, 0x12]);
    enc("lda ( $12 ) , Y", &[0xB1, 0x12]);
    enc("lda [$12]", &[0xA7, 0x12]);
    enc("lda [$12],y", &[0xB7, 0x12]);
    enc("lda $12,s", &[0xA3, 0x12]);
    enc("lda ($12,s),y", &[0xB3, 0x12]);
    enc("pei ($12)", &[0xD4, 0x12]);
    enc("foo = 3\nlda ((foo+1)*2),y", &[0xB1, 0x08]);
    // outermost parens not enclosing everything: plain expression
    enc("lda (1+2)*$100", &[0xAD, 0x00, 0x03]);
    enc("lda ($10)+2,x", &[0xB5, 0x12]);
}

#[test]
fn jumps() {
    enc("jmp $1234", &[0x4C, 0x34, 0x12]);
    enc("jmp $FF1234", &[0x4C, 0x34, 0x12]); // JMP stays absolute, bank ignored
    enc("jml $FF1234", &[0x5C, 0x34, 0x12, 0xFF]);
    enc("jmp ($1234)", &[0x6C, 0x34, 0x12]);
    enc("jmp ($12)", &[0x6C, 0x12, 0x00]);
    enc("jmp ($1234,x)", &[0x7C, 0x34, 0x12]);
    enc("jsr ($1234,x)", &[0xFC, 0x34, 0x12]);
    enc("jmp [$1234]", &[0xDC, 0x34, 0x12]);
    enc("jml [$1234]", &[0xDC, 0x34, 0x12]);
    enc("jsr $12", &[0x20, 0x12, 0x00]);
    enc("jsl $123456", &[0x22, 0x56, 0x34, 0x12]);
    enc("jsl $12", &[0x22, 0x12, 0x00, 0x00]);
    enc("rtl\nrts\nrti", &[0x6B, 0x60, 0x40]);
}

#[test]
fn rom_bank_labels_absolute_mod_64k() {
    let img = assemble(" .org $FF8000\nstart: jsr sub\n jmp start\nsub: rts\n", 0xFF8000, 0x10, 0).unwrap();
    assert_eq!(&img.bytes[..7], &[0x20, 0x06, 0x80, 0x4C, 0x00, 0x80, 0x60]);
    assert_eq!(img.symbols["start"], 0xFF8000);
}

#[test]
fn branches() {
    enc("l: bra l", &[0x80, 0xFE]);
    enc("beq n\nn: nop", &[0xF0, 0x00, 0xEA]);
    enc("bne *+2", &[0xD0, 0x00]);
    enc("bpl *+$81", &[0x10, 0x7F]);
    enc("bmi *-$7E", &[0x30, 0x80]);
    enc("brl l\nnop\nl: nop", &[0x82, 0x01, 0x00, 0xEA, 0xEA]);
    enc("l: brl l", &[0x82, 0xFD, 0xFF]);
    enc("per l\nl: nop", &[0x62, 0x00, 0x00, 0xEA]);
    enc("bcc *+2\nbcs *+2\nbvc *+2\nbvs *+2", &[0x90, 0, 0xB0, 0, 0x50, 0, 0x70, 0]);
}

#[test]
fn branch_out_of_range_error() {
    assert_eq!(errs("nop\nbra *+$82")[0].line, 3);
    assert_eq!(errs("bra *-$7F")[0].line, 2);
}

#[test]
fn branch_in_high_bank() {
    let img = assemble(" .org $FF8000\nl: nop\n bne l\n brl l\n", 0xFF8000, 0x10, 0).unwrap();
    assert_eq!(&img.bytes[..6], &[0xEA, 0xD0, 0xFD, 0x82, 0xFA, 0xFF]);
    // target in another bank
    assert!(assemble(" .org $FF8000\n bra $FE8000\n", 0xFF8000, 0x10, 0).is_err());
}

#[test]
fn block_moves() {
    enc("mvn $12,$34", &[0x54, 0x34, 0x12]);
    enc("mvp $12,$34", &[0x44, 0x34, 0x12]);
    enc("mvn #$12,#$34", &[0x54, 0x34, 0x12]);
    enc("mvn $120000,$340000", &[0x54, 0x34, 0x12]);
}

#[test]
fn signature_ops() {
    enc("brk", &[0x00, 0x00]);
    enc("brk $12", &[0x00, 0x12]);
    enc("cop #3", &[0x02, 0x03]);
    enc("cop", &[0x02, 0x00]);
    enc("wdm", &[0x42, 0x00]);
}

#[test]
fn stack_ops() {
    enc("pea $1234", &[0xF4, 0x34, 0x12]);
    enc("pea #$1234", &[0xF4, 0x34, 0x12]);
    enc("pea $12", &[0xF4, 0x12, 0x00]);
    enc("phb\nplb\nphd\npld\nphk", &[0x8B, 0xAB, 0x0B, 0x2B, 0x4B]);
}

#[test]
fn forward_refs_default_absolute_and_grow_to_long() {
    // forward dp-valued constant: stays absolute (never shrinks)
    enc("lda zp\nzp = $12", &[0xAD, 0x12, 0x00]);
    // backward dp-valued constant: direct page
    enc("zp = $12\nlda zp", &[0xA5, 0x12]);
    // forward long-valued: grows to long
    enc("lda far\nfar = $123456", &[0xAF, 0x56, 0x34, 0x12]);
    // a forward label after the grown instruction lands where expected
    let img = at("lda far,x\nhere: bra here\nfar = $020000", 0x1000);
    assert_eq!(&img[..6], &[0xBF, 0x00, 0x00, 0x02, 0x80, 0xFE]);
}

#[test]
fn chained_growth_terminates() {
    // Each long-grown instruction moves later labels; must converge.
    let src = "lda f1\nlda f2\nf1 = l1+$FF0000\nf2 = l2+$FF0000\nl1: nop\nl2: nop\n";
    let img = assemble(&format!(" .org $1000\n{src}"), 0x1000, 0x20, 0).unwrap();
    assert_eq!(img.symbols["l1"], 0x1008);
    assert_eq!(&img.bytes[..4], &[0xAF, 0x08, 0x10, 0xFF]);
}

#[test]
fn bad_mode_errors() {
    assert_eq!(errs("nop\nsta #1")[0].line, 3);
    assert_eq!(errs("jsl ($12)")[0].line, 2);
    assert_eq!(errs("stx $1234,y")[0].line, 2);
    assert_eq!(errs("lda ($1234),y")[0].line, 2);
    assert_eq!(errs("nop $12")[0].line, 2);
}

#[test]
fn labels_case_sensitive() {
    enc("Foo = 1\nfoo = 2\nlda #Foo\nlda #foo", &[0xA9, 1, 0xA9, 2]);
}

#[test]
fn label_and_instruction_same_line() {
    let img = assemble(" .org $1000\nloop:  dex\n@l: bne loop ; back\n", 0x1000, 4, 0).unwrap();
    assert_eq!(&img.bytes[..3], &[0xCA, 0xD0, 0xFD]);
    assert_eq!(img.symbols["loop"], 0x1000);
}
