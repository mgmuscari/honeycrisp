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

/// ProDOS's date and time (date word, then time word, little-endian) for
/// a Unix time, in UTC: year 0-39 is 2000-2039 and 40-99 is 1940-1999
/// (ProDOS Technical Note #28). Outside 1940-2039: zeros, "no date".
pub fn prodos_stamp(unix: i64) -> [u8; 4] {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    if !(1940..=2039).contains(&year) {
        return [0; 4];
    }
    let date = ((year % 100) << 9 | month << 5 | day) as u16;
    let (hour, minute) = ((secs / 3600) as u8, (secs / 60 % 60) as u8);
    let d = date.to_le_bytes();
    [d[0], d[1], minute, hour]
}

/// The page's New Blank Disk: a freshly formatted volume for Threadsnake
/// work, holding only an empty name map (PYNAMES, a TXT file to ProDOS 8
/// and GS/OS), so any Python name can be written to it; what
/// honeycrisp-disk makes of an empty folder. `blocks` is BLOCKS_140K or
/// BLOCKS_800K. Blocks 0 and 1 are zero: a data disk, not a boot disk.
pub fn blank_at(volume: &str, blocks: usize, stamp: [u8; 4]) -> Result<Vec<u8>, String> {
    if blocks != BLOCKS_140K && blocks != BLOCKS_800K {
        return Err(format!("a blank disk is {BLOCKS_140K} or {BLOCKS_800K} blocks, not {blocks}"));
    }
    build_at(&[], volume, blocks, stamp)
}

/// A ProDOS image of `nodes` named `volume`, `blocks` blocks long, with no
/// dates (the tests' images: the same bytes every run).
pub fn build(nodes: &[Node], volume: &str, blocks: usize) -> Result<Vec<u8>, String> {
    build_at(nodes, volume, blocks, [0; 4])
}

/// The same, `stamp` (prodos_stamp's) the volume's creation date and
/// every entry's creation and modification date (honeycrisp-disk: the
/// host's clock, so a volume's identity means something, mailbox #10).
pub fn build_at(nodes: &[Node], volume: &str, blocks: usize, stamp: [u8; 4]) -> Result<Vec<u8>, String> {
    if !valid_prodos(volume) {
        return Err(format!("{volume:?} is not a ProDOS volume name"));
    }
    // The header's total_blocks is 16 bits (scsi mailbox #9: 65,536 wrote 0).
    if blocks > 65535 {
        return Err(format!("a ProDOS volume is at most 65535 blocks, not {blocks}"));
    }
    let bitmap_blocks = blocks.div_ceil(4096);
    let mut b = Builder { img: vec![0; blocks * BLOCK], used: vec![false; blocks], stamp };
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
    stamp: [u8; 4],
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
        h[0x18..0x1C].copy_from_slice(&self.stamp); // created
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
            e[0x18..0x1C].copy_from_slice(&self.stamp); // created
            e[0x21..0x25].copy_from_slice(&self.stamp); // modified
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

/// A volume's root as a line for the agent ("/WORK: BOIDS.py, pkg/"): each
/// entry by its Python name (the name map's, else the ProDOS name), a
/// folder with a slash, the map itself left out; None for an image that
/// isn't ProDOS. What Maddy's agent couldn't see when it went looking for
/// the program a previous session saved.
pub fn catalog(img: &[u8]) -> Option<String> {
    let v = Volume::new(img);
    let head = v.try_block(VOL_KEY).ok()?;
    if head[4] >> 4 != 0xF || head[4] & 15 == 0 { return None; }
    let map = v.index(VOL_KEY).unwrap_or_default();
    let names: Vec<String> = v.entries(VOL_KEY).into_iter().filter(|e| e.name != INDEX_NAME).map(|e| {
        let py = map.iter().find(|(_, pd)| pd.eq_ignore_ascii_case(&e.name)).map_or(e.name.clone(), |(py, _)| py.clone());
        if e.storage == 0xD { format!("{py}/") } else { py }
    }).collect();
    Some(format!("/{}: {}", v.name(), if names.is_empty() { "(empty)".into() } else { names.join(", ") }))
}

/// The libraries' cards on a volume (deck, lead #L2): each root folder
/// that is a package (it holds `__init__.py`) and holds `CARD.txt`, as
/// (its path as open() takes it, its text, CRs as LFs); none for an
/// image that isn't ProDOS. The next library gets its card read the same
/// way, with no change here.
pub fn cards(img: &[u8]) -> Vec<(String, String)> {
    if catalog(img).is_none() { return Vec::new(); }
    let v = Volume::new(img);
    let map = v.index(VOL_KEY).unwrap_or_default();
    let mut out = Vec::new();
    for e in v.entries(VOL_KEY) {
        if e.storage != 0xD { continue; }
        let py = map.iter().find(|(_, pd)| pd.eq_ignore_ascii_case(&e.name)).map_or(e.name.clone(), |(py, _)| py.clone());
        if v.lookup(&format!("{py}/__init__.py")).is_none() { continue; }
        let Some(c) = v.lookup(&format!("{py}/CARD.txt")) else { continue };
        let text: String = v.read(&c).iter().map(|&b| if b == b'\r' { '\n' } else { (b & 0x7F) as char }).collect();
        out.push((format!("/{}/{py}/CARD.txt", v.name()), text));
    }
    out
}

/// A ProDOS image, read-only.
pub struct Volume<'a> {
    pub img: &'a [u8],
}

impl<'a> Volume<'a> {
    pub fn new(img: &'a [u8]) -> Volume<'a> {
        Volume { img }
    }

    /// Block `k`; a block past the image (a disk's own pointer, which
    /// is input) is an error, never a panic (U12, the audit's INFO).
    fn try_block(&self, k: usize) -> Result<&[u8], String> {
        self.img.get(k * BLOCK..(k + 1) * BLOCK).ok_or_else(|| format!("block {k} is past the image ({} blocks)", self.img.len() / BLOCK))
    }

    fn block(&self, k: usize) -> &[u8] {
        self.try_block(k).unwrap_or(&[0u8; BLOCK])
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

    /// The entries of the directory whose key block is `key`, in order;
    /// those before a pointer past the image (see `try_entries`).
    pub fn entries(&self, key: usize) -> Vec<Entry> {
        self.try_entries(key).unwrap_or_else(|(got, _)| got)
    }

    /// The entries, or (those read, the error) at a chain pointer past
    /// the image.
    pub fn try_entries(&self, key: usize) -> Result<Vec<Entry>, (Vec<Entry>, String)> {
        let mut out = Vec::new();
        let mut blk = key;
        let mut first = true;
        for _ in 0..MAX_DIR_BLOCKS {
            if blk == 0 {
                break;
            }
            let b = match self.try_block(blk) {
                Ok(b) => b,
                Err(e) => return Err((out, e)),
            };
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
        Ok(out)
    }

    /// A file's bytes; those before a pointer past the image (see
    /// `try_read`).
    pub fn read(&self, e: &Entry) -> Vec<u8> {
        self.try_read(e).unwrap_or_else(|(got, _)| got)
    }

    /// A file's bytes, or (those read, the error) at a pointer past the
    /// image.
    pub fn try_read(&self, e: &Entry) -> Result<Vec<u8>, (Vec<u8>, String)> {
        let mut data = Vec::new();
        let push = |k: usize, data: &mut Vec<u8>| -> Result<(), String> {
            if k == 0 {
                data.extend([0u8; BLOCK]);
            } else {
                data.extend_from_slice(self.try_block(k)?);
            }
            Ok(())
        };
        let r = (|| -> Result<(), String> {
            match e.storage {
                1 => push(e.key, &mut data)?,
                2 => {
                    let ix = self.try_block(e.key)?;
                    for i in 0..256 {
                        if data.len() >= e.eof {
                            break;
                        }
                        push(ix[i] as usize | (ix[256 + i] as usize) << 8, &mut data)?;
                    }
                }
                3 => {
                    let m = self.try_block(e.key)?;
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
                            let ix = self.try_block(ik)?;
                            push(ix[i] as usize | (ix[256 + i] as usize) << 8, &mut data)?;
                        }
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        data.truncate(e.eof);
        match r {
            Ok(()) => Ok(data),
            Err(err) => Err((data, err)),
        }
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
        (0..total).filter(|k| self.img.get(map * BLOCK + k / 8).is_some_and(|b| b & (0x80 >> (k % 8)) != 0)).count()
    }
}

/// What `check` found (T7b U7a, the verifier's #3.3 and the lead's #5.3):
/// `errors` a disk ProDOS could be hurt by, `leaks` blocks marked used
/// that nothing reaches (a cut write's allowed failure), and `tolerated`
/// states a cut may leave that ProDOS 8 and GS/OS both accept.
#[derive(Debug, Default, Clone)]
pub struct Report {
    pub errors: Vec<String>,
    pub leaks: Vec<usize>,
    pub tolerated: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// An fsck of a ProDOS image, independent of the reader above (which is
/// lenient): every rule a write must keep.
/// - Every reachable block (blocks 0-1, the volume directory, the bitmap,
///   every directory, index, master and data block) is marked used in
///   the bitmap; used blocks nothing reaches are leaks.
/// - No block is reached twice; every pointer is inside the volume.
/// - An entry's blocks used is what it reaches; its eof fits its storage
///   type; a folder's eof is its chain's (a chain one block longer is
///   tolerated: link first, then the parent's eof, #5.5).
/// - file_count is at least the active entries (one above is tolerated:
///   the count rises before the entry, #8).
/// - Directory chains' prev and next agree, headers say 39-byte entries,
///   13 a block, and a folder's header names its parent's block and
///   entry.
/// - A name map (PYNAMES, version 1) names only entries there, and no
///   Python or ProDOS name twice; an entry it doesn't list is tolerated
///   (a cut between a create and its line, #2.4).
pub fn check(img: &[u8]) -> Report {
    let mut c = Checker { img, r: Report::default(), owner: Vec::new(), total: 0 };
    c.run();
    c.r
}

struct Checker<'a> {
    img: &'a [u8],
    r: Report,
    /// Who reached each block (None: nobody yet).
    owner: Vec<Option<String>>,
    total: usize,
}

impl Checker<'_> {
    fn byte(&self, k: usize, off: usize) -> u8 {
        self.img.get(k * BLOCK + off).copied().unwrap_or(0)
    }

    fn word(&self, k: usize, off: usize) -> usize {
        self.byte(k, off) as usize | (self.byte(k, off + 1) as usize) << 8
    }

    fn err(&mut self, m: String) {
        self.r.errors.push(m);
    }

    /// Mark block `k` reached by `who`: false (and an error) when it is
    /// past the disk or was reached already.
    fn reach(&mut self, k: usize, who: &str) -> bool {
        if k == 0 || k >= self.total {
            self.err(format!("{who}: block {k} is past the disk ({} blocks) or 0", self.total));
            return false;
        }
        if let Some(o) = &self.owner[k] {
            let o = o.clone();
            self.err(format!("block {k} reached twice: by {o} and by {who}"));
            return false;
        }
        self.owner[k] = Some(who.to_string());
        true
    }

    fn run(&mut self) {
        if self.img.len() % BLOCK != 0 || self.img.len() < 8 * BLOCK {
            self.err(format!("the image is {} bytes: not a ProDOS volume", self.img.len()));
            return;
        }
        let blocks = self.img.len() / BLOCK;
        let h = 4;
        if self.byte(VOL_KEY, h) >> 4 != 0xF {
            self.err("block 2 holds no volume directory header".into());
            return;
        }
        self.total = self.word(VOL_KEY, h + 0x25);
        if self.total != blocks {
            self.err(format!("the header says {} blocks, the image has {blocks}", self.total));
            if self.total > blocks || self.total < 8 {
                return;
            }
        }
        self.owner = vec![None; self.total];
        for k in [0, 1] {
            self.owner[k] = Some("the boot blocks".into());
        }
        let map = self.word(VOL_KEY, h + 0x23);
        let nmap = self.total.div_ceil(4096);
        for k in map..map + nmap {
            self.reach(k, "the bitmap");
        }
        self.dir(VOL_KEY, "/", None);
        if map + nmap > self.total {
            return;
        }
        for k in 0..self.total {
            let free = self.byte(map + k / 4096, (k % 4096) / 8) & (0x80 >> (k % 8)) != 0;
            match (&self.owner[k], free) {
                (Some(o), true) => {
                    let o = o.clone();
                    self.err(format!("block {k} is reached (by {o}) but marked free"));
                }
                (None, false) => self.r.leaks.push(k),
                _ => {}
            }
        }
    }

    /// A directory whose key block is `key`, at Python-ish path `path`;
    /// `parent`: (its entry's block, entry number, its entry's eof and
    /// blocks used) for a folder. Its chain's length.
    fn dir(&mut self, key: usize, path: &str, parent: Option<(usize, usize)>) -> usize {
        let mut blk = key;
        let mut prev = 0;
        let mut chain = Vec::new();
        let mut active = 0usize;
        let mut names: Vec<(String, u8, usize)> = Vec::new(); // (ProDOS name, storage, key)
        let mut subdirs = Vec::new();
        let mut map_entry = None;
        while blk != 0 {
            if chain.len() >= MAX_DIR_BLOCKS {
                self.err(format!("{path}: its chain runs past {MAX_DIR_BLOCKS} blocks"));
                break;
            }
            if !self.reach(blk, &format!("folder {path}")) {
                break;
            }
            if self.word(blk, 0) != prev {
                self.err(format!("{path}: block {blk}'s prev link is {}, not {prev}", self.word(blk, 0)));
            }
            chain.push(blk);
            for slot in 0..PER_BLOCK {
                let off = 4 + slot * ENTRY_LEN;
                if blk == key && slot == 0 {
                    continue;
                }
                let st = self.byte(blk, off) >> 4;
                if st == 0 {
                    continue;
                }
                active += 1;
                let len = (self.byte(blk, off) & 15) as usize;
                let name: String = (0..len).map(|i| self.byte(blk, off + 1 + i) as char).collect();
                let ekey = self.word(blk, off + 0x11);
                let used = self.word(blk, off + 0x13);
                let eof = self.word(blk, off + 0x15) | (self.byte(blk, off + 0x17) as usize) << 16;
                let who = format!("{}{name}", if path == "/" { "/".to_string() } else { format!("{path}/") });
                names.push((name.clone(), st, ekey));
                if name == INDEX_NAME && matches!(st, 1..=3) {
                    map_entry = Some(Entry { name: name.clone(), storage: st, file_type: self.byte(blk, off + 0x10), key: ekey, blocks_used: used, eof });
                }
                match st {
                    1..=3 => self.file(&who, st, ekey, used, eof),
                    5 => self.extended(&who, ekey, used),
                    0xD => subdirs.push((who, ekey, used, eof, blk, slot + 1)),
                    _ => self.err(format!("{who}: storage type {st:X} isn't a file's or a folder's")),
                }
            }
            prev = blk;
            blk = self.word(blk, 2);
        }
        // The header.
        let hst = self.byte(key, 4) >> 4;
        let want = if parent.is_none() { 0xF } else { 0xE };
        if hst != want {
            self.err(format!("{path}: its header's storage type is {hst:X}, not {want:X}"));
        }
        if self.byte(key, 4 + 0x1F) as usize != ENTRY_LEN {
            self.err(format!("{path}: its header's entry length is {}, not {ENTRY_LEN}", self.byte(key, 4 + 0x1F)));
        }
        if self.byte(key, 4 + 0x20) as usize != PER_BLOCK {
            self.err(format!("{path}: its header's entries per block is {}, not {PER_BLOCK}", self.byte(key, 4 + 0x20)));
        }
        let count = self.word(key, 4 + 0x21);
        if count < active {
            self.err(format!("{path}: file_count {count} is below its {active} entries"));
        } else if count > active {
            self.r.tolerated.push(format!("{path}: file_count {count} is above its {active} entries"));
        }
        if let Some((pb, pe)) = parent {
            if self.word(key, 4 + 0x23) != pb || self.byte(key, 4 + 0x25) as usize != pe || self.byte(key, 4 + 0x26) as usize != ENTRY_LEN {
                self.err(format!("{path}: its header's parent is block {} entry {}, not block {pb} entry {pe}", self.word(key, 4 + 0x23), self.byte(key, 4 + 0x25)));
            }
        } else if chain.len() != VOL_BLOCKS {
            self.err(format!("the volume directory is {} blocks, not {VOL_BLOCKS}", chain.len()));
        }
        // Its name map.
        if let Some(e) = map_entry {
            self.names(path, &e, &names);
        }
        for (who, k, used, eof, eb, en) in subdirs {
            let n = self.dir(k, &who, Some((eb, en)));
            // The entry's eof and blocks used are one write, after the
            // chain's link (#5.5): both one block behind is a cut there.
            if used + 1 == n && eof + BLOCK == n * BLOCK {
                self.r.tolerated.push(format!("{who}: eof {eof} and blocks used {used} are one block behind its chain of {n}"));
            } else if used != n || eof != n * BLOCK {
                self.err(format!("{who}: eof {eof} and blocks used {used}, but its chain is {n} blocks"));
            }
        }
        chain.len()
    }

    /// A pointer list of an index block (256 pointers, lo then hi).
    fn ptrs(&self, k: usize) -> Vec<usize> {
        (0..256).map(|i| self.byte(k, i) as usize | (self.byte(k, 256 + i) as usize) << 8).collect()
    }

    fn file(&mut self, who: &str, st: u8, key: usize, used: usize, eof: usize) {
        let cap = match st { 1 => BLOCK, 2 => 256 * BLOCK, _ => 128 * 256 * BLOCK };
        if eof > cap {
            self.err(format!("{who}: eof {eof} is past what storage type {st} holds ({cap})"));
        }
        let mut n = 0;
        if !self.reach(key, who) {
            return;
        }
        n += 1;
        match st {
            2 => {
                for p in self.ptrs(key) {
                    if p != 0 && self.reach(p, who) { n += 1; }
                }
            }
            3 => {
                for (j, ix) in self.ptrs(key).into_iter().enumerate() {
                    if ix == 0 { continue; }
                    if j >= 128 {
                        self.err(format!("{who}: its master block points past 128 index blocks"));
                        continue;
                    }
                    if !self.reach(ix, who) { continue; }
                    n += 1;
                    for p in self.ptrs(ix) {
                        if p != 0 && self.reach(p, who) { n += 1; }
                    }
                }
            }
            _ => {}
        }
        if n != used {
            self.err(format!("{who}: blocks used {used}, but it reaches {n}"));
        }
    }

    /// A GS/OS extended file: its key block holds the data and resource
    /// forks' mini-entries (storage type, key, blocks used, eof).
    fn extended(&mut self, who: &str, key: usize, used: usize) {
        if !self.reach(key, who) {
            return;
        }
        let mut n = 1;
        for (fork, off) in [("data", 0usize), ("resource", 0x100)] {
            let st = self.byte(key, off);
            let fk = self.word(key, off + 1);
            let fu = self.word(key, off + 3);
            let feof = self.word(key, off + 5) | (self.byte(key, off + 7) as usize) << 16;
            if st == 0 { continue; }
            let before = self.r.errors.len();
            self.file(&format!("{who} ({fork} fork)"), st, fk, fu, feof);
            if self.r.errors.len() == before { n += fu; }
        }
        if n != used {
            self.err(format!("{who}: blocks used {used}, its forks and key {n}"));
        }
    }

    fn names(&mut self, path: &str, e: &Entry, entries: &[(String, u8, usize)]) {
        let text = Volume::new(self.img).read(e);
        let Some(rest) = text.strip_prefix(format!("{INDEX_HEAD}\r").as_bytes()) else {
            return; // another version, or none: read by the default spelling
        };
        let mut pys: Vec<String> = Vec::new();
        let mut pds: Vec<String> = Vec::new();
        for line in rest.split(|&b| b == b'\r').filter(|l| !l.is_empty()) {
            let line = String::from_utf8_lossy(line);
            let Some((py, pd)) = line.split_once(' ') else {
                self.err(format!("{path}: name map line {line:?} has no space"));
                continue;
            };
            if pys.iter().any(|p| p == py) {
                self.err(format!("{path}: the name map lists {py} twice"));
            }
            if pds.iter().any(|p| p == pd) {
                self.err(format!("{path}: the name map lists {pd} twice"));
            }
            if !entries.iter().any(|(n, ..)| n == pd) {
                self.err(format!("{path}: the name map's {py} {pd} names no entry"));
            }
            pys.push(py.into());
            pds.push(pd.into());
        }
        for (n, ..) in entries {
            if n != INDEX_NAME && !pds.contains(n) {
                self.r.tolerated.push(format!("{path}: {n} isn't in its name map"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// A library's card (deck, lead #L2): a root folder that is a package
    /// (INIT.PY) holding CARD.txt; its path as open() takes it, and its
    /// text with the disk's CRs as LFs.
    #[test]
    fn cards_finds_a_packages_card() {
        let img = crate::deck::image().unwrap();
        let want = crate::deck::FILES.iter().find(|f| f.0 == "CARD.txt").unwrap().1;
        let card = |pkg: &str| crate::deck::NET_FILES.iter().find(|p| p.0 == pkg).unwrap().1.iter().find(|f| f.0 == "CARD.txt").unwrap().1.to_string();
        // deck's, socket's (for socket and ssl), json's, http's
        assert_eq!(super::cards(&img), vec![("/DECK/deck/CARD.txt".to_string(), want.to_string()), ("/DECK/socket/CARD.txt".to_string(), card("socket")),
            ("/DECK/json/CARD.txt".to_string(), card("json")), ("/DECK/http/CARD.txt".to_string(), card("http"))]);
        let f = |n: &str, s: &str| Node::File(n.into(), s.as_bytes().to_vec());
        // a folder that isn't a package, and a package with no card: none
        let plain = build(&[Node::Dir("notes".into(), vec![f("CARD.txt", "x\n")]), Node::Dir("pkg".into(), vec![f("__init__.py", "")])], "W", BLOCKS_140K).unwrap();
        assert!(super::cards(&plain).is_empty());
        assert!(super::cards(&[0u8; 1024]).is_empty(), "not ProDOS");
    }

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

    // ---- T7b U7a: check(), the fsck every write pin runs ------------------

    /// A disk with a bit of everything: a nested folder, a seedling, a
    /// sapling, a tree file (an 800K disk), and a folder of two blocks.
    fn rich() -> Vec<u8> {
        let big: Vec<u8> = (0..140_000).map(|i| (i * 7) as u8).collect();
        let mid: Vec<u8> = (0..3000).map(|i| i as u8).collect();
        let many: Vec<Node> = (0..20).map(|i| f(&format!("m{i}.py"), "x")).collect();
        let nodes = vec![
            f("a.py", "a"), Node::File("big.dat".into(), big), Node::File("mid.txt".into(), mid),
            Node::Dir("pkg".into(), vec![f("__init__.py", "i"), Node::Dir("deep".into(), vec![f("x.py", "x")])]),
            Node::Dir("many".into(), many),
        ];
        build(&nodes, "RICH", BLOCKS_800K).unwrap()
    }

    fn entry_at(img: &[u8], path: &str) -> (usize, usize) {
        // (block, offset) of the entry `path` names
        let v = Volume::new(img);
        let parts: Vec<&str> = path.rsplitn(2, '/').collect();
        let (dir, name) = if parts.len() == 2 { (v.lookup(parts[1]).unwrap().key, parts[0]) } else { (VOL_KEY, parts[0]) };
        let want = v.lookup(path).unwrap().name;
        let mut blk = dir;
        loop {
            for slot in 0..PER_BLOCK {
                let off = 4 + slot * ENTRY_LEN;
                let e = &img[blk * BLOCK + off..];
                if e[0] >> 4 != 0 && e[0] >> 4 < 0xE && &e[1..1 + (e[0] & 15) as usize] == want.as_bytes() {
                    return (blk, off);
                }
            }
            blk = img[blk * BLOCK + 2] as usize | (img[blk * BLOCK + 3] as usize) << 8;
            assert!(blk != 0, "{name}: no entry");
        }
    }

    fn set_free(img: &mut [u8], k: usize, free: bool) {
        let at = 6 * BLOCK + k / 8;
        if free { img[at] |= 0x80 >> (k % 8) } else { img[at] &= !(0x80 >> (k % 8)) }
    }

    fn errs(img: &[u8]) -> Vec<String> {
        check(img).errors
    }

    fn has(img: &[u8], what: &str) {
        let e = errs(img);
        assert!(e.iter().any(|x| x.contains(what)), "want an error with {what:?}, got {e:?}");
    }

    #[test]
    fn check_passes_what_build_makes() {
        for img in [rich(), build(&[f("a.py", "a")], "ONE", BLOCKS_140K).unwrap()] {
            let r = check(&img);
            assert_eq!((r.errors.clone(), r.leaks.clone()), (vec![], vec![]), "{r:?}");
        }
    }

    #[test]
    fn check_finds_a_reached_block_marked_free() {
        let mut img = rich();
        let k = Volume::new(&img).lookup("mid.txt").unwrap().key;
        let d0 = img[k * BLOCK] as usize | (img[k * BLOCK + 256] as usize) << 8;
        set_free(&mut img, d0, true);
        has(&img, &format!("block {d0}"));
        has(&img, "free");
    }

    #[test]
    fn check_counts_a_leak_without_an_error() {
        let mut img = rich();
        let free = (0..BLOCKS_800K).rev().find(|&k| img[6 * BLOCK + k / 8] & (0x80 >> (k % 8)) != 0).unwrap();
        set_free(&mut img, free, false);
        let r = check(&img);
        assert!(r.errors.is_empty(), "{r:?}");
        assert_eq!(r.leaks, vec![free]);
    }

    #[test]
    fn check_finds_a_block_reached_twice() {
        let mut img = rich();
        let ka = Volume::new(&img).lookup("a.py").unwrap().key;
        let (b, off) = entry_at(&img, "pkg/__init__.py");
        img[b * BLOCK + off + 0x11..b * BLOCK + off + 0x13].copy_from_slice(&(ka as u16).to_le_bytes());
        has(&img, "twice");
    }

    #[test]
    fn check_finds_a_pointer_past_the_disk_without_panicking() {
        let mut img = rich();
        let k = Volume::new(&img).lookup("mid.txt").unwrap().key;
        img[k * BLOCK + 1] = 0x88; // index entry 1: block $1388 = 5000
        img[k * BLOCK + 257] = 0x13;
        has(&img, "past the disk");
        let (b, off) = entry_at(&img, "a.py");
        img[b * BLOCK + off + 0x11..b * BLOCK + off + 0x13].copy_from_slice(&60000u16.to_le_bytes());
        has(&img, "past the disk");
        // garbage: errors, never a panic
        let junk: Vec<u8> = (0..BLOCKS_140K * BLOCK).map(|i| (i * 131 + i / 512) as u8).collect();
        assert!(!errs(&junk).is_empty());
    }

    #[test]
    fn check_finds_blocks_used_and_eof_that_disagree() {
        let mut img = rich();
        let (b, off) = entry_at(&img, "mid.txt");
        img[b * BLOCK + off + 0x13] = 1;
        has(&img, "blocks used");
        let mut img = rich();
        let (b, off) = entry_at(&img, "a.py");
        img[b * BLOCK + off + 0x15..b * BLOCK + off + 0x18].copy_from_slice(&[0x58, 0x02, 0]); // 600 in a seedling
        has(&img, "eof");
    }

    #[test]
    fn check_holds_file_count_at_or_above_the_entries() {
        let mut img = rich();
        let h = VOL_KEY * BLOCK + 4;
        let n = img[h + 0x21] as usize | (img[h + 0x22] as usize) << 8;
        img[h + 0x21..h + 0x23].copy_from_slice(&((n + 1) as u16).to_le_bytes());
        let r = check(&img);
        assert!(r.errors.is_empty() && r.tolerated.iter().any(|t| t.contains("file_count")), "{r:?}");
        img[h + 0x21..h + 0x23].copy_from_slice(&((n - 1) as u16).to_le_bytes());
        has(&img, "file_count");
    }

    /// U12 (the audit's INFO): a pointer past the image is an error from
    /// try_entries and try_read, and never a panic from any reader.
    #[test]
    fn a_pointer_past_the_image_is_an_error_not_a_panic() {
        let img = rich();
        let total = img.len() / BLOCK;
        let e = Volume::new(&img).lookup("many").unwrap();
        // a file's key past the end
        let bad = Entry { key: total + 5, storage: 1, eof: 10, ..e.clone() };
        let v = Volume::new(&img);
        assert!(v.try_read(&bad).is_err());
        assert!(v.read(&bad).is_empty() || v.read(&bad).len() <= 10);
        // an index entry past the end
        let mut img2 = img.clone();
        let f = Volume::new(&img2).entries(VOL_KEY).into_iter().find(|e| e.storage == 2).expect("a sapling");
        img2[f.key * BLOCK + 256] = 0xFF; // its first pointer's high byte
        let v = Volume::new(&img2);
        assert!(v.try_read(&f).is_err());
        let _ = v.read(&f);
        // a directory chain past the end
        let mut img3 = img.clone();
        img3[VOL_KEY * BLOCK + 3] = 0xFF;
        let v = Volume::new(&img3);
        assert!(v.try_entries(VOL_KEY).is_err());
        let _ = v.entries(VOL_KEY);
        let _ = v.lookup("many/x.py");
        let _ = v.free_blocks();
        let _ = check(&img3);
    }

    #[test]
    fn check_finds_broken_directory_links_and_headers() {
        let mut img = rich();
        let key = Volume::new(&img).lookup("many").unwrap().key;
        let second = img[key * BLOCK + 2] as usize | (img[key * BLOCK + 3] as usize) << 8;
        assert!(second != 0, "many takes two blocks");
        img[second * BLOCK] ^= 0x01; // its prev link
        has(&img, "link");
        let mut img = rich();
        img[VOL_KEY * BLOCK + 4 + 0x1F] = 0x28;
        has(&img, "entry length");
        let mut img = rich();
        let key = Volume::new(&img).lookup("pkg").unwrap().key;
        img[key * BLOCK + 4 + 0x25] ^= 0x03; // the parent entry's number
        has(&img, "parent");
    }

    #[test]
    fn check_tolerates_a_folder_link_ahead_of_its_eof_only() {
        // #5.5: link first, then the parent's eof. A chain one block past
        // its entry's eof is tolerated; an eof past its chain is not.
        let mut img = rich();
        let (b, off) = entry_at(&img, "many");
        let e = b * BLOCK + off;
        img[e + 0x15..e + 0x18].copy_from_slice(&[0x00, 0x02, 0]); // 512: one block of two
        img[e + 0x13] = 1;
        let r = check(&img);
        assert!(r.errors.is_empty() && r.tolerated.iter().any(|t| t.contains("eof")), "{r:?}");
        img[e + 0x15..e + 0x18].copy_from_slice(&[0x00, 0x06, 0]); // 1536: three
        img[e + 0x13] = 3;
        has(&img, "eof");
    }

    /// The root's name map replaced by `text` (it must fit its block).
    fn set_map(img: &mut [u8], text: &str) {
        let (b, off) = (1..PER_BLOCK).map(|slot| (VOL_KEY, 4 + slot * ENTRY_LEN))
            .find(|&(b, o)| &img[b * BLOCK + o + 1..b * BLOCK + o + 8] == b"PYNAMES").unwrap();
        let e = b * BLOCK + off;
        let key = img[e + 0x11] as usize | (img[e + 0x12] as usize) << 8;
        img[key * BLOCK..key * BLOCK + BLOCK].fill(0);
        img[key * BLOCK..key * BLOCK + text.len()].copy_from_slice(text.as_bytes());
        img[e + 0x15..e + 0x17].copy_from_slice(&(text.len() as u16).to_le_bytes());
    }

    #[test]
    fn check_holds_pynames_to_the_directory() {
        // A line naming no entry, a ProDOS name twice, a Python name twice;
        // an entry the map doesn't list is tolerated (a cut between create
        // and its line, #2.4).
        let base = build(&[f("a.py", "a"), f("b.py", "b")], "NM", BLOCKS_140K).unwrap();
        let with = |text: &str| { let mut img = base.clone(); set_map(&mut img, text); img };
        let head = format!("{INDEX_HEAD}\r");
        assert!(errs(&with(&format!("{head}a.py A.PY\rb.py B.PY\r"))).is_empty());
        has(&with(&format!("{head}a.py A.PY\rb.py B.PY\rc.py C.PY\r")), "no entry");
        has(&with(&format!("{head}a.py A.PY\rb.py B.PY\rc.py A.PY\r")), "A.PY twice");
        has(&with(&format!("{head}a.py A.PY\rb.py B.PY\ra.py B.PY\r")), "a.py twice");
        let r = check(&with(&format!("{head}a.py A.PY\r")));
        assert!(r.errors.is_empty() && r.tolerated.iter().any(|t| t.contains("B.PY")), "{r:?}");
    }

    #[test]
    fn prodos_dates_follow_technical_note_28() {
        // 2026-10-16 12:34:56 UTC: year 26, month 10, day 16; 12:34.
        let d = (26u16 << 9 | 10 << 5 | 16).to_le_bytes();
        assert_eq!(prodos_stamp(1_792_154_096), [d[0], d[1], 34, 12]);
        let d = (99u16 << 9 | 12 << 5 | 31).to_le_bytes();
        assert_eq!(prodos_stamp(946_684_740), [d[0], d[1], 59, 23], "1999 is 99");
        let d = (0u16 << 9 | 2 << 5 | 29).to_le_bytes();
        assert_eq!(prodos_stamp(951_786_120), [d[0], d[1], 2, 1], "2000-02-29 is year 0");
        assert_eq!(prodos_stamp(2_208_988_800), [0; 4], "2040: past what ProDOS holds");
        assert_eq!(prodos_stamp(-1_000_000_000), [0; 4], "1938: before it");
    }

    #[test]
    fn build_at_dates_the_volume_and_every_entry() {
        let st = prodos_stamp(1_792_154_096);
        let img = build_at(&[f("a.py", "a"), Node::Dir("p".into(), vec![f("b.py", "b")])], "D", BLOCKS_140K, st).unwrap();
        assert_eq!(&img[VOL_KEY * BLOCK + 4 + 0x18..VOL_KEY * BLOCK + 4 + 0x1C], &st);
        let (b, off) = entry_at(&img, "p/b.py");
        assert_eq!(&img[b * BLOCK + off + 0x18..b * BLOCK + off + 0x1C], &st, "created");
        assert_eq!(&img[b * BLOCK + off + 0x21..b * BLOCK + off + 0x25], &st, "modified");
        assert!(check(&img).ok());
        assert_eq!(&build(&[f("a.py", "a")], "D", BLOCKS_140K).unwrap()[VOL_KEY * BLOCK + 4 + 0x18..VOL_KEY * BLOCK + 4 + 0x1C], &[0; 4]);
    }

    #[test]
    fn a_catalog_names_a_volumes_files_as_python_sees_them() {
        // Maddy's agent couldn't find the BOIDS.py a previous session saved:
        // the host now shows each drive's root, in the names open() and
        // import take, folders with a slash, PYNAMES left out.
        let f = |n: &str, s: &str| Node::File(n.into(), s.as_bytes().to_vec());
        let nodes = vec![f("BOIDS.py", "x = 1\n"), f("notes.txt", "hi\n"), Node::Dir("pkg".into(), vec![f("m.py", "y = 2\n")])];
        let img = build_at(&nodes, "WORK", BLOCKS_140K, [0; 4]).unwrap();
        assert_eq!(catalog(&img).as_deref(), Some("/WORK: BOIDS.py, notes.txt, pkg/"));
        let empty = blank_at("BLANK", BLOCKS_800K, [0; 4]).unwrap();
        assert_eq!(catalog(&empty).as_deref(), Some("/BLANK: (empty)"));
        assert_eq!(catalog(&vec![0u8; BLOCKS_140K * BLOCK]), None, "not ProDOS");
    }
}
