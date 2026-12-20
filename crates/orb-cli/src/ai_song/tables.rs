//! The AI song format's field tables (docs/ai_song_format.md sections 5 to 10): every key of
//! a section with its controller number, its kind of value and its default. The defaults are
//! the device constructors' blocks; the test `ai_song_import` checks them against the schema's.

/// The kind of a field's value.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// An integer in the range, the byte itself.
    Int(u8, u8),
    /// A boolean, the byte 0 or 1.
    Bool,
    /// One of the names; the byte is the name's index.
    Enum(&'static [&'static str]),
    /// A pattern name `A1`..`D8`, the byte 0..31.
    Pattern,
}

/// One key of a section.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub key: &'static str,
    /// The controller number, which is also the index in the chunk's parameter block.
    pub ctrl: u8,
    pub kind: Kind,
    pub def: u8,
}

const fn num(key: &'static str, ctrl: u8, def: u8) -> Field {
    Field {
        key,
        ctrl,
        kind: Kind::Int(0, 127),
        def,
    }
}

const fn int(key: &'static str, ctrl: u8, lo: u8, hi: u8, def: u8) -> Field {
    Field {
        key,
        ctrl,
        kind: Kind::Int(lo, hi),
        def,
    }
}

const fn flag(key: &'static str, ctrl: u8, def: u8) -> Field {
    Field {
        key,
        ctrl,
        kind: Kind::Bool,
        def,
    }
}

const fn pick(key: &'static str, ctrl: u8, names: &'static [&'static str], def: u8) -> Field {
    Field {
        key,
        ctrl,
        kind: Kind::Enum(names),
        def,
    }
}

const fn pat(ctrl: u8) -> Field {
    Field {
        key: "pattern",
        ctrl,
        kind: Kind::Pattern,
        def: 0,
    }
}

pub const TB303: [Field; 9] = [
    flag("on", 0, 1),
    pat(1),
    num("tune", 2, 64),
    num("cutoff", 3, 20),
    num("reso", 4, 90),
    num("envmod", 5, 20),
    num("decay", 6, 100),
    num("accent", 7, 64),
    pick("waveform", 8, &["saw", "square"], 0),
];

pub const TR808: [Field; 29] = [
    flag("on", 0, 1),
    pat(1),
    num("ac_level", 2, 40),
    num("bd_level", 3, 100),
    num("bd_tone", 4, 64),
    num("bd_decay", 5, 64),
    num("sd_level", 6, 100),
    num("sd_tone", 7, 64),
    num("sd_snappy", 8, 64),
    num("lt_level", 9, 100),
    num("lt_tuning", 10, 64),
    pick("lt_lc", 11, &["LC", "LT"], 0),
    num("mt_level", 12, 100),
    num("mt_tuning", 13, 64),
    pick("mt_mc", 14, &["MC", "MT"], 0),
    num("ht_level", 15, 100),
    num("ht_tuning", 16, 64),
    pick("ht_hc", 17, &["HC", "HT"], 0),
    num("rs_level", 18, 100),
    pick("rs_cl", 19, &["CL", "RS"], 0),
    num("cp_level", 20, 100),
    pick("cp_ma", 21, &["MA", "CP"], 0),
    num("cb_level", 22, 100),
    num("cy_level", 23, 100),
    num("cy_tone", 24, 0),
    num("cy_decay", 25, 100),
    num("oh_level", 26, 100),
    num("oh_decay", 27, 100),
    num("ch_level", 28, 100),
];

pub const TR909: [Field; 30] = [
    flag("on", 0, 1),
    pat(1),
    num("ac_level", 2, 32),
    num("bd_level", 3, 100),
    num("bd_tune", 4, 64),
    num("bd_attack", 5, 64),
    num("bd_decay", 6, 127),
    num("sd_level", 7, 100),
    num("sd_tune", 8, 64),
    num("sd_tone", 9, 64),
    num("sd_snappy", 10, 64),
    num("lt_level", 11, 100),
    num("lt_tune", 12, 64),
    num("lt_decay", 13, 127),
    num("mt_level", 14, 100),
    num("mt_tune", 15, 64),
    num("mt_decay", 16, 127),
    num("ht_level", 17, 100),
    num("ht_tune", 18, 64),
    num("ht_decay", 19, 127),
    num("rs_level", 20, 100),
    num("cp_level", 21, 100),
    num("hh_level", 22, 100),
    num("ch_decay", 23, 32),
    num("oh_decay", 24, 127),
    num("cc_level", 25, 100),
    num("cc_tune", 26, 64),
    num("rc_level", 27, 100),
    num("rc_tune", 28, 64),
    num("flam", 29, 64),
];

pub const DELAY: [Field; 5] = [
    flag("on", 0, 1),
    int("steps", 1, 1, 32, 3),
    pick("mode", 2, &["triplet", "sixteenth"], 1),
    num("feedback", 3, 80),
    num("pan", 4, 64),
];

pub const DIST: [Field; 3] = [flag("on", 0, 1), num("amount", 1, 70), num("shape", 2, 0)];

pub const PCF: [Field; 7] = [
    flag("on", 0, 1),
    num("freq", 1, 70),
    num("q", 2, 64),
    num("amt", 3, 40),
    num("wave", 4, 24),
    num("dec", 5, 90),
    pick("mode", 6, &["bp", "lp"], 1),
];

pub const COMP: [Field; 3] = [
    flag("on", 0, 1),
    num("ratio", 1, 70),
    num("threshold", 2, 64),
];

/// A section of the document that has a track: the four machines and the four effects.
pub struct Sec {
    pub name: &'static str,
    /// The index in `rbs::TRACK_NAMES`.
    pub track: usize,
    pub fields: &'static [Field],
    /// The first automatable field: the machines' `on` and `pattern` belong to the arrangement.
    pub auto_from: usize,
    /// The section holds `patterns`.
    pub patterns: bool,
}

pub const SECS: [Sec; 8] = [
    Sec {
        name: "tb303_1",
        track: 1,
        fields: &TB303,
        auto_from: 2,
        patterns: true,
    },
    Sec {
        name: "tb303_2",
        track: 2,
        fields: &TB303,
        auto_from: 2,
        patterns: true,
    },
    Sec {
        name: "tr808",
        track: 3,
        fields: &TR808,
        auto_from: 2,
        patterns: true,
    },
    Sec {
        name: "tr909",
        track: 4,
        fields: &TR909,
        auto_from: 2,
        patterns: true,
    },
    Sec {
        name: "delay",
        track: 5,
        fields: &DELAY,
        auto_from: 0,
        patterns: false,
    },
    Sec {
        name: "dist",
        track: 6,
        fields: &DIST,
        auto_from: 0,
        patterns: false,
    },
    Sec {
        name: "pcf",
        track: 7,
        fields: &PCF,
        auto_from: 0,
        patterns: false,
    },
    Sec {
        name: "comp",
        track: 8,
        fields: &COMP,
        auto_from: 0,
        patterns: false,
    },
];

/// The mixer's routing names; the byte is the index (docs/ai_song_format.md section 9).
pub const COMP_ROUTES: [&str; 6] = ["off", "master", "tb303_1", "tb303_2", "tr808", "tr909"];
pub const PCF_ROUTES: [&str; 5] = ["off", "tb303_1", "tb303_2", "tr808", "tr909"];

/// The mixer channels' keys: `level`, `pan`, `delay_send` and `dist` are controllers
/// `6 + 6c + k`.
pub const CHANNEL_KEYS: [&str; 5] = ["on", "level", "pan", "delay_send", "dist"];

/// The drum rows, in the order of the `.rbs` columns.
pub const ROWS_808: [&str; 12] = [
    "ACC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB", "CY", "OH", "CH",
];
pub const ROWS_909: [&str; 12] = [
    "ACC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CC", "RC",
];

/// The sizes of the `preserve` members that hold a whole chunk body.
pub const PRESERVE_SIZES: [(&str, usize); 12] = [
    ("head", 256),
    ("glob", 512),
    ("usri", 712),
    ("mixr", 64),
    ("dely", 8),
    ("pcf", 12),
    ("dist", 8),
    ("comp", 8),
    ("tb303_1", 1097),
    ("tb303_2", 1097),
    ("tr808", 6238),
    ("tr909", 6239),
];

/// The names of the nine tracks as the `preserve.tracks` keys.
pub const PRESERVE_TRACKS: [&str; 9] = [
    "mixer", "tb303_1", "tb303_2", "tr808", "tr909", "delay", "dist", "pcf", "comp",
];
