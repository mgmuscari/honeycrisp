//! The built-in boot ROM. A schematic carries no ROM contents, so this is a
//! homebrew firmware written for this emulator (source in `rom/`).

/// Assemble the homebrew ROM into a 128 KB image for banks $FE-$FF.
pub fn image() -> Result<Vec<u8>, String> {
    Err("not yet built".into())
}
