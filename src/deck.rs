//! deck, the cyberdeck UI library (docs/design/deck-library.md), built
//! into the app: libs/deck's files, embedded, become an 800K ProDOS
//! volume DECK holding the package folder `deck`. The launcher's "Deck
//! library" puts it in 3.5" drive 2, where Threadsnake's `import deck`
//! finds it (its volume joins sys.path as '/DECK'; slot 6 drive 2 isn't
//! read: docs/threadsnake-disks.md). An 800K disk, not a 140K one: the
//! 3.5" drive reads it faster (`import deck` 2,585 frames, against
//! 3,447 from a 5.25" disk; mailbox #12 (deck-impl)). The disk carries
//! the sources stripped (`strip`): import time follows their size.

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

/// The network packages beside it (design honeycrisp-modem U7; mailbox
/// #3, modem-reviewer: Threadsnake reads 3.5" drive 2 only, so one disk):
/// socket (with the card for both) and ssl.
pub const NET_FILES: &[(&str, &[(&str, &str)])] = &[
    ("socket", &[
        ("CARD.txt", include_str!("../libs/socket/CARD.txt")),
        ("__init__.py", include_str!("../libs/socket/__init__.py")),
    ]),
    ("ssl", &[
        ("__init__.py", include_str!("../libs/ssl/__init__.py")),
    ]),
    // fetch mode's libraries (U9): json, and http over https:// dials.
    ("json", &[
        ("CARD.txt", include_str!("../libs/json/CARD.txt")),
        ("__init__.py", include_str!("../libs/json/__init__.py")),
    ]),
    ("http", &[
        ("CARD.txt", include_str!("../libs/http/CARD.txt")),
        ("__init__.py", include_str!("../libs/http/__init__.py")),
    ]),
];

/// The package folder as the disk carries it: each .py stripped
/// (`strip`), CARD.txt as it is.
pub fn nodes() -> Vec<Node> {
    let folder = |files: &[(&str, &str)]| files.iter().map(|(n, s)| {
        let text = if n.ends_with(".py") { strip(s) } else { s.to_string() };
        Node::File(n.to_string(), text.into_bytes())
    }).collect();
    let mut out = vec![Node::Dir("deck".into(), folder(FILES))];
    out.extend(NET_FILES.iter().map(|(dir, files)| Node::Dir(dir.to_string(), folder(files))));
    out
}

/// deck's disk: an 800K ProDOS image, volume DECK, folder deck, the
/// sources stripped.
pub fn image() -> Result<Vec<u8>, String> {
    build(&nodes(), "DECK", BLOCKS_800K)
}

/// A Python source as the disk carries it, read faster (import time is
/// ~78% the disk's ~1.2 KB a second and ~20% lexing; mailbox #26
/// (deck-impl)): comments and blank lines go, each docstring of a def,
/// a class or the module is cut to its first line (all help() shows),
/// indentation becomes a space a level, and a bracket's or a
/// backslash's continuation lines lose theirs. Other string literals and
/// every line's code are kept as they are; the repo keeps the commented
/// source.
pub fn strip(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let n = c.len();
    // Logical lines: (indent, text, and if the line is one triple-quoted
    // string: its quote and body).
    let mut lines: Vec<(usize, String, Option<(String, String)>)> = Vec::new();
    let (mut i, mut depth) = (0usize, 0usize);
    let mut cur = String::new();
    let mut indent = 0;
    let mut lone: Option<(String, String)> = None;
    let mut tokens = 0;
    let mut at_start = true;
    while i < n {
        if at_start {
            let mut k = 0;
            while i < n && (c[i] == ' ' || c[i] == '\t') {
                k += if c[i] == '\t' { 8 - k % 8 } else { 1 };
                i += 1;
            }
            if i >= n { break; }
            if c[i] == '\n' { i += 1; continue; }
            if c[i] == '#' {
                while i < n && c[i] != '\n' { i += 1; }
                continue;
            }
            indent = k;
            at_start = false;
        }
        let ch = c[i];
        if ch == '#' {
            while i < n && c[i] != '\n' { i += 1; }
            continue;
        }
        if ch == '\'' || ch == '"' {
            let triple = i + 2 < n && c[i + 1] == ch && c[i + 2] == ch;
            let q = if triple { 3 } else { 1 };
            let start = i;
            i += q;
            while i < n {
                if c[i] == '\\' { i += 2; continue; }
                if c[i] == ch && (!triple || (i + 2 < n && c[i + 1] == ch && c[i + 2] == ch)) {
                    i += q;
                    break;
                }
                if !triple && c[i] == '\n' { break; }
                i += 1;
            }
            let i2 = i.min(n);
            let lit: String = c[start..i2].iter().collect();
            tokens += 1;
            lone = if tokens == 1 && cur.trim().is_empty() && triple && i2 - start >= 6 {
                let body: String = c[start + 3..i2 - 3].iter().collect();
                Some((ch.to_string().repeat(3), body))
            } else {
                None
            };
            cur.push_str(&lit);
            continue;
        }
        if ch == '\\' && i + 1 < n && c[i + 1] == '\n' {
            cur.push_str("\\\n");
            i += 2;
            while i < n && (c[i] == ' ' || c[i] == '\t') { i += 1; }
            continue;
        }
        if ch == '\n' {
            if depth > 0 {
                cur.push('\n');
                i += 1;
                while i < n && (c[i] == ' ' || c[i] == '\t') { i += 1; }
                continue;
            }
            let text = cur.trim_end().to_string();
            if !text.is_empty() { lines.push((indent, text, lone.take())); }
            cur.clear();
            lone = None;
            tokens = 0;
            at_start = true;
            i += 1;
            continue;
        }
        if "([{".contains(ch) { depth += 1; }
        if ")]}".contains(ch) { depth = depth.saturating_sub(1); }
        if !ch.is_whitespace() {
            tokens += 1;
            lone = None;
        }
        cur.push(ch);
        i += 1;
    }
    let text = cur.trim_end().to_string();
    if !text.is_empty() { lines.push((indent, text, lone.take())); }

    let mut out = String::new();
    let mut stack = vec![0usize];
    // the module's first statement may be its docstring
    let mut after_header = true;
    for (ind, text, lone) in lines {
        while *stack.last().unwrap() > ind { stack.pop(); }
        if *stack.last().unwrap() < ind { stack.push(ind); }
        let level = stack.len() - 1;
        let header = {
            let t = text.trim_start();
            (t.starts_with("def ") || t.starts_with("class ")) && t.ends_with(':')
        };
        let line = match lone {
            Some((q, body)) if after_header => {
                let first = body.split('\n').next().unwrap_or("").trim().replace(q.as_str(), "");
                format!("{q}{first}{q}")
            }
            _ => text,
        };
        out.push_str(&" ".repeat(level));
        out.push_str(&line);
        out.push('\n');
        after_header = header;
    }
    out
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

    /// The same for the network packages: libs/socket and libs/ssl, all
    /// of each, and no other package beside them.
    #[test]
    fn net_files_are_libs_socket_and_ssls() {
        for (dir, files) in super::NET_FILES {
            let path = format!("{}/libs/{dir}", env!("CARGO_MANIFEST_DIR"));
            let mut on_disk: Vec<String> = std::fs::read_dir(&path).unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.') && n != "__pycache__")
                .collect();
            on_disk.sort();
            let mut embedded: Vec<String> = files.iter().map(|(n, _)| n.to_string()).collect();
            embedded.sort();
            assert_eq!(embedded, on_disk, "{dir}");
        }
        let mut libs: Vec<String> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/libs")).unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
        libs.sort();
        assert_eq!(libs, ["deck", "http", "json", "socket", "ssl"], "a package in libs/ that the disk doesn't carry");
    }

    /// strip: comments, blank lines and all but a docstring's first line
    /// go; indentation is a space a level; other strings and the code
    /// stay as they are.
    #[test]
    fn strip_keeps_code_and_strings_and_a_docstrings_first_line() {
        let src = r#""""Module doc.

More.
"""
import x  # a comment


def f(a,
      b=2):  # trailing
    """F's first line.

    The rest.
    """
    s = '# not a comment'
    t = """kept
  as is"""
    if a:
        return [1,
                2]
    return 'x\'y'

class K(object):
    '''Kay.'''
    def m(self):
        pass
"#;
        let want = r#""""Module doc."""
import x
def f(a,
b=2):
 """F's first line."""
 s = '# not a comment'
 t = """kept
  as is"""
 if a:
  return [1,
2]
 return 'x\'y'
class K(object):
 '''Kay.'''
 def m(self):
  pass
"#;
        assert_eq!(super::strip(src), want);
    }

    /// The image is an 800K volume DECK that ProDOS reads, holding
    /// deck/ with each file as `nodes` gives it (the .py stripped).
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
            let want = if n.ends_with(".py") { super::strip(s) } else { s.to_string() };
            assert_eq!(got, want.as_bytes(), "deck/{n}");
        }
    }
}
