use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::cpu::Bus;
fn scr(m:&Machine)->String{(0..24).map(|r|{let b=honeycrisp::video::text_addr(false,r);(0..40).map(|c|{let v=m.sys.mem.slow[b+c]&0x7F; if v<0x20 {(v+0x40) as char} else {v as char}}).collect::<String>()+"\n"}).collect()}

const HOOK: &str = r#"
    .org $0300
head = $0380
tail = $0381
xsave = $0382
ksave = $0383
orig = $0384
buf  = $0386
hook:
    stx xsave
    lda head
    cmp tail
    beq passthru
    ldx head
    lda buf,x
    sta ksave
    inx
    txa
    and #$0F
    sta head
    ldx xsave
    lda ksave
    ora #$80
    rts
passthru:
    ldx xsave
    jmp (orig)
"#;

#[test]
fn probe_hook(){
  let Ok(r)=std::fs::read("roms/rom01.bin") else { eprintln!("no rom"); return };
  let mut m=Machine::new(normalize_rom(r),2);
  for _ in 0..1500 { m.run_frame(); }
  m.cpu.e=true; m.cpu.pbr=0; m.cpu.pc=0xE000; m.cpu.stopped=false;
  for _ in 0..400 { m.run_frame(); }
  // install hook: assemble into RAM at $0300
  let img = honeycrisp::asm::assemble(HOOK, 0x0300, 0x100, 0).unwrap();
  for (i,b) in img.bytes.iter().enumerate() { m.sys.mem.fast[0x0300+i]=*b; }
  // save original KSW into orig, set KSW -> $0300
  let (lo,hi)=(m.sys.mem.fast[0x38], m.sys.mem.fast[0x39]);
  m.sys.mem.fast[0x0384]=lo; m.sys.mem.fast[0x0385]=hi;
  m.sys.mem.fast[0x38]=0x00; m.sys.mem.fast[0x39]=0x03;
  m.sys.mem.fast[0x0380]=0; m.sys.mem.fast[0x0381]=0; // head=tail=0
  // enqueue "PRINT 2+2\r"
  let keys=b"PRINT 2+2\r";
  for (i,k) in keys.iter().enumerate(){ m.sys.mem.fast[0x0386+i]=*k; }
  m.sys.mem.fast[0x0381]=keys.len() as u8; // tail
  println!("orig KSW = {:02X}{:02X}", m.sys.mem.fast[0x0385], m.sys.mem.fast[0x0384]);
  // Re-enter Applesoft at warm start so the next RDKEY uses our KSW.
  m.cpu.pbr=0; m.cpu.pc=0xE003; m.cpu.stopped=false;
  let mut strobe=false;
  for _ in 0..200 { m.run_frame(); if m.sys.adb.kbd & 0x80 != 0 { strobe=true; } }
  println!("strobe={strobe} head={} tail={}\n{}", m.sys.mem.fast[0x0380], m.sys.mem.fast[0x0381], scr(&m));
}
