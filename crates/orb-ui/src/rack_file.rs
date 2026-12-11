//! The `.rbr` file (ReBirth Rack): a Master Rack preset.
//!
//! A TOML text with a format name and a version, then one table per stage of the rack. The
//! `.rbs` song is never touched by the rack: when the rack is on, the preset is saved next to
//! the song with the same name and the extension `.rbr`, and a song opened with a `.rbr` beside
//! it gets the preset back. The same file is what the rack's Load and Save buttons use for
//! presets by hand.
//!
//! The reader starts from the rack's defaults, so a file without a key (an older version, a
//! hand edit) keeps the default for it, and every number is clamped to the range of its
//! control, so a hand-edited file cannot put the rack out of range. `active` is not stored: a
//! preset that is loaded is on.
//!
//! Version 2 adds ORB-LFO2000: an `lfo` table (`cross` and one table per LFO, `lfo1` and `lfo2`)
//! and an array of `[[cv]]` tables, one per cable (`from` the output jack's key, `to` the
//! control's registry key, `trim`). A version 1 file has neither: it loads with both LFOs off
//! and no cables. A cable that cannot be plugged is dropped and a trim out of range is clamped;
//! [`CableReport`] counts both so the status bar can say so. An optional `cv_trim` table keeps
//! the trim knobs of the CV inputs that are not at the default 50 % (`"eq.band3.freq" =
//! 0.25`, by registry key; [`CvTrims`]): without it every input is at 50 %.

use std::path::{Path, PathBuf};

use orb_engine::master_rack::{
    CLASSCOMP_RATIO_INF, CV_DEFAULT_TRIM, Cartridge, CrushMode, CvCable, CvOutput, CvPatch,
    EQ_BANDS, EqTarget, KeySource, LFO_RATE_MAX_HZ, LFO_RATE_MIN_HZ, LFO_SHUFFLE_MAX,
    LfoUnitSettings, MasterRackSettings, RotorSpeed, SYNC_DIVISIONS, Waveform,
    params::{self, ParamId},
};
use toml::{Table, Value};

/// The extension of a rack preset file, without the dot.
pub const EXTENSION: &str = "rbr";
/// The format name in the file's `format` key.
const FORMAT: &str = "OpenRB-F38 Master Rack";
/// The version of the layout of the file.
const VERSION: i64 = 2;

/// The `.rbr` file that belongs to the song file `song`: the same folder and name.
pub fn sibling_path(song: &Path) -> PathBuf {
    song.with_extension(EXTENSION)
}

/// The text of the preset file for `settings`, with every input's trim at 50 % (but the
/// plugged cables').
pub fn to_text(settings: &MasterRackSettings) -> String {
    to_text_with_trims(settings, &CvTrims::default())
}

/// The text of the preset file for `settings` and the CV inputs' `trims` (the plugged
/// cables' trims are their inputs').
pub fn to_text_with_trims(settings: &MasterRackSettings, trims: &CvTrims) -> String {
    let mut root = Table::new();
    root.insert("format".into(), Value::String(FORMAT.into()));
    root.insert("version".into(), Value::Integer(VERSION));
    let mut w = Writer(root);
    w.num("input_trim_db", settings.input_trim_db);

    let sc = &settings.sub_clean;
    w.table("sub_clean", |w| {
        w.flag("enabled", sc.enabled);
        w.num("cutoff_hz", sc.cutoff_hz);
    });
    let eq = &settings.eq;
    w.table("eq", |w| {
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

    w.0.insert("lfo".into(), Value::Table(lfo_to_table(&settings.lfo)));
    if let Some(cv) = cables_to_value(&settings.cables) {
        w.0.insert("cv".into(), cv);
    }
    let trims = trims.clone().with_cables(&settings.cables);
    if let Some(t) = cv_trims_to_value(&trims) {
        w.0.insert("cv_trim".into(), t);
    }

    let body = toml::to_string(&w.0).unwrap_or_default();
    format!("# OpenRB-F38 Master Rack preset (.rbr). Edit with care: values are clamped.\n{body}")
}

/// The settings a preset file holds, with the rack on (`active`). An error says why the text is
/// not a rack preset. Cables that were dropped are not reported: see [`from_text_report`].
pub fn from_text(text: &str) -> Result<MasterRackSettings, String> {
    from_text_report(text).map(|(s, _)| s)
}

/// [`from_text`] with the count of the cables that were dropped or clamped.
pub fn from_text_report(text: &str) -> Result<(MasterRackSettings, CableReport), String> {
    from_text_full(text).map(|(s, _, r)| (s, r))
}

/// [`from_text_report`] with the CV inputs' trims (the `cv_trim` table; a plugged cable's trim
/// is its input's, so it wins over the table's).
pub fn from_text_full(text: &str) -> Result<(MasterRackSettings, CvTrims, CableReport), String> {
    let root: Table = text
        .parse()
        .map_err(|e| format!("not a rack preset (invalid TOML): {e}"))?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("not a rack preset (it is not an OpenRB-F38 Master Rack file)".into());
    }
    let version = match root.get("version").and_then(Value::as_integer) {
        Some(v) if v > VERSION => {
            return Err(format!(
                "the preset is version {v}; this app reads up to {VERSION}"
            ));
        }
        Some(v) => v,
        None => return Err("not a rack preset (no version)".into()),
    };
    let mut s = MasterRackSettings {
        active: true,
        ..Default::default()
    };
    let r = Reader(Some(&root));
    r.num("input_trim_db", &mut s.input_trim_db, -12.0, 12.0);

    let sc = r.sub("sub_clean");
    sc.flag("enabled", &mut s.sub_clean.enabled);
    sc.num("cutoff_hz", &mut s.sub_clean.cutoff_hz, 15.0, 60.0);

    let eq = r.sub("eq");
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
            let b = Reader(v.as_table());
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

    let mut report = CableReport::default();
    let mut trims = CvTrims::default();
    // a version 1 file, or one without the `lfo` table, knows no LFO: both stay off
    s.lfo = lfo_off();
    if version >= 2 {
        if let Some(t) = r.sub("lfo").0 {
            s.lfo = lfo_from_table(Some(t), MasterRackSettings::default().lfo)?;
        }
        (s.cables, report) = cables_from_value(root.get("cv"));
        trims = cv_trims_from_value(root.get("cv_trim"), &mut report).with_cables(&s.cables);
    }
    Ok((s, trims, report))
}

/// ORB-LFO2000 with both LFOs off (the state of a file or settings without an `lfo` table).
pub fn lfo_off() -> LfoUnitSettings {
    let mut unit = LfoUnitSettings::default();
    for l in &mut unit.lfo {
        l.on = false;
    }
    unit
}

/// What reading the `[[cv]]` array did: cables that could not be plugged were dropped, trims
/// out of range were clamped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CableReport {
    /// The cables dropped: an unknown output or control key, a trim that is not a number, or
    /// an output or control that already has a cable.
    pub dropped: usize,
    /// The cables kept, and the inputs' trims (`cv_trim`) read, with a trim clamped to -1..1.
    pub clamped: usize,
    /// The entries of the `cv_trim` table dropped: a key that is no control, or a value that
    /// is not a number.
    pub trims_dropped: usize,
}

impl CableReport {
    /// A sentence for the status bar, empty when nothing was dropped or clamped.
    pub fn note(&self) -> String {
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut parts = Vec::new();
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
            let cv = if parts.is_empty() { "CV " } else { "" };
            parts.push(format!("{c} {cv}trim{} clamped", plural(c)));
        }
        parts.join(", ")
    }
}

/// The status message of a preset loaded from `path`, with the report's note when cables were
/// dropped or clamped.
pub fn loaded_message(path: &Path, report: &CableReport) -> String {
    let note = report.note();
    if note.is_empty() {
        format!("Master Rack preset loaded: {}", path.display())
    } else {
        format!("Master Rack preset loaded: {} ({note})", path.display())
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

/// The `lfo` table of ORB-LFO2000's controls (also the app settings' `rack_lfo`).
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
/// numbers are clamped; an unknown waveform is an error.
pub fn lfo_from_table(t: Option<&Table>, base: LfoUnitSettings) -> Result<LfoUnitSettings, String> {
    let mut unit = base;
    let r = Reader(t);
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

/// The `[[cv]]` array of the cables, or none when there are none.
pub fn cables_to_value(patch: &CvPatch) -> Option<Value> {
    let cables: Vec<Value> = patch
        .cables()
        .map(|c| {
            let mut w = Writer(Table::new());
            w.0.insert("from".into(), Value::String(c.from.key().into()));
            w.0.insert("to".into(), Value::String(c.to.key().into()));
            w.num("trim", c.trim);
            Value::Table(w.0)
        })
        .collect();
    (!cables.is_empty()).then_some(Value::Array(cables))
}

/// The cables of a `cv` array (a missing or wrong-typed array is no cables). A cable with an
/// unknown key, a trim that is not a number, or a jack that is taken is dropped; a missing trim
/// is the default 50 %, one out of range is clamped. [`CableReport`] counts both.
pub fn cables_from_value(value: Option<&Value>) -> (CvPatch, CableReport) {
    let mut patch = CvPatch::default();
    let mut report = CableReport::default();
    let Some(Value::Array(items)) = value else {
        return (patch, report);
    };
    for item in items {
        let key = |k: &str| item.get(k).and_then(Value::as_str);
        let from = key("from").and_then(CvOutput::from_key);
        let to = key("to").and_then(ParamId::from_key);
        let trim = match item.get("trim") {
            None => Some(CV_DEFAULT_TRIM),
            Some(Value::Float(f)) => Some(*f as f32),
            Some(Value::Integer(i)) => Some(*i as f32),
            Some(_) => None,
        };
        let (Some(from), Some(to), Some(trim)) = (from, to, trim.filter(|t| !t.is_nan())) else {
            report.dropped += 1;
            continue;
        };
        let clamped = trim.clamp(-1.0, 1.0);
        let cable = CvCable {
            from,
            to,
            trim: clamped,
        };
        if patch.plug(cable).is_err() {
            report.dropped += 1;
        } else if clamped != trim {
            report.clamped += 1;
        }
    }
    (patch, report)
}

/// The trim knobs of the CV inputs, one per control of the registry (by `ParamId::index`):
/// task-191 makes the trim the input's own setting, -1 to 1 (-100 to +100 %), 50 % by default.
/// A cable carries its input's trim (`CvCable::trim`); the knob of an input without a cable
/// keeps its value here, for the files and the settings.
#[derive(Debug, Clone, PartialEq)]
pub struct CvTrims(Vec<f32>);

impl Default for CvTrims {
    fn default() -> Self {
        Self(vec![CV_DEFAULT_TRIM; params::params().len()])
    }
}

impl CvTrims {
    /// The trim of `id`'s input.
    pub fn get(&self, id: ParamId) -> f32 {
        self.0[id.index()]
    }

    /// Sets the trim of `id`'s input, clamped to -1..1 (NaN is ignored).
    pub fn set(&mut self, id: ParamId, trim: f32) {
        if !trim.is_nan() {
            self.0[id.index()] = trim.clamp(-1.0, 1.0);
        }
    }

    /// The trims with each plugged cable's trim on its input: a cable's trim is its input's.
    pub fn with_cables(mut self, patch: &CvPatch) -> Self {
        for c in patch.cables() {
            self.set(c.to, c.trim);
        }
        self
    }
}

/// The `cv_trim` table: the inputs whose trim is not the default 50 %, by registry key, or
/// none when every trim is the default.
pub fn cv_trims_to_value(trims: &CvTrims) -> Option<Value> {
    let mut w = Writer(Table::new());
    for id in params::ids() {
        let t = trims.get(id);
        if t != CV_DEFAULT_TRIM {
            w.num(id.key(), t);
        }
    }
    (!w.0.is_empty()).then_some(Value::Table(w.0))
}

/// The trims of a `cv_trim` table (a missing or wrong-typed table: every trim 50 %). A key
/// that is no control or `active`, or a value that is not a number, is dropped and counted in
/// `report.trims_dropped`; a value out of range is clamped and counted in `report.clamped`.
pub fn cv_trims_from_value(value: Option<&Value>, report: &mut CableReport) -> CvTrims {
    let mut trims = CvTrims::default();
    let Some(Value::Table(t)) = value else {
        return trims;
    };
    for (key, v) in t {
        let trim = match v {
            Value::Float(f) => Some(*f as f32),
            Value::Integer(i) => Some(*i as f32),
            _ => None,
        };
        let (Some(id), Some(trim)) = (ParamId::from_key(key), trim.filter(|t| !t.is_nan())) else {
            report.trims_dropped += 1;
            continue;
        };
        let clamped = trim.clamp(-1.0, 1.0);
        if clamped != trim {
            report.clamped += 1;
        }
        trims.set(id, clamped);
    }
    trims
}

/// Reads the preset file at `path`.
pub fn read(path: &Path) -> Result<MasterRackSettings, String> {
    read_report(path).map(|(s, _)| s)
}

/// [`read`] with the count of the cables that were dropped or clamped.
pub fn read_report(path: &Path) -> Result<(MasterRackSettings, CableReport), String> {
    read_full(path).map(|(s, _, r)| (s, r))
}

/// [`read_report`] with the CV inputs' trims (see [`from_text_full`]).
pub fn read_full(path: &Path) -> Result<(MasterRackSettings, CvTrims, CableReport), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("{}: not a rack preset (not UTF-8 text)", path.display()))?;
    from_text_full(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes the preset file at `path` (every input's trim at 50 % but the plugged cables').
pub fn write(path: &Path, settings: &MasterRackSettings) -> Result<(), String> {
    write_with_trims(path, settings, &CvTrims::default())
}

/// Writes the preset file at `path` with the CV inputs' `trims`.
pub fn write_with_trims(
    path: &Path,
    settings: &MasterRackSettings,
    trims: &CvTrims,
) -> Result<(), String> {
    std::fs::write(path, to_text_with_trims(settings, trims))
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

/// Reads a TOML table over a default: a missing or wrong-typed key leaves the default.
struct Reader<'a>(Option<&'a Table>);

impl<'a> Reader<'a> {
    fn sub(&self, key: &str) -> Reader<'a> {
        Reader(self.0.and_then(|t| t.get(key)).and_then(Value::as_table))
    }

    fn num(&self, key: &str, out: &mut f32, lo: f32, hi: f32) {
        let v = match self.0.and_then(|t| t.get(key)) {
            Some(Value::Float(f)) => *f as f32,
            Some(Value::Integer(i)) => *i as f32,
            _ => return,
        };
        if v.is_finite() {
            *out = v.clamp(lo, hi);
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
    use super::*;

    fn busy() -> MasterRackSettings {
        let mut s = MasterRackSettings {
            active: true,
            input_trim_db: -1.5,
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
        assert_eq!(t["version"].as_integer(), Some(2));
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
                trims_dropped: 0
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
                trims_dropped: 3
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
        let id = |k: &str| ParamId::from_key(k).unwrap();
        let mut s = MasterRackSettings::default();
        let mut trims = CvTrims::default();
        trims.set(id("eq.band3.freq"), 0.25);
        trims.set(id("limiter.ceiling_db"), -1.0);
        s.cables
            .plug(CvCable {
                from: CvOutput::from_key("lfo2.inv1").unwrap(),
                to: id("vinyl.wow"),
                trim: -0.5,
            })
            .unwrap();
        let text = to_text_with_trims(&s, &trims);
        let t: Table = text.parse().unwrap();
        let ct = t["cv_trim"].as_table().unwrap();
        assert_eq!(ct.len(), 3, "{ct:?}");
        assert_eq!(ct["eq.band3.freq"].as_float(), Some(0.25));
        assert_eq!(ct["vinyl.wow"].as_float(), Some(-0.5), "the cable's trim");
        let (back, read, report) = from_text_full(&text).unwrap();
        assert_eq!(report, CableReport::default());
        assert_eq!(back.cables, s.cables);
        assert_eq!(read, trims.clone().with_cables(&s.cables));
        assert_eq!(read.get(id("eq.band3.freq")), 0.25);
        assert_eq!(read.get(id("eq.band3.q")), CV_DEFAULT_TRIM);
        // all at the default: no table, and none read back as all 50 %
        let plain = to_text(&MasterRackSettings::default());
        assert!(!plain.contains("cv_trim"));
        assert_eq!(from_text_full(&plain).unwrap().1, CvTrims::default());
        // bad entries
        let text = format!(
            "{HEAD}[cv_trim]\n\"eq.band3.freq\" = 7\n\"eq.bandX.q\" = 0.1\n\
             \"active\" = 0.2\n\"eq.band2.q\" = \"x\"\n\"eq.band4.q\" = -0.75\n"
        );
        let (_, read, report) = from_text_full(&text).unwrap();
        assert_eq!(
            report,
            CableReport {
                dropped: 0,
                clamped: 1,
                trims_dropped: 3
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
            from_text_full(&text).unwrap().1.get(id("eq.band3.freq")),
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
    fn the_file_has_a_format_and_a_version_and_no_active_flag() {
        let text = to_text(&busy());
        assert!(
            text.contains("format = \"OpenRB-F38 Master Rack\""),
            "{text}"
        );
        assert!(text.contains("version = 2"));
        assert!(!text.contains("active"));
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
        assert_eq!(s.input_trim_db, 12.0);
        assert_eq!(s.limiter.ceiling_db, 0.0);
        assert_eq!(
            s.limiter.boost_db,
            MasterRackSettings::default().limiter.boost_db
        );
        assert_eq!(s.compressor.ratio, 1.0);
        assert_eq!(s.compressor.release_ms, 10.0);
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
        write(&path, &busy()).unwrap();
        assert_eq!(read(&path).unwrap(), busy());
        assert!(read(&dir.join("missing.rbr")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
