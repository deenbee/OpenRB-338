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

use std::path::{Path, PathBuf};

use orb_engine::master_rack::{
    CLASSCOMP_RATIO_INF, Cartridge, CrushMode, EQ_BANDS, EqTarget, KeySource, MasterRackSettings,
    RotorSpeed,
};
use toml::{Table, Value};

/// The extension of a rack preset file, without the dot.
pub const EXTENSION: &str = "rbr";
/// The format name in the file's `format` key.
const FORMAT: &str = "OpenRB-F38 Master Rack";
/// The version of the layout of the file.
const VERSION: i64 = 1;

/// The `.rbr` file that belongs to the song file `song`: the same folder and name.
pub fn sibling_path(song: &Path) -> PathBuf {
    song.with_extension(EXTENSION)
}

/// The text of the preset file for `settings`.
pub fn to_text(settings: &MasterRackSettings) -> String {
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

    let body = toml::to_string(&w.0).unwrap_or_default();
    format!("# OpenRB-F38 Master Rack preset (.rbr). Edit with care: values are clamped.\n{body}")
}

/// The settings a preset file holds, with the rack on (`active`). An error says why the text is
/// not a rack preset.
pub fn from_text(text: &str) -> Result<MasterRackSettings, String> {
    let root: Table = text
        .parse()
        .map_err(|e| format!("not a rack preset (invalid TOML): {e}"))?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("not a rack preset (it is not an OpenRB-F38 Master Rack file)".into());
    }
    match root.get("version").and_then(Value::as_integer) {
        Some(v) if v > VERSION => {
            return Err(format!(
                "the preset is version {v}; this app reads up to {VERSION}"
            ));
        }
        Some(_) => {}
        None => return Err("not a rack preset (no version)".into()),
    }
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
    Ok(s)
}

/// Reads the preset file at `path`.
pub fn read(path: &Path) -> Result<MasterRackSettings, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("{}: not a rack preset (not UTF-8 text)", path.display()))?;
    from_text(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes the preset file at `path`.
pub fn write(path: &Path, settings: &MasterRackSettings) -> Result<(), String> {
    std::fs::write(path, to_text(settings)).map_err(|e| format!("{}: {e}", path.display()))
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
        s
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
        assert!(text.contains("version = 1"));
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
