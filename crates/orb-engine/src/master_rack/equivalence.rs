//! The equivalence test of task-203 (docs/modular_rack.md section 9): the rack of modules
//! running the default patch against the frozen copy of the fixed chain of main `e4fcb4f`
//! (`master_rack/legacy/`), over seeded random scenarios, bit for bit on every output sample,
//! every field of the meters after every call, and the latency.
//!
//! A scenario sets every control of the registry at random (every unit on in half of them),
//! plugs 0 to 17 random CV cables (the ON of the vinyl unit, ORB-Rotary and the limiter
//! included, for `delay_paths`), feeds synthetic key buses that differ from the mix (KEY is
//! random: MIX, 808 or 909; the key whole, short or absent), plays or stops the transport at
//! one of two tempos from the song's start, calls with 1024, 333 or 4096 frames (or a mix,
//! and now and then an empty call followed by new settings),
//! and between calls changes settings and cables (as the player does), toggles the transport
//! and resets the rack. The export path (`process_interleaved_f32_keyed` and `_i16_keyed`) is
//! compared the same way.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::legacy as old;
use super::params::{self, ParamId};
use super::*;

/// The scenarios of the processor and of the export, and their length.
const SCENARIOS: usize = 200;
const EXPORTS: usize = 40;
const SECONDS: usize = 3;

/// xorshift64* from a seed.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in `[0, 1)`.
    fn uniform(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, p: f64) -> bool {
        self.uniform() < p
    }
}

/// The frozen copy's key of the live key `key`: SUB CLEAN's controls are ORB-EQ1's since
/// task-235 (`eq.sub_clean.*`), and `sub_clean.*` in the frozen copy.
fn frozen_key(key: &str) -> String {
    match key.strip_prefix("eq.sub_clean.") {
        Some(rest) => format!("sub_clean.{rest}"),
        None => key.to_string(),
    }
}

/// The live key of the frozen copy's key `key` (see [`frozen_key`]).
fn live_key(key: &str) -> String {
    match key.strip_prefix("sub_clean.") {
        Some(rest) => format!("eq.sub_clean.{rest}"),
        None => key.to_string(),
    }
}

/// The ON switches of the audio units.
const UNIT_SWITCHES: [&str; 10] = [
    "eq.sub_clean.enabled",
    "eq.enabled",
    "stereo.enabled",
    "vinyl.enabled",
    "bitcrush.enabled",
    "rotary.enabled",
    "saturation.enabled",
    "compressor.enabled",
    "classcomp.enabled",
    "limiter.enabled",
];

fn id(key: &str) -> ParamId {
    ParamId::from_key(key).unwrap_or_else(|| panic!("no control {key}"))
}

/// Whether the frozen copy has the control: not the mixer's (task-213), which is not in the
/// default patch, nor MASTER IN's PAD (task-268), which is off by default.
fn in_frozen(p: &params::Param) -> bool {
    p.unit != params::Unit::Mixer && p.key != "input.pad"
}

/// The controls the frozen copy has ([`in_frozen`]). Leaving the others out keeps the
/// scenarios those of task-203.
fn frozen_params() -> Vec<&'static params::Param> {
    params::params().iter().filter(|p| in_frozen(p)).collect()
}

/// The controls whose moves click in the frozen copy and glide or fade in the live rack since
/// task-269 and task-270 (`master_rack/moving.rs` tests their moves). They have a random
/// position in every scenario, and hold it: with them still, every sample is still the fixed
/// chain's. The bands' controls (`eq.band*`) are held too ([`is_held`]).
const HELD: [&str; 36] = [
    "eq.enabled",
    "eq.sub_clean.enabled",
    "eq.sub_clean.cutoff_hz",
    "eq.low_cut.enabled",
    "eq.low_cut.freq",
    "eq.low_cut.steep",
    "eq.high_cut.enabled",
    "eq.high_cut.freq",
    "eq.high_cut.steep",
    "stereo.enabled",
    "stereo.bass_mono",
    "stereo.bass_mono_hz",
    "vinyl.enabled",
    "vinyl.cartridge",
    "vinyl.rpm45",
    "vinyl.wow",
    "vinyl.flutter",
    "vinyl.wear",
    "bitcrush.enabled",
    "bitcrush.mode",
    "rotary.enabled",
    "rotary.drive",
    "rotary.crunch",
    "rotary.xover_hz",
    "rotary.blend",
    "rotary.mic_distance",
    "saturation.enabled",
    "saturation.drive",
    "saturation.warmth",
    "compressor.enabled",
    "classcomp.enabled",
    "classcomp.solo",
    "limiter.enabled",
    "limiter.ceiling_db",
    "limiter.soft_clip",
    "limiter.soft_clip_amount",
];

/// Whether the control `key` holds still within a scenario with the settings `s`.
/// ORB-ClassComp's KEY and HPF do with SOLO on, which lets hear them change.
fn is_held(key: &str, s: &MasterRackSettings) -> bool {
    let heard = matches!(key, "classcomp.key" | "classcomp.sidechain") && s.classcomp.solo;
    heard || key.starts_with("eq.band") || HELD.contains(&key)
}

/// A random cable: a random jack into a random control that is not held, a delaying unit's ON
/// a quarter of the time; a taken jack or input plugs nothing.
///
/// The ON of ORB-Vinyl and of ORB-Rotary toggles by the cable as in the frozen copy (it was
/// clean there) in a unit that is in the path already. ORB-LIMAX's clicked, so its cable has no
/// trim: the unit stays as it is, on or off, and in the path. A cable that takes a delaying unit
/// in or out of the path is not compared here; moving.rs measures it.
fn plug_random(s: &mut MasterRackSettings, rng: &mut Rng) {
    let from = CvOutput::from_index(rng.below(CvOutput::COUNT)).unwrap();
    let to = if rng.chance(0.25) {
        id(DELAY_SWITCH_KEYS[rng.below(3)])
    } else {
        let all: Vec<ParamId> = params::ids()
            .filter(|id| in_frozen(id.param()) && !is_held(id.key(), s))
            .collect();
        all[rng.below(all.len())]
    };
    let mut trim = (rng.uniform() * 2.0 - 1.0) as f32;
    if to.key() == "limiter.enabled" {
        trim = 0.0;
    }
    let _ = s.cables.plug(CvCable { from, to, trim });
}

/// Which of the delaying units are in the path: on, or with a cable on their ON.
fn in_path(s: &MasterRackSettings) -> [bool; 3] {
    DELAY_SWITCH_KEYS.map(|key| {
        let to = id(key);
        to.param().get(s) >= 0.5 || s.cables.cable_into(to).is_some()
    })
}

/// Every control at a random position, the rack on, `0..=17` random cables.
fn random_settings(rng: &mut Rng, all_on: bool) -> MasterRackSettings {
    let mut s = MasterRackSettings {
        active: true,
        ..MasterRackSettings::default()
    };
    for p in frozen_params() {
        p.set_norm(&mut s, rng.uniform());
    }
    if all_on {
        for key in UNIT_SWITCHES {
            id(key).param().set(&mut s, 1.0);
        }
    }
    for _ in 0..rng.below(CvOutput::COUNT + 1) {
        plug_random(&mut s, rng);
    }
    s
}

/// A change between calls: a few controls moved (none that is held), and sometimes the cables
/// changed or all pulled out. A change of the cables that would take a delaying unit into or
/// out of the path is not made: the live rack crosses to the other latency (task-270), the
/// frozen copy jumps.
fn mutate(s: &mut MasterRackSettings, rng: &mut Rng) {
    let mut all = frozen_params();
    all.retain(|p| !is_held(p.key, s));
    for _ in 0..1 + rng.below(4) {
        all[rng.below(all.len())].set_norm(s, rng.uniform());
    }
    let before = *s;
    match rng.below(6) {
        0 => s.cables = CvPatch::default(),
        1 | 2 => plug_random(s, rng),
        3 => {
            let first = s.cables.cables().next().copied();
            if let Some(c) = first {
                s.cables.unplug_output(c.from);
            }
        }
        _ => {}
    }
    if in_path(s) != in_path(&before) {
        s.cables = before.cables;
    }
}

/// The frozen copy's settings for `s`, through the registry's keys (bank 1 and its cables);
/// both `Debug` forms must be equal, but for the mixer's settings, the PAD and the KEY's IN,
/// which the frozen copy has not.
fn to_legacy(s: &MasterRackSettings) -> old::MasterRackSettings {
    let mut o = old::MasterRackSettings {
        active: s.active,
        ..old::MasterRackSettings::default()
    };
    for p in frozen_params() {
        let q = old::params::ParamId::from_key(&frozen_key(p.key))
            .unwrap_or_else(|| panic!("the frozen copy has no {}", p.key))
            .param();
        q.set(&mut o, p.get(s));
    }
    for c in s.cables.cables() {
        o.cables
            .plug(old::CvCable {
                from: old::CvOutput::from_index(c.from.index()).unwrap(),
                to: old::params::ParamId::from_key(&frozen_key(c.to.key())).unwrap(),
                trim: c.trim,
            })
            .unwrap();
    }
    let mixer = format!(", mixer: {:?}", s.mixer);
    let pad = format!(", input_pad: {:?}", s.input_pad);
    assert_eq!(
        format!("{s:?}")
            .replacen(&mixer, "", 1)
            .replacen(&pad, "", 1)
            .replacen(", key_in: false", "", 1),
        format!("{o:?}"),
        "settings conversion"
    );
    o
}

/// What [`meter_bits`] calls on both racks' meters.
impl params::CvTarget {
    fn key(self) -> String {
        self.param().expect("a built-in control").key()
    }
}

/// Every field of the meters as bits, the same list for both racks.
macro_rules! meter_bits {
    ($m:expr) => {{
        let m = &$m;
        let mut v: Vec<u64> = [
            m.input_peak_l,
            m.input_peak_r,
            m.output_peak_l,
            m.output_peak_r,
            m.output_rms_l,
            m.output_rms_r,
            m.compressor_gr_db,
            m.limiter_gr_db,
            m.lufs_momentary,
            m.lufs_short,
            m.correlation,
            m.vinyl_turn,
            m.crush_peak,
            m.classcomp_gr_db,
            m.rotary_horn,
            m.rotary_drum,
            m.lfo[0],
            m.lfo[1],
            m.lfo_sum,
        ]
        .iter()
        .map(|x| u64::from(x.to_bits()))
        .collect();
        v.push(u64::from(m.rotary_fast));
        for c in &m.cv {
            match c {
                None => v.push(u64::MAX),
                Some(c) => {
                    // the control by its key in today's table (the frozen copy's or a
                    // `ParamRef`'s, the frozen copy's SUB CLEAN keys mapped)
                    let key = live_key(&c.to.key());
                    let to = params::ParamRef::from_key(&key).expect("a control");
                    v.push(to.id().index() as u64);
                    v.push(u64::from(to.inst()));
                    v.push(u64::from(c.norm.to_bits()));
                }
            }
        }
        v
    }};
}

/// Panics at the first sample whose bits differ.
fn same_bits(what: &str, live: &[f32], frozen: &[f32]) {
    assert_eq!(live.len(), frozen.len(), "{what}: lengths");
    if let Some(i) = live
        .iter()
        .zip(frozen)
        .position(|(a, b)| a.to_bits() != b.to_bits())
    {
        panic!(
            "{what}: sample {i} differs: modules {} ({:#010x}), frozen {} ({:#010x})",
            live[i],
            live[i].to_bits(),
            frozen[i],
            frozen[i].to_bits()
        );
    }
}

/// A synthetic program: a few partials with a slow tremolo, noise and loud bursts, at a level
/// that drives the limiter now and then.
struct Program {
    freqs: [f64; 3],
    phases: [f64; 3],
    level: f64,
    noise: f64,
    rng: Rng,
    t: u64,
}

impl Program {
    fn new(rng: &mut Rng) -> Self {
        Self {
            freqs: [
                30.0 + 200.0 * rng.uniform(),
                200.0 + 2_000.0 * rng.uniform(),
                2_000.0 + 15_000.0 * rng.uniform(),
            ],
            phases: [0.0; 3],
            level: 0.05 + 1.2 * rng.uniform(),
            noise: 0.2 * rng.uniform(),
            rng: Rng::new(rng.next()),
            t: 0,
        }
    }

    fn sample(&mut self, ch: usize) -> f32 {
        let mut x = 0.0;
        for (k, (f, p)) in self.freqs.iter().zip(&mut self.phases).enumerate() {
            *p += 2.0 * PI * f * (1.0 + 0.01 * ch as f64) / SAMPLE_RATE;
            x += p.sin() / (k + 1) as f64;
        }
        let trem = 0.6 + 0.4 * (self.t as f64 * 2.0 * PI * 0.7 / SAMPLE_RATE).sin();
        let burst = if (self.t / 4_410) % 7 == 3 { 2.5 } else { 1.0 };
        let n = self.noise * (2.0 * self.rng.uniform() - 1.0);
        ((x * trem * burst + n) * self.level * 0.5) as f32
    }

    /// `n` stereo frames.
    fn frames(&mut self, n: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for _ in 0..n {
            l.push(self.sample(0));
            r.push(self.sample(1));
            self.t += 1;
        }
        (l, r)
    }
}

/// A key bus: decaying hits at `period` frames (a drum machine's channel), not the mix.
fn key_bus(start: usize, n: usize, period: usize, freq: f64) -> Vec<f32> {
    (start..start + n)
        .map(|t| {
            let age = (t % period) as f64;
            let env = (-age / 2_000.0).exp();
            (env * (2.0 * PI * freq * age / SAMPLE_RATE).sin() * 0.9) as f32
        })
        .collect()
}

/// Both racks take `s` as the player hands settings over (copy, recalculate the filters).
fn apply(live: &mut MasterRack, frozen: &mut old::MasterRack, s: &MasterRackSettings) {
    // the panel's settings as the player takes them: the default patch, the panel as bank 1
    live.update(RackUpdate::new(RackSettings::from_panel(s)).unwrap());
    assert!(
        !live.swap_pending(),
        "the default patch stays: no plan change"
    );
    frozen.settings = to_legacy(s);
    frozen.recalculate_filters();
}

/// One processor scenario.
fn scenario(seed: u64) {
    let mut rng = Rng::new(seed);
    let mut s = random_settings(&mut rng, seed.is_multiple_of(2));
    let mut live = MasterRack::new();
    let mut frozen = old::MasterRack::new();
    apply(&mut live, &mut frozen, &s);
    let tempo: u32 = if rng.chance(0.5) { 120_000 } else { 87_500 };
    let mut playing = rng.chance(0.75);
    let mut ticks = 0.0;
    let sizes = [1024, 333, 4096];
    // one size for the whole scenario, or a mix
    let size_mode = rng.below(4);
    // the key: whole, short (a part of the call), absent
    let key_mode = rng.below(3);
    let (p808, p909) = (5_000 + rng.below(20_000), 3_000 + rng.below(20_000));
    let mut program = Program::new(&mut rng);
    let total = SECONDS * SAMPLE_RATE as usize;
    let mut done = 0;
    let mut call = 0;
    while done < total {
        // an empty call now and then (the first call in a tenth of the scenarios): it primes
        // the smoothers with its settings, and the next call may bring others
        let empty = if call == 0 {
            seed % 10 == 3
        } else {
            rng.chance(0.03)
        };
        let n = if empty {
            0
        } else {
            sizes[if size_mode < 3 {
                size_mode
            } else {
                rng.below(3)
            }]
            .min(total - done)
        };
        let (mut l1, mut r1) = program.frames(n);
        let (mut l2, mut r2) = (l1.clone(), r1.clone());
        let k808 = key_bus(done, n, p808, 60.0);
        let k909 = key_bus(done, n, p909, 180.0);
        let key = match key_mode {
            0 => Some([&k808[..], &k909[..]]),
            1 => Some([&k808[..n / 2], &k909[..n / 3]]),
            _ => None,
        };
        for (tp, tempo_, ticks_) in [
            (
                &mut live.transport_playing,
                &mut live.song_tempo,
                &mut live.song_ticks,
            ),
            (
                &mut frozen.transport_playing,
                &mut frozen.song_tempo,
                &mut frozen.song_ticks,
            ),
        ] {
            *tp = playing;
            *tempo_ = tempo;
            *ticks_ = ticks;
        }
        live.process_stereo_keyed(&mut l1, &mut r1, key);
        frozen.process_stereo_keyed(&mut l2, &mut r2, key);
        let what = format!("seed {seed} call {call} at frame {done} ({n} frames)");
        same_bits(&format!("{what}, left"), &l1, &l2);
        same_bits(&format!("{what}, right"), &r1, &r2);
        assert_eq!(
            meter_bits!(live.meters),
            meter_bits!(frozen.meters),
            "{what}: meters {:?} / {:?}",
            live.meters,
            frozen.meters
        );
        assert_eq!(
            live.latency_samples(),
            frozen.latency_samples(),
            "{what}: latency"
        );
        if playing {
            ticks += n as f64 * tempo as f64 * crate::seq::TEMPO_STEP / 64.0;
        }
        done += n;
        call += 1;
        // what happens between calls
        // after an empty call, always new settings
        if empty || rng.chance(0.15) {
            mutate(&mut s, &mut rng);
            apply(&mut live, &mut frozen, &s);
        }
        if rng.chance(0.04) {
            playing = !playing;
        }
        if rng.chance(0.02) {
            // a song switch: the player resets the rack and plays from the start
            live.reset();
            frozen.reset();
            ticks = 0.0;
        }
    }
}

/// One export scenario: both export functions, f32 and i16.
fn export(seed: u64) {
    let mut rng = Rng::new(seed ^ 0x0E0E_0E0E);
    let s = random_settings(&mut rng, seed.is_multiple_of(2));
    let frames = 10_000 + rng.below(60_000);
    let mut program = Program::new(&mut rng);
    let (l, r) = program.frames(frames);
    let mut samples: Vec<i16> = l
        .iter()
        .zip(&r)
        .flat_map(|(a, b)| [a, b].map(|x| (x * 32768.0).clamp(-32768.0, 32767.0) as i16))
        .collect();
    if rng.chance(0.3) {
        // an odd trailing sample
        samples.push(1234);
    }
    let key_frames = if rng.chance(0.5) {
        frames
    } else {
        rng.below(frames)
    };
    let k808 = key_bus(0, key_frames, 7_000, 55.0);
    let k909 = key_bus(0, key_frames, 5_000, 200.0);
    let keys: Vec<[f32; 2]> = k808.iter().zip(&k909).map(|(a, b)| [*a, *b]).collect();
    let tempo = [120_000, 133_000][rng.below(2)];
    let start_ticks = rng.below(4 * 768) as f64;
    let t = SongTransport { tempo, start_ticks };
    let t_old = old::SongTransport { tempo, start_ticks };
    let o = to_legacy(&s);
    let rs = RackSettings::from_panel(&s);
    let a = process_interleaved_f32_keyed(&rs, &samples, &keys, t);
    let b = old::process_interleaved_f32_keyed(&o, &samples, &keys, t_old);
    same_bits(&format!("export seed {seed}, f32"), &a, &b);
    let a = process_interleaved_i16_keyed(&rs, &samples, &keys, t);
    let b = old::process_interleaved_i16_keyed(&o, &samples, &keys, t_old);
    assert!(a == b, "export seed {seed}, i16: the samples differ");
}

/// Runs `f` on `0..count` over the machine's threads.
fn each_seed(count: usize, f: fn(u64)) {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        break;
                    }
                    f(i as u64);
                }
            });
        }
    });
}

/// The settings conversion is exact for the default and for random settings.
#[test]
fn the_frozen_copy_takes_the_same_settings() {
    to_legacy(&MasterRackSettings::default());
    let mut rng = Rng::new(7);
    for i in 0..200 {
        to_legacy(&random_settings(&mut rng, i % 2 == 0));
    }
}

/// task-203 AC #2: the default patch of modules renders every sample and meter of the fixed
/// chain.
#[test]
fn the_default_patch_is_the_fixed_chain_bit_for_bit() {
    each_seed(SCENARIOS, scenario);
}

/// task-203 AC #2: the export path too.
#[test]
fn the_default_patch_exports_as_the_fixed_chain() {
    each_seed(EXPORTS, export);
}

/// Every module has the shape the design gives it (docs/modular_rack.md 1.3 and 1.5).
#[test]
fn the_modules_have_their_ports_and_latency() {
    use modules::*;
    assert_eq!((LfoModule::INPUTS, LfoModule::OUTPUTS), (0, 0));
    assert_eq!((VinylModule::LATENCY, RotaryModule::LATENCY), (192, 40));
    assert_eq!(LimiterModule::LATENCY, LOOKAHEAD_SAMPLES);
    assert_eq!(
        DEFAULT_PATCH.iter().filter(|k| k.has_audio()).count(),
        9,
        "nine audio modules between MASTER IN and MASTER OUT (SUB CLEAN is ORB-EQ1's, task-235)"
    );
    assert_eq!(SLICE, LFO_BLOCK);
}

/// task-265: TRIM's range went from -12..+12 to -24..+3 dB; at 0 and -12 dB the sound is the
/// frozen chain's, sample for sample.
#[test]
fn the_trim_sounds_as_before_at_0_and_minus_12_db() {
    for db in [0.0, -12.0] {
        let s = MasterRackSettings {
            active: true,
            input_trim_db: db,
            ..MasterRackSettings::default()
        };
        let mut live = MasterRack::new();
        let mut frozen = old::MasterRack::new();
        apply(&mut live, &mut frozen, &s);
        assert_eq!(live.settings.banks[0].input_trim_db, db);
        let mut rng = Rng::new(265);
        let mut noise = Program::new(&mut rng);
        for _ in 0..16 {
            let (mut l, mut r) = noise.frames(1024);
            let (mut fl, mut fr) = (l.clone(), r.clone());
            live.process_stereo(&mut l, &mut r);
            frozen.process_stereo(&mut fl, &mut fr);
            same_bits("left", &l, &fl);
            same_bits("right", &r, &fr);
        }
    }
}
