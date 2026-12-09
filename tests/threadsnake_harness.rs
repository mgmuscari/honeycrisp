//! The test harness itself (src/threadsnake.rs Repl).

use honeycrisp::threadsnake::Repl;

/// The harness's machine is the same at any time of day: its clock doesn't
/// start from the host's, whose digits the boot banner prints in a number of
/// cycles that depends on them, which moved every later timing.
#[test]
fn the_harness_clock_starts_from_a_fixed_time_not_the_hosts() {
    let r = Repl::boot().unwrap();
    let since_1970 = r.m.sys.rtc.seconds() as i64 - 2_082_844_800;
    assert!((honeycrisp::threadsnake::BOOT_UNIX_TIME..honeycrisp::threadsnake::BOOT_UNIX_TIME + 60).contains(&since_1970), "{since_1970}");
}
