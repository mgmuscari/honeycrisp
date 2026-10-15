//! ProDOS volumes for Threadsnake's disks (Tier 1 T6a U4): a builder that
//! makes a `.po` image (140K or 800K) from a tree of files, and a reader,
//! the tests' oracle for the ROM's own (rom/threadsnake/prodos.s).
//!
//! Python's names don't fit ProDOS's (a letter, then letters, digits and
//! `.`, at most 15), so every directory the builder writes holds a name
//! map, `PYNAMES` (docs/threadsnake-disks.md): each Python name and the
//! ProDOS name it was given. Where a directory has one, it alone decides
//! (mailbox #3, Maddy; #7, reviewer); a hand-made directory without one
//! is read by the default spelling (upper case, `_` as `.`).

pub const BLOCK: usize = 512;
/// A 5.25" disk's blocks, and a 3.5" disk's.
pub const BLOCKS_140K: usize = 280;
pub const BLOCKS_800K: usize = 1600;
/// The name map's own ProDOS name, in every directory the builder makes.
pub const INDEX_NAME: &str = "PYNAMES";
/// Its first line.
pub const INDEX_HEAD: &str = "THREADSNAKE NAMES 1";
/// The longest name map the ROM reads (prodos.s PD_MAP_MAX).
pub const MAP_MAX: usize = 8192;
/// The most blocks of one directory the ROM walks (prodos.s PD_DIRMAX).
pub const MAX_DIR_BLOCKS: usize = 64;

const ENTRY_LEN: usize = 0x27;
const PER_BLOCK: usize = 0x0D;
const VOL_KEY: usize = 2;
const VOL_BLOCKS: usize = 4;
const TXT: u8 = 0x04;
const BIN: u8 = 0x06;
const DIR: u8 = 0x0F;

/// A file or a directory to put on a disk, by its Python (host) name.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    File(String, Vec<u8>),
    Dir(String, Vec<Node>),
}

impl Node {
    fn name(&self) -> &str {
        match self {
            Node::File(n, _) | Node::Dir(n, _) => n,
        }
    }
}

/// The tree under a host folder, entries sorted by name (dot-files and
/// `__pycache__` left out).
#[cfg(not(target_arch = "wasm32"))]
pub fn read_folder(dir: &std::path::Path) -> Result<Vec<Node>, String> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?
        .collect::<Result<_, _>>().map_err(|e| format!("{}: {e}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "__pycache__" {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            out.push(Node::Dir(name, read_folder(&path)?));
        } else {
            out.push(Node::File(name, std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?));
        }
    }
    Ok(out)
}

/// True for a valid ProDOS name.
pub fn valid_prodos(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty() && b.len() <= 15 && b[0].is_ascii_uppercase()
        && b.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'.')
}

/// A Python name's default ProDOS spelling: upper case, `_` as `.`, and
/// `__init__.py` as INIT.PY. It may not be valid (a leading `_`, too long):
/// then the builder chooses another and the name map records it.
pub fn default_spelling(name: &str) -> String {
    if name == "__init__.py" {
        return "INIT.PY".into();
    }
    name.chars().map(|c| if c == '_' { '.' } else { c.to_ascii_uppercase() }).collect()
}

/// Every Python name in one directory -> its ProDOS name: the default
/// spelling where it is valid and free, else one the builder makes (the
/// letters and digits of the default, a `.N`, and the extension), and
/// never INDEX_NAME. Err for a name the map can't hold (a space, a
/// control character, or not ASCII).
pub fn spell_dir(names: &[&str]) -> Result<Vec<String>, String> {
    let mut taken: Vec<String> = vec![INDEX_NAME.to_string()];
    let mut out = vec![String::new(); names.len()];
    for n in names {
        if n.is_empty() || !n.bytes().all(|c| c.is_ascii_graphic()) {
            return Err(format!("{n:?}: a name for a disk is printable ASCII with no spaces"));
        }
    }
    // The valid defaults first, in order, so a later odd name can't take one.
    for (i, n) in names.iter().enumerate() {
        let d = default_spelling(n);
        if valid_prodos(&d) && !taken.contains(&d) {
            taken.push(d.clone());
            out[i] = d;
        }
    }
    for (i, n) in names.iter().enumerate() {
        if !out[i].is_empty() {
            continue;
        }
        let d = default_spelling(n);
        let (stem, ext) = match d.rfind('.') {
            Some(p) if p > 0 && d.len() - p <= 4 => (d[..p].to_string(), d[p..].to_string()),
            _ => (d.clone(), String::new()),
        };
        let mut stem: String = stem.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
        while stem.starts_with(|c: char| !c.is_ascii_uppercase()) && !stem.is_empty() {
            stem.remove(0);
        }
        if stem.is_empty() {
            stem = "X".into();
        }
        let mut k = 1;
        let chosen = loop {
            let tail = format!(".{k}{ext}");
            let room = 15 - tail.len();
            let s: String = stem.chars().take(room).collect();
            let s = s.trim_end_matches('.').to_string();
            let cand = format!("{s}{tail}");
            if valid_prodos(&cand) && !taken.contains(&cand) {
                break cand;
            }
            k += 1;
        };
        taken.push(chosen.clone());
        out[i] = chosen;
    }
    Ok(out)
}

/// A ProDOS image of `nodes` named `volume`, `blocks` blocks long.
pub fn build(nodes: &[Node], volume: &str, blocks: usize) -> Result<Vec<u8>, String> {
    if !valid_prodos(volume) {
        return Err(format!("{volume:?} is not a ProDOS volume name"));
    }
    let bitmap_blocks = blocks.div_ceil(4096);
    let mut b = Builder { img: vec![0; blocks * BLOCK], used: vec![false; blocks] };
    for k in 0..VOL_KEY + VOL_BLOCKS + bitmap_blocks {
        b.used[k] = true;
    }
    let vol: Vec<usize> = (VOL_KEY..VOL_KEY + VOL_BLOCKS).collect();
    b.dir_into(&vol, nodes, volume, "/", None)?;
    // The volume header's own fields: the bitmap and the total.
    let h = VOL_KEY * BLOCK + 4;
    b.img[h + 0x23..h + 0x25].copy_from_slice(&((VOL_KEY + VOL_BLOCKS) as u16).to_le_bytes());
    b.img[h + 0x25..h + 0x27].copy_from_slice(&(blocks as u16).to_le_bytes());
    for k in 0..blocks {
        if !b.used[k] {
            let byte = (VOL_KEY + VOL_BLOCKS) * BLOCK + k / 8;
            b.img[byte] |= 0x80 >> (k % 8);
        }
    }
    Ok(b.img)
}

struct Builder {
    img: Vec<u8>,
    used: Vec<bool>,
}

impl Builder {
    fn alloc(&mut self) -> Result<usize, String> {
        let k = self.used.iter().position(|u| !u).ok_or("the disk is full")?;
        self.used[k] = true;
        Ok(k)
    }

    fn put(&mut self, block: usize, off: usize, bytes: &[u8]) {
        let a = block * BLOCK + off;
        self.img[a..a + bytes.len()].copy_from_slice(bytes);
    }

    /// Write a directory's entries (its name map first) into `blocks`
    /// (more are taken as needed); the header names it `name`, a volume
    /// when `parent` is None, else a subdirectory with its parent entry;
    /// `path` is its Python path, for an error.
    fn dir_into(&mut self, blocks: &[usize], nodes: &[Node], name: &str, path: &str, parent: Option<(usize, usize)>) -> Result<(usize, usize), String> {
        let names: Vec<&str> = nodes.iter().map(Node::name).collect();
        let spelled = spell_dir(&names)?;
        let mut index = format!("{INDEX_HEAD}\r");
        for (n, s) in names.iter().zip(&spelled) {
            index.push_str(&format!("{n} {s}\r"));
        }
        // What the ROM reads of a directory, and no more (U5b).
        if index.len() > MAP_MAX {
            return Err(format!("folder {path:?}: its name map is {} bytes, past the ROM's {MAP_MAX} (8 KB): put some in another folder", index.len()));
        }
        let most = MAX_DIR_BLOCKS * PER_BLOCK - 2;
        if nodes.len() > most {
            return Err(format!("folder {path:?} holds {} files and folders: the ROM reads {most} at most ({MAX_DIR_BLOCKS} blocks); put some in another folder", nodes.len()));
        }
        // The entries: (ProDOS name, storage type, file type, key block, blocks used, eof).
        let mut entries: Vec<(String, u8, u8, usize, usize, usize, Option<usize>)> = Vec::new();
        let (key, used, st) = self.file(index.as_bytes())?;
        entries.push((INDEX_NAME.into(), st, TXT, key, used, index.len(), None));
        for (node, s) in nodes.iter().zip(&spelled) {
            match node {
                Node::File(n, data) => {
                    let (key, used, st) = self.file(data)?;
                    let ty = if is_text(n) { TXT } else { BIN };
                    entries.push((s.clone(), st, ty, key, used, data.len(), None));
                }
                Node::Dir(_, kids) => {
                    let kb = self.alloc()?;
                    entries.push((s.clone(), 0xD, DIR, kb, 0, 0, Some(kids.len())));
                }
            }
        }
        // Lay the entries out: the header takes slot 0 of the key block.
        // The volume's directory is its four blocks and no more: ProDOS
        // never chains a fifth (U4b).
        let slots = entries.len() + 1;
        if parent.is_none() && slots > blocks.len() * PER_BLOCK {
            return Err(format!("the disk's root holds at most {} files and folders (ProDOS's {} entries, its name map one): put more in a folder",
                blocks.len() * PER_BLOCK - 2, blocks.len() * PER_BLOCK - 1));
        }
        let mut blocks = blocks.to_vec();
        while blocks.len() * PER_BLOCK < slots {
            let k = self.alloc()?;
            blocks.push(k);
        }
        for (i, &blk) in blocks.iter().enumerate() {
            let prev = if i == 0 { 0 } else { blocks[i - 1] };
            let next = blocks.get(i + 1).copied().unwrap_or(0);
            self.put(blk, 0, &(prev as u16).to_le_bytes());
            self.put(blk, 2, &(next as u16).to_le_bytes());
        }
        let key_block = blocks[0];
        let at = |slot: usize| (blocks[slot / PER_BLOCK], 4 + (slot % PER_BLOCK) * ENTRY_LEN);
        // The header.
        let mut h = [0u8; ENTRY_LEN];
        let st = if parent.is_none() { 0xF } else { 0xE };
        h[0] = st << 4 | name.len() as u8;
        h[1..1 + name.len()].copy_from_slice(name.as_bytes());
        if parent.is_some() {
            h[0x10] = 0x75;
        }
        h[0x1E] = 0xE3; // access
        h[0x1F] = ENTRY_LEN as u8;
        h[0x20] = PER_BLOCK as u8;
        h[0x21..0x23].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        if let Some((pblock, pentry)) = parent {
            h[0x23..0x25].copy_from_slice(&(pblock as u16).to_le_bytes());
            h[0x25] = pentry as u8;
            h[0x26] = ENTRY_LEN as u8;
        }
        let (b0, o0) = at(0);
        self.put(b0, o0, &h);
        // The entries, and each subdirectory under its own.
        let mut subdirs = Vec::new();
        for (i, (pname, st, ty, key, used, eof, kids)) in entries.iter().enumerate() {
            let mut e = [0u8; ENTRY_LEN];
            e[0] = st << 4 | pname.len() as u8;
            e[1..1 + pname.len()].copy_from_slice(pname.as_bytes());
            e[0x10] = *ty;
            e[0x11..0x13].copy_from_slice(&(*key as u16).to_le_bytes());
            e[0x13..0x15].copy_from_slice(&(*used as u16).to_le_bytes());
            e[0x15..0x18].copy_from_slice(&(*eof as u32).to_le_bytes()[..3]);
            e[0x1E] = 0xE3;
            e[0x25..0x27].copy_from_slice(&(key_block as u16).to_le_bytes());
            let (bk, off) = at(i + 1);
            self.put(bk, off, &e);
            if kids.is_some() {
                subdirs.push((i, bk, i + 1));
            }
        }
        for (i, bk, slot) in subdirs {
            let Node::Dir(py, kids) = &nodes[i - 1] else { unreachable!() };
            let (pname, ..) = &entries[i];
            let key = entries[i].3;
            let sub = if path == "/" { py.clone() } else { format!("{path}/{py}") };
            let (dblocks, dused) = self.dir_into(&[key], kids, pname, &sub, Some((bk, slot % PER_BLOCK + 1)))?;
            // The subdirectory's entry: its blocks and its size.
            let (b, off) = at(i + 1);
            self.put(b, off + 0x13, &(dused as u16).to_le_bytes());
            self.put(b, off + 0x15, &((dblocks * BLOCK) as u32).to_le_bytes()[..3]);
        }
        Ok((blocks.len(), blocks.len()))
    }

    /// A file's blocks: (key block, blocks used, storage type).
    fn file(&mut self, data: &[u8]) -> Result<(usize, usize, u8), String> {
        let n = data.len().div_ceil(BLOCK).max(1);
        if n == 1 {
            let k = self.alloc()?;
            self.put(k, 0, data);
            return Ok((k, 1, 1));
        }
        if n <= 256 {
            let index = self.alloc()?;
            for i in 0..n {
                let k = self.alloc()?;
                self.put(k, 0, &data[i * BLOCK..data.len().min((i + 1) * BLOCK)]);
                self.img[index * BLOCK + i] = k as u8;
                self.img[index * BLOCK + 256 + i] = (k >> 8) as u8;
            }
            return Ok((index, n + 1, 2));
        }
        if n > 256 * 128 {
            return Err("a file over 16 MB".into());
        }
        let master = self.alloc()?;
        let mut used = 1;
        for j in 0..n.div_ceil(256) {
            let index = self.alloc()?;
            used += 1;
            self.img[master * BLOCK + j] = index as u8;
            self.img[master * BLOCK + 256 + j] = (index >> 8) as u8;
            for i in 0..256.min(n - j * 256) {
                let b = j * 256 + i;
                let k = self.alloc()?;
                used += 1;
                self.put(k, 0, &data[b * BLOCK..data.len().min((b + 1) * BLOCK)]);
                self.img[index * BLOCK + i] = k as u8;
                self.img[index * BLOCK + 256 + i] = (k >> 8) as u8;
            }
        }
        Ok((master, used, 3))
    }
}

/// Text files (TXT, $04): Python source and the usual data; the rest BIN.
fn is_text(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [".py", ".txt", ".csv", ".json", ".md", ".cfg", ".ini", ".dat"].iter().any(|e| l.ends_with(e))
}

/// One directory entry, as the reader sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub storage: u8,
    pub file_type: u8,
    pub key: usize,
    pub blocks_used: usize,
    pub eof: usize,
}

/// A ProDOS image, read-only.
pub struct Volume<'a> {
    pub img: &'a [u8],
}

impl<'a> Volume<'a> {
    pub fn new(img: &'a [u8]) -> Volume<'a> {
        Volume { img }
    }

    fn block(&self, k: usize) -> &[u8] {
        &self.img[k * BLOCK..(k + 1) * BLOCK]
    }

    fn word(&self, k: usize, off: usize) -> usize {
        let b = self.block(k);
        b[off] as usize | (b[off + 1] as usize) << 8
    }

    /// The volume's name.
    pub fn name(&self) -> String {
        let b = self.block(VOL_KEY);
        String::from_utf8_lossy(&b[5..5 + (b[4] & 15) as usize]).into_owned()
    }

    /// The entries of the directory whose key block is `key`, in order.
    pub fn entries(&self, key: usize) -> Vec<Entry> {
        let mut out = Vec::new();
        let mut blk = key;
        let mut first = true;
        for _ in 0..MAX_DIR_BLOCKS {
            if blk == 0 {
                break;
            }
            let b = self.block(blk);
            for slot in 0..PER_BLOCK {
                if first && slot == 0 {
                    continue;
                }
                let e = &b[4 + slot * ENTRY_LEN..4 + (slot + 1) * ENTRY_LEN];
                let st = e[0] >> 4;
                if st == 0 {
                    continue;
                }
                out.push(Entry {
                    name: String::from_utf8_lossy(&e[1..1 + (e[0] & 15) as usize]).into_owned(),
                    storage: st,
                    file_type: e[0x10],
                    key: e[0x11] as usize | (e[0x12] as usize) << 8,
                    blocks_used: e[0x13] as usize | (e[0x14] as usize) << 8,
                    eof: e[0x15] as usize | (e[0x16] as usize) << 8 | (e[0x17] as usize) << 16,
                });
            }
            first = false;
            blk = self.word(blk, 2);
        }
        out
    }

    /// A file's bytes.
    pub fn read(&self, e: &Entry) -> Vec<u8> {
        let mut data = Vec::new();
        let push = |k: usize, data: &mut Vec<u8>| {
            if k == 0 {
                data.extend([0u8; BLOCK]);
            } else {
                data.extend_from_slice(self.block(k));
            }
        };
        match e.storage {
            1 => push(e.key, &mut data),
            2 => {
                let ix = self.block(e.key);
                for i in 0..256 {
                    if data.len() >= e.eof {
                        break;
                    }
                    push(ix[i] as usize | (ix[256 + i] as usize) << 8, &mut data);
                }
            }
            3 => {
                let m = self.block(e.key);
                'outer: for j in 0..128 {
                    let ik = m[j] as usize | (m[256 + j] as usize) << 8;
                    for i in 0..256 {
                        if data.len() >= e.eof {
                            break 'outer;
                        }
                        if ik == 0 {
                            data.extend([0u8; BLOCK]);
                            continue;
                        }
                        let ix = self.block(ik);
                        push(ix[i] as usize | (ix[256 + i] as usize) << 8, &mut data);
                    }
                }
            }
            _ => {}
        }
        data.truncate(e.eof);
        data
    }

    /// The name map of the directory `key`: (Python name, ProDOS name)
    /// pairs, or None for a directory without one (hand-made).
    pub fn index(&self, key: usize) -> Option<Vec<(String, String)>> {
        let e = self.entries(key).into_iter().find(|e| e.name == INDEX_NAME)?;
        let text = String::from_utf8_lossy(&self.read(&e)).into_owned();
        let lines = text.strip_prefix(INDEX_HEAD)?.strip_prefix('\r')?.split('\r');
        Some(lines.filter(|l| !l.is_empty()).filter_map(|l| l.split_once(' ')).map(|(a, b)| (a.into(), b.into())).collect())
    }

    /// The entry a Python path names, `a/b.py` from the volume's root:
    /// each part through its directory's name map (it alone decides), or
    /// by the default spelling where a directory has none.
    pub fn lookup(&self, path: &str) -> Option<Entry> {
        let mut key = VOL_KEY;
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let mut found = None;
        for (i, part) in parts.iter().enumerate() {
            let prodos = match self.index(key) {
                Some(map) => map.into_iter().find(|(py, _)| py == part)?.1,
                None => default_spelling(part),
            };
            let e = self.entries(key).into_iter().find(|e| e.name.eq_ignore_ascii_case(&prodos))?;
            if i + 1 < parts.len() {
                if e.storage != 0xD {
                    return None;
                }
                key = e.key;
            }
            found = Some(e);
        }
        found
    }

    /// Free blocks, from the volume bitmap.
    pub fn free_blocks(&self) -> usize {
        let total = self.word(VOL_KEY, 4 + 0x25);
        let map = self.word(VOL_KEY, 4 + 0x23);
        (0..total).filter(|k| self.img[map * BLOCK + k / 8] & (0x80 >> (k % 8)) != 0).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(n: &str, s: &str) -> Node {
        Node::File(n.into(), s.as_bytes().to_vec())
    }

    #[test]
    fn a_file_reads_back_by_its_python_path() {
        let nodes = vec![f("greet.py", "def hi():\n    return 'hi'\n"), Node::Dir("pkg".into(), vec![f("__init__.py", "x = 1\n"), f("sub_mod.py", "y = 2\n")])];
        let img = build(&nodes, "LIBS", BLOCKS_140K).unwrap();
        assert_eq!(img.len(), 140 * 1024);
        let v = Volume::new(&img);
        assert_eq!(v.name(), "LIBS");
        assert_eq!(v.read(&v.lookup("greet.py").unwrap()), b"def hi():\n    return 'hi'\n");
        assert_eq!(v.read(&v.lookup("pkg/__init__.py").unwrap()), b"x = 1\n");
        assert_eq!(v.read(&v.lookup("pkg/sub_mod.py").unwrap()), b"y = 2\n");
        assert_eq!(v.lookup("pkg/sub_mod.py").unwrap().name, "SUB.MOD.PY");
        assert_eq!(v.lookup("pkg/__init__.py").unwrap().name, "INIT.PY");
        assert!(v.lookup("nope.py").is_none());
        assert!(v.lookup("greet.py/x").is_none());
    }

    #[test]
    fn files_of_every_size_read_back() {
        let sizes = [0usize, 1, 511, 512, 513, 600, 4096, 70_000, 140_000];
        for (blocks, top) in [(BLOCKS_140K, 70_000), (BLOCKS_800K, 140_000)] {
            let nodes: Vec<Node> = sizes.iter().filter(|&&n| n <= top)
                .map(|&n| Node::File(format!("f{n}.dat"), (0..n).map(|i| (i * 7 + n) as u8).collect())).collect();
            let img = build(&nodes, "SIZES", blocks).unwrap();
            let v = Volume::new(&img);
            for n in sizes.iter().filter(|&&n| n <= top) {
                let e = v.lookup(&format!("f{n}.dat")).unwrap();
                assert_eq!(v.read(&e), (0..*n).map(|i| (i * 7 + n) as u8).collect::<Vec<u8>>(), "{n} bytes");
                assert_eq!(e.storage, if *n <= 512 { 1 } else if *n <= 128 * 1024 { 2 } else { 3 });
            }
        }
    }

    #[test]
    fn the_bitmap_counts_every_block_used() {
        let nodes = vec![f("a.py", &"x\n".repeat(400)), Node::Dir("d".into(), vec![f("b.py", "b\n")])];
        let img = build(&nodes, "BITS", BLOCKS_140K).unwrap();
        let v = Volume::new(&img);
        // boot 2, volume directory 4, bitmap 1; per directory its name map
        // (1); a.py (800 bytes: index + 2); d's key block, b.py (1).
        let used = 2 + 4 + 1 + 1 + 3 + 1 + 1 + 1;
        assert_eq!(v.free_blocks(), BLOCKS_140K - used);
    }

    #[test]
    fn a_full_disk_is_an_error() {
        let nodes = vec![Node::File("big.dat".into(), vec![1; 150_000])];
        assert_eq!(build(&nodes, "FULL", BLOCKS_140K).unwrap_err(), "the disk is full");
    }

    #[test]
    fn names_get_a_prodos_spelling_and_the_map_keeps_both() {
        let names = ["my_lib.py", "_bisect.py", "bisect.py", "__init__.py", "a_twenty_char_name_x.py", "BISECT.1.PY", "pynames", "data.txt"];
        let s = spell_dir(&names).unwrap();
        assert_eq!(s[0], "MY.LIB.PY");
        assert_eq!(s[2], "BISECT.PY");
        assert_eq!(s[3], "INIT.PY");
        assert_eq!(s[7], "DATA.TXT");
        for x in &s {
            assert!(valid_prodos(x), "{x}");
            assert_ne!(x, INDEX_NAME);
        }
        let mut u = s.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), s.len(), "every name its own: {s:?}");
        // _bisect's default (.BISECT.PY) is no name; BISECT.1.PY was given
        // to a file that spelled it, so _bisect takes the next.
        assert_eq!(s[5], "BISECT.1.PY");
        assert_eq!(s[1], "BISECT.2.PY");
        assert!(spell_dir(&["two words.py"]).is_err());
        let nodes: Vec<Node> = names.iter().map(|n| f(n, n)).collect();
        let img = build(&nodes, "NAMES", BLOCKS_140K).unwrap();
        let v = Volume::new(&img);
        for n in names {
            assert_eq!(v.read(&v.lookup(n).unwrap()), n.as_bytes(), "{n}");
        }
        let map = v.index(VOL_KEY).unwrap();
        assert_eq!(map.len(), names.len());
    }

    #[test]
    fn an_indexed_directory_alone_decides() {
        // The map is the only way in: a name it lacks isn't there, even if
        // a file has its default spelling (mailbox #7).
        let img = build(&[f("x_y.py", "1\n")], "IDX", BLOCKS_140K).unwrap();
        let v = Volume::new(&img);
        assert!(v.lookup("x_y.py").is_some());
        assert!(v.lookup("X.Y.PY").is_none());
        assert!(v.lookup("X_Y.py").is_none(), "case-sensitive, as CPython's import");
    }

    #[test]
    fn a_hand_made_directory_reads_by_the_default_spelling() {
        let mut img = build(&[f("x_y.py", "1\n")], "HAND", BLOCKS_140K).unwrap();
        // Take the name map away: its entry's storage type to 0.
        let b = VOL_KEY * BLOCK + 4 + ENTRY_LEN;
        assert_eq!(&img[b + 1..b + 8], INDEX_NAME.as_bytes());
        img[b] = 0;
        let v = Volume::new(&img);
        assert!(v.index(VOL_KEY).is_none());
        assert_eq!(v.read(&v.lookup("x_y.py").unwrap()), b"1\n");
    }

    /// The volume's directory is blocks 2-5 and nothing more (ProDOS
    /// never chains a fifth), 51 entries, the name map one of them
    /// (U4b, #15v): 50 files and folders at the root, an error past it.
    #[test]
    fn the_root_holds_fifty_entries() {
        let nodes: Vec<Node> = (0..50).map(|i| f(&format!("m{i}.py"), &format!("v = {i}\n"))).collect();
        let img = build(&nodes, "FIFTY", BLOCKS_140K).unwrap();
        let v = Volume::new(&img);
        assert_eq!(v.entries(VOL_KEY).len(), 51);
        assert_eq!(v.word(5, 2), 0, "the volume directory ends at block 5");
        let more: Vec<Node> = (0..51).map(|i| f(&format!("m{i}.py"), "")).collect();
        assert_eq!(build(&more, "MORE", BLOCKS_140K).unwrap_err(),
            "the disk's root holds at most 50 files and folders (ProDOS's 51 entries, its name map one): put more in a folder");
    }

    #[test]
    fn a_big_directory_takes_more_blocks() {
        let nodes: Vec<Node> = (0..60).map(|i| f(&format!("m{i}.py"), &format!("v = {i}\n"))).collect();
        let sub = vec![Node::Dir("d".into(), nodes)];
        let img = build(&sub, "SUB", BLOCKS_140K).unwrap();
        let v = Volume::new(&img);
        assert_eq!(v.read(&v.lookup("d/m59.py").unwrap()), b"v = 59\n");
        let d = v.lookup("d").unwrap();
        assert_eq!(d.blocks_used, 5, "61 entries and the header: 5 blocks");
    }

    /// U5b (#20.3): the ROM reads a name map of 8 KB at most, and walks
    /// a directory's chain for PD_DIRMAX (64) blocks at most; the builder
    /// makes neither past it.
    #[test]
    fn a_folder_past_what_the_rom_reads_is_refused() {
        let long: Vec<Node> = (0..300).map(|i| f(&format!("a_long_module_name_{i:03}.py"), "")).collect();
        let err = build(&[Node::Dir("d".into(), long)], "BIG", BLOCKS_800K).unwrap_err();
        assert!(err.starts_with("folder \"d\": its name map is ") && err.contains("past the ROM's 8192"), "{err}");
        let short = |n: usize| -> Vec<Node> {
            (0..n).map(|i| f(&format!("{}{}{}", (b'a' + (i / 1296) as u8) as char,
                char::from_digit((i / 36 % 36) as u32, 36).unwrap(), char::from_digit((i % 36) as u32, 36).unwrap()), "")).collect()
        };
        let img = build(&[Node::Dir("d".into(), short(830))], "MAX", BLOCKS_800K).unwrap();
        let v = Volume::new(&img);
        assert_eq!(v.lookup("d").unwrap().blocks_used, MAX_DIR_BLOCKS);
        assert_eq!(v.lookup("d/an1").unwrap().name, "AN1");
        let err = build(&[Node::Dir("d".into(), short(831))], "MAX", BLOCKS_800K).unwrap_err();
        assert_eq!(err, "folder \"d\" holds 831 files and folders: the ROM reads 830 at most (64 blocks); put some in another folder");
    }

    /// The reader (the ROM's oracle) walks no more of a chain than the ROM.
    #[test]
    fn a_looping_directory_chain_ends() {
        let img0 = build(&[f("a.py", "a")], "LOOP", BLOCKS_140K).unwrap();
        let mut img = img0.clone();
        img[5 * BLOCK + 2] = 2;
        let v = Volume::new(&img);
        assert!(Volume::new(&img0).entries(VOL_KEY).len() < v.entries(VOL_KEY).len());
        assert!(v.entries(VOL_KEY).len() <= MAX_DIR_BLOCKS * PER_BLOCK);
    }

    #[test]
    fn a_folder_reads_into_nodes_without_dot_files_or_pycache() {
        let d = std::env::temp_dir().join(format!("prodos-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("pkg/__pycache__")).unwrap();
        std::fs::write(d.join("b.py"), "b").unwrap();
        std::fs::write(d.join("a.txt"), "a").unwrap();
        std::fs::write(d.join(".hidden"), "h").unwrap();
        std::fs::write(d.join("pkg/__init__.py"), "i").unwrap();
        std::fs::write(d.join("pkg/__pycache__/x.pyc"), "c").unwrap();
        let nodes = read_folder(&d).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(nodes, vec![f("a.txt", "a"), f("b.py", "b"), Node::Dir("pkg".into(), vec![f("__init__.py", "i")])]);
    }

    #[test]
    fn subdirectory_headers_point_at_their_parent_entry() {
        let img = build(&[f("a.py", "a"), Node::Dir("p".into(), vec![f("b.py", "b")])], "PAR", BLOCKS_140K).unwrap();
        let v = Volume::new(&img);
        let d = v.lookup("p").unwrap();
        let h = &img[d.key * BLOCK + 4..d.key * BLOCK + 4 + ENTRY_LEN];
        assert_eq!(h[0] >> 4, 0xE);
        let (pb, pe) = (h[0x23] as usize | (h[0x24] as usize) << 8, h[0x25] as usize);
        let pent = &img[pb * BLOCK + 4 + (pe - 1) * ENTRY_LEN..];
        assert_eq!(&pent[1..2], b"P");
        assert_eq!(pent[0] >> 4, 0xD);
    }
}
