//! The rack's user page, docs/rack/README.md, against the code: every control of the parameter
//! registry has its row in its module's table (matched by the label of its jack on the back),
//! with the range and the default the registry gives, the control names are ones the fronts
//! print, and the factory presets are listed. Change the code, then the page.

use std::collections::BTreeSet;

use orb_engine::master_rack::params::{Param, Unit, ids_of};
use orb_engine::master_rack::{
    BitcrushSettings, Cartridge, MasterRackSettings, ModuleKind, SYNC_DIVISIONS, Waveform,
    trim_factor,
};

use super::{CARTRIDGE_NAMES, CRUSH_NAMES, eq_presets, factory_presets, plate, vinyl_presets};

const PAGE: &str = include_str!("../../../../docs/rack/README.md");

/// The front's sources, where its labels are string literals.
const FRONTS: [&str; 5] = [
    include_str!("../masterrack.rs"),
    include_str!("classcomp.rs"),
    include_str!("lfo.rs"),
    include_str!("plate.rs"),
    include_str!("rotary.rs"),
];

/// The units with a table, by the heading of their section.
const UNITS: [(&str, Unit); 12] = [
    ("MASTER IN", Unit::Input),
    ("ORB-EQ1", Unit::Eq),
    ("STEREO", Unit::Stereo),
    ("ORB-Vinyl", Unit::Vinyl),
    ("F38-BCSH", Unit::Bitcrush),
    ("ORB-Rotary", Unit::Rotary),
    ("SATURATION", Unit::Saturation),
    ("ORB-VCA200", Unit::Compressor),
    ("ORB-ClassComp", Unit::ClassComp),
    ("ORB-LIMAX", Unit::Limiter),
    ("ORB-LFO2000", Unit::Lfo),
    ("MIXER", Unit::Mixer),
];

/// The page's section of `name`: from its heading to the next one.
fn section(name: &str) -> &'static str {
    let head = format!("\n### {name}\n");
    let from = PAGE
        .find(&head)
        .unwrap_or_else(|| panic!("docs/rack/README.md has no heading `### {name}`"))
        + head.len();
    let rest = &PAGE[from..];
    let to = ["\n## ", "\n### "]
        .iter()
        .filter_map(|h| rest.find(h))
        .min()
        .unwrap_or(rest.len());
    &rest[..to]
}

/// The table rows of a section: (control, jack, range, default).
fn rows(section: &str) -> Vec<[&str; 4]> {
    section
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Control "))
        .map(|l| {
            let c: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(c.len(), 5, "{l}");
            [c[0], c[1], c[2], c[3]]
        })
        .collect()
}

/// The jack labels of a cell: `TRIM`, `1 ON, 2 ON`, `B1–B6 Q` (B1 Q to B6 Q).
fn jacks(cell: &str) -> Vec<String> {
    cell.split(", ")
        .flat_map(|part| match part.split_once('–') {
            None => vec![part.to_string()],
            Some((a, b)) => {
                let (prefix, from) = a.split_at(a.len() - 1);
                let (to, rest) = b[prefix.len()..].split_at(1);
                let digit = |s: &str| s.parse::<u8>().unwrap();
                (digit(from)..=digit(to))
                    .map(|i| format!("{prefix}{i}{rest}"))
                    .collect()
            }
        })
        .collect()
}

/// A number with at most two decimals, without trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.to_string()
}

fn hz(v: f64) -> String {
    if v >= 1000.0 {
        format!("{} kHz", num(v / 1000.0))
    } else {
        format!("{} Hz", num(v))
    }
}

/// The names of a switch's or a selector's positions, as the front shows them.
fn names(p: &Param) -> Option<Vec<&'static str>> {
    let list = match p.key {
        "bitcrush.mode" => CRUSH_NAMES.to_vec(),
        "vinyl.cartridge" => {
            assert_eq!(CARTRIDGE_NAMES.len(), Cartridge::ALL.len());
            CARTRIDGE_NAMES.to_vec()
        }
        "vinyl.rpm45" => vec!["33", "45"],
        "classcomp.key" => vec!["MIX", "808", "909"],
        "rotary.fast" => vec!["SLOW", "FAST"],
        "rotary.crunch" => vec!["SMOOTH", "CRUNCH"],
        "eq.low_cut.steep" | "eq.high_cut.steep" => vec!["12 dB", "24 dB"],
        k if k.ends_with(".target") => vec!["STEREO", "MID", "SIDE"],
        k if k.ends_with(".waveform") => Waveform::ALL.map(super::lfo::wave_name).to_vec(),
        _ if p.kind == orb_engine::master_rack::params::Kind::Switch => vec!["off", "on"],
        _ => return None,
    };
    assert_eq!(list.len() as f64, p.max - p.min + 1.0, "{}", p.key);
    Some(list)
}

/// A value of `p` as the page writes it.
fn value(p: &Param, v: f64) -> String {
    if let Some(n) = names(p) {
        return n[v as usize].to_string();
    }
    let key = p.key;
    let signed = |v: f64, unit: &str| {
        let plus = if p.min < 0.0 && p.max > 0.0 && v > 0.0 {
            "+"
        } else {
            ""
        };
        format!("{plus}{}{unit}", num(v))
    };
    let percent = || signed((v * 100.0).round(), " %");
    if key.ends_with(".division") {
        SYNC_DIVISIONS[v as usize].label.to_string()
    } else if key == "bitcrush.rate" {
        let rate = BitcrushSettings {
            rate: v as f32,
            ..Default::default()
        };
        // one decimal, as the knob shows it
        format!("{} kHz", num((rate.rate_hz() / 100.0).round() / 10.0))
    } else if key.ends_with("_trim") {
        let pct = ((trim_factor(v as f32) - 1.0) * 100.0).round();
        let plus = if pct > 0.0 { "+" } else { "" };
        format!("{plus}{} %", num(pct))
    } else if key == "rotary.auto_s" {
        // the bottom of the knob is OFF; its top and the first time above OFF are whole
        if v == p.min {
            "OFF".to_string()
        } else {
            format!("{} s", num(v))
        }
    } else if key == "rotary.blend" {
        match v {
            0.0 => "DRUM 100 %".to_string(),
            1.0 => "HORN 100 %".to_string(),
            _ => "BOTH".to_string(),
        }
    } else if key.ends_with(".ratio") {
        if v >= 100.0 {
            "∞:1".to_string()
        } else {
            format!("{}:1", num(v))
        }
    } else if key.ends_with(".pan") {
        match (v * 100.0).round() {
            n if n < 0.0 => format!("L {}", num(-n)),
            n if n > 0.0 => format!("R {}", num(n)),
            _ => "C".to_string(),
        }
    } else if key == "limiter.ceiling_db" {
        format!("{} dBTP", num(v))
    } else if key.ends_with("_db") {
        signed(v, " dB")
    } else if key.ends_with("_hz") || key.ends_with(".freq") {
        hz(v)
    } else if key.ends_with("_ms") {
        format!("{} ms", num(v))
    } else if key.ends_with("_deg") {
        format!("{} deg", num(v))
    } else if key.ends_with(".q") || key.ends_with(".bits") || key == "saturation.drive" {
        num(v)
    } else {
        percent()
    }
}

fn range(p: &Param) -> String {
    if p.key == "classcomp.key" {
        // the selector has a position more than its CV input moves over
        let keys = super::classcomp::KEYS;
        assert_eq!(names(p).unwrap(), keys[..3]);
        return keys.join(", ");
    }
    if let Some(n) = names(p) {
        return n.join(", ");
    }
    if p.key == "rotary.auto_s" {
        let first = orb_engine::master_rack::AUTO_MIN_S as f64;
        return format!("OFF, {} to {}", value(p, first), value(p, p.max));
    }
    format!("{} to {}", value(p, p.min), value(p, p.max))
}

#[test]
fn the_page_has_every_control_with_its_range_and_default() {
    let defaults = MasterRackSettings::default();
    let mut wrong = Vec::new();
    for (name, unit) in UNITS {
        let params: Vec<&Param> = ids_of(unit).map(|id| id.param()).collect();
        let mut seen = BTreeSet::new();
        for [control, jack, want_range, want_default] in rows(section(name)) {
            let mut got_defaults = Vec::new();
            for label in jacks(jack) {
                let Some(p) = params.iter().find(|p| p.label == label) else {
                    wrong.push(format!("{name}: no jack {label}"));
                    continue;
                };
                assert!(seen.insert(p.key), "{name}: {label} twice");
                if range(p) != want_range {
                    let got = range(p);
                    wrong.push(format!("{name} {label}: range {want_range}, code {got}"));
                }
                got_defaults.push(value(p, p.get(&defaults)));
            }
            if got_defaults.windows(2).all(|w| w[0] == w[1]) {
                got_defaults.truncate(1);
            }
            let got = got_defaults.join(" / ");
            if got != want_default {
                wrong.push(format!("{name} {jack}: default {want_default}, code {got}"));
            }
            // the control's name is one the fronts print
            let printed = |s: &str| FRONTS.iter().any(|f| f.contains(&format!("\"{s}\"")));
            let control = control.split(" (").next().unwrap();
            if control != "Waveform" && !printed(control) && !control.split(" / ").all(printed) {
                wrong.push(format!("{name}: no front prints {control}"));
            }
        }
        for p in params.iter().filter(|p| !seen.contains(p.key)) {
            wrong.push(format!(
                "{name}: {} ({}) is not in the table",
                p.label, p.key
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let listed: BTreeSet<Unit> = UNITS.iter().map(|u| u.1).collect();
    assert_eq!(listed, Unit::ALL.into_iter().collect());
}

#[test]
fn the_page_has_every_module_and_factory_preset() {
    for kind in [
        ModuleKind::MasterIn,
        ModuleKind::Lfo,
        ModuleKind::Eq,
        ModuleKind::Stereo,
        ModuleKind::Vinyl,
        ModuleKind::Bitcrush,
        ModuleKind::Rotary,
        ModuleKind::Saturation,
        ModuleKind::Compressor,
        ModuleKind::ClassComp,
        ModuleKind::Limiter,
        ModuleKind::Splitter,
        ModuleKind::Mixer,
        ModuleKind::MasterOut,
    ] {
        section(plate::kind_name(kind));
    }
    // the four machines share one
    let machines = section("303 A, 303 B, 808 and 909");
    for word in ["MASTER / DIRECT", "LEVEL", "PAN", "AUDIO OUT", "MIXER"] {
        assert!(machines.contains(word), "{word}");
    }
    // the lists wrap over lines
    let text = PAGE.split_whitespace().collect::<Vec<_>>().join(" ");
    let presets = factory_presets()
        .iter()
        .map(|p| p.name)
        .chain(eq_presets().iter().map(|p| p.name))
        .chain(vinyl_presets().iter().map(|p| p.name))
        .collect::<Vec<_>>();
    for name in presets {
        assert!(text.contains(name), "preset {name}");
    }
}
