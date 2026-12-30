//! The `.rbr` file (ReBirth Rack): a Master Rack preset.
//!
//! A TOML text with a format name and a version, then one table per stage of the rack. The
//! `.rbs` song is never touched by the rack: saving a song writes the preset next to it with
//! the same name and the extension `.rbr` (on or in bypass; not for a song that never used the
//! rack), and a song opened with a `.rbr` beside it gets the preset back. The same file is
//! what the rack's Load and Save buttons use for presets by hand.
//!
//! The reader starts from the rack's defaults, so a file without a key (an older version, a
//! hand edit) keeps the default for it, and every number is clamped to the range of its
//! control, so a hand-edited file cannot put the rack out of range. A version 3 file has an
//! `active` key (task-220): `false` is a rack saved in bypass; a file without it (versions 1
//! and 2, or a version 3 written before) is on.
//!
//! Version 2 adds ORB-LFO2000: an `lfo` table (`cross` and one table per LFO, `lfo1` and `lfo2`)
//! and an array of `[[cv]]` tables, one per cable (`from` the output jack's key, `to` the
//! control's registry key, `trim`). A version 1 file has neither: it loads with both LFOs off
//! and no cables. A cable that cannot be plugged is dropped and a trim out of range is clamped;
//! [`CableReport`] counts both so the status bar can say so. An optional `cv_trim` table keeps
//! the trim knobs of the CV inputs that are not at the default 50 % (`"eq.band3.freq" =
//! 0.25`, by registry key; [`RackCvTrims`]): without it every input is at 50 %.
//!
//! Version 3 (task-206, docs/modular_rack.md 8, docs/master_rack.md 2) is the modular patch: a
//! `rack` array of the movable modules by instance key (`"eq"`, `"eq#2"`, `"splitter"`), one
//! table per instance in the layout of version 2 (`["eq#2"]`), the `[[audio]]` cables
//! (`from`, `to` as `<instance>.<port>`) and instance keys in `[[cv]]` and `[cv_trim]`. A file
//! without `rack` (versions 1 and 2) is the default patch with its tables as the settings of
//! instance #1. The app reads and writes the whole rack, [`RackSettings`] with the trims of
//! every instance ([`read_rack`], [`write_rack`], task-207).
//!
//! Version 4 (task-235, decided in task-234) has no SUB CLEAN module: SUB CLEAN is ORB-EQ1's
//! input stage, a `sub_clean` table (`enabled`, `cutoff_hz`) inside each EQ's table
//! (`[eq.sub_clean]`, `["eq#2".sub_clean]`), and its CV inputs are `eq.sub_clean.enabled` and
//! `eq.sub_clean.cutoff_hz` (`eq#2.sub_clean.cutoff_hz`). A version 3 reader would drop the
//! SUB CLEANs of such a file, so it is a new version, which those readers refuse. Older files
//! are turned into this layout with the same sound before they are read (`migrate.rs`). The
//! writer writes version 4 for a rack without third-party modules.
//!
//! Version 5 (task-252, docs/third_party_modules.md 5) is a rack with third-party modules: their
//! instance keys (`acme.tapedelay`, `acme.tapedelay#2`) in `rack`, one table each, and cables
//! and trims to their ports and controls. Older apps refuse it, so that they do not drop the
//! modules. What the installed modules are is a [`Registry`]; one that is not there, or in
//! another version, is kept as it was read and passes the audio (`ext.rs`, [`RackModules`]).
//!
//! A cable the user gave a color (task-260) has an optional `color` by name in its `[[audio]]`
//! or `[[cv]]` table; the three fixed cables have theirs in `[fixed_cable_colors]`. The reader
//! takes only the keys it knows, so older apps open such a file and the version stays 4; an
//! unknown name is the automatic color.
//!
//! A machine's output (task-275) is a `from` of `[[audio]]`: `machine_303a.out`,
//! `machine_303b.out`, `machine_808.out`, `machine_909.out`. The machines are in every rack, so
//! `rack` does not list them, and an older app drops their cables with its notice.
//!
//! ORB-ClassComp's KEY IN (task-283) is a `to` of `[[audio]]`, `classcomp.key_in`, and the KEY's
//! position IN is `key_in = true` in its table, beside `key`, the position to go back to. Both
//! are written only when used, so the version stays: an older app drops the cable and ignores
//! the key, both with its notice, and its KEY is on `key`. A new name in `key` would have made
//! it refuse the whole file.
//!
//! What a file holds that is not read as it is (a clamped number, a value of the wrong type, an
//! unknown key or color name) is counted in [`CableReport`] for the status bar (task-221,
//! `check.rs`).

mod check;
mod colors;
mod ext;
mod migrate;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};

pub use colors::{Cable, CableColor, CableColors, FixedCable};
pub use ext::{MissingModule, ModuleState, RackModules, SavedModule, Version, Why, shape_of, spec};
pub use orb_modules::Registry;

use ext::Reading;
use orb_engine::master_rack::{
    CLASSCOMP_RATIO_INF, CV_DEFAULT_TRIM, Cartridge, CrushMode, CvSource, EQ_BANDS, EqTarget,
    INPUT_TRIM_MAX_DB, INPUT_TRIM_MIN_DB, KeySource, LFO_RATE_MAX_HZ, LFO_RATE_MIN_HZ,
    LFO_SHUFFLE_MAX, LfoUnitSettings, MACHINES, MAX_COPIES, MIXER_MAX_DB, MIXER_OFF_DB,
    MasterRackSettings, ModuleKind, ModuleRef, PatchError, PortRef, RackCvCable, RackCvPatch,
    RackPatch, RackSettings, RotorSpeed, SYNC_DIVISIONS, Waveform,
    params::{self, CvTarget, ExtControl, ExtParam, ParamRef, Unit},
};
use toml::{Table, Value};

/// The extension of a rack preset file, without the dot.
pub const EXTENSION: &str = "rbr";
/// The format name in the file's `format` key.
const FORMAT: &str = "OpenRB-F38 Master Rack";
/// The version written for a rack without third-party modules.
const VERSION: i64 = 4;
/// The version of a rack with them, the newest one that is read.
const VERSION_MODULES: i64 = 5;
/// The largest file that is read. A rack of 24 modules with 64 controls is under 1 MiB.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// The `.rbr` file that belongs to the song file `song`: the same folder and name.
pub fn sibling_path(song: &Path) -> PathBuf {
    song.with_extension(EXTENSION)
}

/// The preset opening the song `song` loads: its [`sibling_path`], when that is a file.
pub fn beside(song: &Path) -> Option<PathBuf> {
    Some(sibling_path(song)).filter(|f| f.is_file())
}

/// The text of the preset file for one bank (tests): the default patch with `settings` in
/// bank 1, every input's trim at 50 % (but the plugged cables').
pub fn to_text(settings: &MasterRackSettings) -> String {
    to_text_rack(&RackSettings::from_panel(settings), &RackCvTrims::default())
}

/// The tables of one instance's settings (`eq` with its `sub_clean`, ..., `mixer`, `lfo`), by
/// unit key, as the version 2 file laid them out but SUB CLEAN inside the EQ's (version 4).
fn bank_tables(settings: &MasterRackSettings) -> Table {
    let mut w = Writer(Table::new());

    let sc = &settings.sub_clean;
    let eq = &settings.eq;
    w.table("eq", |w| {
        w.table("sub_clean", |w| {
            w.flag("enabled", sc.enabled);
            w.num("cutoff_hz", sc.cutoff_hz);
        });
        w.flag("enabled", eq.enabled);
        w.num("output_db", eq.output_db);
        for (name, cut) in [("low_cut", &eq.low_cut), ("high_cut", &eq.high_cut)] {
            w.table(name, |w| {
                w.flag("enabled", cut.enabled);
                w.num("freq", cut.freq);
                w.flag("steep", cut.steep);
            });
        }
        let bands = eq
            .bands
            .iter()
            .map(|b| {
                let mut w = Writer(Table::new());
                w.flag("enabled", b.enabled);
                w.num("freq", b.freq);
                w.num("gain_db", b.gain_db);
                w.num("q", b.q);
                let target = match b.target {
                    EqTarget::Stereo => "stereo",
                    EqTarget::Mid => "mid",
                    EqTarget::Side => "side",
                };
                w.0.insert("target".into(), Value::String(target.into()));
                Value::Table(w.0)
            })
            .collect();
        w.0.insert("bands".into(), Value::Array(bands));
    });
    let st = &settings.stereo;
    w.table("stereo", |w| {
        w.flag("enabled", st.enabled);
        w.flag("bass_mono", st.bass_mono_enabled);
        w.num("bass_mono_hz", st.bass_mono_freq);
        w.num("width", st.width);
    });
    let v = &settings.vinyl;
    w.table("vinyl", |w| {
        w.flag("enabled", v.enabled);
        let cartridge = match v.cartridge {
            Cartridge::MovingMagnet => "moving_magnet",
            Cartridge::MovingCoil => "moving_coil",
            Cartridge::Ceramic => "ceramic",
            Cartridge::Shellac => "shellac",
        };
        w.0.insert("cartridge".into(), Value::String(cartridge.into()));
        w.num("crackle", v.crackle);
        w.num("density", v.density);
        w.num("hiss", v.hiss);
        w.num("rumble", v.rumble);
        w.num("wow", v.wow);
        w.num("flutter", v.flutter);
        w.num("wear", v.wear);
        w.flag("rpm45", v.rpm45);
        w.num("mix", v.mix);
    });
    let b = &settings.bitcrush;
    w.table("bitcrush", |w| {
        w.flag("enabled", b.enabled);
        let mode = match b.mode {
            CrushMode::Bitcrush => "bitcrush",
            CrushMode::HighCrush => "high_crush",
            CrushMode::SineCrush => "sine_crush",
        };
        w.0.insert("mode".into(), Value::String(mode.into()));
        w.num("rate", b.rate);
        w.num("bits", b.bits);
        w.num("mix", b.mix);
        w.num("level_db", b.level_db);
    });
    let ro = &settings.rotary;
    w.table("rotary", |w| {
        w.flag("enabled", ro.enabled);
        w.num("drive", ro.drive);
        w.flag("crunch", ro.crunch);
        w.num("xover_hz", ro.xover_hz);
        w.num("accel", ro.accel);
        w.flag("fast", ro.speed == RotorSpeed::Fast);
        w.flag("stop", ro.stop);
        w.num("slow_trim", ro.slow_trim);
        w.num("fast_trim", ro.fast_trim);
        w.num("auto_s", ro.auto_s);
        w.num("doppler", ro.doppler);
        w.num("blend", ro.blend);
        w.num("mic_distance", ro.mic_distance);
        w.num("mix", ro.mix);
        w.num("volume_db", ro.volume_db);
    });
    let sat = &settings.saturation;
    w.table("saturation", |w| {
        w.flag("enabled", sat.enabled);
        w.num("drive", sat.drive);
        w.num("warmth", sat.warmth);
        w.num("mix", sat.mix);
    });
    let c = &settings.compressor;
    w.table("compressor", |w| {
        w.flag("enabled", c.enabled);
        w.num("threshold_db", c.threshold_db);
        w.num("ratio", c.ratio);
        w.num("attack_ms", c.attack_ms);
        // negative: the automatic, program dependent release
        w.num("release_ms", c.release_ms);
        w.flag("sidechain_hpf", c.sidechain_hpf);
        w.num("sidechain_hz", c.sidechain_hz);
        w.num("makeup_db", c.makeup_db);
        w.num("mix", c.mix);
        w.num("knee_db", c.knee_db);
    });
    let cc = &settings.classcomp;
    w.table("classcomp", |w| {
        w.flag("enabled", cc.enabled);
        w.num("input_db", cc.input_db);
        w.num("threshold_db", cc.threshold_db);
        w.flag("soft_knee", cc.soft_knee);
        // CLASSCOMP_RATIO_INF (100) is ∞:1
        w.num("ratio", cc.ratio);
        w.num("attack_ms", cc.attack_ms);
        w.num("release_ms", cc.release_ms);
        w.flag("adapt_release", cc.adapt_release);
        let key = match cc.key {
            KeySource::Mix => "mix",
            KeySource::Tr808 => "tr808",
            KeySource::Tr909 => "tr909",
        };
        w.0.insert("key".into(), Value::String(key.into()));
        // only when on: a rack that does not use it is written as before there was a KEY IN
        if cc.key_in {
            w.flag("key_in", true);
        }
        w.flag("sidechain", cc.sidechain);
        w.flag("solo", cc.solo);
        w.num("output_db", cc.output_db);
    });
    let l = &settings.limiter;
    w.table("limiter", |w| {
        w.flag("enabled", l.enabled);
        w.num("boost_db", l.boost_db);
        w.num("ceiling_db", l.ceiling_db);
        w.num("release_ms", l.release_ms);
        w.flag("true_peak", l.true_peak);
        w.flag("soft_clip", l.soft_clip);
        w.num("soft_clip_amount", l.soft_clip_amount);
    });

    w.table("mixer", |w| {
        for (i, ch) in settings.mixer.ch.iter().enumerate() {
            w.table(&format!("ch{}", i + 1), |w| {
                w.num("level_db", ch.level_db);
                w.num("pan", ch.pan);
            });
        }
    });
    w.0.insert("lfo".into(), Value::Table(lfo_to_table(&settings.lfo)));
    w.0
}

/// The text of the preset file for the whole rack: the patch, the settings of each module
/// instance in it, the CV cables and the CV inputs' `trims` (the cables' trims are their
/// inputs'). Version 4. With every cable in its automatic color. A third-party module is not
/// written: it needs [`to_text_with`].
pub fn to_text_rack(settings: &RackSettings, trims: &RackCvTrims) -> String {
    to_text_colored(settings, trims, &CableColors::default())
}

/// [`to_text_rack`] with the chosen `colors` on their cables.
pub fn to_text_colored(
    settings: &RackSettings,
    trims: &RackCvTrims,
    colors: &CableColors,
) -> String {
    to_text_with(settings, trims, colors, &RackModules::default())
}

/// [`to_text_colored`] with the rack's third-party `modules`. Version 5 when it has one of
/// them, else version 4.
pub fn to_text_with(
    settings: &RackSettings,
    trims: &RackCvTrims,
    colors: &CableColors,
    modules: &RackModules,
) -> String {
    let mut root = Table::new();
    let third_party = modules.of(&settings.patch).next().is_some();
    let version = if third_party {
        VERSION_MODULES
    } else {
        VERSION
    };
    root.insert("format".into(), Value::String(FORMAT.into()));
    root.insert("version".into(), Value::Integer(version));
    // on or in bypass (task-220); a file without the key is on
    root.insert("active".into(), Value::Boolean(settings.active));
    let mut w = Writer(root);
    w.num("input_trim_db", settings.banks[0].input_trim_db);
    // a file without the key has PAD off (task-268)
    w.flag("input_pad", settings.banks[0].input_pad);
    let (rack, mut audio) = patch_to_values(&settings.patch, modules);
    let cables = settings.patch.cables().filter(|&(f, t)| {
        let written = |p, out| any_port_key(&settings.patch, modules, p, out).is_some();
        written(f, true) && written(t, false)
    });
    add_colors(
        &mut audio,
        cables.map(|(f, t)| colors.get(Cable::Audio(f, t))),
    );
    let mut fixed = Table::new();
    for c in FixedCable::ALL {
        if let Some(color) = colors.get(Cable::Fixed(c)) {
            fixed.insert(c.key().into(), Value::String(color.key().into()));
        }
    }
    if !fixed.is_empty() {
        w.0.insert("fixed_cable_colors".into(), Value::Table(fixed));
    }
    w.0.insert("rack".into(), rack);
    w.0.insert("audio".into(), audio);
    for &m in settings.patch.modules() {
        if let Some(unit) = m.kind.unit() {
            let mut tables = bank_tables(&settings.banks[m.inst as usize]);
            if let Some(t) = tables.remove(unit.key()) {
                w.0.insert(module_key(m), t);
            }
        }
    }
    for (key, table) in ext::tables(settings, modules) {
        w.0.insert(key, Value::Table(table));
    }
    if let Some(cv) = cables_to_value(settings, modules, colors) {
        w.0.insert("cv".into(), cv);
    }
    let trims = trims.clone().with_cables(&settings.cv);
    let mut table = match cv_trims_to_value(&trims) {
        Some(Value::Table(t)) => t,
        _ => Table::new(),
    };
    let entries = ext::trim_entries(&settings.patch, modules, &trims, CV_DEFAULT_TRIM);
    for (key, trim) in entries {
        match trim {
            Ok(t) => {
                let mut w = Writer(std::mem::take(&mut table));
                w.num(&key, t);
                table = w.0;
            }
            Err(kept) => {
                table.insert(key, kept);
            }
        }
    }
    if !table.is_empty() {
        w.0.insert("cv_trim".into(), Value::Table(table));
    }
    let body = toml::to_string(&w.0).unwrap_or_default();
    format!("# OpenRB-F38 Master Rack preset (.rbr). Edit with care: values are clamped.\n{body}")
}

/// Puts each of `colors` that is one on its cable's table in the array `cables`.
fn add_colors(cables: &mut Value, colors: impl Iterator<Item = Option<CableColor>>) {
    let Value::Array(items) = cables else { return };
    for (item, color) in items.iter_mut().zip(colors) {
        if let (Value::Table(t), Some(color)) = (item, color) {
            t.insert("color".into(), Value::String(color.key().into()));
        }
    }
}

/// The colors the file `root` gives to the cables of `rack` (as read from it). The first table
/// of a cable wins; a color of no cable or of no name we know is left out. A name we do not
/// know on a plugged cable is counted in `report`, once per cable; not on an `audio` table of a
/// file without a `rack` array (`has_rack`), whose cables are not read.
fn colors_from_root(
    root: &Table,
    rack: &RackSettings,
    modules: &RackModules,
    has_rack: bool,
    report: &mut CableReport,
) -> CableColors {
    let mut colors = CableColors::default();
    let mut counted = Vec::new();
    for (array, audio) in [("audio", true), ("cv", false)] {
        let Some(Value::Array(items)) = root.get(array) else {
            continue;
        };
        for item in items {
            let key = |k: &str| item.get(k).and_then(Value::as_str);
            let cable = if audio {
                let port =
                    |k: &str, out| port_from_key(k, out).or_else(|| ext::port_of(modules, k, out));
                let from = key("from").and_then(|k| port(k, true));
                let to = key("to").and_then(|k| port(k, false));
                from.zip(to).map(|(f, t)| Cable::Audio(f, t))
            } else {
                let from = key("from").and_then(CvSource::from_key);
                let to = key("to").and_then(ParamRef::from_key);
                from.zip(to).map(|(f, t)| Cable::Cv(f, t))
            };
            let Some(cable) = cable.filter(|c| c.plugged(rack)) else {
                continue;
            };
            if colors.get(cable).is_none() {
                colors.set(cable, key("color").and_then(CableColor::from_key));
            }
            // a CV table whose trim is no number is a dropped cable, counted as one
            let dropped = !audio
                && item.get("trim").is_some_and(|t| match t {
                    Value::Float(f) => f.is_nan(),
                    Value::Integer(_) => false,
                    _ => true,
                });
            if (has_rack || !audio) && !dropped && !counted.contains(&cable) {
                counted.push(cable);
                check::cable_color(item.get("color"), report);
            }
        }
    }
    let fixed = root.get("fixed_cable_colors");
    for c in FixedCable::ALL {
        let name = fixed.and_then(|t| t.get(c.key())).and_then(Value::as_str);
        colors.set(Cable::Fixed(c), name.and_then(CableColor::from_key));
    }
    colors
}

/// Bank 1 of a preset file with the rack on and the CV cables between the instances #1, as a
/// one-bank `MasterRackSettings` (tests of the bank layout), with the count of what was
/// dropped or clamped.
pub fn from_text_report(text: &str) -> Result<(MasterRackSettings, CableReport), String> {
    use orb_engine::master_rack::{CvCable, CvPatch};
    let (rack, _, report) = from_text_rack(text)?;
    let mut bank = rack.banks[0];
    bank.active = true;
    bank.cables = CvPatch::default();
    for c in rack.cv.cables() {
        let Some(to) = c.to.param() else { continue };
        if c.from.inst() == 0 && to.inst() == 0 {
            let _ = bank.cables.plug(CvCable {
                from: c.from.out(),
                to: to.id(),
                trim: c.trim,
            });
        }
    }
    Ok((bank, report))
}

/// [`from_text_report`] without the report (tests).
pub fn from_text(text: &str) -> Result<MasterRackSettings, String> {
    from_text_report(text).map(|(s, _)| s)
}

/// The rack when it is new (File > New, a song without a rack preset, the app's start): the
/// default patch, no copies, every control at its default (both LFOs on: no cable is plugged, so
/// they modulate nothing, task-266), no CV cable and the rack in bypass, as a fresh install's
/// rack. The one meaning of "default" for the app (task-215). Its CV inputs' trims are
/// [`RackCvTrims::default`].
pub fn default_rack() -> RackSettings {
    RackSettings::from_panel(&MasterRackSettings::default())
}

/// The whole rack of a preset file (versions 1 to 5), with the rack on, the CV inputs' trims
/// (a plugged cable's trim is its input's, so it wins over the table's) and the count of what
/// was dropped or clamped. With no module installed; the third-party modules of the file are
/// only in [`from_text_colored`]'s [`RackRead::modules`].
pub fn from_text_rack(text: &str) -> Result<(RackSettings, RackCvTrims, CableReport), String> {
    from_text_colored(text).map(|r| (r.settings, r.trims, r.report))
}

/// What a preset file holds.
#[derive(Debug)]
pub struct RackRead {
    pub settings: RackSettings,
    pub trims: RackCvTrims,
    pub colors: CableColors,
    /// The third-party modules, to be written with the rack.
    pub modules: RackModules,
    pub report: CableReport,
}

/// [`from_text_rack`] with the cables' chosen colors and the third-party modules, none of them
/// installed.
pub fn from_text_colored(text: &str) -> Result<RackRead, String> {
    from_text_with(text, &Registry::default())
}

/// [`from_text_colored`] with the installed modules of `registry`. It reads their drawings'
/// files ([`Registry::get`]): not on a thread that must not wait.
pub fn from_text_with(text: &str, registry: &Registry) -> Result<RackRead, String> {
    let (read, too_late) = read_text(text, registry, false)?;
    if too_late {
        // with a newer module's latency a cable of the file does not fit: such modules pass
        // the audio instead, so that no cable is lost
        return Ok(read_text(text, registry, true)?.0);
    }
    Ok(read)
}

/// The file's rack; also whether a cable to a module was refused for the latency.
fn read_text(
    text: &str,
    registry: &Registry,
    no_latency: bool,
) -> Result<(RackRead, bool), String> {
    let mut root: Table = text
        .parse()
        .map_err(|e| format!("not a rack preset (invalid TOML): {e}"))?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("not a rack preset (it is not an OpenRB-F38 Master Rack file)".into());
    }
    let version = match root.get("version").and_then(Value::as_integer) {
        Some(v) if v < 1 => return Err(format!("not a rack preset (version {v})")),
        Some(v) if v > VERSION_MODULES => {
            return Err(format!(
                "the preset is version {v}; this app reads up to {VERSION_MODULES}"
            ));
        }
        Some(v) => v,
        None => return Err("not a rack preset (no version)".into()),
    };
    let mut report = CableReport::default();
    if version < 4 {
        // SUB CLEAN modules into ORB-EQ1s, with the same sound (task-235)
        migrate::sub_clean_into_eq(&mut root, &mut report);
    }
    // without `rack` the file is the default patch (versions 1 and 2, or a version 3 by hand)
    let has_rack = matches!(root.get("rack"), Some(Value::Array(_)));
    if root.contains_key("rack") && !has_rack {
        // a `rack` that is not an array is one dropped entry, and the default patch
        report.modules_dropped += 1;
    }
    let mut third = Reading::new(registry, &root, no_latency);
    let third_party = (version >= VERSION_MODULES).then_some(&mut third);
    let (patch, too_late) = if has_rack {
        patch_from_values(
            root.get("rack"),
            root.get("audio"),
            third_party,
            &mut report,
        )
    } else {
        (RackPatch::default(), false)
    };
    if has_rack {
        // a table of an instance that is not in `rack` is ignored and counted
        for (key, v) in &root {
            let built_in =
                module_from_key(key).is_some_and(|m| m.kind.unit().is_some() && !patch.contains(m));
            let other = version >= VERSION_MODULES && v.is_table() && third.is_absent_instance(key);
            if built_in || other {
                report.modules_dropped += 1;
            }
        }
    }
    check::skipped(&root, version, &patch, has_rack, &mut report);
    let clamped = Cell::new(0);
    let mut rack = RackSettings::from_panel(&MasterRackSettings::default());
    // on unless a version 3 file says `active = false` (a song saved in bypass, task-220)
    rack.active = version < 3 || root.get("active").and_then(Value::as_bool).unwrap_or(true);
    rack.patch = patch;
    for inst in 0..MAX_COPIES {
        // the file's tables of this instance, under the unit keys the bank reader knows
        let mut src = Table::new();
        if inst == 0 {
            // MASTER IN's keys, at the top of the file
            for key in ["input_trim_db", "input_pad"] {
                if let Some(v) = root.get(key) {
                    src.insert(key.into(), v.clone());
                }
            }
        }
        for kind in ModuleKind::MOVABLE {
            let m = ModuleRef::new(kind, inst as u8);
            let (Some(unit), true) = (kind.unit(), patch.contains(m)) else {
                continue;
            };
            if let Some(t) = root.get(&module_key(m)) {
                src.insert(unit.key().into(), t.clone());
            }
        }
        // a bank no module uses keeps the defaults (a third-party module's number is a slot)
        let uses = |m: &ModuleRef| m.kind != ModuleKind::Ext && m.inst as usize == inst;
        if inst == 0 || patch.modules().iter().any(uses) {
            rack.banks[inst] = read_bank(&src, version, &clamped)?;
        }
    }
    report.values_clamped += clamped.get();
    third.panels(&mut rack, &mut report);
    let mut trims = RackCvTrims::default();
    if version >= 2 {
        let cv;
        (cv, report) = cables_from_value(root.get("cv"), &patch, Some(&mut third), report);
        rack.cv = cv;
        trims = cv_trims_from_value(root.get("cv_trim"), Some(&mut third), &mut report)
            .with_cables(&rack.cv);
    }
    let modules = third.modules;
    let colors = colors_from_root(&root, &rack, &modules, has_rack, &mut report);
    let read = RackRead {
        settings: rack,
        trims,
        colors,
        modules,
        report,
    };
    Ok((read, too_late && !no_latency))
}

/// One instance's settings from its tables (`src` holds them by unit key; `input_trim_db` and
/// `input_pad` for instance #1), over the defaults; the numbers clamped are counted in
/// `clamped`.
fn read_bank(
    root: &Table,
    version: i64,
    clamped: &Cell<usize>,
) -> Result<MasterRackSettings, String> {
    let mut s = MasterRackSettings {
        active: false,
        ..Default::default()
    };
    let r = Reader(Some(root), clamped);
    let (lo, hi) = (INPUT_TRIM_MIN_DB, INPUT_TRIM_MAX_DB);
    r.num("input_trim_db", &mut s.input_trim_db, lo, hi);
    r.flag("input_pad", &mut s.input_pad);

    let eq = r.sub("eq");
    // SUB CLEAN, the EQ's input stage (version 4; older files are migrated to it)
    let sc = eq.sub("sub_clean");
    sc.flag("enabled", &mut s.sub_clean.enabled);
    sc.num("cutoff_hz", &mut s.sub_clean.cutoff_hz, 15.0, 60.0);

    eq.flag("enabled", &mut s.eq.enabled);
    eq.num("output_db", &mut s.eq.output_db, -12.0, 12.0);
    for (name, cut, lo, hi) in [
        ("low_cut", &mut s.eq.low_cut, 20.0, 400.0),
        ("high_cut", &mut s.eq.high_cut, 3000.0, 20000.0),
    ] {
        let c = eq.sub(name);
        c.flag("enabled", &mut cut.enabled);
        c.num("freq", &mut cut.freq, lo, hi);
        c.flag("steep", &mut cut.steep);
    }
    if let Some(Value::Array(bands)) = eq.0.and_then(|t| t.get("bands")) {
        for (band, v) in s.eq.bands.iter_mut().zip(bands).take(EQ_BANDS) {
            let b = Reader(v.as_table(), clamped);
            b.flag("enabled", &mut band.enabled);
            b.num("freq", &mut band.freq, 20.0, 20000.0);
            b.num("gain_db", &mut band.gain_db, -12.0, 12.0);
            b.num("q", &mut band.q, 0.3, 10.0);
            let name = v.get("target").and_then(Value::as_str);
            band.target = match name {
                Some("mid") => EqTarget::Mid,
                Some("side") => EqTarget::Side,
                Some("stereo") | None => EqTarget::Stereo,
                Some(other) => return Err(format!("unknown EQ band target {other:?}")),
            };
        }
    }

    let st = r.sub("stereo");
    st.flag("enabled", &mut s.stereo.enabled);
    st.flag("bass_mono", &mut s.stereo.bass_mono_enabled);
    st.num("bass_mono_hz", &mut s.stereo.bass_mono_freq, 40.0, 250.0);
    st.num("width", &mut s.stereo.width, 0.0, 2.0);

    let v = r.sub("vinyl");
    v.flag("enabled", &mut s.vinyl.enabled);
    s.vinyl.cartridge = match v.0.and_then(|t| t.get("cartridge")).and_then(Value::as_str) {
        Some("moving_magnet") | None => Cartridge::MovingMagnet,
        Some("moving_coil") => Cartridge::MovingCoil,
        Some("ceramic") => Cartridge::Ceramic,
        Some("shellac") => Cartridge::Shellac,
        Some(other) => return Err(format!("unknown vinyl cartridge {other:?}")),
    };
    for (key, out) in [
        ("crackle", &mut s.vinyl.crackle),
        ("density", &mut s.vinyl.density),
        ("hiss", &mut s.vinyl.hiss),
        ("rumble", &mut s.vinyl.rumble),
        ("wow", &mut s.vinyl.wow),
        ("flutter", &mut s.vinyl.flutter),
        ("wear", &mut s.vinyl.wear),
        ("mix", &mut s.vinyl.mix),
    ] {
        v.num(key, out, 0.0, 1.0);
    }
    v.flag("rpm45", &mut s.vinyl.rpm45);

    let b = r.sub("bitcrush");
    b.flag("enabled", &mut s.bitcrush.enabled);
    s.bitcrush.mode = match b.0.and_then(|t| t.get("mode")).and_then(Value::as_str) {
        Some("bitcrush") | None => CrushMode::Bitcrush,
        Some("high_crush") => CrushMode::HighCrush,
        Some("sine_crush") => CrushMode::SineCrush,
        Some(other) => return Err(format!("unknown bitcrush mode {other:?}")),
    };
    b.num("rate", &mut s.bitcrush.rate, 0.0, 1.0);
    b.num("bits", &mut s.bitcrush.bits, 1.0, 16.0);
    b.num("mix", &mut s.bitcrush.mix, 0.0, 1.0);
    b.num("level_db", &mut s.bitcrush.level_db, -24.0, 6.0);

    let ro = r.sub("rotary");
    let rs = &mut s.rotary;
    ro.flag("enabled", &mut rs.enabled);
    ro.num("drive", &mut rs.drive, 0.0, 1.0);
    ro.flag("crunch", &mut rs.crunch);
    ro.num("xover_hz", &mut rs.xover_hz, 200.0, 2000.0);
    ro.num("accel", &mut rs.accel, 0.0, 1.0);
    let mut fast = rs.speed == RotorSpeed::Fast;
    ro.flag("fast", &mut fast);
    rs.speed = if fast {
        RotorSpeed::Fast
    } else {
        RotorSpeed::Slow
    };
    ro.flag("stop", &mut rs.stop);
    ro.num("slow_trim", &mut rs.slow_trim, -1.0, 1.0);
    ro.num("fast_trim", &mut rs.fast_trim, -1.0, 1.0);
    ro.num("auto_s", &mut rs.auto_s, 0.0, 30.0);
    ro.num("doppler", &mut rs.doppler, 0.0, 1.0);
    ro.num("blend", &mut rs.blend, 0.0, 1.0);
    ro.num("mic_distance", &mut rs.mic_distance, 0.0, 1.0);
    ro.num("mix", &mut rs.mix, 0.0, 1.0);
    ro.num("volume_db", &mut rs.volume_db, -24.0, 12.0);

    let sat = r.sub("saturation");
    sat.flag("enabled", &mut s.saturation.enabled);
    sat.num("drive", &mut s.saturation.drive, 0.0, 10.0);
    sat.num("warmth", &mut s.saturation.warmth, 0.0, 1.0);
    sat.num("mix", &mut s.saturation.mix, 0.0, 1.0);

    let c = r.sub("compressor");
    c.flag("enabled", &mut s.compressor.enabled);
    c.num("threshold_db", &mut s.compressor.threshold_db, -40.0, 0.0);
    c.num("ratio", &mut s.compressor.ratio, 1.0, 20.0);
    c.num("attack_ms", &mut s.compressor.attack_ms, 0.1, 100.0);
    c.num("release_ms", &mut s.compressor.release_ms, -1.0, 2000.0);
    if s.compressor.release_ms < 0.0 {
        s.compressor.release_ms = -1.0;
    } else {
        // the shortest release is 10 ms
        if s.compressor.release_ms < 10.0 {
            clamped.set(clamped.get() + 1);
        }
        s.compressor.release_ms = s.compressor.release_ms.max(10.0);
    }
    c.flag("sidechain_hpf", &mut s.compressor.sidechain_hpf);
    c.num("sidechain_hz", &mut s.compressor.sidechain_hz, 20.0, 300.0);
    c.num("makeup_db", &mut s.compressor.makeup_db, 0.0, 24.0);
    c.num("mix", &mut s.compressor.mix, 0.0, 1.0);
    c.num("knee_db", &mut s.compressor.knee_db, 0.0, 24.0);

    let cc = r.sub("classcomp");
    let cs = &mut s.classcomp;
    cc.flag("enabled", &mut cs.enabled);
    cc.num("input_db", &mut cs.input_db, -12.0, 12.0);
    cc.num("threshold_db", &mut cs.threshold_db, -36.0, 0.0);
    cc.flag("soft_knee", &mut cs.soft_knee);
    cc.num("ratio", &mut cs.ratio, 1.0, CLASSCOMP_RATIO_INF);
    cc.num("attack_ms", &mut cs.attack_ms, 0.1, 100.0);
    cc.num("release_ms", &mut cs.release_ms, 10.0, 1000.0);
    cc.flag("adapt_release", &mut cs.adapt_release);
    cs.key = match cc.0.and_then(|t| t.get("key")).and_then(Value::as_str) {
        Some("mix") | None => KeySource::Mix,
        Some("tr808") => KeySource::Tr808,
        Some("tr909") => KeySource::Tr909,
        Some(other) => return Err(format!("unknown ORB-ClassComp key {other:?}")),
    };
    cc.flag("key_in", &mut cs.key_in);
    cc.flag("sidechain", &mut cs.sidechain);
    cc.flag("solo", &mut cs.solo);
    cc.num("output_db", &mut cs.output_db, -12.0, 24.0);

    let l = r.sub("limiter");
    l.flag("enabled", &mut s.limiter.enabled);
    l.num("boost_db", &mut s.limiter.boost_db, 0.0, 18.0);
    l.num("ceiling_db", &mut s.limiter.ceiling_db, -6.0, 0.0);
    l.num("release_ms", &mut s.limiter.release_ms, 5.0, 500.0);
    l.flag("true_peak", &mut s.limiter.true_peak);
    l.flag("soft_clip", &mut s.limiter.soft_clip);
    l.num(
        "soft_clip_amount",
        &mut s.limiter.soft_clip_amount,
        0.0,
        1.0,
    );

    let mx = r.sub("mixer");
    for (i, ch) in s.mixer.ch.iter_mut().enumerate() {
        let c = mx.sub(&format!("ch{}", i + 1));
        c.num("level_db", &mut ch.level_db, MIXER_OFF_DB, MIXER_MAX_DB);
        c.num("pan", &mut ch.pan, -1.0, 1.0);
    }

    // a version 1 file, or one without the `lfo` table, knows no LFO: both stay off
    s.lfo = lfo_off();
    if version >= 2
        && let Some(t) = r.sub("lfo").0
    {
        s.lfo = lfo_from_table(Some(t), MasterRackSettings::default().lfo, clamped)?;
    }
    Ok(s)
}

/// ORB-LFO2000 with both LFOs off (the state of a file or settings without an `lfo` table).
pub fn lfo_off() -> LfoUnitSettings {
    let mut unit = LfoUnitSettings::default();
    for l in &mut unit.lfo {
        l.on = false;
    }
    unit
}

/// What reading a file changed: what could not be used was dropped or ignored, what was out of
/// range was clamped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CableReport {
    /// The cables dropped: an unknown output or control key, a trim that is not a number, or
    /// an output or control that already has a cable.
    pub dropped: usize,
    /// The cables kept, and the inputs' trims (`cv_trim`) read, with a trim clamped to -1..1.
    pub clamped: usize,
    /// The entries of the `cv_trim` table dropped: a key that is no control, or a value that
    /// is not a number.
    pub trims_dropped: usize,
    /// The `rack` entries dropped (an unknown, repeated, fixed or past-the-limit module) and
    /// the tables of instances that are not in `rack`, ignored.
    pub modules_dropped: usize,
    /// The kinds of the `rack` entries dropped that this app does not have, one for each such
    /// entry (all of them counted in `modules_dropped`).
    pub unknown_modules: Vec<String>,
    /// The `[[audio]]` cables dropped: an unknown port, a port that already has a cable, a
    /// cycle, a module that is not in the rack.
    pub audio_dropped: usize,
    /// The numbers of the modules' controls clamped to their range.
    pub values_clamped: usize,
    /// The values ignored: of the wrong type, not finite, past the end of a list, or a cable
    /// color with an unknown name.
    pub values_ignored: usize,
    /// The keys and tables ignored because the app does not know them.
    pub unknown_keys: usize,
    /// The third-party modules that do not run, one for each id and version.
    pub missing: Vec<MissingModule>,
    /// The controls the installed version of a module does not have, kept in the file.
    pub unknown_controls: usize,
}

impl CableReport {
    /// A sentence for the status bar, empty when the file was read as it is.
    pub fn note(&self) -> String {
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut parts = Vec::new();
        let n = self.missing.len();
        if n > 0 {
            // the first few by name: a status bar is one line
            let named: Vec<String> = self.missing.iter().take(3).map(|m| m.to_string()).collect();
            let more = match n - named.len() {
                0 => String::new(),
                k => format!(" and {k} more"),
            };
            let named = named.join(", ");
            parts.push(format!(
                "{n} module{} not installed: {named}{more}",
                plural(n)
            ));
        }
        let k = self.unknown_controls;
        if k > 0 {
            parts.push(format!("{k} unknown control{} kept", plural(k)));
        }
        let m = self.modules_dropped;
        if m > 0 {
            parts.push(format!("{m} module{} dropped", plural(m)));
        }
        let a = self.audio_dropped;
        if a > 0 {
            parts.push(format!("{a} audio cable{} dropped", plural(a)));
        }
        let d = self.dropped;
        if d > 0 {
            parts.push(format!("{d} CV cable{} dropped", plural(d)));
        }
        let t = self.trims_dropped;
        if t > 0 {
            parts.push(format!("{t} CV trim{} dropped", plural(t)));
        }
        let c = self.clamped;
        if c > 0 {
            // "CV" unless a part about cables or modules says what the trims are
            let others = self.modules_dropped + self.audio_dropped;
            let cv = if others + self.dropped + self.trims_dropped == 0 {
                "CV "
            } else {
                ""
            };
            parts.push(format!("{c} {cv}trim{} clamped", plural(c)));
        }
        let v = self.values_clamped;
        if v > 0 {
            parts.push(format!("{v} value{} clamped", plural(v)));
        }
        let i = self.values_ignored;
        if i > 0 {
            parts.push(format!("{i} invalid value{} ignored", plural(i)));
        }
        let u = self.unknown_keys;
        if u > 0 {
            parts.push(format!("{u} unknown key{} ignored", plural(u)));
        }
        parts.join(", ")
    }
}

/// What a file of `rack` with `modules` leaves out of what the app holds, for the status bar
/// after a save; empty when it holds all of it.
pub fn save_note(rack: &RackSettings, modules: &RackModules) -> String {
    match ext::given_way(rack, modules) {
        0 => String::new(),
        1 => "1 kept CV cable not saved: its LFO output has another cable".into(),
        n => format!("{n} kept CV cables not saved: their LFO outputs have other cables"),
    }
}

/// The status message of a preset loaded from `path`, with the report's note when something
/// was dropped, clamped or ignored, and "in bypass" when the file says the rack was saved in
/// bypass.
pub fn loaded_message(path: &Path, report: &CableReport, active: bool) -> String {
    let note = report.note();
    let state = if active { "" } else { " in bypass" };
    if note.is_empty() {
        format!("Master Rack preset loaded{state}: {}", path.display())
    } else {
        format!(
            "Master Rack preset loaded{state}: {} ({note})",
            path.display()
        )
    }
}

/// The key of a waveform in the file.
fn waveform_key(w: Waveform) -> &'static str {
    match w {
        Waveform::Sine => "sine",
        Waveform::Triangle => "triangle",
        Waveform::SawUp => "saw_up",
        Waveform::SawDown => "saw_down",
        Waveform::Square => "square",
        Waveform::RandomStep => "random_step",
        Waveform::RandomSmooth => "random_smooth",
    }
}

/// The `lfo` table of ORB-LFO2000's controls.
pub fn lfo_to_table(unit: &LfoUnitSettings) -> Table {
    let mut w = Writer(Table::new());
    w.num("cross", unit.cross);
    for (i, l) in unit.lfo.iter().enumerate() {
        w.table(&format!("lfo{}", i + 1), |w| {
            w.flag("on", l.on);
            w.num("rate_hz", l.rate_hz);
            w.flag("sync", l.sync);
            let division = Value::Integer(l.division as i64);
            w.0.insert("division".into(), division);
            let waveform = Value::String(waveform_key(l.waveform).into());
            w.0.insert("waveform".into(), waveform);
            w.num("level", l.level);
            w.num("phase_deg", l.phase_deg);
            w.num("shuffle", l.shuffle);
            w.num("lag", l.lag);
        });
    }
    w.0
}

/// ORB-LFO2000's controls from an `lfo` table over `base`: a missing key keeps `base`'s value,
/// numbers are clamped and counted in `clamped`; an unknown waveform is an error.
fn lfo_from_table(
    t: Option<&Table>,
    base: LfoUnitSettings,
    clamped: &Cell<usize>,
) -> Result<LfoUnitSettings, String> {
    let mut unit = base;
    let r = Reader(t, clamped);
    r.num("cross", &mut unit.cross, -1.0, 1.0);
    for (i, l) in unit.lfo.iter_mut().enumerate() {
        let r = r.sub(&format!("lfo{}", i + 1));
        r.flag("on", &mut l.on);
        r.num("rate_hz", &mut l.rate_hz, LFO_RATE_MIN_HZ, LFO_RATE_MAX_HZ);
        r.flag("sync", &mut l.sync);
        let mut division = l.division as f32;
        let last = (SYNC_DIVISIONS.len() - 1) as f32;
        r.num("division", &mut division, 0.0, last);
        l.division = division.round() as u8;
        let name = r.0.and_then(|t| t.get("waveform")).and_then(Value::as_str);
        if let Some(name) = name {
            l.waveform = Waveform::ALL
                .into_iter()
                .find(|w| waveform_key(*w) == name)
                .ok_or_else(|| format!("unknown LFO waveform {name:?}"))?;
        }
        r.num("level", &mut l.level, 0.0, 1.0);
        r.num("phase_deg", &mut l.phase_deg, 0.0, 360.0);
        r.num("shuffle", &mut l.shuffle, 0.0, LFO_SHUFFLE_MAX);
        r.num("lag", &mut l.lag, 0.0, 1.0);
    }
    Ok(unit)
}

/// The `[[cv]]` array of the cables, or none when there are none. A cable into a third-party
/// module is written when `modules` knows it, with the entries the reader kept aside.
fn cables_to_value(
    rack: &RackSettings,
    modules: &RackModules,
    colors: &CableColors,
) -> Option<Value> {
    let mut cables: Vec<Value> = rack
        .cv
        .cables()
        .filter_map(|&c| {
            let mut w = Writer(match c.to {
                CvTarget::Param(to) => {
                    let mut t = Table::new();
                    t.insert("from".into(), Value::String(c.from.key()));
                    t.insert("to".into(), Value::String(to.key()));
                    if let Some(color) = Cable::cv(c).and_then(|c| colors.get(c)) {
                        t.insert("color".into(), Value::String(color.key().into()));
                    }
                    t
                }
                CvTarget::Ext(to) => ext::cable_table(&rack.patch, modules, c.from, to)?,
            });
            w.num("trim", c.trim);
            Some(Value::Table(w.0))
        })
        .collect();
    let lfo = |inst| rack.patch.contains(ModuleRef::new(ModuleKind::Lfo, inst));
    cables.extend(ext::kept_cables(rack, modules, lfo).map(Value::Table));
    (!cables.is_empty()).then_some(Value::Array(cables))
}

/// The cables of a `cv` array (a missing or wrong-typed array is no cables), added to
/// `report`. A cable with an unknown key, a trim that is not a number, a jack that is taken
/// or an end whose module is not in `patch` is dropped; a missing trim is the default 50 %,
/// one out of range is clamped. [`CableReport`] counts both. `third` holds the third-party
/// modules of the file.
fn cables_from_value(
    value: Option<&Value>,
    rack: &RackPatch,
    mut third: Option<&mut Reading>,
    mut report: CableReport,
) -> (RackCvPatch, CableReport) {
    let mut patch = RackCvPatch::default();
    let Some(Value::Array(items)) = value else {
        return (patch, report);
    };
    for item in items {
        let key = |k: &str| item.get(k).and_then(Value::as_str);
        let from = key("from")
            .and_then(CvSource::from_key)
            .filter(|f| rack.contains(ModuleRef::new(ModuleKind::Lfo, f.inst())));
        let built_in = key("to")
            .and_then(ParamRef::from_key)
            .filter(|t| rack.contains(module_of(*t)));
        // a third-party control: the slot it is in, and the control if it has a jack
        let other = match (built_in, third.as_deref_mut(), key("to")) {
            (None, Some(third), Some(to)) => third.cv_target(to),
            _ => None,
        };
        let trim = number(item.get("trim"), CV_DEFAULT_TRIM);
        let to: Option<CvTarget> = match other {
            Some((_, target)) => target.map(CvTarget::Ext),
            None => built_in.map(CvTarget::Param),
        };
        let (Some(from), Some(trim)) = (from, trim) else {
            report.dropped += 1;
            continue;
        };
        let Some(to) = to else {
            match (other, third.as_deref_mut()) {
                // a control the installed module has no jack for: kept for the file
                (Some((slot, _)), Some(third)) => third.note_cable(slot, from, item, false),
                _ => report.dropped += 1,
            }
            continue;
        };
        let clamped = trim.clamp(-1.0, 1.0);
        let cable = RackCvCable {
            from,
            to,
            trim: clamped,
        };
        if patch.plug(cable).is_err() {
            report.dropped += 1;
            continue;
        }
        report.clamped += usize::from(clamped != trim);
        if let (Some((slot, _)), Some(third)) = (other, third.as_deref_mut()) {
            third.note_cable(slot, from, item, true);
        }
    }
    (patch, report)
}

/// A trim of a file: `default` when there is none, nothing when it is not a number.
fn number(v: Option<&Value>, default: f32) -> Option<f32> {
    let v = match v {
        None => Some(default),
        Some(Value::Float(f)) => Some(*f as f32),
        Some(Value::Integer(i)) => Some(*i as f32),
        Some(_) => None,
    };
    v.filter(|v| !v.is_nan())
}

/// The `cv_trim` table: the inputs whose trim is not the default 50 %, by registry key, or
/// none when every trim is the default. The third-party modules' are not in it.
pub fn cv_trims_to_value(trims: &RackCvTrims) -> Option<Value> {
    let mut w = Writer(Table::new());
    for r in params::refs() {
        let t = trims.get(r);
        if t != CV_DEFAULT_TRIM {
            w.num(&r.key(), t);
        }
    }
    (!w.0.is_empty()).then_some(Value::Table(w.0))
}

/// The trim knobs of the CV inputs of every module instance: one per control of the registry
/// and instance, and those of the third-party modules by slot. Task-191 makes the trim the
/// input's own setting, -1 to 1 (-100 to +100 %), 50 % by default. A cable carries its input's
/// trim (`RackCvCable::trim`); the knob of an input without a cable keeps its value here, for
/// the files.
#[derive(Debug, Clone, PartialEq)]
pub struct RackCvTrims {
    built_in: Vec<f32>,
    /// By slot and control (the ON switch first), the ones off the default.
    third_party: BTreeMap<(u8, u16), f32>,
}

impl Default for RackCvTrims {
    fn default() -> Self {
        Self {
            built_in: vec![CV_DEFAULT_TRIM; params::params().len() * MAX_COPIES],
            third_party: BTreeMap::new(),
        }
    }
}

impl RackCvTrims {
    fn slot(r: ParamRef) -> usize {
        r.inst() as usize * params::params().len() + r.id().index()
    }

    fn ext_slot(p: ExtParam) -> (u8, u16) {
        let control = match p.control {
            ExtControl::Active => 0,
            ExtControl::Nth(k) => u16::from(k) + 1,
        };
        (p.slot, control)
    }

    /// The trim of `r`'s input.
    pub fn get(&self, r: ParamRef) -> f32 {
        self.built_in[Self::slot(r)]
    }

    /// Sets the trim of `r`'s input, clamped to -1..1 (NaN is ignored).
    pub fn set(&mut self, r: ParamRef, trim: f32) {
        if !trim.is_nan() {
            self.built_in[Self::slot(r)] = trim.clamp(-1.0, 1.0);
        }
    }

    /// The trim of a third-party control's input.
    pub fn get_ext(&self, p: ExtParam) -> f32 {
        let trim = self.third_party.get(&Self::ext_slot(p));
        trim.copied().unwrap_or(CV_DEFAULT_TRIM)
    }

    /// [`RackCvTrims::set`] for a third-party control's input.
    pub fn set_ext(&mut self, p: ExtParam, trim: f32) {
        if !trim.is_nan() {
            let trim = trim.clamp(-1.0, 1.0);
            if trim == CV_DEFAULT_TRIM {
                self.third_party.remove(&Self::ext_slot(p));
            } else {
                self.third_party.insert(Self::ext_slot(p), trim);
            }
        }
    }

    /// Every input of the third-party module in `slot` back at the default.
    pub fn forget_ext(&mut self, slot: u8) {
        self.third_party.retain(|&(s, _), _| s != slot);
    }

    /// The trims with each plugged cable's trim on its input: a cable's trim is its input's.
    pub fn with_cables(mut self, patch: &RackCvPatch) -> Self {
        for c in patch.cables() {
            match c.to {
                CvTarget::Param(to) => self.set(to, c.trim),
                CvTarget::Ext(to) => self.set_ext(to, c.trim),
            }
        }
        self
    }
}

/// The trims of a `cv_trim` table (a missing or wrong-typed table: every trim 50 %). A key
/// that is no control or `active`, or a value that is not a number, is dropped and counted in
/// `report.trims_dropped`; a value out of range is clamped and counted in `report.clamped`.
fn cv_trims_from_value(
    value: Option<&Value>,
    mut third: Option<&mut Reading>,
    report: &mut CableReport,
) -> RackCvTrims {
    let mut trims = RackCvTrims::default();
    let Some(Value::Table(t)) = value else {
        return trims;
    };
    for (key, v) in t {
        let trim = number(Some(v), CV_DEFAULT_TRIM);
        let built_in = ParamRef::from_key(key);
        let other = match (built_in, third.as_deref_mut()) {
            (None, Some(third)) => third.cv_target(key),
            _ => None,
        };
        // a control the installed module has no jack for: kept for the file
        if let (Some((slot, None)), Some(third)) = (other, third.as_deref_mut()) {
            third.keep_trim(slot, key, v);
            continue;
        }
        let ext = other.and_then(|(_, target)| target);
        let (true, Some(trim)) = (built_in.is_some() || ext.is_some(), trim) else {
            report.trims_dropped += 1;
            continue;
        };
        let clamped = trim.clamp(-1.0, 1.0);
        if clamped != trim {
            report.clamped += 1;
        }
        if let Some(r) = built_in {
            trims.set(r, clamped);
        }
        if let Some(p) = ext {
            trims.set_ext(p, clamped);
        }
    }
    trims
}

/// The control's module: the kind whose unit it belongs to, and its instance.
fn module_of(r: ParamRef) -> ModuleRef {
    let unit = r.param().unit;
    let kind = if unit == Unit::Input {
        ModuleKind::MasterIn
    } else {
        ModuleKind::MOVABLE
            .into_iter()
            .find(|k| k.unit() == Some(unit))
            .unwrap_or(ModuleKind::MasterIn)
    };
    ModuleRef::new(kind, r.inst())
}

/// The key of a kind of module in the file (`eq`, `splitter`, `master_in`).
fn kind_key(kind: ModuleKind) -> &'static str {
    match kind {
        ModuleKind::MasterIn => "master_in",
        ModuleKind::MasterOut => "master_out",
        ModuleKind::Splitter => "splitter",
        k => k.unit().map_or("", Unit::key),
    }
}

/// The keys of the machines' modules, which are fixed as MASTER IN (task-275): an app before
/// them drops their cables, with its notice.
const MACHINE_KEYS: [&str; MACHINES] =
    ["machine_303a", "machine_303b", "machine_808", "machine_909"];

/// The key of a module instance: `eq` for #1, `eq#2` for #2. A third-party module's is
/// [`SavedModule::key`].
pub fn module_key(m: ModuleRef) -> String {
    if m.kind == ModuleKind::Machine {
        return MACHINE_KEYS[usize::from(m.inst)].into();
    }
    match m.inst {
        0 => kind_key(m.kind).into(),
        n => format!("{}#{}", kind_key(m.kind), n + 1),
    }
}

/// The movable module with this key (`eq#1` reads as `eq`); none for an unknown kind, an
/// instance outside #1 to #4 or a fixed module.
pub fn module_from_key(key: &str) -> Option<ModuleRef> {
    let (name, inst) = match key.split_once('#') {
        None => (key, 0),
        Some((name, n)) => match n.as_bytes() {
            &[d @ b'1'..=b'9'] if usize::from(d - b'0') <= MAX_COPIES => (name, d - b'1'),
            _ => return None,
        },
    };
    ModuleKind::MOVABLE
        .into_iter()
        .find(|k| kind_key(*k) == name)
        .map(|k| ModuleRef::new(k, inst))
}

/// The names of the ports of a kind, input or output ports by index.
fn port_names(kind: ModuleKind, output: bool) -> &'static [&'static str] {
    match (kind, output) {
        (ModuleKind::MasterIn, true) => &["mix", "key808", "key909"],
        (ModuleKind::Splitter, true) => &["out_a", "out_b"],
        (ModuleKind::Mixer, false) => &["in1", "in2", "in3", "in4"],
        (ModuleKind::ClassComp, false) => &["in", "key_in"],
        (k, true) if k.outputs() == 1 => &["out"],
        (k, false) if k.inputs() == 1 => &["in"],
        _ => &[],
    }
}

/// The `<instance>.<port>` key of a built-in module's port.
fn port_key(p: PortRef, output: bool) -> String {
    let name = port_names(p.module.kind, output)
        .get(p.port as usize)
        .copied()
        .unwrap_or("");
    format!("{}.{name}", module_key(p.module))
}

/// [`port_key`] of any module of `patch`; none for one of a third-party module that `modules`
/// does not know.
fn any_port_key(
    patch: &RackPatch,
    modules: &RackModules,
    p: PortRef,
    output: bool,
) -> Option<String> {
    if p.module.kind == ModuleKind::Ext {
        return ext::port_key(modules.get(patch, p.module)?, p.port, output);
    }
    Some(port_key(p, output))
}

/// The port of a `<instance>.<port>` key of a built-in module; MASTER IN, the machines and
/// MASTER OUT included.
fn port_from_key(key: &str, output: bool) -> Option<PortRef> {
    let (module, port) = key.split_once('.')?;
    let m = match module {
        "master_in" => ModuleRef::MASTER_IN,
        "master_out" => ModuleRef::MASTER_OUT,
        _ => match MACHINE_KEYS.iter().position(|k| *k == module) {
            Some(k) => ModuleRef::machine(k),
            None => module_from_key(module)?,
        },
    };
    let port = port_names(m.kind, output).iter().position(|n| *n == port)?;
    Some(PortRef {
        module: m,
        port: port as u8,
    })
}

/// The `rack` array (the movable modules' keys, top to bottom) and the `audio` array (a
/// `from`/`to` table per cable) of a patch. A third-party module that `modules` does not know
/// is left out, with its cables.
fn patch_to_values(patch: &RackPatch, modules: &RackModules) -> (Value, Value) {
    let rack = patch
        .modules()
        .iter()
        .filter_map(|&m| match m.kind {
            ModuleKind::Ext => modules.get(patch, m).map(SavedModule::key),
            _ => Some(module_key(m)),
        })
        .map(Value::String)
        .collect();
    let audio = patch
        .cables()
        .filter_map(|(from, to)| {
            let mut t = Table::new();
            let from = any_port_key(patch, modules, from, true)?;
            let to = any_port_key(patch, modules, to, false)?;
            t.insert("from".into(), Value::String(from));
            t.insert("to".into(), Value::String(to));
            Some(Value::Table(t))
        })
        .collect();
    (Value::Array(rack), Value::Array(audio))
}

/// The patch of a `rack` array and an `audio` array. An entry of `rack` that is not a known
/// module, repeats one or passes the limit of 24 is dropped; an `audio` cable that cannot be
/// plugged is dropped (the first of two for a port wins); both are counted in `report`.
/// Without `audio` the built-in modules are cabled in series in the order of the rack, from
/// MASTER IN to MASTER OUT, skipping ORB-LFO2000 (which has no audio). `third` (a version 5
/// file) takes the third-party modules; also returns whether a cable of one was refused for
/// the latency.
fn patch_from_values(
    rack: Option<&Value>,
    audio: Option<&Value>,
    mut third: Option<&mut Reading>,
    report: &mut CableReport,
) -> (RackPatch, bool) {
    let mut patch = RackPatch::empty();
    let Some(Value::Array(items)) = rack else {
        return (RackPatch::default(), false);
    };
    for item in items {
        let key = item.as_str();
        let placed = match key.and_then(module_from_key) {
            Some(m) => !patch.contains(m) && patch.place_unrouted(m).is_ok(),
            None => key
                .zip(third.as_deref_mut())
                .is_some_and(|(key, third)| third.place(&mut patch, key)),
        };
        if !placed {
            report.modules_dropped += 1;
            if let Some(key) = key {
                let kind = key.split_once('#').map_or(key, |(kind, _)| kind);
                let known = ModuleKind::ALL.into_iter().any(|k| kind_key(k) == kind);
                if !known && !(third.is_some() && ext::parse_key(key).is_some()) {
                    report.unknown_modules.push(kind.to_string());
                }
            }
        }
    }
    let mut too_late = false;
    match audio {
        None => {
            let mut prev = ModuleRef::MASTER_IN.output(0);
            for m in patch.modules().to_vec() {
                if m.kind.inputs() > 0 && m.kind.outputs() > 0 {
                    let _ = patch.connect(prev, m.input(0));
                    prev = m.output(0);
                }
            }
            let _ = patch.connect(prev, ModuleRef::MASTER_OUT.input(0));
        }
        Some(Value::Array(cables)) => {
            for c in cables {
                let key = |k: &str| c.get(k).and_then(Value::as_str);
                let port = |k: &str, out| {
                    let third = third.as_deref();
                    port_from_key(k, out).or_else(|| third?.port(k, out))
                };
                let from = key("from").and_then(|k| port(k, true));
                let to = key("to").and_then(|k| port(k, false));
                let done = match (from, to) {
                    (Some(f), Some(t)) => patch.connect(f, t),
                    _ => Err(PatchError::NoSuchPort),
                };
                if let Err(e) = done {
                    too_late |= e == PatchError::LatencyFull;
                    report.audio_dropped += 1;
                }
            }
        }
        Some(_) => report.audio_dropped += 1,
    }
    (patch, too_late)
}

/// Reads the preset file at `path` as the whole rack (see [`from_text_rack`]).
pub fn read_rack(path: &Path) -> Result<(RackSettings, RackCvTrims, CableReport), String> {
    read_rack_colored(path).map(|r| (r.settings, r.trims, r.report))
}

/// [`read_rack`] with the cables' chosen colors and the third-party modules, none of them
/// installed.
pub fn read_rack_colored(path: &Path) -> Result<RackRead, String> {
    read_rack_with(path, &Registry::default())
}

/// [`from_text_with`] of the file at `path`.
pub fn read_rack_with(path: &Path, registry: &Registry) -> Result<RackRead, String> {
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| at(&e))?;
    let mut bytes = Vec::new();
    let mut limited = file.take(MAX_FILE_BYTES + 1);
    limited.read_to_end(&mut bytes).map_err(|e| at(&e))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(at(&"not a rack preset (too large)"));
    }
    let text = String::from_utf8(bytes).map_err(|_| at(&"not a rack preset (not UTF-8 text)"))?;
    from_text_with(&text, registry).map_err(|e| at(&e))
}

/// Writes the whole rack as the preset file at `path` (see [`to_text_rack`]).
pub fn write_rack(path: &Path, settings: &RackSettings, trims: &RackCvTrims) -> Result<(), String> {
    write_rack_colored(path, settings, trims, &CableColors::default())
}

/// [`write_rack`] with the chosen `colors` on their cables.
pub fn write_rack_colored(
    path: &Path,
    settings: &RackSettings,
    trims: &RackCvTrims,
    colors: &CableColors,
) -> Result<(), String> {
    write_rack_with(path, settings, trims, colors, &RackModules::default())
}

/// [`write_rack_colored`] with the rack's third-party `modules` ([`to_text_with`]).
pub fn write_rack_with(
    path: &Path,
    settings: &RackSettings,
    trims: &RackCvTrims,
    colors: &CableColors,
    modules: &RackModules,
) -> Result<(), String> {
    std::fs::write(path, to_text_with(settings, trims, colors, modules))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Builds a TOML table.
struct Writer(Table);

impl Writer {
    fn num(&mut self, key: &str, v: f32) {
        // three decimals: the file stays readable (no 0.7099999785 of an f32)
        let v = (v as f64 * 1000.0).round() / 1000.0;
        self.0.insert(key.into(), Value::Float(v));
    }

    fn flag(&mut self, key: &str, v: bool) {
        self.0.insert(key.into(), Value::Boolean(v));
    }

    fn table(&mut self, key: &str, fill: impl FnOnce(&mut Writer)) {
        let mut w = Writer(Table::new());
        fill(&mut w);
        self.0.insert(key.into(), Value::Table(w.0));
    }
}

/// Reads a TOML table over a default: a missing or wrong-typed key leaves the default
/// (`check.rs` counts the wrong types). The second field counts the numbers clamped.
struct Reader<'a>(Option<&'a Table>, &'a Cell<usize>);

impl<'a> Reader<'a> {
    fn sub(&self, key: &str) -> Reader<'a> {
        let t = self.0.and_then(|t| t.get(key)).and_then(Value::as_table);
        Reader(t, self.1)
    }

    fn num(&self, key: &str, out: &mut f32, lo: f32, hi: f32) {
        let v = match self.0.and_then(|t| t.get(key)) {
            Some(Value::Float(f)) => *f as f32,
            Some(Value::Integer(i)) => *i as f32,
            _ => return,
        };
        if v.is_finite() {
            *out = v.clamp(lo, hi);
            if *out != v {
                self.1.set(self.1.get() + 1);
            }
        }
    }

    fn flag(&self, key: &str, out: &mut bool) {
        if let Some(Value::Boolean(b)) = self.0.and_then(|t| t.get(key)) {
            *out = *b;
        }
    }
}

#[cfg(test)]
mod tests {
    use orb_engine::master_rack::params::ParamId;
    use orb_engine::master_rack::{CvCable, CvOutput};

    use super::*;

    /// A third-party module's vendor must not be a name the rack already uses: every built-in
    /// kind, unit and machine is reserved (docs/third_party_modules.md 4.2). A new one fails
    /// here until it is added to orb-modules' list.
    #[test]
    fn built_in_names_are_reserved_for_third_party_modules() {
        let mut names: Vec<String> = Unit::ALL.iter().map(|u| u.key().to_string()).collect();
        for kind in ModuleKind::ALL {
            let copies = if kind == ModuleKind::Machine {
                MACHINES
            } else {
                1
            };
            for inst in 0..copies {
                names.push(module_key(ModuleRef::new(kind, inst as u8)));
            }
        }
        // The CV outputs' first words (`lfo1`, `lfo2`, `sum`), and the ids' form of the two
        // fixed ends.
        names.extend(CvOutput::all().map(|o| o.key().split('.').next().unwrap().to_string()));
        names.extend(["master-in", "master-out"].map(String::from));
        for name in names {
            assert!(
                orb_modules::manifest::RESERVED_VENDORS.contains(&name.as_str()),
                "{name:?} is not in orb_modules::manifest::RESERVED_VENDORS"
            );
        }
    }

    fn busy() -> MasterRackSettings {
        let mut s = MasterRackSettings {
            active: true,
            input_trim_db: -1.5,
            input_pad: true,
            ..Default::default()
        };
        s.sub_clean.cutoff_hz = 30.0;
        s.eq.output_db = 0.5;
        s.eq.low_cut.enabled = true;
        s.eq.low_cut.freq = 35.0;
        s.eq.high_cut.steep = true;
        s.eq.bands[1].gain_db = -2.5;
        s.eq.bands[1].freq = 310.0;
        s.eq.bands[1].q = 1.4;
        s.eq.bands[3].target = EqTarget::Side;
        s.eq.bands[3].gain_db = 1.5;
        s.stereo.width = 1.2;
        s.saturation.drive = 4.5;
        s.bitcrush.enabled = true;
        s.bitcrush.mode = CrushMode::SineCrush;
        s.bitcrush.bits = 5.5;
        s.bitcrush.level_db = -3.0;
        s.vinyl.enabled = true;
        s.vinyl.cartridge = Cartridge::Shellac;
        s.vinyl.crackle = 0.75;
        s.vinyl.wear = 0.6;
        s.vinyl.rpm45 = true;
        s.compressor.release_ms = -1.0;
        s.compressor.sidechain_hz = 120.0;
        s.rotary.enabled = true;
        s.rotary.speed = RotorSpeed::Fast;
        s.rotary.crunch = true;
        s.rotary.xover_hz = 650.0;
        s.rotary.slow_trim = -0.25;
        s.rotary.auto_s = 12.0;
        s.rotary.blend = 0.75;
        s.classcomp.enabled = true;
        s.classcomp.ratio = CLASSCOMP_RATIO_INF;
        s.classcomp.soft_knee = false;
        s.classcomp.adapt_release = true;
        s.classcomp.sidechain = true;
        s.classcomp.key = KeySource::Tr909;
        s.classcomp.output_db = 3.5;
        s.limiter.true_peak = false;
        s.limiter.ceiling_db = -0.3;
        s.lfo.cross = -0.25;
        s.lfo.lfo[0].rate_hz = 2.5;
        s.lfo.lfo[0].waveform = Waveform::RandomSmooth;
        s.lfo.lfo[0].shuffle = 0.5;
        s.lfo.lfo[1].on = false;
        s.lfo.lfo[1].sync = true;
        s.lfo.lfo[1].division = 7;
        s.lfo.lfo[1].waveform = Waveform::SawDown;
        s.lfo.lfo[1].level = 0.75;
        s.lfo.lfo[1].phase_deg = 90.0;
        s.lfo.lfo[1].lag = 0.25;
        for (from, to, trim) in [
            (CvOutput::normal(0, 0), "eq.band3.freq", 0.5),
            (CvOutput::inverted(1, 3), "saturation.drive", -0.75),
            (CvOutput::SUM, "lfo.lfo1.rate_hz", 1.0),
        ] {
            let to = ParamId::from_key(to).unwrap();
            s.cables.plug(CvCable { from, to, trim }).unwrap();
        }
        s
    }

    const HEAD: &str = "format = \"OpenRB-F38 Master Rack\"\nversion = 2\n";

    #[test]
    fn lfo_settings_and_cables_are_written_in_the_version_2_layout() {
        let t: Table = to_text(&busy()).parse().unwrap();
        assert_eq!(t["version"].as_integer(), Some(4));
        assert_eq!(t["lfo"]["cross"].as_float(), Some(-0.25));
        assert_eq!(t["lfo"]["lfo2"]["waveform"].as_str(), Some("saw_down"));
        assert_eq!(t["lfo"]["lfo2"]["division"].as_integer(), Some(7));
        let cv = t["cv"].as_array().unwrap();
        assert_eq!(cv.len(), 3);
        assert_eq!(cv[0]["from"].as_str(), Some("lfo1.out1"));
        assert_eq!(cv[0]["to"].as_str(), Some("eq.band3.freq"));
        assert_eq!(cv[1]["from"].as_str(), Some("lfo2.inv4"));
        assert_eq!(cv[2]["from"].as_str(), Some("sum"));
        // no cables, no `cv` array
        assert!(
            !to_text(&MasterRackSettings::default())
                .parse::<Table>()
                .unwrap()
                .contains_key("cv")
        );
    }

    #[test]
    fn every_output_key_round_trips_through_a_file() {
        let mut s = MasterRackSettings::default();
        for (from, to) in CvOutput::all().zip(targets(CvOutput::COUNT)) {
            s.cables
                .plug(CvCable {
                    from,
                    to,
                    trim: 0.5,
                })
                .unwrap();
        }
        let (back, report) = from_text_report(&to_text(&s)).unwrap();
        assert_eq!(report, CableReport::default());
        assert_eq!(back.cables, s.cables);
        assert_eq!(back.cables.cables().count(), 17);
    }

    fn targets(n: usize) -> Vec<ParamId> {
        orb_engine::master_rack::params::params()
            .iter()
            .filter_map(|p| ParamId::from_key(p.key))
            .take(n)
            .collect()
    }

    #[test]
    fn a_version_1_file_loads_with_the_lfo_off_and_no_cables() {
        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\n[saturation]\ndrive = 7\n\
                    [lfo.lfo1]\nrate_hz = 9\n[[cv]]\nfrom = \"lfo1.out1\"\n\
                    to = \"eq.band3.freq\"\n";
        let (s, report) = from_text_report(text).unwrap();
        assert!(s.lfo.lfo.iter().all(|l| !l.on));
        assert!(s.cables.is_empty());
        assert_eq!(report, CableReport::default());
        assert_eq!(
            s.lfo.lfo[0].rate_hz,
            MasterRackSettings::default().lfo.lfo[0].rate_hz
        );
        assert_eq!(s.saturation.drive, 7.0);
        // a version 2 file without the `lfo` table leaves the unit off too
        let s = from_text(HEAD).unwrap();
        assert_eq!(s.lfo, lfo_off());
        assert!(s.lfo.lfo.iter().all(|l| !l.on));
        // with the table, a missing key keeps the default (on)
        let s = from_text(&format!("{HEAD}[lfo.lfo1]\nrate_hz = 2\n")).unwrap();
        assert!(s.lfo.lfo[0].on && s.lfo.lfo[0].rate_hz == 2.0);
        assert!(s.cables.is_empty());
    }

    #[test]
    fn cables_that_cannot_be_plugged_are_dropped_and_counted() {
        let text = format!(
            "{HEAD}\
             [[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ntrim = 0.25\n\
             [[cv]]\nfrom = \"lfo1.out9\"\nto = \"eq.band3.q\"\n\
             [[cv]]\nfrom = \"lfo1.out2\"\nto = \"eq.bandX.q\"\n\
             [[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.q\"\n\
             [[cv]]\nfrom = \"lfo1.out3\"\nto = \"eq.band3.freq\"\n\
             [[cv]]\nfrom = \"lfo1.out4\"\nto = \"active\"\n\
             [[cv]]\nfrom = \"lfo1.inv1\"\nto = \"eq.band2.q\"\ntrim = \"x\"\n\
             [[cv]]\nfrom = \"lfo1.inv2\"\nto = \"eq.band2.gain_db\"\ntrim = 7\n\
             [[cv]]\nfrom = \"lfo1.inv3\"\nto = \"eq.band4.gain_db\"\ntrim = -3.5\n\
             [[cv]]\nfrom = \"lfo1.inv4\"\nto = \"eq.band5.gain_db\"\n"
        );
        let (s, report) = from_text_report(&text).unwrap();
        // 6 dropped: unknown output, unknown input, taken output, taken input, `active`, bad trim
        assert_eq!(
            report,
            CableReport {
                dropped: 6,
                clamped: 2,
                trims_dropped: 0,
                ..Default::default()
            }
        );
        let get = |from: &str, key: &str| {
            s.cables
                .cable_from(CvOutput::from_key(from).unwrap())
                .filter(|c| c.to == ParamId::from_key(key).unwrap())
        };
        assert_eq!(get("lfo1.out1", "eq.band3.freq").unwrap().trim, 0.25);
        assert_eq!(get("lfo1.inv2", "eq.band2.gain_db").unwrap().trim, 1.0);
        assert_eq!(get("lfo1.inv3", "eq.band4.gain_db").unwrap().trim, -1.0);
        assert_eq!(
            get("lfo1.inv4", "eq.band5.gain_db").unwrap().trim,
            orb_engine::master_rack::CV_DEFAULT_TRIM
        );
        assert_eq!(s.cables.cables().count(), 4);
        assert_eq!(report.note(), "6 CV cables dropped, 2 trims clamped");
        assert_eq!(CableReport::default().note(), "");
        assert_eq!(
            CableReport {
                dropped: 1,
                ..Default::default()
            }
            .note(),
            "1 CV cable dropped"
        );
        assert_eq!(
            CableReport {
                dropped: 1,
                clamped: 2,
                trims_dropped: 3,
                ..Default::default()
            }
            .note(),
            "1 CV cable dropped, 3 CV trims dropped, 2 trims clamped"
        );
    }

    /// The inputs' trims off 50 % go in the `cv_trim` table and come back; a plugged cable's
    /// trim is its input's; a file without the table has every input at 50 %; bad entries
    /// are dropped or clamped and counted.
    #[test]
    fn the_inputs_trims_are_written_and_read() {
        let id = |k: &str| ParamRef::from_key(k).unwrap();
        let mut s = RackSettings::default();
        let mut trims = RackCvTrims::default();
        trims.set(id("eq.band3.freq"), 0.25);
        trims.set(id("limiter.ceiling_db"), -1.0);
        s.cv.plug(RackCvCable {
            from: CvSource::from_key("lfo2.inv1").unwrap(),
            to: id("vinyl.wow").into(),
            trim: -0.5,
        })
        .unwrap();
        let text = to_text_rack(&s, &trims);
        let t: Table = text.parse().unwrap();
        let ct = t["cv_trim"].as_table().unwrap();
        assert_eq!(ct.len(), 3, "{ct:?}");
        assert_eq!(ct["eq.band3.freq"].as_float(), Some(0.25));
        assert_eq!(ct["vinyl.wow"].as_float(), Some(-0.5), "the cable's trim");
        let (back, read, report) = from_text_rack(&text).unwrap();
        assert_eq!(report, CableReport::default());
        assert_eq!(back.cv, s.cv);
        assert_eq!(read, trims.clone().with_cables(&s.cv));
        assert_eq!(read.get(id("eq.band3.freq")), 0.25);
        assert_eq!(read.get(id("eq.band3.q")), CV_DEFAULT_TRIM);
        // all at the default: no table, and none read back as all 50 %
        let plain = to_text(&MasterRackSettings::default());
        assert!(!plain.contains("cv_trim"));
        assert_eq!(from_text_rack(&plain).unwrap().1, RackCvTrims::default());
        // bad entries
        let text = format!(
            "{HEAD}[cv_trim]\n\"eq.band3.freq\" = 7\n\"eq.bandX.q\" = 0.1\n\
             \"active\" = 0.2\n\"eq.band2.q\" = \"x\"\n\"eq.band4.q\" = -0.75\n"
        );
        let (_, read, report) = from_text_rack(&text).unwrap();
        assert_eq!(
            report,
            CableReport {
                dropped: 0,
                clamped: 1,
                trims_dropped: 3,
                ..Default::default()
            }
        );
        assert_eq!(read.get(id("eq.band3.freq")), 1.0);
        assert_eq!(read.get(id("eq.band4.q")), -0.75);
        assert_eq!(read.get(id("eq.band2.q")), CV_DEFAULT_TRIM);
        // a cable's trim wins over the table's
        let text = format!(
            "{HEAD}[[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ntrim = 0.1\n\
             [cv_trim]\n\"eq.band3.freq\" = 0.9\n"
        );
        assert_eq!(
            from_text_rack(&text).unwrap().1.get(id("eq.band3.freq")),
            0.1
        );
    }

    #[test]
    fn lfo_values_are_clamped_and_an_unknown_waveform_is_refused() {
        let text = format!(
            "{HEAD}[lfo]\ncross = 5\n[lfo.lfo1]\nrate_hz = 99\nlevel = -1\ndivision = 99\n\
             shuffle = 2\nphase_deg = 400\n"
        );
        let s = from_text(&text).unwrap();
        assert_eq!(s.lfo.cross, 1.0);
        let l = &s.lfo.lfo[0];
        assert_eq!(l.rate_hz, LFO_RATE_MAX_HZ);
        assert_eq!(l.level, 0.0);
        assert_eq!(l.division as usize, SYNC_DIVISIONS.len() - 1);
        assert_eq!(l.shuffle, LFO_SHUFFLE_MAX);
        assert_eq!(l.phase_deg, 360.0);
        let bad = format!("{HEAD}[lfo.lfo2]\nwaveform = \"x\"\n");
        assert!(from_text(&bad).unwrap_err().contains("waveform"));
    }

    #[test]
    fn a_preset_survives_the_round_trip() {
        let s = busy();
        let back = from_text(&to_text(&s)).unwrap();
        assert_eq!(back, s);
        // the defaults too
        let d = MasterRackSettings {
            active: true,
            ..Default::default()
        };
        assert_eq!(from_text(&to_text(&d)).unwrap(), d);
    }

    #[test]
    fn the_file_has_a_format_a_version_and_the_active_key() {
        let text = to_text(&busy());
        assert!(
            text.contains("format = \"OpenRB-F38 Master Rack\""),
            "{text}"
        );
        assert!(text.contains("version = 4"));
        // version 3 on keeps whether the rack is on (task-220); `busy` is on
        assert!(text.contains("active = true"));
        let mut off = busy();
        off.active = false;
        let t = to_text(&off);
        assert!(t.contains("active = false") && t.contains("version = 4"));
        assert!(!from_text_rack(&t).unwrap().0.active);
    }

    /// A file without the key, of any version, is on; `active = false` is read from version 3.
    #[test]
    fn a_file_without_the_active_key_is_on() {
        let head = "format = \"OpenRB-F38 Master Rack\"\n";
        for v in [1, 2, 3, 4] {
            let (s, _, _) = from_text_rack(&format!("{head}version = {v}\n")).unwrap();
            assert!(s.active, "version {v}");
        }
        for v in [3, 4] {
            let text = format!("{head}version = {v}\nactive = false\n");
            assert!(!from_text_rack(&text).unwrap().0.active, "version {v}");
        }
        // a version 2 file never held it: a stray key is ignored
        let (s, _, _) = from_text_rack(&format!("{head}version = 2\nactive = false\n")).unwrap();
        assert!(s.active);
    }

    #[test]
    fn a_loaded_preset_is_on_and_a_missing_key_keeps_the_default() {
        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\n[saturation]\ndrive = 7\n";
        let s = from_text(text).unwrap();
        assert!(s.active);
        assert_eq!(s.saturation.drive, 7.0);
        let d = MasterRackSettings::default();
        assert_eq!(s.saturation.warmth, d.saturation.warmth);
        assert_eq!(s.compressor, d.compressor);
        assert_eq!(s.eq, d.eq);
        // an older preset (no vinyl table) keeps the unit off
        assert_eq!(s.vinyl, d.vinyl);
        assert!(!s.vinyl.enabled);
        // and without the newer units' tables, ORB-Rotary and ORB-ClassComp stay off
        assert_eq!(s.rotary, d.rotary);
        assert_eq!(s.classcomp, d.classcomp);
        assert!(!s.rotary.enabled && !s.classcomp.enabled);
    }

    #[test]
    fn an_unknown_cartridge_is_refused_and_vinyl_values_are_clamped() {
        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\n[vinyl]\ncartridge = \"x\"\n";
        assert!(from_text(text).unwrap_err().contains("cartridge"));
        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\n[vinyl]\nenabled = true\n\
                    cartridge = \"ceramic\"\nhiss = 4\nwear = -1\n";
        let s = from_text(text).unwrap();
        assert!(s.vinyl.enabled);
        assert_eq!(s.vinyl.cartridge, Cartridge::Ceramic);
        assert_eq!(s.vinyl.hiss, 1.0);
        assert_eq!(s.vinyl.wear, 0.0);
    }

    #[test]
    fn values_are_clamped_and_nan_is_ignored() {
        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\ninput_trim_db = 99\n\
                    [limiter]\nceiling_db = 5\nboost_db = nan\n[compressor]\nratio = -3\n\
                    release_ms = 2\n";
        let s = from_text(text).unwrap();
        assert_eq!(s.input_trim_db, INPUT_TRIM_MAX_DB);
        assert_eq!(s.limiter.ceiling_db, 0.0);
        assert_eq!(
            s.limiter.boost_db,
            MasterRackSettings::default().limiter.boost_db
        );
        assert_eq!(s.compressor.ratio, 1.0);
        assert_eq!(s.compressor.release_ms, 10.0);
    }

    /// task-268: PAD is written and read back; a file without the key has it off.
    #[test]
    fn the_pad_goes_around_and_a_file_without_it_has_it_off() {
        let mut s = default_rack();
        assert!(!s.banks[0].input_pad);
        for on in [true, false] {
            s.banks[0].input_pad = on;
            let text = to_text_rack(&s, &RackCvTrims::default());
            assert!(text.contains(&format!("input_pad = {on}\n")), "{text}");
            let (back, _, _) = from_text_rack(&text).unwrap();
            assert_eq!(back.banks[0].input_pad, on);
        }
        let old = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\ninput_trim_db = -2\n";
        assert!(!from_text(old).unwrap().input_pad);
    }

    /// task-265: TRIM is -24 to +3 dB. An older file's value above +3 (it went to +12) loads
    /// as +3; every other value loads with the same bits.
    #[test]
    fn an_old_files_trim_above_3_db_loads_as_3_and_the_rest_as_it_is() {
        let load = |db: f32| {
            let text = format!(
                "format = \"OpenRB-F38 Master Rack\"\nversion = 1\ninput_trim_db = {db:?}\n"
            );
            from_text(&text).unwrap().input_trim_db
        };
        assert_eq!((INPUT_TRIM_MIN_DB, INPUT_TRIM_MAX_DB), (-24.0, 3.0));
        for db in [12.0, 3.5, 3.001] {
            assert_eq!(load(db), 3.0, "{db}");
        }
        for db in [3.0, 2.9, 0.0, -0.3, -12.0, -23.999, -24.0] {
            assert_eq!(load(db).to_bits(), db.to_bits(), "{db}");
        }
        assert_eq!(load(-99.0), -24.0);
    }

    #[test]
    fn other_text_is_refused_with_a_reason() {
        assert!(from_text("hello = [").unwrap_err().contains("TOML"));
        assert!(
            from_text("a = 1")
                .unwrap_err()
                .contains("not an OpenRB-F38")
        );
        let newer = "format = \"OpenRB-F38 Master Rack\"\nversion = 9\n";
        assert!(from_text(newer).unwrap_err().contains("version 9"));
        let bad =
            "format = \"OpenRB-F38 Master Rack\"\nversion = 1\n[[eq.bands]]\ntarget = \"x\"\n";
        assert!(from_text(bad).unwrap_err().contains("target"));
    }

    #[test]
    fn the_sibling_has_the_songs_name_and_the_rbr_extension() {
        let song = Path::new("songs").join("My Tune.rbs");
        assert_eq!(sibling_path(&song), Path::new("songs").join("My Tune.rbr"));
        // a song without the usual extension, or with upper case, still gets a sibling
        assert_eq!(sibling_path(Path::new("a.RBS")), Path::new("a.rbr"));
        assert_eq!(sibling_path(Path::new("a")), Path::new("a.rbr"));
        // dots in the name stay
        assert_eq!(sibling_path(Path::new("v1.2.rbs")), Path::new("v1.2.rbr"));
    }

    #[test]
    fn write_and_read_use_a_file() {
        let dir = std::env::temp_dir().join(format!("orb_rbr_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.rbr");
        let mut rack = RackSettings::from_panel(&busy());
        rack.active = true;
        write_rack(&path, &rack, &RackCvTrims::default()).unwrap();
        let (back, _, _) = read_rack(&path).unwrap();
        assert_eq!(back.banks[0], rack.banks[0]);
        assert_eq!((back.patch, back.cv), (rack.patch, rack.cv));
        assert!(read_rack(&dir.join("missing.rbr")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn unit_tables(s: &RackSettings, m: ModuleRef) -> Value {
        bank_tables(&s.banks[m.inst as usize])[m.kind.unit().unwrap().key()].clone()
    }

    fn rbr(body: &str) -> String {
        format!("format = \"OpenRB-F38 Master Rack\"\nversion = 3\n{body}")
    }

    /// A patch with copies, a splitter, a mixer, extra cables, CV cables between instances
    /// and trims.
    fn modular() -> (RackSettings, RackCvTrims) {
        let mut s = RackSettings::from_panel(&busy());
        let at = |s: &RackSettings, k| s.patch.position(ModuleRef::new(k, 0)).unwrap();
        let eq_pos = at(&s, ModuleKind::Eq) + 1;
        s.insert(ModuleKind::Eq, eq_pos).unwrap();
        s.insert(ModuleKind::Lfo, 0).unwrap();
        let end = s.patch.len();
        s.insert(ModuleKind::Splitter, end).unwrap();
        let end = s.patch.len();
        s.insert(ModuleKind::Mixer, end).unwrap();
        let split = ModuleRef::new(ModuleKind::Splitter, 0);
        let mixer = ModuleRef::new(ModuleKind::Mixer, 0);
        s.patch.connect(split.output(1), mixer.input(1)).unwrap();
        s.banks[1].eq.output_db = -2.0;
        s.banks[1].eq.bands[2].freq = 440.0;
        s.banks[1].lfo.lfo[0].rate_hz = 3.0;
        s.banks[0].mixer.ch[1].level_db = -6.0;
        s.banks[0].mixer.ch[1].pan = 0.5;
        let key = |k: &str| ParamRef::from_key(k).unwrap();
        for (from, to, trim) in [
            ("lfo#2.lfo1.out1", "eq#2.band3.freq", 0.5),
            ("lfo1.inv2", "eq#2.output_db", -0.25),
            ("lfo#2.sum", "mixer.ch2.pan", 1.0),
        ] {
            let from = CvSource::from_key(from).unwrap();
            let to = key(to).into();
            s.cv.plug(RackCvCable { from, to, trim }).unwrap();
        }
        let mut trims = RackCvTrims::default();
        trims.set(key("eq#2.band2.q"), -0.75);
        trims.set(key("eq.band2.q"), 0.125);
        (s, trims)
    }

    #[test]
    fn a_version_4_file_round_trips_a_modular_patch() {
        let (mut s, trims) = modular();
        assert_eq!(s.patch.count(ModuleKind::Eq), 2);
        s.banks[1].sub_clean.enabled = false;
        s.banks[1].sub_clean.cutoff_hz = 33.0;
        let text = to_text_rack(&s, &trims);
        let t: Table = text.parse().unwrap();
        assert_eq!(t["version"].as_integer(), Some(4));
        let rack: Vec<_> = t["rack"].as_array().unwrap().iter().collect();
        assert!(rack.contains(&&Value::String("eq#2".into())));
        assert!(t["eq#2"]["output_db"].as_float() == Some(-2.0));
        // SUB CLEAN is in each EQ's table (task-235), and no module of its own
        assert_eq!(t["eq#2"]["sub_clean"]["enabled"].as_bool(), Some(false));
        assert_eq!(t["eq#2"]["sub_clean"]["cutoff_hz"].as_float(), Some(33.0));
        assert_eq!(t["eq"]["sub_clean"]["enabled"].as_bool(), Some(true));
        assert!(!t.contains_key("sub_clean"));
        assert!(t.contains_key("mixer") && !t.contains_key("vinyl#2"));
        // the panel's three cables and the three between instances
        let cv = t["cv"].as_array().unwrap();
        assert_eq!(cv.len(), 6);
        assert!(
            cv.iter()
                .any(|c| c["to"].as_str() == Some("eq#2.band3.freq"))
        );
        assert!(cv.iter().any(|c| c["from"].as_str() == Some("lfo#2.sum")));
        let (back, read, report) = from_text_rack(&text).unwrap();
        assert_eq!(report, CableReport::default(), "{text}");
        assert!(back.active);
        assert_eq!(back.patch, s.patch);
        assert_eq!(back.cv, s.cv);
        assert_eq!(read, trims.clone().with_cables(&s.cv));
        for &m in s.patch.modules() {
            if m.kind.unit().is_some() {
                assert_eq!(unit_tables(&back, m), unit_tables(&s, m), "{m:?}");
            }
        }
        assert_eq!(back.banks[0].input_trim_db, s.banks[0].input_trim_db);
        // writing what was read gives the same text
        assert_eq!(to_text_rack(&back, &read), text);
        // the trims of both instances
        let q = |k: &str| ParamRef::from_key(k).unwrap();
        assert_eq!(read.get(q("eq.band2.q")), 0.125);
        assert_eq!(read.get(q("eq#2.band2.q")), -0.75);
    }

    /// task-283: a rack with KEY INs goes around, one per copy, with the position the KEY goes
    /// back to; one that uses none has no trace of them in its text.
    #[test]
    fn the_key_in_goes_around_and_is_written_only_when_used() {
        let (mut s, trims) = modular();
        s.insert(ModuleKind::ClassComp, 0).unwrap();
        let plain = to_text_rack(&s, &trims);
        assert!(!plain.contains("key_in"), "{plain}");
        let [cc, cc2] = [0, 1].map(|n| ModuleRef::new(ModuleKind::ClassComp, n));
        let was = s.patch;
        let mut plug = |from: PortRef, m: ModuleRef| {
            s.patch.connect(from, m.key_in().unwrap()).unwrap();
        };
        plug(ModuleRef::machine(3).output(0), cc);
        plug(ModuleRef::MASTER_IN.output(2), cc2);
        s.follow_key_ins(&was);
        let text = to_text_rack(&s, &trims);
        let t: Table = text.parse().unwrap();
        assert_eq!(t["version"].as_integer(), Some(4));
        for m in ["classcomp", "classcomp#2"] {
            assert_eq!(t[m]["key_in"].as_bool(), Some(true));
            let to = format!("{m}.key_in");
            let audio = t["audio"].as_array().unwrap();
            assert!(audio.iter().any(|c| c["to"].as_str() == Some(&to)));
        }
        assert_eq!(t["classcomp"]["key"].as_str(), Some("tr909"));
        let (back, read, report) = from_text_rack(&text).unwrap();
        assert_eq!(report, CableReport::default(), "{text}");
        assert_eq!((back.patch, back.cv), (s.patch, s.cv));
        for n in 0..2 {
            assert_eq!(back.banks[n].classcomp, s.banks[n].classcomp);
        }
        assert_eq!(to_text_rack(&back, &read), text);
        // the file without its new lines, which is what an app before the KEY IN takes of it:
        // the same rack, the KEYs on their old positions
        let mut old = t.clone();
        for m in ["classcomp", "classcomp#2"] {
            old[m].as_table_mut().unwrap().remove("key_in");
        }
        let kept = |c: &Value| !c["to"].as_str().unwrap().ends_with(".key_in");
        old["audio"].as_array_mut().unwrap().retain(kept);
        assert_eq!(old.to_string(), plain.parse::<Table>().unwrap().to_string());
        // a value of the wrong type is counted, a loop is dropped
        let bad = text.replacen("key_in = true", "key_in = 1", 1);
        let (_, _, report) = from_text_rack(&bad).unwrap();
        assert_eq!(report.values_ignored, 1);
    }

    /// Files of versions 1 and 2 are the default patch with their tables in bank #1.
    #[test]
    fn older_files_load_as_the_default_patch() {
        // (the factory presets: orb-ui's `rack_file` tests)
        for mut panel in [busy(), MasterRackSettings::default()] {
            panel.active = true;
            let want = RackSettings::from_panel(&panel);
            // a version 2 file of the panel
            let v2 = to_text(&panel).replace("version = 3", "version = 2");
            let v2 = v2
                .lines()
                .filter(|l| !l.starts_with("rack") && !l.starts_with("audio"));
            let v2: String = v2.map(|l| format!("{l}\n")).collect();
            let v2 = v2.replace("audio = []", "");
            let (got, _, report) = from_text_rack(&v2).unwrap();
            assert_eq!(report, CableReport::default());
            assert_eq!(got.patch, RackPatch::default());
            assert_eq!(got.banks[0], want.banks[0]);
            assert_eq!(got, want);
            // and the version 3 writer's file
            assert_eq!(from_text_rack(&to_text(&panel)).unwrap().0, want);
        }
        // a hand-written version 1 file
        let v1 = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\n[saturation]\ndrive = 7\n";
        let (got, _, _) = from_text_rack(v1).unwrap();
        assert_eq!(got.patch, RackPatch::default());
        assert_eq!(got.banks[0].saturation.drive, 7.0);
        assert!(got.cv.is_empty());
    }

    #[test]
    fn without_audio_the_modules_are_cabled_in_series_in_the_order_of_rack() {
        let text = rbr(
            "rack = [\"lfo\", \"sub_clean\", \"splitter\", \"eq#2\", \"eq\", \"eq\", \"bogus\", \
             \"master_in\", \"eq#5\", \"mixer#1\", 4]\n[\"eq#2\"]\noutput_db = 3\n\
             [\"vinyl#3\"]\nenabled = true\n[vinyl]\nenabled = true\n",
        );
        let (s, _, report) = from_text_rack(&text).unwrap();
        // dropped: the repeated eq, bogus, master_in, eq#5, the number 4 and the 3 tables
        // of instances that are not in the rack (vinyl#3, vinyl)
        assert_eq!(report.modules_dropped, 5 + 2, "{report:?}");
        assert_eq!(report.audio_dropped, 0);
        let keys: Vec<_> = s.patch.modules().iter().map(|&m| module_key(m)).collect();
        // the SUB CLEAN, which feeds no EQ, is a flat ORB-EQ1 in its place: the lowest copy
        // the rack has not (task-235)
        assert_eq!(keys, ["lfo", "eq#3", "splitter", "eq#2", "eq", "mixer"]);
        assert!(!s.banks[2].eq.enabled && s.banks[2].sub_clean.enabled);
        assert!(!s.banks[1].sub_clean.enabled && !s.banks[0].sub_clean.enabled);
        let cables: Vec<_> = s
            .patch
            .cables()
            .map(|(f, t)| (port_key(f, true), port_key(t, false)))
            .collect();
        let want = [
            ("master_in.mix", "eq#3.in"),
            ("eq#3.out", "splitter.in"),
            ("splitter.out_a", "eq#2.in"),
            ("eq#2.out", "eq.in"),
            ("eq.out", "mixer.in1"),
            ("mixer.out", "master_out.in"),
        ];
        assert_eq!(cables.len(), want.len(), "{cables:?}");
        for (f, t) in want {
            assert!(
                cables.contains(&(f.to_string(), t.to_string())),
                "{f} {cables:?}"
            );
        }
        assert_eq!(s.banks[1].eq.output_db, 3.0);
        assert_eq!(report.note(), "7 modules dropped");
    }

    #[test]
    fn modules_past_the_limits_and_bad_audio_cables_are_dropped_and_counted() {
        let kinds = [
            "eq",
            "vinyl",
            "bitcrush",
            "rotary",
            "saturation",
            "compressor",
        ];
        let mut rack: Vec<String> = Vec::new();
        for k in kinds {
            rack.push(format!("\"{k}\""));
            for n in 2..=4 {
                rack.push(format!("\"{k}#{n}\""));
            }
        }
        rack.push("\"limiter\"".into()); // the 25th
        let audio = "[[audio]]\nfrom = \"master_in.mix\"\nto = \"eq.in\"\n\
             [[audio]]\nfrom = \"master_in.mix\"\nto = \"eq#2.in\"\n\
             [[audio]]\nfrom = \"eq#2.out\"\nto = \"eq.in\"\n\
             [[audio]]\nfrom = \"eq.out\"\nto = \"eq#2.in\"\n\
             [[audio]]\nfrom = \"eq#2.out\"\nto = \"eq.in\"\n\
             [[audio]]\nfrom = \"eq#2.out\"\nto = \"eq#3.in\"\n\
             [[audio]]\nfrom = \"eq#3.out\"\nto = \"eq#2.in\"\n\
             [[audio]]\nfrom = \"limiter.out\"\nto = \"master_out.in\"\n\
             [[audio]]\nfrom = \"eq.nope\"\nto = \"master_out.in\"\n\
             [[audio]]\nfrom = \"mixer.out\"\nto = \"master_out.in\"\n\
             [[audio]]\nfrom = 3\n\
             [[audio]]\nfrom = \"eq#4.out\"\nto = \"master_out.in\"\n";
        let text = rbr(&format!("rack = [{}]\n{audio}", rack.join(", ")));
        let (s, _, report) = from_text_rack(&text).unwrap();
        assert_eq!(s.patch.len(), 24);
        assert_eq!(report.modules_dropped, 1);
        let cables = s.patch.cables().count();
        // 12 entries: the repeated source, the cycle, the module not in the rack, the unknown
        // port and the entry without `to` are dropped (the first cable of a port wins)
        assert_eq!(cables + report.audio_dropped, 12, "{report:?}");
        assert!(report.audio_dropped >= 7, "{report:?}");
        // an empty audio array is no cables, not a series chain
        let (s, _, report) = from_text_rack(&rbr("rack = [\"eq\"]\naudio = []\n")).unwrap();
        assert_eq!(s.patch.cables().count(), 0);
        assert_eq!(report, CableReport::default());
    }

    #[test]
    fn cv_cables_to_modules_that_are_not_in_the_rack_are_dropped() {
        let text = rbr("rack = [\"lfo#2\", \"eq\"]\n\
             [[cv]]\nfrom = \"lfo#2.lfo1.out1\"\nto = \"eq.band3.freq\"\n\
             [[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.q\"\n\
             [[cv]]\nfrom = \"lfo#2.lfo1.out2\"\nto = \"eq#2.band3.q\"\n\
             [[cv]]\nfrom = \"lfo#2.lfo1.out3\"\nto = \"input.trim_db\"\ntrim = 0.5\n");
        let (s, _, report) = from_text_rack(&text).unwrap();
        assert_eq!(s.cv.cables().count(), 2);
        assert_eq!(report.dropped, 2);
    }

    #[test]
    fn hostile_files_do_not_panic() {
        for body in [
            "rack = [1, [], {}]\naudio = 5\ncv = \"x\"\ncv_trim = [1]\n",
            "rack = \"eq\"\naudio = [1, [], {}]\n",
            "rack = [\"eq#\", \"#2\", \"eq#0\", \"eq#10\", \"\", \"eq.in\"]\naudio = [{}]\n",
            "eq = 3\n\"eq#2\" = [1]\nrack = [\"eq#2\"]\n",
            "rack = [\"eq\"]\n[eq]\nbands = [1, 2, { freq = \"x\" }]\n",
        ] {
            let _ = from_text_rack(&rbr(body));
        }
        assert!(from_text_rack("version = 3").is_err());
        // a rack that is not an array is counted
        let (s, _, r) = from_text_rack(&rbr("rack = \"eq\"\n")).unwrap();
        assert_eq!((s.patch, r.modules_dropped), (RackPatch::default(), 1));
        // versions below 1 are refused
        for v in ["0", "-3"] {
            let text = format!("format = \"OpenRB-F38 Master Rack\"\nversion = {v}\n");
            assert!(from_text_rack(&text).unwrap_err().contains("version"));
        }
    }

    /// NaN, infinity and a huge array neither panic nor leave the limits.
    #[test]
    fn nan_infinity_and_huge_arrays_stay_within_the_limits() {
        let body = "input_trim_db = nan\n[eq]\noutput_db = inf\n[[eq.bands]]\nfreq = -inf\n\
                    gain_db = nan\n[sub_clean]\ncutoff_hz = nan\n[mixer.ch1]\npan = inf\n\
                    level_db = -inf\n[lfo]\ncross = nan\n[lfo.lfo1]\nrate_hz = inf\n\
                    [cv_trim]\n\"eq.band3.q\" = nan\n\"eq.band3.freq\" = inf\n\
                    [[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.q\"\ntrim = nan\n\
                    [[cv]]\nfrom = \"lfo1.out2\"\nto = \"eq.band3.gain_db\"\ntrim = inf\n";
        let (s, trims, report) = from_text_rack(&rbr(body)).unwrap();
        assert_eq!(s.banks[0].input_trim_db, 0.0);
        // a value that is not finite is ignored: the default stays
        assert_eq!(
            s.banks[0].eq.output_db,
            MasterRackSettings::default().eq.output_db
        );
        assert_eq!(
            s.banks[0].sub_clean.cutoff_hz,
            MasterRackSettings::default().sub_clean.cutoff_hz
        );
        assert_eq!(
            s.banks[0].mixer.ch[0].level_db,
            MasterRackSettings::default().mixer.ch[0].level_db
        );
        assert_eq!(trims.get(ParamRef::from_key("eq.band3.freq").unwrap()), 1.0);
        assert_eq!(report.dropped, 1);
        assert_eq!(s.cv.cables().next().unwrap().trim, 1.0);
        // 50 000 entries of each array: nothing past the limits is kept
        let rack = "\"eq\", ".repeat(50_000);
        let audio = "{ from = \"eq.out\", to = \"eq.in\" }, ".repeat(50_000);
        let text = rbr(&format!("rack = [{rack}]\naudio = [{audio}]\n"));
        let (s, _, report) = from_text_rack(&text).unwrap();
        assert_eq!(s.patch.len(), 1);
        assert_eq!(report.modules_dropped, 49_999);
        assert_eq!(s.patch.cables().count(), 0);
        assert_eq!(report.audio_dropped, 50_000);
    }

    /// A version 1 and a version 2 file written literally render the same samples, bit for
    /// bit, as the rack of the settings they hold, built directly (the chain's own
    /// sample-equality with the frozen original is `orb-engine`'s `equivalence.rs`).
    #[test]
    fn version_1_and_2_files_render_the_same_samples_as_the_settings_they_hold() {
        use orb_engine::master_rack::process_interleaved_f32;

        let v1 = "format = \"OpenRB-F38 Master Rack\"\nversion = 1\ninput_trim_db = -2\n\
                  [eq]\nenabled = true\noutput_db = 1.5\n[[eq.bands]]\nenabled = true\n\
                  freq = 900\ngain_db = 4\nq = 1.2\n[saturation]\nenabled = true\ndrive = 7\n\
                  mix = 0.8\n[compressor]\nenabled = true\nthreshold_db = -20\nratio = 4\n";
        let v2 = format!(
            "{}[lfo]\ncross = 0.25\n[lfo.lfo1]\non = true\nrate_hz = 3\n\
             [[cv]]\nfrom = \"lfo1.out1\"\nto = \"saturation.drive\"\ntrim = 0.5\n\
             [[cv]]\nfrom = \"lfo1.inv2\"\nto = \"eq.output_db\"\ntrim = -0.25\n",
            v1.replace("version = 1", "version = 2")
        );
        let mut base = MasterRackSettings {
            active: true,
            input_trim_db: -2.0,
            ..Default::default()
        };
        base.lfo = lfo_off();
        base.eq.enabled = true;
        base.eq.output_db = 1.5;
        base.eq.bands[0].enabled = true;
        base.eq.bands[0].freq = 900.0;
        base.eq.bands[0].gain_db = 4.0;
        base.eq.bands[0].q = 1.2;
        base.saturation.enabled = true;
        base.saturation.drive = 7.0;
        base.saturation.mix = 0.8;
        base.compressor.enabled = true;
        base.compressor.threshold_db = -20.0;
        base.compressor.ratio = 4.0;
        let mut with_cv = base;
        with_cv.lfo = LfoUnitSettings::default();
        with_cv.lfo.cross = 0.25;
        with_cv.lfo.lfo[0].on = true;
        with_cv.lfo.lfo[0].rate_hz = 3.0;
        // the version 2 file leaves the second LFO at the default (on)
        let cable = |from, to: &str, trim| CvCable {
            from,
            to: ParamId::from_key(to).unwrap(),
            trim,
        };
        let out1 = CvOutput::from_key("lfo1.out1").unwrap();
        let inv2 = CvOutput::from_key("lfo1.inv2").unwrap();
        with_cv
            .cables
            .plug(cable(out1, "saturation.drive", 0.5))
            .unwrap();
        with_cv
            .cables
            .plug(cable(inv2, "eq.output_db", -0.25))
            .unwrap();
        // a loud, busy stereo signal, two seconds
        let mut x = 12_345u32;
        let signal: Vec<i16> = (0..2 * 88_200)
            .map(|i| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (x >> 17) as i16 as f64 / 32_768.0;
                let tone = (i as f64 * 0.05).sin();
                ((0.5 * tone + 0.3 * noise) * 24_000.0) as i16
            })
            .collect();
        for (text, want) in [(v1.to_string(), base), (v2, with_cv)] {
            let (got, _, report) = from_text_rack(&text).unwrap();
            assert_eq!(report, CableReport::default());
            let want = RackSettings::from_panel(&want);
            let a = process_interleaved_f32(&got, &signal);
            let b = process_interleaved_f32(&want, &signal);
            assert_eq!(a.len(), b.len());
            assert!(a.iter().zip(&b).all(|(p, q)| p.to_bits() == q.to_bits()));
            // the rack is doing something: the output is not the input
            let dry = process_interleaved_f32(&RackSettings::default(), &signal);
            assert!(a.iter().zip(&dry).any(|(p, q)| p.to_bits() != q.to_bits()));
        }
    }

    /// The files API (`write_rack`, `read_rack`) on the song's sibling path keeps the whole
    /// patch; the app's song path is the panel's (menu.rs tests `rack_tests`).
    #[test]
    fn the_sibling_rbr_keeps_the_whole_modular_patch_through_the_files_api() {
        let (s, trims) = modular();
        let dir = std::env::temp_dir().join(format!("orb_rbr_song_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = sibling_path(&dir.join("Tune.rbs"));
        write_rack(&file, &s, &trims).unwrap();
        let (back, read, report) = read_rack(&file).unwrap();
        assert_eq!(report, CableReport::default());
        assert_eq!((back.patch, back.cv), (s.patch, s.cv));
        assert_eq!(read, trims.clone().with_cables(&s.cv));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
