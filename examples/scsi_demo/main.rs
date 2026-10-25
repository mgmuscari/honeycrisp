//! The seek demo's builder: writes a 40SC .hda (volumes HD1, HD2) whose
//! files sit at the start, middle and end of each volume, with the
//! Threadsnake program that reads them (seekdemo.py) on HD1.
//!
//!   cargo run --release --example scsi_demo -- OUT_DIR
//!
//! then, with the sound on (Palimpsest boots from the hard disk alone):
//!
//!   honeycrisp --hd OUT_DIR/SEEKDEMO.hda --type 'import seekdemo\n'
//!
//! The image never goes into the repo or roms/: give it a scratch folder.

mod image;

fn main() {
    let Some(dir) = std::env::args().nth(1) else {
        eprintln!("usage: scsi_demo OUT_DIR");
        std::process::exit(2);
    };
    let run = || -> Result<(), String> {
        let img = image::image()?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("{dir}: {e}"))?;
        let path = std::path::Path::new(&dir).join("SEEKDEMO.hda");
        std::fs::write(&path, &img).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("wrote {} ({} blocks, HD1 + HD2)", path.display(), img.len() / 512);
        for (p, c) in image::plan(&img) {
            println!("  cylinder {c:3}  {p}");
        }
        println!("run: honeycrisp --hd {} --type 'import seekdemo\\n'", path.display());
        Ok(())
    };
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
