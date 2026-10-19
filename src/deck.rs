//! deck, the cyberdeck UI library (docs/design/deck-library.md), built
//! into the app: libs/deck's files, embedded, become an 800K ProDOS
//! volume DECK holding the package folder `deck`. The launcher's "Deck
//! library" puts it in 3.5" drive 2, where Threadsnake's `import deck`
//! finds it (its volume joins sys.path as '/DECK'; slot 6 drive 2 isn't
//! read: docs/threadsnake-disks.md). An 800K disk, not a 140K one: the
//! 3.5" drive reads it faster (`import deck` 2,585 frames, against
//! 3,447 from a 5.25" disk; mailbox #12 (deck-impl)).

use crate::prodos::{build, Node, BLOCKS_800K};

/// The package's files, as libs/deck holds them (a test keeps the two
/// lists the same).
pub const FILES: &[(&str, &str)] = &[
    ("CARD.txt", include_str!("../libs/deck/CARD.txt")),
    ("__init__.py", include_str!("../libs/deck/__init__.py")),
    ("app.py", include_str!("../libs/deck/app.py")),
    ("cursor.py", include_str!("../libs/deck/cursor.py")),
    ("events.py", include_str!("../libs/deck/events.py")),
    ("font.py", include_str!("../libs/deck/font.py")),
    ("screen.py", include_str!("../libs/deck/screen.py")),
    ("theme.py", include_str!("../libs/deck/theme.py")),
    ("widgets.py", include_str!("../libs/deck/widgets.py")),
    ("wm.py", include_str!("../libs/deck/wm.py")),
];

/// deck's disk: an 800K ProDOS image, volume DECK, folder deck.
pub fn image() -> Result<Vec<u8>, String> {
    let files = FILES.iter().map(|(n, s)| Node::File(n.to_string(), s.as_bytes().to_vec())).collect();
    build(&[Node::Dir("deck".into(), files)], "DECK", BLOCKS_800K)
}

#[cfg(test)]
mod tests {
    /// Every file in libs/deck is embedded, and nothing else (a module
    /// added to the library and forgotten here would be missing from the
    /// app's disk).
    #[test]
    fn deck_files_are_libs_decks() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/libs/deck");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir).unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.') && n != "__pycache__")
            .collect();
        on_disk.sort();
        let mut embedded: Vec<String> = super::FILES.iter().map(|(n, _)| n.to_string()).collect();
        embedded.sort();
        assert_eq!(embedded, on_disk);
    }

    /// The image is an 800K volume DECK that ProDOS reads, holding
    /// deck/ with each file's bytes.
    #[test]
    fn deck_image_is_an_800k_volume_holding_the_package() {
        let img = super::image().unwrap();
        assert_eq!(img.len(), crate::prodos::BLOCKS_800K * 512);
        let rep = crate::prodos::check(&img);
        assert!(rep.ok() && rep.leaks.is_empty(), "{:?} {:?}", rep.errors, rep.leaks);
        let v = crate::prodos::Volume::new(&img);
        for (n, s) in super::FILES {
            let e = v.lookup(&format!("deck/{n}")).unwrap_or_else(|| panic!("deck/{n} isn't on the disk"));
            let mut got = v.read(&e);
            if e.file_type == 0x04 {
                got.iter_mut().for_each(|b| if *b == b'\r' { *b = b'\n' });
            }
            assert_eq!(got, s.as_bytes(), "deck/{n}");
        }
    }
}
