//! What a front end offers for an accelerator: one list, here, that the
//! desktop launcher reads directly and the web reads through the wasm
//! (`json`). Each name is the spec's (`accel::from_spec`); each switch is
//! a ZipGS DIP switch with its manual default (`zip::Dips`), described
//! from the Instruction Manual v1.04, the register sheet and the FAQ
//! (docs/research/accelerators.md §2).

use serde::Serialize;

/// A card model: the spec's name for it, what it's called, and the
/// choices it offers.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    /// The spec's first field (`zip`).
    pub name: &'static str,
    /// The status line's name for it ("ZipGS").
    pub label: &'static str,
    /// One line for a menu's hover text.
    pub about: &'static str,
    /// The clocks a menu offers, in MHz (a spec may name any of 1-20).
    pub mhz: &'static [u32],
    pub default_mhz: u32,
    /// The cache sizes it came with, in KB: a spec may name only these.
    pub cache_kb: &'static [u32],
    pub default_kb: u32,
}

/// A DIP switch: the spec names it bare when it's on and the manual's
/// default is off, `no`+name when it's off and the default is on.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub name: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    /// As shipped (Instruction Manual v1.04 pp. 3-4).
    pub default: bool,
}

/// The clocks Zip sold and users ran (FAQ Q14, research §5).
const CLOCKS: &[u32] = &[7, 8, 10, 12, 14, 16];

pub const MODELS: &[Model] = &[Model {
    name: "zip",
    label: "ZipGS",
    about: "A ZipGS accelerator: its own 65816 and a cache, in the CPU socket",
    mhz: CLOCKS,
    default_mhz: 8,
    cache_kb: &[8, 16, 32, 64],
    default_kb: 8,
}];

/// The DIP switches in the order the status line names them (`Dips::names`).
pub const SWITCHES: &[Switch] = &[
    Switch { name: "lc", label: "Language-card cache",
             about: "Caches $C000-$DFFF, the language card's $D000 banks (SW1-1). No known software needs it off.", default: true },
    Switch { name: "paddle", label: "Paddle delay",
             about: "1 MHz for 5 ms after a paddle access ($C070, $C020), so joysticks read right (SW1-2).", default: true },
    Switch { name: "ext", label: "AppleTalk delay",
             about: "1 MHz for 5 ms after every interrupt, for System 6's AppleTalk driver; with VBL on, about a third of the time (SW1-3).", default: false },
    Switch { name: "counter", label: "Counter delay",
             about: "1 MHz for 5 ms after a beam-counter read ($C02E, $C07E), so raster timing and self-test 05 pass (SW1-4).", default: true },
    Switch { name: "cps", label: "CPS follow",
             about: "Runs at the motherboard's speed whenever the IIgs is slow (Control Panel Normal, a 5.25\" drive on). Disk IIs and border demos need it (SW1-5).", default: true },
    Switch { name: "slot6", label: "Slot 6 delay",
             about: "1 MHz for about 53 ms after slot 6 is accessed, for a card's own timing loops (SW2-2).", default: true },
    Switch { name: "speaker", label: "Speaker delay",
             about: "1 MHz for 5 ms after a speaker click ($C030), so sounds keep their pitch (SW2-8).", default: true },
];

pub fn model(name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.name == name)
}

/// The catalog as JSON: `{"models": [Model], "switches": [Switch]}`.
pub fn json() -> String {
    #[derive(Serialize)]
    struct Catalog { models: &'static [Model], switches: &'static [Switch] }
    serde_json::to_string(&Catalog { models: MODELS, switches: SWITCHES }).expect("the catalog serializes")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accel::{from_spec, zip::{Dips, Zip}};

    #[test]
    fn accel_catalog_switches_are_the_dips_with_their_defaults() {
        let d = Dips::default();
        for s in SWITCHES {
            assert_eq!(d.get(s.name), Some(s.default), "{}", s.name);
            let mut flipped = d;
            flipped.put(s.name, !s.default).unwrap();
            assert_eq!(flipped.names(), vec![if s.default { format!("no{}", s.name) } else { s.name.to_string() }],
                       "{}: flipped alone, it's the one the status line names", s.name);
        }
        // In the status line's order.
        let mut all = d;
        for s in SWITCHES { all.put(s.name, !s.default).unwrap(); }
        let names: Vec<String> = all.names().into_iter().map(|n| n.trim_start_matches("no").to_string()).collect();
        let want: Vec<&str> = SWITCHES.iter().map(|s| s.name).collect();
        assert_eq!(names, want);
        assert_eq!(d.get("turbo"), None);
    }

    #[test]
    fn accel_catalog_every_choice_is_a_spec_the_core_takes() {
        for m in MODELS {
            assert!(m.mhz.contains(&m.default_mhz) && m.cache_kb.contains(&m.default_kb), "{}", m.name);
            for mhz in m.mhz { for kb in m.cache_kb {
                let mut card = from_spec(&format!("{}:{mhz}:{kb}", m.name)).unwrap().unwrap();
                assert_eq!(card.describe(), format!("{} {mhz} MHz {kb}K", m.label));
                assert_eq!(card.as_any().downcast_mut::<Zip>().unwrap().config().cache_kb, *kb);
            } }
            let d = from_spec(m.name).unwrap().unwrap().describe();
            assert_eq!(d, format!("{} {} MHz {}K", m.label, m.default_mhz, m.default_kb), "a bare name is the defaults");
        }
    }

    #[test]
    fn accel_catalog_json_is_the_lists() {
        let v: serde_json::Value = serde_json::from_str(&json()).unwrap();
        assert_eq!(v["models"].as_array().unwrap().len(), MODELS.len());
        assert_eq!(v["models"][0]["name"], "zip");
        assert_eq!(v["models"][0]["cache_kb"], serde_json::json!([8, 16, 32, 64]));
        assert_eq!(v["switches"].as_array().unwrap().len(), SWITCHES.len());
        assert_eq!(v["switches"][3]["name"], "counter");
        assert_eq!(v["switches"][3]["default"], true);
        assert!(v["switches"].as_array().unwrap().iter().all(|s| !s["about"].as_str().unwrap().is_empty()));
    }
}
