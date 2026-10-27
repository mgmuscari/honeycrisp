//! What the agent is told about the machine it drives (design P7 (2)).
//! Palimpsest's reference is a document in the repo, included at build
//! time, so it reads as documentation and is reviewed as such; the tests
//! keep it honest against the ROM.

/// Threadsnake and Palimpsest as built, for the Palimpsest profile's
/// system prompt (`docs/pythia/palimpsest-context.md`).
pub const PALIMPSEST: &str = concat!("\n\n", include_str!("../../../docs/pythia/palimpsest-context.md"));

/// The most the reference may be, in bytes: past it, the prompt grows
/// without anyone deciding it should.
pub const PALIMPSEST_CAP: usize = 9100;

/// The machine the Keyboard profile drives.
pub const IIGS: &str = "\n\nThe machine: an Apple IIgs (1986), a 65C816 at 2.8 MHz with an ADB keyboard and mouse. \
Text screens are 40 or 80 columns; graphics are lo-res, hi-res, double hi-res and super hi-res (320 or 640 \
pixels across: the GS/OS desktop). The Open-Apple key is Command. Software loads from 5.25\" and 3.5\" disks, and from a SCSI hard disk \
when one is attached (its partitions are volumes such as /HD1): while a drive runs, a load or save is under way.";

/// The machine the Applesoft profile drives.
pub const APPLESOFT: &str = "\n\nThe machine: an Apple IIgs in ROM 01's Applesoft BASIC. Lines typed with a number \
are stored in the program; without one they run at once. RUN runs, LIST lists, NEW clears; Ctrl-C stops a running \
program. Variable names keep two significant characters (AB and ABC are one variable); $ ends a string's name, \
% an integer's. An error prints ?SYNTAX ERROR (or another) IN line, and stops the program.";

#[cfg(test)]
mod tests {
    use super::*;

    /// Names in a `.byte n,"name", ...` table of `src`, from `label:` to
    /// the next label; `<...>` names (the ROM's own, no program can spell
    /// them) left out.
    fn table(src: &str, label: &str) -> Vec<String> {
        let mut lines = src.lines().skip_while(|l| !l.starts_with(&format!("{label}:")));
        let first = lines.next().expect(label);
        std::iter::once(first).chain(lines.take_while(|l| l.starts_with(char::is_whitespace)))
            .map(|l| l.split(';').next().unwrap())
            .flat_map(|l| l.split('"').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>())
            .filter(|n| !n.starts_with('<')).collect()
    }

    fn named(doc: &str, name: &str) -> bool {
        doc.match_indices(name).any(|(i, _)| {
            let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            !word(doc[..i].chars().last()) && !word(doc[i + name.len()..].chars().next())
        })
    }

    #[test]
    fn the_reference_names_every_builtin_in_the_roms_table() {
        let names = table(include_str!("../../../rom/threadsnake/objects.s"), "bi_names");
        assert!(names.len() > 40 && names.contains(&"print".to_string()) && names.contains(&"filter".to_string()), "{names:?}");
        let missing: Vec<_> = names.iter().filter(|n| !named(PALIMPSEST, n)).collect();
        assert!(missing.is_empty(), "builtins the reference doesn't name: {missing:?}");
    }

    /// T6b U1 (mailbox #3, Seam 5): the iigs module's natives, in their own
    /// table (`<text>` there; `text` its public name), each named in the
    /// reference as iigs.NAME (or os.NAME: os.listdir's native follows them).
    #[test]
    fn the_reference_names_every_iigs_call() {
        let src = include_str!("../../../rom/threadsnake/objects.s");
        let mut lines = src.lines().skip_while(|l| !l.starts_with("ig_names:"));
        lines.next().expect("ig_names");
        let names: Vec<String> = lines.take_while(|l| l.starts_with(char::is_whitespace))
            .map(|l| l.split(';').next().unwrap())
            .flat_map(|l| l.split('"').skip(1).step_by(2).map(|n| n.trim_matches(['<', '>']).to_string()).collect::<Vec<_>>())
            .collect();
        let ig_n: usize = include_str!("../../../rom/threadsnake/defs.s").lines()
            .find_map(|l| l.strip_prefix("IG_N")).and_then(|l| l.split(';').next()?.trim().strip_prefix('=')?.trim().parse().ok())
            .expect("defs.s IG_N");
        assert!(names.contains(&"text".to_string()) && names.len() == ig_n, "IG_N = {ig_n}: {names:?}");
        // (the os module's natives sit at the table's end: os.listdir)
        let missing: Vec<_> = names.iter().filter(|n| !PALIMPSEST.contains(&format!("iigs.{n}(")) && !PALIMPSEST.contains(&format!("os.{n}("))).collect();
        assert!(missing.is_empty(), "iigs calls the reference doesn't name: {missing:?}");
    }

    #[test]
    fn the_reference_names_every_method_attribute_and_keyword() {
        // Mailbox #27: "and the _update forms" hid three methods.
        let names = table(include_str!("../../../rom/threadsnake/objects.s"), "mt_names");
        assert!(names.contains(&"append".to_string()) && names.contains(&"symmetric_difference_update".to_string()), "{names:?}");
        let missing: Vec<_> = names.iter().filter(|n| !named(PALIMPSEST, n)).collect();
        assert!(missing.is_empty(), "methods, attributes and keywords the reference doesn't name: {missing:?}");
    }

    #[test]
    fn the_reference_names_every_exception_class() {
        let src = include_str!("../../../rom/threadsnake/repl.s");
        let classes: Vec<&str> = src.lines().filter(|l| l.starts_with("exn_"))
            .filter_map(|l| l.split('"').nth(1)).collect();
        assert!(classes.contains(&"ZeroDivisionError") && classes.len() > 20, "{classes:?}");
        let missing: Vec<_> = classes.iter().filter(|c| !named(PALIMPSEST, c)).collect();
        assert!(missing.is_empty(), "classes the reference doesn't name: {missing:?}");
    }

    #[test]
    fn the_reference_stays_small_and_never_offers_monitor() {
        assert_eq!(PALIMPSEST_CAP, 9100, "T6b (Maddy, 2026-10-15): room for iigs; graphics (lead, mailbox #30): 8,600; 9,000 for the window-manager work (lead, 2026-10-19); 9,100 for the modem port's line (modem lead #L4, 2026-10-19)");
        assert!(PALIMPSEST.len() <= PALIMPSEST_CAP, "{} bytes: the prompt grows without notice", PALIMPSEST.len());
        // Mailbox #93: monitor() needs the keyboard an agent's exec hasn't got.
        assert!(!PALIMPSEST.contains("monitor()"));
        for note in [IIGS, APPLESOFT] { assert!(note.len() < 1000, "{note}"); }
    }

    #[test]
    fn the_reference_says_threadsnake_writes_prodos_disks() {
        // Stale since T7b: "no ProDOS, no disk writes".
        assert!(!PALIMPSEST.contains("no disk writes"), "{PALIMPSEST}");
        assert!(PALIMPSEST.contains("no ProDOS 8; Threadsnake reads and writes ProDOS disks itself (open, save)"), "{PALIMPSEST}");
    }

    #[test]
    fn the_reference_says_a_hard_disk_is_the_root_without_a_floppy() {
        // hd-writer U4: with no floppy the first hard-disk volume is '/',
        // and it's written like a floppy (no read-only caveat).
        assert!(PALIMPSEST.contains("else the hard disk's (/HD1); no disk: OSError [Errno 19]."), "{PALIMPSEST}");
        assert!(!PALIMPSEST.to_lowercase().contains("read-only"), "{PALIMPSEST}");
    }
}
