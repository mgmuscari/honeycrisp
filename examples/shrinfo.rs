//! Debug aid: run N frames, then report SHR state: SCBs, palettes, and
//! which palette indices the pixels on each band of lines actually use.
use honeycrisp::machine::{normalize_rom, Machine};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut m = Machine::new(normalize_rom(std::fs::read(&a[1]).unwrap()), 18);
    m.insert_disk(0, &std::fs::read(&a[2]).unwrap(), &a[2]).unwrap();
    let n: u64 = a[3].parse().unwrap();
    for _ in 0..n { m.run_frame(); }
    let s = &m.sys.mem.slow;
    println!("newvideo={:02X} border={:X} shadow={:02X}", m.sys.video.newvideo, m.sys.video.border, m.sys.mem.map.shadow);
    for band in (0..200).step_by(20) {
        let scb = s[0x1_9D00 + band];
        let mut used = [0u32; 16];
        for y in band..band + 20 {
            for x in 0..160 {
                let b = s[0x1_2000 + y * 160 + x];
                used[(b >> 4) as usize] += 1;
                used[(b & 15) as usize] += 1;
            }
        }
        let u: Vec<String> = used.iter().enumerate().filter(|(_, c)| **c > 0).map(|(i, c)| format!("{i:X}:{c}")).collect();
        println!("lines {band:3}: scb={scb:02X} idx used {}", u.join(" "));
    }
    for p in 0..2 {
        let pal: Vec<String> = (0..16).map(|i| { let o = 0x1_9E00 + p * 32 + i * 2; format!("{:03X}", u16::from_le_bytes([s[o], s[o + 1]])) }).collect();
        println!("palette {p}: {}", pal.join(" "));
    }
    // Same for fast-RAM bank 01 (unshadowed copy), in case shadowing is off.
    let f = &m.sys.mem.fast;
    let diff = (0..32000).filter(|i| f[0x1_2000 + i] != s[0x1_2000 + i]).count();
    let palf: Vec<String> = (0..16).map(|i| { let o = 0x1_9E00 + i * 2; format!("{:03X}", u16::from_le_bytes([f[o], f[o + 1]])) }).collect();
    println!("bank01 palette 0: {}  scb0={:02X}", palf.join(" "), f[0x1_9D00]);
    let nz = (0..32000).filter(|i| f[0x1_2000 + i] != 0).count();
    println!("bank01 nonzero pixel bytes: {nz}");
    println!("bytes differing between bank 01 and E1 pixel area: {diff}");
}
