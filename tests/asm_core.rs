//! Assembler core: expressions, labels, constants, data directives, errors.

use honeycrisp::asm::{assemble, AsmError, Image};

fn asm(src: &str) -> Image {
    match assemble(src, 0x1000, 0x100, 0xEE) {
        Ok(i) => i,
        Err(e) => panic!("unexpected errors: {:?}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>()),
    }
}

/// Bytes emitted starting at $1000 (first `n`).
fn bytes(src: &str, n: usize) -> Vec<u8> {
    asm(&format!("  .org $1000\n{src}")).bytes[..n].to_vec()
}

fn errs(src: &str) -> Vec<AsmError> {
    match assemble(src, 0x1000, 0x100, 0xEE) {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

fn val(expr: &str) -> u32 {
    asm(&format!("v = {expr}\n")).symbols["v"]
}

#[test]
fn image_shape_and_fill() {
    let i = asm("");
    assert_eq!(i.base, 0x1000);
    assert_eq!(i.bytes.len(), 0x100);
    assert!(i.bytes.iter().all(|&b| b == 0xEE));
}

#[test]
fn number_forms() {
    assert_eq!(val("123"), 123);
    assert_eq!(val("$7F"), 0x7F);
    assert_eq!(val("$abCD"), 0xABCD);
    assert_eq!(val("%1010"), 10);
    assert_eq!(val("'A'"), 0x41);
    assert_eq!(val("'A'|$80"), 0xC1);
    assert_eq!(val("';'"), 0x3B);
}

#[test]
fn operator_precedence() {
    assert_eq!(val("2+3*4"), 14);
    assert_eq!(val("(2+3)*4"), 20);
    assert_eq!(val("1<<4|1"), 17);
    assert_eq!(val("$F0&$3C^$FF"), (0xF0 & 0x3C) ^ 0xFF);
    assert_eq!(val("1|2^3&1"), 1 | (2 ^ (3 & 1)));
    assert_eq!(val("100/7"), 14);
    assert_eq!(val("100%7"), 2);
    assert_eq!(val("$100>>4"), 0x10);
    assert_eq!(val("10-2-3"), 5);
    assert_eq!(val("-1+3"), 2);
    assert_eq!(val("~0&$FF"), 0xFF);
}

#[test]
fn byte_selectors() {
    assert_eq!(val("<$123456"), 0x56);
    assert_eq!(val(">$123456"), 0x34);
    assert_eq!(val("^$123456"), 0x12);
    assert_eq!(val("<($1234+1)"), 0x35);
}

#[test]
fn labels_constants_and_star() {
    let i = asm("  .org $1000\nstart: nop\nnext:\n  .byte 1,2\nend = *\nhere: .word *\n");
    assert_eq!(i.symbols["start"], 0x1000);
    assert_eq!(i.symbols["next"], 0x1001);
    assert_eq!(i.symbols["end"], 0x1003);
    assert_eq!(&i.bytes[3..5], &[0x03, 0x10]);
}

#[test]
fn forward_reference_in_data() {
    assert_eq!(bytes(".word later\n.byte <later, >later\nlater: .byte $AA", 5), vec![0x04, 0x10, 0x04, 0x10, 0xAA]);
}

#[test]
fn local_labels_scoped_to_global() {
    let i = asm("  .org $1000\na1:\n@x: .byte 1\n .word @x\nb1:\n@x: .byte 2\n .word @x\n");
    assert_eq!(&i.bytes[..6], &[1, 0x00, 0x10, 2, 0x03, 0x10]);
}

#[test]
fn data_directives() {
    assert_eq!(bytes(".byte 1, \"hi\", 'c'", 4), vec![1, b'h', b'i', b'c']);
    assert_eq!(bytes(".word $1234,5", 4), vec![0x34, 0x12, 5, 0]);
    assert_eq!(bytes(".long $123456", 3), vec![0x56, 0x34, 0x12]);
    assert_eq!(bytes(".dword $12345678", 4), vec![0x78, 0x56, 0x34, 0x12]);
    assert_eq!(bytes(".ascii \"AB\"", 3), vec![b'A', b'B', 0xEE]);
    assert_eq!(bytes(".asciiz \"AB\"", 3), vec![b'A', b'B', 0]);
    assert_eq!(bytes(".hibytes \"AB\"", 2), vec![0xC1, 0xC2]);
    assert_eq!(bytes(".res 2,$55\n.byte 1", 3), vec![0x55, 0x55, 1]);
    assert_eq!(bytes(".res 2\n.byte 1", 3), vec![0xEE, 0xEE, 1]);
    assert_eq!(bytes(".byte 1\n.align 4,0\n.byte 2", 5), vec![1, 0, 0, 0, 2]);
}

#[test]
fn string_escapes() {
    assert_eq!(bytes(r#".byte "\n\r\"\\\0\x7f""#, 6), vec![10, 13, b'"', b'\\', 0, 0x7F]);
}

#[test]
fn directives_are_case_insensitive_and_comments_ignored() {
    assert_eq!(bytes(".BYTE 1 ; comment, with \"stuff\"\n.Byte ';' ; x", 2), vec![1, b';']);
}

#[test]
fn org_moves_pc() {
    let i = asm(".org $1010\nx: .byte 9\n");
    assert_eq!(i.symbols["x"], 0x1010);
    assert_eq!(i.bytes[0x10], 9);
}

#[test]
fn error_outside_image() {
    let e = errs(".org $1100\n.byte 1\n");
    assert_eq!(e[0].line, 2);
    let e = errs("\n.org $FFF\n.byte 1\n");
    assert_eq!(e[0].line, 3);
}

#[test]
fn error_undefined_symbol_line() {
    let e = errs(".org $1000\n.byte 1\n.word nope\n");
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].line, 3);
    assert!(e[0].msg.contains("nope"), "{}", e[0]);
    assert!(e[0].to_string().contains('3'));
}

#[test]
fn error_redefinition() {
    let e = errs("x = 1\nx = 2\n");
    assert_eq!(e[0].line, 2);
    let e = errs(".org $1000\nl: nop\nl: nop\n");
    assert_eq!(e[0].line, 3);
}

#[test]
fn error_byte_range_and_garbage() {
    assert_eq!(errs(".org $1000\n.byte 256\n")[0].line, 2);
    assert_eq!(errs(".org $1000\n.byte 1+\n")[0].line, 2);
    assert_eq!(errs(".org $1000\n.bogus 1\n")[0].line, 2);
    assert_eq!(errs("\n\nfrobnicate\n")[0].line, 3);
}

#[test]
fn multiple_errors_reported() {
    let e = errs(".org $1000\n.word a1\n.word b1\n");
    assert_eq!(e.iter().map(|e| e.line).collect::<Vec<_>>(), vec![2, 3]);
}

#[test]
fn assert_directive() {
    asm(".org $1000\n.byte 1\n.assert * = $1001, \"pc\"\n");
    let e = errs(".assert later = 2, \"boom\"\nlater = 3\n");
    assert_eq!(e[0].line, 1);
    assert!(e[0].msg.contains("boom"));
}

#[test]
fn conditional_assembly() {
    assert_eq!(bytes("f = 1\n.if f\n.byte 1\n.else\n.byte 2\n.endif\n.if f-1\n.byte 3\n.else\n.byte 4\n.endif", 2), vec![1, 4]);
    // nested, inner never evaluated when outer is false
    assert_eq!(bytes(".if 0\n.if undefined_sym\n.byte 1\n.endif\n.else\n.byte 5\n.endif", 1), vec![5]);
    // must be known in pass 1
    assert_eq!(errs(".if later\n.endif\nlater = 1\n")[0].line, 1);
    assert!(!errs(".if 1\n").is_empty());
}
