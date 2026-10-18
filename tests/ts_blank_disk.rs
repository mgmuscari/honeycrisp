//! The browser's New Blank Disk (prodos::blank_at): made for Threadsnake
//! work, so every Python name is writable on it through the ROM, not only
//! those whose default spelling is ProDOS's. Its root holds an empty name
//! map, PYNAMES, and nothing else.

use honeycrisp::prodos::{blank_at, check, Volume, BLOCKS_140K, BLOCKS_800K, INDEX_HEAD, INDEX_NAME};
use honeycrisp::threadsnake::Repl;

fn say(r: &mut Repl, l: &str) -> String {
    r.exec(l, 20000).unwrap().text
}

fn img_of(r: &mut Repl, big: bool) -> Vec<u8> {
    if big {
        r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image()
    } else {
        r.m.sys.iwm.disks[0].as_ref().unwrap().to_image()
    }
}

#[test]
fn a_blank_disk_holds_only_an_empty_name_map() {
    for blocks in [BLOCKS_140K, BLOCKS_800K] {
        let img = blank_at("BLANK", blocks, [0; 4]).unwrap();
        let r = check(&img);
        assert!(r.ok() && r.leaks.is_empty(), "{blocks}: {r:?}");
        let v = Volume::new(&img);
        let e = v.entries(2);
        assert_eq!(e.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [INDEX_NAME], "{blocks}");
        assert_eq!(e[0].file_type, 0x04, "a TXT file, as ProDOS 8 and GS/OS list it");
        assert_eq!(v.read(&e[0]), format!("{INDEX_HEAD}\r").into_bytes(), "{blocks}: an empty map");
    }
}

#[test]
fn any_python_name_is_writable_on_a_fresh_blank_disk_through_the_rom() {
    for (blocks, big) in [(BLOCKS_140K, false), (BLOCKS_800K, true)] {
        let mut r = Repl::boot().unwrap();
        r.insert_disk_at(0, &blank_at("BLANK", blocks, [0; 4]).unwrap()).unwrap();
        // A leading underscore, and a name past ProDOS's 15 characters:
        // neither has a valid default spelling, so only the map can hold them.
        for (name, text) in [("_util.py", "X = 1"), ("a_rather_long_module_name.py", "Y = 2")] {
            assert_eq!(say(&mut r, &format!("f = open('/BLANK/{name}', 'w')")), "", "{blocks}: {name}");
            assert_eq!(say(&mut r, &format!("n = f.write('{text}')")), "", "{blocks}: {name}");
            assert_eq!(say(&mut r, "f.close()"), "", "{blocks}: {name}");
            assert_eq!(say(&mut r, &format!("print(open('/BLANK/{name}').read())")), format!("{text}\n"), "{blocks}: {name} reads back");
        }
        let img = img_of(&mut r, big);
        let rep = check(&img);
        assert!(rep.ok() && rep.leaks.is_empty(), "{blocks}: {rep:?}");
        let v = Volume::new(&img);
        let map = v.index(2).expect("the root's name map");
        for py in ["_util.py", "a_rather_long_module_name.py"] {
            assert!(map.iter().any(|(p, _)| p == py), "{blocks}: {py} not in {map:?}");
        }
    }
}
