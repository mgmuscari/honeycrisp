//! The seek demo's hard disk: Apple's 40SC (82,020 blocks, volumes HD1
//! and HD2), each volume holding three small files at its start, middle
//! and end, a cylinder apart (gap files between them, never read), so
//! that reading them in turn moves the ProDrive's heads between one
//! cylinder and the full stroke. (Small, because Threadsnake's open()
//! reads a whole file: a 40 KB one takes it about 100 frames, 2 KB 11.) HD1 also holds the program
//! (seekdemo.py) and its plan (seekplan.py: each file's path and the
//! cylinder it starts on, from the drive's own geometry).
//!
//! Shared by the builder (main.rs) and tests/scsi_demo.rs.

use honeycrisp::prodos::{build, Node, Volume};
use honeycrisp::scsi::apm;
use honeycrisp::scsi::mech::Geometry;

pub const PROGRAM: &str = include_str!("seekdemo.py");
/// Apple's 40SC (apm::PRESETS).
pub const BLOCKS: u32 = 82_020;
/// A spot file: 4 data blocks and its index.
pub const FILE_BYTES: usize = 2 * 1024;
pub const SPOTS: [&str; 3] = ["start", "mid", "end"];
pub const PER_SPOT: usize = 3;
/// A gap between a spot's files: 100 data blocks and its index, so with
/// the file about one cylinder (105 blocks in the outer zone, 84 in the
/// inner).
const GAP_BYTES: usize = 100 * 512;
/// A spot's blocks: its files and the gaps between.
const SPOT_BLOCKS: usize = PER_SPOT * (FILE_BYTES / 512 + 1) + (PER_SPOT - 1) * (GAP_BYTES / 512 + 1);
/// Room left after the end spot (the bitmap, rounding).
const TAIL: usize = 8;

fn file(name: &str, bytes: Vec<u8>) -> Node {
    Node::File(name.into(), bytes)
}

/// A spot's files, a gap between each two: distinct bytes, so nothing
/// reads as a cached copy of another.
fn spot(name: &str, vol: u8) -> Vec<Node> {
    let mut out = Vec::new();
    for i in 0..PER_SPOT {
        if i > 0 { out.push(file(&format!("{name}gap{i}.bin"), vec![0; GAP_BYTES])); }
        out.push(file(&format!("{name}{i}.bin"), vec![vol << 4 | i as u8; FILE_BYTES]));
    }
    out
}

/// A tree file's blocks for `n` data blocks: its master index, an index
/// per 256, the data.
fn tree_blocks(n: usize) -> usize {
    1 + n.div_ceil(256) + n
}

/// A filler of about `blocks` blocks in all (zero if there's no room).
fn filler(name: &str, blocks: usize) -> Option<Node> {
    let mut n = blocks.saturating_sub(2);
    while n > 0 && tree_blocks(n) > blocks { n -= 1; }
    (n > 256).then(|| file(name, vec![0; n * 512]))
}

/// One volume of `size` blocks: `head` (the program, on HD1) first, then
/// the start spot, a filler to the middle, the middle spot, a filler to
/// the end, the end spot.
fn volume(name: &str, vol: u8, size: usize, head: &[Node]) -> Result<Vec<u8>, String> {
    // The used blocks once `nodes` are in, measured from a build.
    let used = |nodes: &[Node]| -> Result<usize, String> {
        let img = build(nodes, name, size)?;
        let v = Volume::new(&img);
        Ok(v.entries(2).iter().map(|e| e.key + e.blocks_used).max().unwrap_or(0))
    };
    let mut nodes: Vec<Node> = head.to_vec();
    nodes.extend(spot(SPOTS[0], vol));
    let at = used(&nodes)?;
    let mid = size / 2 - SPOT_BLOCKS / 2;
    nodes.extend(filler("filler1.bin", mid - at));
    nodes.extend(spot(SPOTS[1], vol));
    let at = used(&nodes)?;
    let end = size - TAIL - SPOT_BLOCKS;
    nodes.extend(filler("filler2.bin", end - at));
    nodes.extend(spot(SPOTS[2], vol));
    build(&nodes, name, size)
}

/// Each spot file's Python path and the cylinder its data starts on.
pub fn plan(img: &[u8]) -> Vec<(String, u32)> {
    let geo = Geometry::for_blocks(BLOCKS);
    let mut out = Vec::new();
    let parts = apm::partitions(img).into_iter().filter(|p| apm::rom_takes_as_prodos(&p.kind));
    for (k, p) in parts.enumerate() {
        let (start, size) = (p.start, p.size);
        let vol = &img[start as usize * 512..(start + size) as usize * 512];
        let v = Volume::new(vol);
        let prefix = if k == 0 { String::new() } else { format!("/HD{}", k + 1) };
        for s in SPOTS {
            for i in 0..PER_SPOT {
                let pname = format!("{s}{i}.bin");
                // ProDOS names are upper case; '.' kept.
                let e = v.entries(2).into_iter().find(|e| e.name.eq_ignore_ascii_case(&pname)).expect("a spot file");
                out.push((format!("{prefix}/{pname}"), geo.locate(start + e.key as u32).cyl));
            }
        }
    }
    out
}

fn plan_py(plan: &[(String, u32)]) -> String {
    let mut s = String::from("# Made by examples/scsi_demo (the host builder): each file and the cylinder\n# its data starts on.\nFILES = [\n");
    for (p, c) in plan {
        // Fixed width: the same bytes whatever the numbers, so the layout
        // doesn't move when they're filled in.
        s.push_str(&format!("    ('{p}', {c:4}),\n"));
    }
    s.push_str("]\n");
    s
}

/// The demo's .hda.
pub fn image() -> Result<Vec<u8>, String> {
    let sizes = apm::blank_layout(BLOCKS);
    let make = |plan: &[(String, u32)]| -> Result<Vec<u8>, String> {
        let head = [file("seekdemo.py", PROGRAM.as_bytes().to_vec()), file("seekplan.py", plan_py(plan).into_bytes())];
        let hd1 = volume("HD1", 1, sizes[0].1 as usize, &head)?;
        let hd2 = volume("HD2", 2, sizes[1].1 as usize, &[])?;
        apm::from_volumes(&[hd1, hd2])
    };
    // Twice: the plan names the cylinders of a layout that holds the plan.
    let blank: Vec<(String, u32)> = (0..2 * SPOTS.len() * PER_SPOT)
        .map(|i| (format!("{}/{}{}.bin", if i < SPOTS.len() * PER_SPOT { "" } else { "/HD2" }, SPOTS[i / PER_SPOT % SPOTS.len()], i % PER_SPOT), 0))
        .collect();
    let first = make(&blank)?;
    let p = plan(&first);
    let img = make(&p)?;
    if plan(&img) != p {
        return Err("the plan moved the files".into());
    }
    Ok(img)
}
