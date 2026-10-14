//! Honeycrisp: an Apple IIgs emulator, derived from the Apple IIgs schematic (8 sheets) plus
//! public datasheets for the stock parts (W65C816, Z8530, ES5503, M50740).
//! Behaviour of Apple's custom ASICs (FPI, Mega II, VGC, GLUs, IWM) that the
//! schematic cannot express is marked `// NOT-FROM-SCHEMATIC:` where it appears.

pub mod timing;
pub mod cpu;
pub mod mem;
pub mod adb;
pub mod rtc;
pub mod video;
pub mod crt;
pub mod fmath;
pub mod noise;
pub mod amp;
pub mod board;
pub mod sound;
pub mod scc;
pub mod iwm;
pub mod drive35;
pub mod slot;
pub mod system;
pub mod pythia_host;
pub mod agent_panel;
pub mod machine;
pub mod frontend;
pub mod rom;
pub mod threadsnake;
pub mod prodos;
pub mod asm;
