//! Debug aid: print Palimpsest's symbols, sorted by address, optionally
//! filtered by a substring, and how much of bank $FE is used.  cargo run --release --example romsyms -- [FILTER]
use honeycrisp::{asm::assemble, rom::SOURCE};

fn main() {
    let filter = std::env::args().nth(1).unwrap_or_default();
    if let Err(e) = honeycrisp::rom::image() {
        eprintln!("{e}");
        std::process::exit(1)
    }
    let img = assemble(SOURCE, 0xFE_0000, 0x2_0000, 0xFF).unwrap();
    let mut syms: Vec<_> = img.symbols.iter().filter(|(k, _)| k.contains(&filter)).collect();
    syms.sort_by_key(|&(k, &v)| (v, k.clone()));
    for (k, v) in syms { println!("{v:06X} {k}"); }
    // Bank $FE: everything up to the last byte that is not the fill.
    let used = img.bytes[..0x1_0000].iter().rposition(|&b| b != 0xFF).map_or(0, |i| i + 1);
    eprintln!("bank $FE used: {used} bytes (through ${:06X})", 0xFE_0000 + used.max(1) - 1);
}
