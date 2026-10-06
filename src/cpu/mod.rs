//! W65C816S core. Every bus cycle goes through `Bus`, so the system can charge
//! each access its real duration (FPI fast RAM vs. Mega II 1 MHz side).

/// One call == one CPU clock cycle.
pub trait Bus {
    fn read(&mut self, addr: u32) -> u8;
    fn write(&mut self, addr: u32, val: u8);
    /// Internal operation cycle (VDA=VPA=0). `addr` is what the pins show.
    fn idle(&mut self, addr: u32);
    /// Level-sensitive /IRQ, asserted.
    fn irq(&self) -> bool { false }
    /// Edge-triggered /NMI; return true once per falling edge.
    fn take_nmi(&mut self) -> bool { false }
}
