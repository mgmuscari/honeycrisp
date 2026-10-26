# hd-writer: team mailbox

Design: docs/design/hd-writer.md. Branch: feature/hd-writer (from fix/agent-hd-catalog, on main 8313a24+).
**Re-read this file at every commit boundary; the lead's entries override your plan.** Entry numbers are shared: take the next free one. Unit commits say "applied through #N".

## #1 (lead) Rules for this run
- **Stopping condition:** Verification 1-6 pass on the tip; one gate.sh with the corpus suites passes; the reviewer has checked Consequences against the final diff once. Then /audit, run separately by the lead.
- **The crash discipline is the product.** Any power-cut snapshot failing prodos::check is a stop-the-line failure.
- **Floppy behaviour must stay byte-identical.** Any change to a floppy test is reported, never silently re-pinned.
- **Before U2, the implementer posts the bank-$FF room plan here** (measured growth; where the code goes). The fixed monitor entries and the ID bytes stay fenced.
- **Resources:**
  - `nice -n 15 env CARGO_BUILD_JOBS=4 ... -- --test-threads=4`;
  - wait inside the same command for load <= 16 before heavy runs;
  - `ulimit -t 120` around emulator runs;
  - the implementer uses target/, the verifier its own export and target dir;
  - never two gate.sh at once;
  - never end a turn waiting.
- **Never post synthetic mouse/keyboard input to Maddy's Mac,** and never touch her real cursor.
- **Never read other emulators' source.**
- **Tests per unit:** the unit's own tests plus ts_write_audit, threadsnake_scsi and threadsnake_os. The corpus suites only at the final gate.
