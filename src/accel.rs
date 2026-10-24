//! Accelerator cards: the seam between the 65816's pins and the FPI
//! (docs/design/accelerators.md). A card sees every CPU cycle before the
//! motherboard does and decides how it is spent: on the card's own clock,
//! or as a real FPI cycle the CPU waits out.
//!
//! With no card (`System::accel` = None) nothing here runs and every cycle
//! is `System::charge`, exactly as before the seam.

use crate::mem::Target;

/// What kind of cycle the CPU is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Write,
    /// An internal operation (VDA=VPA=0): no bus access.
    Idle,
    /// A read with /VP low (an interrupt or reset vector).
    Vector,
}

/// One CPU cycle as the pins show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub kind: Kind,
    /// 24-bit address.
    pub addr: u32,
    /// The FPI's decode of it (`Memory::decode`), with the offset into the
    /// storage it lands on. A cache keys on this, not on `addr`: bank,
    /// language-card and aux switching remap the same address.
    pub target: Target,
    /// The FPI would make this a 1 MHz cycle (Mega II RAM, I/O, slots, a
    /// shadowed write): the `slow` argument stock passes to `charge`.
    pub slow: bool,
}

/// Motherboard state a card may look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusState {
    /// `System::ticks` at the start of the cycle.
    pub now: u64,
    /// The FPI is running fast: $C036 bit 7 set and no slot 4-7 drive
    /// slowdown (`System::fast_mode`).
    pub fpi_fast: bool,
}

/// How a cycle is spent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spend {
    /// On the card's own clock, ending at tick `until`. The motherboard bus
    /// isn't used: FPI refresh and 1 MHz sync state don't move.
    Card { until: u64 },
    /// The CPU stalls for a real FPI cycle (`charge(slow)`), then waits for
    /// the card's next clock edge (`Accelerator::resync`).
    Motherboard { slow: bool },
    /// The card is off the clock (disabled, or following the FPI's slow
    /// speed): exactly stock's `charge(slow)`, with no resync. The CPU runs
    /// on the motherboard's clock, so cycle counts are stock's.
    Transparent,
}

pub trait Accelerator {
    /// One CPU cycle: how it is spent.
    fn cycle(&mut self, access: Access, bus: &BusState) -> Spend;
    /// After a `Motherboard` cycle ended at `now`: when the CPU's next cycle
    /// can start on the card's clock (its next edge at or after `now`).
    fn resync(&mut self, now: u64) -> u64 {
        now
    }
    /// The card answers a read itself (its registers, its ROM): Some(value),
    /// and the motherboard's storage isn't read. Called before the FPI's
    /// decode is acted on, for reads, fetches and vector pulls. The cycle is
    /// still spent through `cycle`.
    fn read(&mut self, _addr: u32, _target: &Target, _kind: Kind, _now: u64) -> Option<u8> {
        None
    }
    /// The card takes a write itself: true, and the motherboard doesn't see
    /// it. False lets it through (a card may still watch it).
    fn write(&mut self, _addr: u32, _target: &Target, _val: u8, _now: u64) -> bool {
        false
    }
    /// A slot DMA write went by (cache snoop).
    fn dma_write(&mut self, _addr: u32, _val: u8) {}
    /// /RESET. `cold` = power on.
    fn reset(&mut self, _cold: bool) {}
    /// For the status line ("ZipGS 8 MHz 8K").
    fn describe(&self) -> String;
}
