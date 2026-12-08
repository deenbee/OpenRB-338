//! The factory presets of the TR-808 and TR-909 step editors: 16 classic grooves of each
//! machine, with the knob settings of their sound. They are built in and read only: loading one
//! writes its steps, length, shuffle and knobs into the current pattern and the machine, as an
//! edit the song saves; the preset itself is never changed or saved.
//!
//! A row is 16 characters, one per step: `.` is off. On the 808 any other character is a hit. On
//! the 909 `o` is a soft hit (1), `x` a loud hit (2) and `f` a flam (3); the accent row (AC)
//! takes `x`. The 909's closed and open hi-hats (CH, OH) never share a step, as on the machine.

use crate::model::Panel;

/// One factory preset.
#[derive(Clone, Copy, Debug)]
pub struct DrumPreset {
    /// The style, as the menu shows it.
    pub name: &'static str,
    pub shuffle: bool,
    /// The rows that play: (instrument 0..12, 16 steps). The others are cleared.
    pub rows: &'static [(usize, &'static str)],
    /// Knob positions (0..=1000) by control name (`bd_decay` for `tr808.bd_decay`). The
    /// machine's other knobs go back to their default, 500.
    pub knobs: &'static [(&'static str, i32)],
}

// the instrument rows of the two machines (drum_editor.rs NAMES_808 / NAMES_909)
const AC: usize = 0;
const BD: usize = 1;
const SD: usize = 2;
const LT: usize = 3;
const MT: usize = 4;
const HT: usize = 5;
const RS: usize = 6;
const CP: usize = 7;
const CB_808: usize = 8;
const CY_808: usize = 9;
const OH_808: usize = 10;
const CH_808: usize = 11;
const CH_909: usize = 8;
const OH_909: usize = 9;
const CC_909: usize = 10;
const RC_909: usize = 11;

/// The TR-808's presets.
pub const PRESETS_808: [DrumPreset; 16] = [
    DrumPreset {
        name: "Boom Bap",
        shuffle: true,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x......x..x....."),
            (SD, "....x.......x..."),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_decay", 700),
            ("bd_tone", 350),
            ("sd_snappy", 650),
            ("sd_tone", 400),
        ],
    },
    DrumPreset {
        name: "Electro",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x.....x...x....."),
            (CP, "....x.......x..."),
            (CB_808, "..x..x....x..x.."),
            (CH_808, "x.xxx.x.x.xxx.x."),
        ],
        knobs: &[
            ("bd_decay", 800),
            ("bd_tone", 300),
            ("cb_level", 400),
            ("ch_level", 600),
        ],
    },
    DrumPreset {
        name: "Miami Bass",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x.....x.x.....x."),
            (SD, "....x.......x..."),
            (CP, "....x.......x..."),
            (CH_808, "xxxxxxxxxxxxxxxx"),
        ],
        knobs: &[
            ("bd_decay", 1000),
            ("bd_level", 700),
            ("bd_tone", 200),
            ("ch_level", 450),
        ],
    },
    DrumPreset {
        name: "Trap",
        shuffle: false,
        rows: &[
            (AC, "x.......x......."),
            (BD, "x......x..x....."),
            (SD, "........x......."),
            (CP, "........x......."),
            (OH_808, "..............x."),
            (CH_808, "x.x.x.x.x.xxxx.."),
        ],
        knobs: &[
            ("bd_decay", 1000),
            ("bd_level", 750),
            ("bd_tone", 150),
            ("sd_snappy", 800),
            ("oh_decay", 300),
        ],
    },
    DrumPreset {
        name: "Old School Rap",
        shuffle: false,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x..x..x...x..x.."),
            (SD, "....x.......x..."),
            (CP, "....x.......x..."),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[("bd_decay", 650), ("sd_tone", 550), ("sd_snappy", 550)],
    },
    DrumPreset {
        name: "Freestyle",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x..x..x...x....."),
            (SD, "....x.......x..."),
            (LT, "..........x..x.."),
            (CB_808, "x..x..x...x.x..."),
            (CH_808, "xxxxxxxxxxxxxxxx"),
        ],
        knobs: &[
            ("bd_decay", 600),
            ("lt_tuning", 450),
            ("cb_level", 450),
            ("ch_level", 500),
        ],
    },
    DrumPreset {
        name: "R&B Slow Jam",
        shuffle: true,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x.......x.x....."),
            (SD, "....x.......x..."),
            (RS, "..x.......x....."),
            (CY_808, "x..............."),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_decay", 900),
            ("bd_tone", 250),
            ("sd_tone", 300),
            ("sd_snappy", 400),
            ("cy_decay", 800),
        ],
    },
    DrumPreset {
        name: "Electro Funk",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x..x....x.x....."),
            (CP, "....x.......x..."),
            (CB_808, ".x....x..x......"),
            (OH_808, "...x.......x...."),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[("bd_decay", 750), ("oh_decay", 350), ("cb_level", 450)],
    },
    DrumPreset {
        name: "Acid House",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (RS, ".......x......x."),
            (CP, "....x.......x..."),
            (OH_808, "..x...x...x...x."),
            (CH_808, "x...x...x...x..."),
        ],
        knobs: &[
            ("bd_decay", 550),
            ("bd_tone", 450),
            ("oh_decay", 400),
            ("cp_level", 600),
        ],
    },
    DrumPreset {
        name: "Detroit Techno",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (CB_808, ".......x..x....."),
            (OH_808, "..x...x...x...x."),
            (CH_808, "xx.xxx.xxx.xxx.x"),
        ],
        knobs: &[
            ("bd_decay", 500),
            ("bd_tone", 550),
            ("oh_decay", 450),
            ("ch_level", 550),
        ],
    },
    DrumPreset {
        name: "Chicago House",
        shuffle: true,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (OH_808, "..x...x...x...x."),
            (CH_808, "x...x...x...x..."),
        ],
        knobs: &[("bd_decay", 600), ("oh_decay", 550), ("cp_level", 650)],
    },
    DrumPreset {
        name: "Dancehall",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x..x....x..x...."),
            (RS, "...x..x....x..x."),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[("bd_decay", 850), ("bd_tone", 300), ("rs_level", 650)],
    },
    DrumPreset {
        name: "Reggaeton (Dembow)",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (SD, "...x..x....x..x."),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_decay", 800),
            ("bd_tone", 300),
            ("sd_tone", 600),
            ("sd_snappy", 600),
        ],
    },
    DrumPreset {
        name: "Synth Pop",
        shuffle: false,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x.......x.x....."),
            (SD, "....x.......x..."),
            (CP, "....x.......x..."),
            (CY_808, "x..............."),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[("bd_decay", 450), ("sd_snappy", 700), ("cy_decay", 700)],
    },
    DrumPreset {
        name: "Breakbeat",
        shuffle: false,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x.x.......x..x.."),
            (SD, "....x..x.x..x..x"),
            (CH_808, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_decay", 400),
            ("bd_tone", 600),
            ("sd_snappy", 750),
            ("sd_tone", 600),
        ],
    },
    DrumPreset {
        name: "Latin Percussion",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x.......x......."),
            (LT, "x..x..x.x..x..x."),
            (MT, "..x....x..x....x"),
            (HT, ".x...x.....x...."),
            (RS, "x..x..x...x.x..."),
            (CP, "xxxxxxxxxxxxxxxx"),
            (CB_808, "x.x.xx.x.x.xx.x."),
        ],
        knobs: &[
            ("cb_level", 400),
            ("cp_level", 350),
            ("lt_tuning", 400),
            ("ht_tuning", 600),
        ],
    },
];

/// The TR-909's presets.
pub const PRESETS_909: [DrumPreset; 16] = [
    DrumPreset {
        name: "House",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (CH_909, "x...x...x...x..."),
            (OH_909, "..x...x...x...x."),
        ],
        knobs: &[("bd_decay", 600), ("oh_decay", 450), ("cp_level", 650)],
    },
    DrumPreset {
        name: "Deep House",
        shuffle: true,
        rows: &[
            (BD, "x...x...x...x..."),
            (RS, "...o..o...o....."),
            (CP, "....x.......x..."),
            (CH_909, "x...x...x...x..."),
            (OH_909, "..o...o...o...o."),
        ],
        knobs: &[
            ("bd_tune", 350),
            ("bd_decay", 700),
            ("oh_decay", 600),
            ("hh_level", 400),
        ],
    },
    DrumPreset {
        name: "Chicago Jack",
        shuffle: true,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (RS, "..o..o....o..o.."),
            (CP, "....x.......x..."),
            (CH_909, "xoxoxoxoxoxoxoxo"),
        ],
        knobs: &[("bd_attack", 650), ("ch_decay", 350), ("rs_level", 550)],
    },
    DrumPreset {
        name: "Detroit Techno",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (CH_909, "xx.xxx.xxx.xxx.x"),
            (OH_909, "..x...x...x...x."),
            (RC_909, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[("bd_decay", 550), ("rc_level", 400), ("oh_decay", 400)],
    },
    DrumPreset {
        name: "Berlin Techno",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (LT, ".......o......o."),
            (RS, ".......o.o....o."),
            (CH_909, "oo.ooo.ooo.ooo.o"),
            (OH_909, "..x...x...x...x."),
            (RC_909, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_tune", 300),
            ("bd_decay", 800),
            ("bd_attack", 700),
            ("lt_tune", 350),
            ("oh_decay", 350),
            ("rc_level", 350),
        ],
    },
    DrumPreset {
        name: "Acid Techno",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (CH_909, "xo.oxo.oxo.oxo.o"),
            (OH_909, "..x...x...x...x."),
        ],
        knobs: &[
            ("bd_attack", 750),
            ("bd_decay", 500),
            ("ch_decay", 300),
            ("oh_decay", 400),
        ],
    },
    DrumPreset {
        name: "Trance",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (CH_909, "x...x...x...x..."),
            (OH_909, "..x...x...x...x."),
            (CC_909, "x..............."),
        ],
        knobs: &[
            ("bd_tune", 450),
            ("bd_decay", 500),
            ("oh_decay", 500),
            ("cc_level", 450),
        ],
    },
    DrumPreset {
        name: "Hard Trance",
        shuffle: false,
        rows: &[
            (AC, "x.x.x.x.x.x.x.x."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (CH_909, "xo.oxo.oxo.oxo.o"),
            (OH_909, "..x...x...x...x."),
            (RC_909, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_attack", 800),
            ("bd_decay", 450),
            ("oh_decay", 350),
            ("rc_level", 450),
        ],
    },
    DrumPreset {
        name: "Gabber",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (CP, "....x.......x..."),
            (OH_909, "..x...x...x...x."),
        ],
        knobs: &[
            ("bd_level", 900),
            ("bd_tune", 200),
            ("bd_attack", 1000),
            ("bd_decay", 900),
            ("ac_level", 800),
        ],
    },
    DrumPreset {
        name: "UK Garage (2-Step)",
        shuffle: true,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x......x..x....."),
            (SD, "....x.......x..."),
            (RS, "...o.......o.o.."),
            (CH_909, "o.o.o.o.o.o.o.o."),
            (OH_909, ".......x.......x"),
        ],
        knobs: &[
            ("bd_decay", 450),
            ("sd_snappy", 700),
            ("sd_tone", 600),
            ("oh_decay", 300),
        ],
    },
    DrumPreset {
        name: "Progressive House",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (RS, "......o......o.."),
            (CP, "....x.......x..."),
            (CH_909, "oxo.oxo.oxo.oxo."),
            (OH_909, "...x.......x...."),
        ],
        knobs: &[("bd_decay", 550), ("ch_decay", 450), ("oh_decay", 500)],
    },
    DrumPreset {
        name: "Minimal Techno",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (RS, "..o....o..o..o.."),
            (CP, "............x..."),
            (CH_909, "..x...x...x...x."),
        ],
        knobs: &[
            ("bd_tune", 400),
            ("bd_decay", 350),
            ("ch_decay", 250),
            ("rs_level", 600),
        ],
    },
    DrumPreset {
        name: "Big Beat",
        shuffle: false,
        rows: &[
            (AC, "....x.......x..."),
            (BD, "x.x.......x..x.."),
            (SD, "....x..o.o..x..o"),
            (CH_909, "x.x.x.x.x.x.x.x."),
            (CC_909, "x..............."),
        ],
        knobs: &[
            ("bd_attack", 700),
            ("bd_decay", 650),
            ("sd_tone", 650),
            ("sd_snappy", 800),
            ("cc_level", 550),
        ],
    },
    DrumPreset {
        name: "Eurodance",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x...x...x...x..."),
            (SD, "....x.......x..."),
            (CP, "....x.......x..."),
            (CH_909, "xx.xxx.xxx.xxx.x"),
            (OH_909, "..x...x...x...x."),
        ],
        knobs: &[("bd_decay", 500), ("sd_snappy", 650), ("oh_decay", 450)],
    },
    DrumPreset {
        name: "EBM / Industrial",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x..xx..xx..xx..x"),
            (SD, "....x.......x..."),
            (CP, "....x.......x..."),
            (CH_909, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_tune", 350),
            ("bd_attack", 800),
            ("bd_decay", 400),
            ("sd_snappy", 850),
        ],
    },
    DrumPreset {
        name: "Electro",
        shuffle: false,
        rows: &[
            (AC, "x...x...x...x..."),
            (BD, "x.....x...x....."),
            (SD, "....f.......x..."),
            (CP, "....x.......x..."),
            (HT, "............x..."),
            (MT, ".............x.."),
            (LT, "..............x."),
            (CH_909, "x.x.x.x.x.x.x.x."),
        ],
        knobs: &[
            ("bd_decay", 750),
            ("ht_tune", 600),
            ("lt_tune", 400),
            ("flam", 450),
        ],
    },
];

/// The presets of `row` (2 = TR-808, 3 = TR-909).
pub fn presets(row: usize) -> &'static [DrumPreset; 16] {
    if row == 2 { &PRESETS_808 } else { &PRESETS_909 }
}

/// The value (0..=3) of each of the 12x16 steps of a preset on its machine.
pub fn preset_steps(preset: &DrumPreset, is808: bool) -> [[u8; 16]; 12] {
    let mut steps = [[0u8; 16]; 12];
    for &(instrument, row) in preset.rows {
        for (step, c) in row.bytes().take(16).enumerate() {
            steps[instrument][step] = match c {
                b'.' => 0,
                _ if is808 => 1,
                b'o' => 1,
                b'f' => 3,
                _ => 2,
            };
        }
    }
    steps
}

impl Panel {
    /// Loads a factory preset into the current pattern of `row` (2 = TR-808, 3 = TR-909): its
    /// 16 steps, the length 16, its shuffle, and the machine's knobs (the preset's settings, the
    /// others at their default).
    pub fn load_drum_preset(&mut self, row: usize, preset: &DrumPreset) {
        if !(2..=3).contains(&row) {
            return;
        }
        let is808 = row == 2;
        let pattern = self.rows[row].pattern;
        self.set_pattern_shuffle(row, pattern, preset.shuffle);
        let len = self.rows[row].len[pattern as usize];
        for _ in 0..len.abs_diff(16) {
            self.step_pattern_len(row, pattern, if len < 16 { 1 } else { -1 });
        }
        let steps = preset_steps(preset, is808);
        for (instrument, row_steps) in steps.iter().enumerate() {
            for (step, &v) in row_steps.iter().enumerate() {
                if is808 {
                    self.set_step808_instrument(instrument, step, v != 0);
                } else {
                    self.set_step909_instrument(instrument, step, v);
                }
            }
        }
        let machine = if is808 { "tr808" } else { "tr909" };
        let prefix = format!("{machine}.");
        let mut ids = self.knob_ids_with_prefix(&prefix);
        ids.sort();
        for id in ids {
            let name = &id[prefix.len()..];
            let p = preset
                .knobs
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(500, |&(_, p)| p);
            self.set_knob(&id, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knob_names(p: &Panel, machine: &str) -> Vec<String> {
        let prefix = format!("{machine}.");
        p.knob_ids_with_prefix(&prefix)
            .into_iter()
            .map(|id| id[prefix.len()..].to_string())
            .collect()
    }

    #[test]
    fn presets_are_well_formed() {
        let panel = Panel::new();
        for (machine, list, is808) in [
            ("tr808", &PRESETS_808, true),
            ("tr909", &PRESETS_909, false),
        ] {
            let knobs = knob_names(&panel, machine);
            let mut names = Vec::new();
            for preset in list {
                assert!(
                    !names.contains(&preset.name),
                    "{machine}: {} twice",
                    preset.name
                );
                names.push(preset.name);
                for &(instrument, row) in preset.rows {
                    assert!(instrument < 12, "{}: instrument {instrument}", preset.name);
                    assert_eq!(row.len(), 16, "{}: row {instrument}", preset.name);
                    let allowed: &[u8] = match (is808, instrument) {
                        (true, _) | (false, AC) => b".x",
                        (false, _) => b".oxf",
                    };
                    assert!(
                        row.bytes().all(|c| allowed.contains(&c)),
                        "{}: row {instrument} {row}",
                        preset.name
                    );
                }
                for &(name, p) in preset.knobs {
                    assert!(
                        knobs.iter().any(|k| k == name),
                        "{}: knob {name}",
                        preset.name
                    );
                    assert!((0..=1000).contains(&p), "{}: {name} {p}", preset.name);
                }
                if !is808 {
                    let steps = preset_steps(preset, false);
                    for (step, (ch, oh)) in steps[CH_909].iter().zip(steps[OH_909]).enumerate() {
                        assert!(
                            *ch == 0 || oh == 0,
                            "{}: CH and OH on step {}",
                            preset.name,
                            step + 1
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn load_preset_writes_steps_length_shuffle_and_knobs() {
        for (row, list) in [(2, &PRESETS_808), (3, &PRESETS_909)] {
            for preset in list {
                let mut p = Panel::new();
                p.step_pattern_len(row, p.rows[row].pattern, -5);
                let machine = if row == 2 { "tr808" } else { "tr909" };
                for name in knob_names(&p, machine) {
                    p.set_knob(&format!("{machine}.{name}"), 123);
                }
                p.load_drum_preset(row, preset);
                let pattern = p.rows[row].pattern as usize;
                assert_eq!(p.rows[row].len[pattern], 16, "{}", preset.name);
                assert_eq!(
                    p.rows[row].shuffle[pattern], preset.shuffle,
                    "{}",
                    preset.name
                );
                let want = preset_steps(preset, row == 2);
                for (instrument, want_row) in want.iter().enumerate() {
                    for (step, &want_value) in want_row.iter().enumerate() {
                        let got = if row == 2 {
                            u8::from(p.steps808[instrument][step])
                        } else {
                            p.steps909[instrument][step]
                        };
                        assert_eq!(got, want_value, "{}", preset.name);
                    }
                }
                for name in knob_names(&p, machine) {
                    let want = preset
                        .knobs
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map_or(500, |&(_, v)| v);
                    assert_eq!(
                        p.knob(&format!("{machine}.{name}")),
                        want,
                        "{}",
                        preset.name
                    );
                }
            }
        }
    }
}
