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
    /// The spec's first field (`zipgsx`).
    pub name: &'static str,
    /// Older names a spec may still use (`zip`).
    pub aliases: &'static [&'static str],
    /// The status line's name for it ("ZipGSX").
    pub label: &'static str,
    /// Zip's model number.
    pub part: &'static str,
    /// One line for a menu's hover text.
    pub about: &'static str,
    /// The clocks a menu offers, in MHz (a spec may name any of 1-20).
    pub mhz: &'static [u32],
    pub default_mhz: u32,
    /// The cache sizes it came with, in KB: a spec may name only these.
    pub cache_kb: &'static [u32],
    pub default_kb: u32,
    /// It has DMA hardware ($C059 bit 1) as it comes.
    pub dma: bool,
    /// The add-on that gives it DMA, if there is one: the spec's `dma`.
    pub dma_kit: Option<&'static str>,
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

/// The three ZipGS models (research §2.1 [DOC] unless marked). The
/// clocks are the same list for each [INF]: no source ties a clock to a
/// model. Caches are as shipped; an owner's cache upgrade isn't offered.
pub const MODELS: &[Model] = &[
    Model {
        name: "zipgs", aliases: &[], label: "ZipChip GS", part: "1500",
        about: "ZipChip GS (1500): sits in the CPU socket only; 8K cache. DMA only with the 1501 kit, a slot card.",
        mhz: CLOCKS, default_mhz: 8, cache_kb: &[8], default_kb: 8, dma: false, dma_kit: Some("1501 DMA kit"),
    },
    Model {
        name: "zipplus", aliases: &[], label: "ZipChip GS Plus", part: "1525",
        about: "ZipChip GS Plus (1525): the socket chip and a slot card for DMA; 16K cache.",
        mhz: CLOCKS, default_mhz: 8, cache_kb: &[16], default_kb: 16, dma: true, dma_kit: None,
    },
    // [INF] DMA present: the GSX is a slot card, as the Plus's and the
    // 1501's DMA are; no source says so of the GSX itself.
    Model {
        name: "zipgsx", aliases: &["zip"], label: "ZipGSX", part: "1600",
        about: "ZipGSX (1600): a slot card (slots 1-4) cabled to the CPU socket; 8, 16, 32 or 64K cache; DIP switches on the card.",
        mhz: CLOCKS, default_mhz: 8, cache_kb: &[8, 16, 32, 64], default_kb: 8, dma: true, dma_kit: None,
    },
];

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
    Switch { name: "slot1", label: "Slot 1 delay",
             about: "1 MHz for about 53 ms after slot 1 is accessed ($C090-$C09F, $C100), for a card's own timing loops (SW2-7).", default: false },
    Switch { name: "slot2", label: "Slot 2 delay",
             about: "1 MHz for about 53 ms after slot 2 is accessed ($C0A0-$C0AF, $C200), for a card's own timing loops (SW2-6).", default: true },
    Switch { name: "slot3", label: "Slot 3 delay",
             about: "1 MHz for about 53 ms after slot 3 is accessed ($C0B0-$C0BF, $C300), for a card's own timing loops (SW2-5).", default: false },
    Switch { name: "slot4", label: "Slot 4 delay",
             about: "1 MHz for about 53 ms after slot 4 is accessed ($C0C0-$C0CF, $C400), for a card's own timing loops (SW2-4).", default: false },
    Switch { name: "slot5", label: "Slot 5 delay",
             about: "1 MHz for about 53 ms after slot 5 is accessed ($C0D0-$C0DF, $C500), for a card's own timing loops (SW2-3).", default: false },
    Switch { name: "slot6", label: "Slot 6 delay",
             about: "1 MHz for about 53 ms after slot 6 is accessed ($C0E0-$C0EF, $C600), for a card's own timing loops (SW2-2).", default: true },
    Switch { name: "slot7", label: "Slot 7 delay",
             about: "1 MHz for about 53 ms after slot 7 is accessed ($C0F0-$C0FF, $C700), for a card's own timing loops (SW2-1).", default: false },
    Switch { name: "speaker", label: "Speaker delay",
             about: "1 MHz for 5 ms after a speaker click ($C030), so sounds keep their pitch (SW2-8).", default: true },
];

/// A model by its name or an alias.
pub fn model(name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.name == name || m.aliases.contains(&name))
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

    /// Every slot's delay is a switch ($C05C bits 7-1, SW2-1..7), on as
    /// shipped for slots 2 and 6 only.
    #[test]
    fn accel_catalog_has_all_seven_slot_delays() {
        let slots: Vec<(&str, bool)> = SWITCHES.iter().filter(|s| s.name.starts_with("slot")).map(|s| (s.name, s.default)).collect();
        assert_eq!(slots, [("slot1", false), ("slot2", true), ("slot3", false), ("slot4", false), ("slot5", false), ("slot6", true), ("slot7", false)]);
        for n in 1..=7 {
            let s = SWITCHES.iter().find(|s| s.name == format!("slot{n}")).unwrap();
            assert_eq!(s.label, format!("Slot {n} delay"));
            assert!(s.about.contains(&format!("SW2-{}", 8 - n)), "{}", s.about);
        }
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
            for a in m.aliases { assert_eq!(from_spec(a).unwrap().unwrap().describe(), d, "{a}"); }
        }
    }

    #[test]
    fn accel_catalog_models_are_the_three_zips() {
        let names: Vec<&str> = MODELS.iter().map(|m| m.name).collect();
        assert_eq!(names, ["zipgs", "zipplus", "zipgsx"]);
        let gs = model("zipgs").unwrap();
        assert_eq!((gs.part, gs.cache_kb, gs.dma, gs.dma_kit.is_some()), ("1500", &[8u32][..], false, true));
        let plus = model("zipplus").unwrap();
        assert_eq!((plus.part, plus.cache_kb, plus.dma, plus.dma_kit), ("1525", &[16u32][..], true, None));
        let gsx = model("zipgsx").unwrap();
        assert_eq!((gsx.part, gsx.cache_kb, gsx.dma, gsx.dma_kit), ("1600", &[8u32, 16, 32, 64][..], true, None));
        assert_eq!(model("zip"), Some(gsx), "the old name");
        assert_eq!(model("zip9"), None);
    }

    #[test]
    fn accel_catalog_json_is_the_lists() {
        let v: serde_json::Value = serde_json::from_str(&json()).unwrap();
        assert_eq!(v["models"].as_array().unwrap().len(), MODELS.len());
        assert_eq!(v["models"][2]["name"], "zipgsx");
        assert_eq!(v["models"][2]["aliases"], serde_json::json!(["zip"]));
        assert_eq!(v["models"][2]["cache_kb"], serde_json::json!([8, 16, 32, 64]));
        assert_eq!(v["models"][0]["dma_kit"], "1501 DMA kit");
        assert_eq!(v["switches"].as_array().unwrap().len(), SWITCHES.len());
        assert_eq!(v["switches"][3]["name"], "counter");
        assert_eq!(v["switches"][3]["default"], true);
        assert!(v["switches"].as_array().unwrap().iter().all(|s| !s["about"].as_str().unwrap().is_empty()));
    }
}
