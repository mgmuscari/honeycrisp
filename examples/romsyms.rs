//! Debug aid: print Palimpsest's symbols, sorted by address, optionally
//! filtered by a substring, and how much of banks $FC-$FE is used.  cargo run --release --example romsyms -- [FILTER]
use honeycrisp::{asm::assemble, rom::SOURCE};

fn main() {
    let filter = std::env::args().nth(1).unwrap_or_default();
    if let Err(e) = honeycrisp::rom::image() {
        eprintln!("{e}");
        std::process::exit(1)
    }
    let img = assemble(SOURCE, honeycrisp::rom::ROM_BASE, honeycrisp::rom::ROM_SIZE, 0xFF).unwrap();
    let mut syms: Vec<_> = img.symbols.iter().filter(|(k, _)| k.contains(&filter)).collect();
    syms.sort_by_key(|&(k, &v)| (v, k.clone()));
    for (k, v) in syms { println!("{v:06X} {k}"); }
    // Each Threadsnake bank: everything up to the last byte that is not the fill.
    for bank in [0xFCu32, 0xFD, 0xFE] {
        let off = ((bank << 16) - honeycrisp::rom::ROM_BASE) as usize;
        let b = &img.bytes[off..off + 0x1_0000];
        let used = b.iter().rposition(|&x| x != 0xFF).map_or(0, |i| i + 1);
        eprintln!("bank ${bank:02X} used: {used} bytes");
    }
}
