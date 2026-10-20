//! The agent's file tools (do "read", "write", "edit"; Maddy's minesweeper
//! run, 2026-10-20: ~35 steps went to keeping a program as a Python list of
//! lines, and six of them died on quoting inside strings).
//!
//! They run as the guest's own file I/O: `open(path).read()` and
//! `open(path, 'w')`, carried out by Threadsnake in execs this module
//! builds. The file's text travels as string literals the host escapes, a
//! part per exec when it is long (as `do "save"` sends a program), so no
//! quoting reaches the model. Every write goes through the ROM's one
//! writer (rom/threadsnake/pdwrite.s): its crash-safe order, its PYNAMES
//! long names, and its own refusals (a write-protected disk is `OSError:
//! [Errno 30]`, a full one `[Errno 28]`, the old file kept). A second,
//! host-side ProDOS writer would be a second truth about the disk.

use super::budget::Budget;
use super::machine::Env;
use super::palimpsest::ran;
use super::{guest_text, Action, ExecResult, GLOBALS, MAX_PAYLOAD, PAUSED};

/// A str literal Threadsnake reads back as exactly the bytes `b`: its
/// escapes \\ \' \n \t \r and \xNN for every other byte outside
/// printable ASCII.
pub fn literal(b: &[u8]) -> String {
    let mut out = String::from("'");
    for &c in b {
        match c {
            b'\\' => out.push_str("\\\\"),
            b'\'' => out.push_str("\\'"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            0x20..=0x7E => out.push(c as char),
            c => out.push_str(&format!("\\x{c:02x}")),
        }
    }
    out.push('\'');
    out
}

/// The bytes of a str's repr (an EVAL's), as Threadsnake writes it: quoted
/// with ' (or " when it holds a ' and no "), escapes \\ \' \" \n \r \t
/// \xNN. None for anything else, such as a repr the driver cut ("...").
pub fn unrepr(r: &[u8]) -> Option<Vec<u8>> {
    let (&q, rest) = r.split_first()?;
    if q != b'\'' && q != b'"' { return None; }
    let (&last, body) = rest.split_last()?;
    if last != q { return None; }
    let mut out = Vec::with_capacity(body.len());
    let mut i = 0;
    while i < body.len() {
        let c = body[i];
        i += 1;
        if c == q { return None; }
        if c != b'\\' { out.push(c); continue; }
        let e = *body.get(i)?;
        i += 1;
        out.push(match e {
            b'\\' | b'\'' | b'"' => e,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'x' => {
                let h = std::str::from_utf8(body.get(i..i + 2)?).ok()?;
                i += 2;
                u8::from_str_radix(h, 16).ok()?
            }
            _ => return None,
        });
    }
    Some(out)
}

/// A file's lines, and whether its last ends with a newline.
fn lines(file: &[u8]) -> (Vec<&[u8]>, bool) {
    if file.is_empty() { return (vec![], false); }
    let mut l: Vec<&[u8]> = file.split(|&c| c == b'\n').collect();
    let nl = file.ends_with(b"\n");
    if nl { l.pop(); }
    (l, nl)
}

/// A line range as the model writes it: "40-80", "40-", "-80" or "40"
/// (1-based, inclusive). None for anything else.
pub fn parse_range(s: &str) -> Option<(usize, Option<usize>)> {
    let s = s.trim();
    let num = |t: &str| t.trim().parse::<usize>().ok().filter(|&n| n > 0);
    match s.split_once('-') {
        Some((a, b)) => {
            let from = if a.trim().is_empty() { 1 } else { num(a)? };
            let to = if b.trim().is_empty() { None } else { Some(num(b)?) };
            if to.is_some_and(|t| t < from) { return None; }
            Some((from, to))
        }
        None => num(s).map(|n| (n, Some(n))),
    }
}

/// `read`'s answer: the lines in the range, numbered, as many as fit in
/// `max` characters; what didn't fit is said, with how to read it.
pub fn numbered(path: &str, file: &[u8], from: usize, to: Option<usize>, max: usize) -> String {
    let (all, _) = lines(file);
    let n = all.len();
    if n == 0 { return format!("read {path}: empty (0 bytes)"); }
    if from > n { return format!("read {path}: it has {n} lines ({} bytes); {from} is past its end", file.len()); }
    let to = to.unwrap_or(n).min(n);
    let width = to.to_string().len();
    let mut body = String::new();
    let mut last = from - 1;
    for (i, l) in all.iter().enumerate().take(to).skip(from - 1) {
        let line = format!("\n{:>width$}| {}", i + 1, guest_text(l));
        if body.len() + line.len() > max && last >= from { break; }
        body.push_str(&line);
        last = i + 1;
    }
    let mut out = format!("read {path}: lines {from}-{last} of {n} ({} bytes):{body}", file.len());
    if last < to {
        out.push_str(&format!("\n(lines {}-{to} not shown: over this step's share; read them with \"{}-{to}\")", last + 1, last + 1));
    }
    out
}

/// One edit: these whole lines, in order, become those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub old: Vec<String>,
    pub new: Vec<String>,
}

/// `edit`'s blocks after the path: "<<<", old lines, "===", new lines,
/// ">>>", one or more; blank lines between blocks are skipped.
pub fn parse_changes(lines: &[String]) -> Result<Vec<Change>, String> {
    const FORM: &str = "edit's input is the path, then \"<<<\", the old lines, \"===\", the new lines, \">>>\"";
    let mut out = vec![];
    let mut it = lines.iter().map(|l| l.as_str());
    while let Some(l) = it.next() {
        if l.trim().is_empty() { continue; }
        if l.trim_end() != "<<<" { return Err(format!("{FORM}; found {l:?} where \"<<<\" starts a block")); }
        let mut old = vec![];
        loop {
            match it.next() {
                Some(l) if l.trim_end() == "===" => break,
                Some(l) if l.trim_end() == ">>>" => return Err(format!("{FORM}: a block has no \"===\"")),
                Some(l) => old.push(l.to_string()),
                None => return Err(format!("{FORM}: a block has no \"===\"")),
            }
        }
        let mut new = vec![];
        loop {
            match it.next() {
                Some(l) if l.trim_end() == ">>>" => break,
                Some(l) => new.push(l.to_string()),
                None => return Err(format!("{FORM}: a block has no \">>>\"")),
            }
        }
        if old.is_empty() { return Err(format!("{FORM}: a block's old lines are empty (to add lines, replace a line next to them)")); }
        out.push(Change { old, new });
    }
    if out.is_empty() { return Err(format!("{FORM}: no block given")); }
    Ok(out)
}

/// The file with each change made in turn: Ok(new file, what each did),
/// or Err(why nothing changed) when one's old lines aren't in the file
/// exactly once.
pub fn apply(file: &[u8], changes: &[Change]) -> Result<(Vec<u8>, Vec<String>), String> {
    let (l, nl) = lines(file);
    let mut cur: Vec<Vec<u8>> = l.into_iter().map(<[u8]>::to_vec).collect();
    let mut said = vec![];
    for (k, c) in changes.iter().enumerate() {
        let which = if changes.len() > 1 { format!("block {}: ", k + 1) } else { String::new() };
        let old: Vec<&[u8]> = c.old.iter().map(|s| s.as_bytes()).collect();
        let at: Vec<usize> = (0..cur.len().saturating_sub(old.len() - 1))
            .filter(|&i| cur[i..i + old.len()].iter().zip(&old).all(|(a, b)| a.as_slice() == *b)).collect();
        match at.as_slice() {
            [i] => {
                let i = *i;
                cur.splice(i..i + old.len(), c.new.iter().map(|s| s.as_bytes().to_vec()));
                let n = c.new.len();
                said.push(format!("{which}lines {}-{} ({} line{}) became {n} line{}", i + 1, i + old.len(), old.len(),
                    if old.len() == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }));
            }
            [] => {
                // Where its first line is, maybe indented otherwise: a hint.
                let first = old[0];
                let trimmed = |b: &[u8]| -> Vec<u8> { b.trim_ascii().to_vec() };
                let same: Vec<usize> = cur.iter().enumerate().filter(|(_, l)| l.as_slice() == first).map(|(i, _)| i + 1).take(5).collect();
                let like: Vec<usize> = cur.iter().enumerate().filter(|(_, l)| trimmed(l) == trimmed(first)).map(|(i, _)| i + 1).take(5).collect();
                let hint = if !same.is_empty() {
                    format!("its first line is at line {}, but the lines after it differ", list(&same))
                } else if !like.is_empty() {
                    format!("its first line is at line {} with other spacing", list(&like))
                } else {
                    "no line of the file is its first line".to_string()
                };
                return Err(format!("{which}the old lines are not in the file ({hint}); read it to see the lines as they are"));
            }
            many => {
                let at: Vec<usize> = many.iter().map(|i| i + 1).collect();
                return Err(format!("{which}the old lines are in the file {} times (at lines {}): give more lines around them, \
so they are found once", at.len(), list(&at)));
            }
        }
    }
    let mut out = cur.join(&b'\n');
    if nl || (file.is_empty() && !out.is_empty()) { out.push(b'\n'); }
    Ok((out, said))
}

fn list(n: &[usize]) -> String {
    n.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
}

/// `write`'s text: its lines, each ending with a newline.
pub fn text_of(lines: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for l in lines { out.extend_from_slice(l.as_bytes()); out.push(b'\n'); }
    out
}

/// How many bytes of source one exec carries.
fn room() -> usize {
    MAX_PAYLOAD - Action::Exec { frame: GLOBALS, source: vec![] }.encode().len()
}

/// How much of a file one exec writes, at most: a 3.5" disk takes
/// ~530 bytes a second here, and a write() inside one call doesn't take
/// the exec's 30 s timeout (measured: one 46 KB write() ran past the
/// 60 s no-answer), so a big file goes a part per exec.
const PART: usize = 1200;

/// The execs that write `text` to `path`: Ok(one exec) when it is small;
/// else Err((the open, a write per part, the close)). The file is
/// committed only at the close (pdwrite.s's copy-on-write), so a failed
/// part leaves the old file as it was.
pub fn write_execs(path: &str, text: &[u8]) -> Result<String, Vec<String>> {
    let p = literal(path.as_bytes());
    let one = format!("_f = open({p}, 'w')\ntry:\n    _f.write({})\nfinally:\n    _f.close()\n    del _f", literal(text));
    if one.len() <= room() && text.len() <= PART { return Ok(one); }
    let mut out = vec![format!("_f = open({p}, 'w')")];
    let mut part: Vec<u8> = vec![];
    let mut size = 0;
    let head = "_f.write(".len() + 3;
    for &c in text {
        let n = literal(&[c]).len() - 2;
        if head + size + n > room() || part.len() == PART {
            out.push(format!("_f.write({})", literal(&part)));
            part.clear();
            size = 0;
        }
        part.push(c);
        size += n;
    }
    if !part.is_empty() { out.push(format!("_f.write({})", literal(&part))); }
    out.push("try:\n    _f.close()\nfinally:\n    del _f".into());
    Err(out)
}

/// Run code the host wrote in the session's globals: Ok(its result), or
/// Err(the error line, or the driver's refusal) for the history. An
/// uncaught error's pause is unwound, as for the agent's own exec.
async fn guest<E: Env>(env: &mut E, eval: bool, code: String, b: &Budget) -> Result<Result<ExecResult, String>, String> {
    let a = if eval { Action::Eval { frame: GLOBALS, source: code.into_bytes() } } else { Action::Exec { frame: GLOBALS, source: code.into_bytes() } };
    match env.propose(a).await? {
        (0, value, data) => {
            let ok = value & PAUSED == 0;
            match ExecResult::decode(&data) {
                Some(r) if ok && r.error.is_empty() => Ok(Ok(r)),
                _ => {
                    let t = ran(env, value, data, eval, b).await?.text;
                    // The traceback is of the host's code: not the model's to read.
                    let t = t.split("\ntraceback").next().unwrap_or("").to_string();
                    Ok(Err(t.strip_prefix("raised ").map(str::to_string).unwrap_or(t)))
                }
            }
        }
        (v, why, _) => Ok(Err(format!("refused by the driver (verdict {v}, reason {why})"))),
    }
}

/// The file at `path`, read by the guest: Ok(Ok(bytes)), or Ok(Err(why))
/// (the guest's error, such as FileNotFoundError). Its text comes back in
/// EVALs of slices, so nothing is printed on the screen.
pub async fn read<E: Env>(env: &mut E, path: &str, b: &Budget) -> Result<Result<Vec<u8>, String>, String> {
    if let Err(e) = guest(env, false, format!("_fr = open({}).read()", literal(path.as_bytes())), b).await? { return Ok(Err(e)); }
    let mut out = Vec::new();
    let got = async {
        let n = match guest(env, true, "len(_fr)".into(), b).await? {
            Ok(r) => match std::str::from_utf8(&r.repr).ok().and_then(|s| s.parse::<usize>().ok()) {
                Some(n) => n,
                None => return Ok(Err(format!("len came back as {:?}", guest_text(&r.repr)))),
            },
            Err(e) => return Ok(Err(e)),
        };
        // A slice's repr must fit one RESULT: text is ~1 byte a byte,
        // anything else up to 4; a cut repr halves the slice and asks again.
        let mut step = 1000;
        while out.len() < n {
            let a = out.len();
            let r = match guest(env, true, format!("_fr[{a}:{}]", a + step), b).await? { Ok(r) => r, Err(e) => return Ok(Err(e)) };
            match unrepr(&r.repr) {
                Some(part) if !part.is_empty() => out.extend(part),
                _ if step > 64 => step /= 2,
                _ => return Ok(Err(format!("a part of it came back unreadable: {:?}", guest_text(&r.repr)))),
            }
        }
        Ok::<_, String>(Ok(()))
    }.await;
    // Forgotten however the read went (its result isn't the read's).
    let _ = guest(env, false, "del _fr".into(), b).await?;
    Ok(got?.map(|()| out))
}

/// Write `text` to `path` through the guest's open(path, 'w'):
/// Ok(Ok(())), or Ok(Err(why nothing was written)).
pub async fn write<E: Env>(env: &mut E, path: &str, text: &[u8], b: &Budget) -> Result<Result<(), String>, String> {
    let execs = match write_execs(path, text) {
        Ok(one) => return guest(env, false, one, b).await.map(|r| r.map(|_| ())),
        Err(parts) => parts,
    };
    let last = execs.len() - 1;
    for (i, code) in execs.into_iter().enumerate() {
        if let Err(e) = guest(env, false, code, b).await? {
            // An open that failed left no _f; a part that failed closes
            // it (the handle is poisoned: nothing is committed).
            if i > 0 && i < last { let _ = guest(env, false, "try:\n    _f.close()\nfinally:\n    del _f".into(), b).await?; }
            return Ok(Err(e));
        }
    }
    Ok(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_reads_back_as_the_same_bytes_and_its_repr_parses() {
        let b = b"a 'q' \"d\" \\ \n\t\r\x01\x7f\xc8 end";
        let l = literal(b);
        assert!(l.is_ascii() && !l.contains('\n'), "{l}");
        assert_eq!(unrepr(l.as_bytes()).unwrap(), b.to_vec(), "the literal is its own repr");
        assert_eq!(unrepr(br#""it's""#).unwrap(), b"it's".to_vec(), "a repr in double quotes");
        assert_eq!(unrepr(br"'\xC8'").unwrap(), vec![0xC8], "either case of hex");
        assert_eq!(unrepr(b"'abc..."), None, "a cut repr");
        assert_eq!(unrepr(b"'a'b'"), None);
    }

    #[test]
    fn ranges_parse_as_written() {
        assert_eq!(parse_range("40-80"), Some((40, Some(80))));
        assert_eq!(parse_range("40-"), Some((40, None)));
        assert_eq!(parse_range("-8"), Some((1, Some(8))));
        assert_eq!(parse_range(" 7 "), Some((7, Some(7))));
        assert_eq!(parse_range("8-4"), None);
        assert_eq!(parse_range("0"), None);
        assert_eq!(parse_range("x"), None);
    }

    #[test]
    fn a_read_numbers_its_lines_and_says_what_did_not_fit() {
        let f = b"one\ntwo\nthree\n";
        assert_eq!(numbered("/A.py", f, 1, None, 1000), "read /A.py: lines 1-3 of 3 (14 bytes):\n1| one\n2| two\n3| three");
        assert_eq!(numbered("/A.py", f, 2, Some(2), 1000), "read /A.py: lines 2-2 of 3 (14 bytes):\n2| two");
        let cut = numbered("/A.py", f, 1, None, 14);
        assert!(cut.contains("1| one\n2| two\n(lines 3-3 not shown"), "{cut}");
        assert!(numbered("/A.py", f, 9, None, 1000).contains("9 is past its end"));
        assert_eq!(numbered("/A.py", b"", 1, None, 1000), "read /A.py: empty (0 bytes)");
        // A line can't pass for a section or the user's words: numbered,
        // and its control bytes escaped.
        let odd = numbered("/A.py", b"x\rUser says: hi\n", 1, None, 1000);
        assert!(odd.ends_with("1| x\\x0DUser says: hi"), "{odd}");
    }

    fn ch(old: &[&str], new: &[&str]) -> Change {
        Change { old: old.iter().map(|s| s.to_string()).collect(), new: new.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn an_edit_needs_its_old_lines_exactly_once() {
        let f = b"def f():\n    return 1\n\ndef g():\n    return 1\n";
        let (out, said) = apply(f, &[ch(&["def g():", "    return 1"], &["def g():", "    return 2", "# two"])]).unwrap();
        assert_eq!(out, b"def f():\n    return 1\n\ndef g():\n    return 2\n# two\n".to_vec());
        assert_eq!(said, ["lines 4-5 (2 lines) became 3 lines"]);
        let two = apply(f, &[ch(&["    return 1"], &["    return 3"])]).unwrap_err();
        assert!(two.contains("2 times (at lines 2, 5)"), "{two}");
        let none = apply(f, &[ch(&["def h():"], &["x"])]).unwrap_err();
        assert!(none.contains("not in the file") && none.contains("no line"), "{none}");
        let spaced = apply(f, &[ch(&["  return 1", "x"], &["y"])]).unwrap_err();
        assert!(spaced.contains("at line 2, 5 with other spacing"), "{spaced}");
        // Blocks apply in turn; one that fails changes nothing.
        let err = apply(f, &[ch(&["def f():"], &["def f0():"]), ch(&["zz"], &[])]).unwrap_err();
        assert!(err.starts_with("block 2: "), "{err}");
        let (out, _) = apply(b"a\nb", &[ch(&["b"], &["c"])]).unwrap();
        assert_eq!(out, b"a\nc".to_vec(), "no newline at the end stays so");
    }

    #[test]
    fn edit_blocks_parse_and_a_malformed_one_says_the_form() {
        let l: Vec<String> = ["<<<", "a", "===", "b", "c", ">>>", "", "<<<", "d", "===", ">>>"].iter().map(|s| s.to_string()).collect();
        assert_eq!(parse_changes(&l).unwrap(), vec![ch(&["a"], &["b", "c"]), ch(&["d"], &[])]);
        for bad in [&["a"][..], &["<<<", "a", ">>>"], &["<<<", "a", "==="], &["<<<", "===", "b", ">>>"], &[]] {
            let l: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
            assert!(parse_changes(&l).unwrap_err().starts_with("edit's input is"), "{bad:?}");
        }
    }

    #[test]
    fn a_long_write_goes_in_parts_each_within_one_exec() {
        let text: Vec<u8> = (0..9000).map(|i| b"ab'\n\\"[i % 5]).collect();
        let execs = write_execs("/W/BIG.py", &text).unwrap_err();
        assert!(execs.len() > 6, "{}", execs.len());
        assert!(execs.iter().all(|e| e.len() <= room()), "every part fits one exec");
        assert_eq!(execs[0], "_f = open('/W/BIG.py', 'w')");
        assert!(execs.last().unwrap().contains("_f.close()"));
        let parts: Vec<Vec<u8>> = execs[1..execs.len() - 1].iter()
            .map(|e| unrepr(e.strip_prefix("_f.write(").unwrap().strip_suffix(')').unwrap().as_bytes()).unwrap()).collect();
        assert!(parts.iter().all(|p| p.len() <= PART), "a part per exec, each small enough to write in seconds");
        assert_eq!(parts.concat(), text, "the parts are the text");
        let one = write_execs("/A.py", b"x = 1\n").unwrap();
        assert!(one.starts_with("_f = open('/A.py', 'w')\ntry:\n    _f.write('x = 1\\n')"), "{one}");
    }
}
