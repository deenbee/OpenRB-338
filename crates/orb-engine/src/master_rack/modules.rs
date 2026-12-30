//! The Master Rack's units as modules (task-203, docs/modular_rack.md section 1): each unit owns
//! its DSP state, its smoothers, its priming and the parameters its filters were computed
//! from, and processes a slice of at most [`SLICE`] samples from its input port into its output
//! port (f64 stereo, [`StereoBuf`]). [`MasterRack`](super::MasterRack) runs them as the
//! default patch ([`DEFAULT_PATCH`], today's order) between the fixed MASTER IN
//! ([`MasterInModule`]) and METERS ([`MetersModule`]).
//!
//! The split keeps every sample of the fixed chain (section 1.4): a module steps its smoothers
//! on every sample even while it is off, primes them on its first slice, and redoes its per
//! slice setup idempotently; the limiter and ORB-ClassComp's key line take every sample even
//! off; the audio stays f64 between modules. The test `master_rack/equivalence.rs` renders the
//! default patch against the frozen copy of the fixed chain (`master_rack/legacy/`).

use std::f64::consts::PI;

use super::classcomp::{ClassComp, ClassCompParams, Keys};
use super::lfo::{Clock, Lfo};
use super::rotary::{Rotary, RotaryParams};
use super::*;

/// The most samples a module processes at once: one control block.
pub const SLICE: usize = LFO_BLOCK;

/// Audio between modules: stereo f64, as `l` and `r` inside the fixed chain.
pub type StereoBuf = [[f64; SLICE]; 2];

/// A silent port.
pub const SILENCE: StereoBuf = [[0.0; SLICE]; 2];

/// Whether a delaying module is in the signal path ([`ModuleKind::in_path`]): one off by a
/// cable still delays (docs/modular_rack.md 5.3). While its switch changes that, the rack
/// crosses between its two timelines ([`Crossing`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    Out,
    Entering,
    In,
    Leaving,
}

/// What is the same for every module in a slice.
pub struct SliceCtx<'a> {
    /// The samples of the slice, 1..=[`SLICE`].
    pub n: usize,
    pub transport_playing: bool,
    /// `1 - exp(-1 / (SMOOTH_SECONDS * SAMPLE_RATE))`.
    pub smooth_k: f64,
    /// Where the module of this step is, if it delays.
    pub path: Path,
    /// During a crossing, the share of the new timeline in each sample.
    pub share: &'a [f64; SLICE],
    /// MASTER IN's key buses (channel 0 the TR-808's, 1 the TR-909's) for ORB-ClassComp's
    /// internal key (docs/modular_rack.md 2.3), silence where the caller gave none.
    pub key: &'a StereoBuf,
    /// How long ORB-ClassComp's key waits: the latency of the audio at its input, `A` of
    /// docs/modular_rack.md 5.2: on the old and on the new timeline, equal but in a crossing.
    pub key_delay: [usize; 2],
    /// How long each input waits on its compensation line, `d = A - L_in` of
    /// docs/modular_rack.md 5.1 (0 for an input without a cable), on the old and on the new
    /// timeline: they differ from 0 only where paths join, at a mixer, a third-party module
    /// with several inputs or an ORB-ClassComp with a cable in its KEY IN.
    pub in_delay: [[usize; MAX_INPUTS]; 2],
}

impl SliceCtx<'_> {
    /// The end of a delaying module: `out` holds what it makes of `inp`, delayed, unless it is
    /// out of the path. Out, `inp` passes; coming in or leaving, the two cross.
    pub fn cross_path(&self, inp: &StereoBuf, out: &mut StereoBuf) {
        if self.path == Path::In {
            return;
        }
        for (out, inp) in out.iter_mut().zip(inp) {
            for (i, (out, &dry)) in out.iter_mut().zip(inp).take(self.n).enumerate() {
                *out = match self.path {
                    Path::Entering => fade_to(dry, *out, self.share[i]),
                    Path::Leaving => fade_to(*out, dry, self.share[i]),
                    _ => dry,
                };
            }
        }
    }
}

/// `dry` into `wet` by a unit's switch over a slice of `n` samples: all of `wet` when it is
/// fully on.
fn fade_unit(on: &mut OnFade, enabled: bool, n: usize, dry: &StereoBuf, wet: &mut StereoBuf) {
    if enabled && on.is_full() {
        return;
    }
    for i in 0..n {
        let share = on.step(enabled);
        for (wet, dry) in wet.iter_mut().zip(dry) {
            wet[i] = fade_to(dry[i], wet[i], share);
        }
    }
}

/// What a module adds to its meter over a call: the largest gain reduction (compressor,
/// ORB-ClassComp, limiter) or peak (the bitcrusher's LEDs) of the call's samples.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModuleAcc {
    pub max: f32,
}

impl ModuleKind {
    /// Its delay in samples while it is in the path (docs/modular_rack.md 1.5). 0 for
    /// [`ModuleKind::Ext`], whose modules have their own ([`ExtShape::latency`]).
    pub fn latency(self) -> usize {
        match self {
            ModuleKind::MasterIn
            | ModuleKind::MasterOut
            | ModuleKind::Machine
            | ModuleKind::Ext => 0,
            ModuleKind::Lfo => LfoModule::LATENCY,
            ModuleKind::Eq => EqModule::LATENCY,
            ModuleKind::Stereo => StereoModule::LATENCY,
            ModuleKind::Vinyl => VinylModule::LATENCY,
            ModuleKind::Bitcrush => BitcrushModule::LATENCY,
            ModuleKind::Rotary => RotaryModule::LATENCY,
            ModuleKind::Saturation => SaturationModule::LATENCY,
            ModuleKind::Compressor => CompressorModule::LATENCY,
            ModuleKind::ClassComp => ClassCompModule::LATENCY,
            ModuleKind::Limiter => LimiterModule::LATENCY,
            ModuleKind::Splitter => SplitterModule::LATENCY,
            ModuleKind::Mixer => MixerModule::LATENCY,
        }
    }

    /// Whether an instance with the settings `bank` is in the signal path: on, or with a CV
    /// cable on its ON switch (`on_cabled`). The fixed kinds always are. (A third-party module is
    /// not asked here: [`ExtRack::paths`].)
    pub fn in_path(self, bank: &MasterRackSettings, on_cabled: bool) -> bool {
        match self {
            ModuleKind::MasterIn
            | ModuleKind::MasterOut
            | ModuleKind::Machine
            | ModuleKind::Ext => true,
            ModuleKind::Lfo => LfoModule::in_path(bank, on_cabled),
            ModuleKind::Eq => EqModule::in_path(bank, on_cabled),
            ModuleKind::Stereo => StereoModule::in_path(bank, on_cabled),
            ModuleKind::Vinyl => VinylModule::in_path(bank, on_cabled),
            ModuleKind::Bitcrush => BitcrushModule::in_path(bank, on_cabled),
            ModuleKind::Rotary => RotaryModule::in_path(bank, on_cabled),
            ModuleKind::Saturation => SaturationModule::in_path(bank, on_cabled),
            ModuleKind::Compressor => CompressorModule::in_path(bank, on_cabled),
            ModuleKind::ClassComp => ClassCompModule::in_path(bank, on_cabled),
            ModuleKind::Limiter => LimiterModule::in_path(bank, on_cabled),
            ModuleKind::Splitter => SplitterModule::in_path(bank, on_cabled),
            ModuleKind::Mixer => MixerModule::in_path(bank, on_cabled),
        }
    }
}

/// The shape every movable module has (docs/modular_rack.md 1.3). The rack dispatches with a
/// `match` on [`ModuleKind`]; the trait is not used as an object.
pub trait RackModule: Default {
    /// Audio ports.
    const INPUTS: usize;
    const OUTPUTS: usize;
    /// Its delay in samples while it is in the path.
    const LATENCY: usize;
    /// Whether it is in the signal path: on, or with a CV cable on its ON switch.
    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool;
    /// Back to the state of a fresh module, keeping its filters' coefficients (as
    /// `MasterRack::reset` always did): the next slice primes it again.
    ///
    /// It runs on the audio thread (a module coming in with a plan change). The default builds
    /// the module on the stack and moves it in: at most 9600 bytes (ORB-Vinyl; ORB-Rotary
    /// 5520, ORB-EQ1 4304, ORB-LIMAX 3120, the others under 0.8 KiB), about the size the fixed
    /// chain already built there when a vinyl or rotary unit switched on. ORB-ClassComp and the
    /// mixer, whose lines are on the heap, reset in place.
    fn reset(&mut self) {
        *self = Self::default();
    }
    /// Sets the coefficients of its filters from `bank`, keeping their state: all of them with
    /// `force`, else only those whose parameters moved since the last call. Not of the filters
    /// that glide ([`Section`], [`Filter`]), which take their knobs as they run.
    fn set_filters(&mut self, _bank: &MasterRackSettings, _force: bool) {}
    /// Processes `ctx.n` samples from `ins` into `outs` with the settings `bank` (the panel's or
    /// a control block's effective ones), adding to its meter in `acc`.
    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        acc: &mut ModuleAcc,
    );
}

/// Runs a module from its inputs `ins` (at least [`RackModule::INPUTS`], each its port's
/// buffer or [`SILENCE`]) into its output buffers `outs` (at least [`RackModule::OUTPUTS`]).
#[inline]
pub fn run_module<M: RackModule>(
    m: &mut M,
    ctx: &SliceCtx,
    bank: &MasterRackSettings,
    ins: &[&StereoBuf],
    outs: &mut [StereoBuf],
    acc: &mut ModuleAcc,
) {
    m.process(ctx, bank, &ins[..M::INPUTS], &mut outs[..M::OUTPUTS], acc);
}

/// The smoothing constant of every user-facing gain.
pub fn smooth_k() -> f64 {
    1.0 - (-1.0 / (SMOOTH_SECONDS * SAMPLE_RATE)).exp()
}

// ---------------------------------------------------------------------------------------------
// Fixed modules

/// MASTER IN: the ReBirth mix through the INPUT TRIM (task-212) and the PAD (task-268), and
/// the IN meter after them.
#[derive(Debug, Clone, Default)]
pub struct MasterInModule {
    sm_trim: Smooth,
    primed: bool,
}

impl MasterInModule {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The rack's input `left` and `right` (`ctx.n` frames) trimmed into `out`; `peak` takes
    /// the IN meter's peaks.
    pub fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        left: &[f32],
        right: &[f32],
        out: &mut StereoBuf,
        peak: &mut [f32; 2],
    ) {
        // one gain for both, so the PAD glides as TRIM does; off, it takes exactly 0 dB
        let pad_db = if bank.input_pad { INPUT_PAD_DB } else { 0.0 };
        let trim_t = 10.0f64.powf((bank.input_trim_db as f64 - pad_db as f64) / 20.0);
        if !self.primed {
            self.sm_trim.cur = trim_t;
            self.primed = true;
        }
        for i in 0..ctx.n {
            let trim = self.sm_trim.step(trim_t, ctx.smooth_k);
            let l = left[i] as f64 * trim;
            let r = right[i] as f64 * trim;
            peak[0] = peak[0].max(l.abs() as f32);
            peak[1] = peak[1].max(r.abs() as f32);
            out[0][i] = l;
            out[1][i] = r;
        }
    }
}

/// METERS' accumulators over a call: the OUT peaks and the sums of the RMS and the
/// correlation.
#[derive(Debug, Clone, Copy, Default)]
pub struct OutAcc {
    pub peak: [f32; 2],
    pub sum_ll: f64,
    pub sum_rr: f64,
    pub sum_lr: f64,
}

/// METERS: what reaches MASTER OUT (peaks, RMS, LUFS, correlation). No audio ports: it reads
/// MASTER OUT's input.
#[derive(Debug, Clone)]
pub struct MetersModule {
    // Loudness meter (BS.1770 K-weighting, 100 ms sub-blocks)
    k_shelf_l: Biquad,
    k_shelf_r: Biquad,
    k_high_l: Biquad,
    k_high_r: Biquad,
    lufs_ring: [f64; LUFS_RING],
    lufs_head: usize,
    lufs_filled: usize,
    lufs_part_sum: f64,
    lufs_part_n: usize,
    pub correlation: f64,
}

impl Default for MetersModule {
    fn default() -> Self {
        Self {
            k_shelf_l: Biquad::default(),
            k_shelf_r: Biquad::default(),
            k_high_l: Biquad::default(),
            k_high_r: Biquad::default(),
            lufs_ring: [0.0; LUFS_RING],
            lufs_head: 0,
            lufs_filled: 0,
            lufs_part_sum: 0.0,
            lufs_part_n: 0,
            correlation: 0.0,
        }
    }
}

impl MetersModule {
    /// The filters' state and the loudness and correlation history (the K-weighting's
    /// coefficients stay).
    pub fn reset(&mut self) {
        for b in [
            &mut self.k_shelf_l,
            &mut self.k_shelf_r,
            &mut self.k_high_l,
            &mut self.k_high_r,
        ] {
            b.reset();
        }
        self.lufs_ring.fill(0.0);
        self.lufs_head = 0;
        self.lufs_filled = 0;
        self.lufs_part_sum = 0.0;
        self.lufs_part_n = 0;
        self.correlation = 0.0;
    }

    /// The K-weighting's coefficients.
    pub fn set_filters(&mut self) {
        self.k_shelf_l.set_k_shelf();
        self.k_shelf_r.set_k_shelf();
        self.k_high_l.set_k_highpass();
        self.k_high_r.set_k_highpass();
    }

    /// Meters `ctx.n` samples of `inp`, MASTER OUT's input.
    pub fn process(&mut self, ctx: &SliceCtx, inp: &StereoBuf, acc: &mut OutAcc) {
        for (&l, &r) in inp[0][..ctx.n].iter().zip(&inp[1][..ctx.n]) {
            acc.peak[0] = acc.peak[0].max(l.abs() as f32);
            acc.peak[1] = acc.peak[1].max(r.abs() as f32);

            // Loudness (K-weighted) and correlation of what leaves the rack
            let kl = self.k_high_l.process(self.k_shelf_l.process(l));
            let kr = self.k_high_r.process(self.k_shelf_r.process(r));
            self.lufs_part_sum += kl * kl + kr * kr;
            self.lufs_part_n += 1;
            if self.lufs_part_n >= LUFS_SUB_BLOCK {
                self.lufs_ring[self.lufs_head] = self.lufs_part_sum;
                self.lufs_head = (self.lufs_head + 1) % LUFS_RING;
                self.lufs_filled = (self.lufs_filled + 1).min(LUFS_RING);
                self.lufs_part_sum = 0.0;
                self.lufs_part_n = 0;
            }
            acc.sum_ll += l * l;
            acc.sum_rr += r * r;
            acc.sum_lr += l * r;
        }
    }

    /// The loudness in LUFS over the last `blocks` 100 ms sub-blocks: the completed ones and the
    /// one being filled, so the window is between `blocks - 1` and `blocks` sub-blocks long.
    pub fn loudness(&self, blocks: usize) -> f64 {
        let done = self.lufs_filled.min(blocks.saturating_sub(1));
        let mut sum = self.lufs_part_sum;
        let mut count = self.lufs_part_n as f64;
        for i in 0..done {
            let idx = (self.lufs_head + LUFS_RING - 1 - i) % LUFS_RING;
            sum += self.lufs_ring[idx];
            count += LUFS_SUB_BLOCK as f64;
        }
        if count < 1.0 {
            return LUFS_FLOOR;
        }
        let mean_square = sum / count;
        if mean_square <= 1e-12 {
            return LUFS_FLOOR;
        }
        (-0.691 + 10.0 * mean_square.log10()).max(LUFS_FLOOR)
    }
}

// ---------------------------------------------------------------------------------------------
// Movable modules

/// ORB-LFO2000: two LFOs and the state of the CV inputs its cables feed. No audio: the rack
/// steps it once per control block ([`LFO_BLOCK`]).
#[derive(Debug, Clone, Default)]
pub struct LfoModule {
    pub lfo: Lfo,
    /// The LFO controls the LFOs ran with in the last control block (the panel's, or modulated
    /// by a cable in the block before).
    pub settings: LfoUnitSettings,
    /// Per output jack: the state of its cable's CV input, and the cable it belongs to (a
    /// new cable starts from a fresh state).
    pub cv_hold: [CvHold; CvOutput::COUNT],
    pub cv_cables: [Option<RackCvCable>; CvOutput::COUNT],
}

impl LfoModule {
    /// The LFOs' outputs of a control block at the song position `ticks`.
    pub fn step(&mut self, ticks: f64) -> [f64; 2] {
        self.lfo.step(&self.settings, Clock { ticks })
    }

    /// Back to the start of a render: the LFOs and the CV inputs' state.
    pub fn reset_modulation(&mut self) {
        self.lfo.reset();
        self.forget_cables();
    }

    /// Every cable is new: no switch or step state from an earlier patch.
    pub fn forget_cables(&mut self) {
        self.cv_hold = [CvHold::default(); CvOutput::COUNT];
        self.cv_cables = [None; CvOutput::COUNT];
    }
}

impl RackModule for LfoModule {
    const INPUTS: usize = 0;
    const OUTPUTS: usize = 0;
    const LATENCY: usize = 0;

    fn in_path(_bank: &MasterRackSettings, _on_cabled: bool) -> bool {
        false
    }

    fn reset(&mut self) {
        self.reset_modulation();
    }

    /// Nothing per sample: the LFOs move per control block (`MasterRack::control_block`).
    fn process(
        &mut self,
        _ctx: &SliceCtx,
        _bank: &MasterRackSettings,
        _ins: &[&StereoBuf],
        _outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
    }
}

/// ORB-EQ1: SUB CLEAN at its input (task-235: a 24 dB/oct infrasonic high-pass, the bank's
/// `sub_clean`), then the cuts, six bands (stereo, mid or side) and the output gain. SUB CLEAN
/// has its own ON switch: it works with the EQ off too.
///
/// The filters' knobs glide and their switches fade ([`Section`]); a band whose GAIN is at 0 dB
/// is off, and one that changes between STEREO, MID and SIDE fades out of the one and into the
/// other. ACTIVE fades the whole EQ.
#[derive(Debug, Clone)]
pub struct EqModule {
    // two cascaded sections each; a cut's second one is in at 24 dB/oct
    sub_clean: [Section; 2],
    low_cut: [Section; 2],
    high_cut: [Section; 2],
    /// Per band its filter and the signal it is on: a band on the mid or the side filters that
    /// one alone.
    bands: [(Section, EqTarget); EQ_BANDS],
    sm_out: Smooth,
    on: OnFade,
    primed: bool,
}

impl Default for EqModule {
    fn default() -> Self {
        Self {
            sub_clean: [Section::new(Shape::HighPass); 2],
            low_cut: [Section::new(Shape::HighPass); 2],
            high_cut: [Section::new(Shape::LowPass); 2],
            bands: std::array::from_fn(|i| (Section::new(band_shape(i)), EqTarget::Stereo)),
            sm_out: Smooth::default(),
            on: OnFade::default(),
            primed: false,
        }
    }
}

/// `[l, r]` to `[mid, side]` over the first `n` samples.
fn to_mid_side([l, r]: &mut StereoBuf, n: usize) {
    for (l, r) in l[..n].iter_mut().zip(&mut r[..n]) {
        (*l, *r) = (0.5 * (*l + *r), 0.5 * (*l - *r));
    }
}

/// `[mid, side]` to `[l, r]` over the first `n` samples.
fn from_mid_side([m, s]: &mut StereoBuf, n: usize) {
    for (m, s) in m[..n].iter_mut().zip(&mut s[..n]) {
        (*m, *s) = (*m + *s, *m - *s);
    }
}

impl RackModule for EqModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = 0;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.eq.enabled || bank.sub_clean.enabled || on_cabled
    }

    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        let n = ctx.n;
        let s = &bank.eq;
        let out_t = 10.0f64.powf(s.output_db as f64 / 20.0);
        if !self.primed {
            self.sm_out.cur = out_t;
            self.primed = true;
        }
        let mut gain = [0.0; SLICE];
        for g in &mut gain[..n] {
            *g = self.sm_out.step(out_t, ctx.smooth_k);
        }
        for (out, inp) in out.iter_mut().zip(inp) {
            out[..n].copy_from_slice(&inp[..n]);
        }

        // SUB CLEAN, then the cuts, stereo bands, mid/side bands, output gain
        let sub = bank.sub_clean;
        let sub = sub.enabled.then(|| Tone::cut(sub.cutoff_hz as f64));
        for f in &mut self.sub_clean {
            let [l, r] = &mut *out;
            f.run(sub, [&mut l[..n], &mut r[..n]]);
        }
        let back = !self.on.is_unused();
        if self.on.begin(s.enabled) && back {
            let cuts = self.low_cut.iter_mut().chain(&mut self.high_cut);
            for f in cuts.chain(self.bands.iter_mut().map(|(f, _)| f)) {
                f.restart();
            }
        }
        if !s.enabled && self.on.is_out() {
            return;
        }
        let dry = *out;
        for (cut, pair) in [
            (&s.low_cut, &mut self.low_cut),
            (&s.high_cut, &mut self.high_cut),
        ] {
            let tone = cut_tone(cut);
            for (f, tone) in pair.iter_mut().zip([tone, tone.filter(|_| cut.steep)]) {
                let [l, r] = &mut *out;
                f.run(tone, [&mut l[..n], &mut r[..n]]);
            }
        }
        let mut tones = [None; EQ_BANDS];
        let mut ms = false;
        for ((tone, (f, on)), band) in tones.iter_mut().zip(&mut self.bands).zip(&s.bands) {
            // a band that is out goes where it is wanted; one that is not leaves first
            if f.is_out() {
                *on = band.target;
            }
            *tone = band_tone(band).filter(|_| *on == band.target);
            if *on == EqTarget::Stereo {
                let [l, r] = &mut *out;
                f.run(*tone, [&mut l[..n], &mut r[..n]]);
            } else {
                ms |= tone.is_some() || !f.is_out();
            }
        }
        if ms {
            to_mid_side(out, n);
        }
        for ((f, on), tone) in self.bands.iter_mut().zip(tones) {
            match on {
                EqTarget::Stereo => {}
                EqTarget::Mid => f.run(tone, [&mut out[0][..n]]),
                EqTarget::Side => f.run(tone, [&mut out[1][..n]]),
            }
        }
        if ms {
            from_mid_side(out, n);
        }
        for ch in out.iter_mut() {
            for (x, g) in ch[..n].iter_mut().zip(&gain) {
                *x *= g;
            }
        }
        fade_unit(&mut self.on, s.enabled, n, &dry, out);
    }
}

/// STEREO: bass mono and width (task-212: its own module).
#[derive(Debug, Clone)]
pub struct StereoModule {
    // Bass mono: a 24 dB/oct high-pass (two cascaded sections) on the side signal
    side_hp: [Section; 2],
    sm_width: Smooth,
    on: OnFade,
    primed: bool,
}

impl Default for StereoModule {
    fn default() -> Self {
        Self {
            side_hp: [Section::new(Shape::HighPass); 2],
            sm_width: Smooth::default(),
            on: OnFade::default(),
            primed: false,
        }
    }
}

impl RackModule for StereoModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = 0;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.stereo.enabled || on_cabled
    }

    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        let n = ctx.n;
        let s = &bank.stereo;
        let width_t = s.width as f64;
        if !self.primed {
            self.sm_width.cur = width_t;
            self.primed = true;
        }
        let mut width = [0.0; SLICE];
        for w in &mut width[..n] {
            *w = self.sm_width.step(width_t, ctx.smooth_k);
        }
        for (out, inp) in out.iter_mut().zip(inp) {
            out[..n].copy_from_slice(&inp[..n]);
        }
        let back = !self.on.is_unused();
        if self.on.begin(s.enabled) && back {
            for f in &mut self.side_hp {
                f.restart();
            }
        }
        if !s.enabled && self.on.is_out() {
            return;
        }
        // Bass mono high-passes the side signal (24 dB/oct), so what is below the crossover is
        // mono and a mono input passes untouched. (Subtracting a low-passed copy instead cannot
        // cancel: the low-pass lags in phase, and at 40 Hz with a 100 Hz crossover it removes
        // almost nothing.)
        let tone = s
            .bass_mono_enabled
            .then(|| Tone::cut(s.bass_mono_freq as f64));
        let bass_mono = tone.is_some() || !self.side_hp[0].is_out();
        let mut ms = *out;
        to_mid_side(&mut ms, n);
        for f in &mut self.side_hp {
            f.run(tone, [&mut ms[1][..n]]);
        }
        for i in 0..n {
            // at a width of 1 without bass mono the input passes untouched
            if bass_mono || (width[i] - 1.0).abs() > 0.001 {
                let (mid, side) = (ms[0][i], ms[1][i] * width[i]);
                out[0][i] = mid + side;
                out[1][i] = mid - side;
            }
        }
        fade_unit(&mut self.on, s.enabled, n, inp, out);
    }
}

/// ORB-Vinyl: wow and flutter, the record's noise, the cartridge.
#[derive(Debug, Clone, Default)]
pub struct VinylModule {
    pub vinyl: Vinyl,
    was_on: bool,
}

impl RackModule for VinylModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = VINYL_DELAY;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.vinyl.enabled || on_cabled
    }

    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        // switched off by a cable: still in the path, all dry (the mix glides to 0); by hand
        // the crossing takes it out
        let mut vs = bank.vinyl;
        if !vs.enabled && ctx.path != Path::Leaving {
            vs.mix = 0.0;
        }
        let p = VinylParams::new(&vs, ctx.transport_playing);
        // the record starts and stops in about 150 ms
        let gate_k = 1.0 - (-1.0 / (0.150 * SAMPLE_RATE)).exp();
        let on = ctx.path != Path::Out;
        if on && !self.was_on {
            // a unit switched on starts clean; its delay line has the signal up to now, for the
            // crossing, but after a bypass or a plan change, when that is stale
            if ctx.path == Path::Entering {
                self.vinyl.start_warm();
            } else {
                self.vinyl = Vinyl::default();
            }
        }
        self.was_on = on;
        if on {
            self.vinyl
                .process(inp, out, ctx.n, &p, ctx.smooth_k, gate_k);
        } else {
            self.vinyl.feed(inp, ctx.n);
        }
        ctx.cross_path(inp, out);
    }
}

/// The crusher in one MODE: the held samples, and the high crush's crossover low-pass.
#[derive(Debug, Clone, Copy, Default)]
struct Crusher {
    mode: CrushMode,
    hold: [f64; 2],
    low: [f64; 2],
}

impl Crusher {
    /// The crushed sample of `dry`; `take` is whether the hold takes a new one.
    #[inline]
    fn process(&mut self, dry: [f64; 2], take: bool, levels: f64, lp_k: f64) -> [f64; 2] {
        // high crush crushes only what is above the crossover (a one-pole split, which sums
        // back to the input exactly)
        let mut src = dry;
        if self.mode == CrushMode::HighCrush {
            for ch in 0..2 {
                self.low[ch] += lp_k * (dry[ch] - self.low[ch]);
                src[ch] = dry[ch] - self.low[ch];
            }
        }
        if take {
            let sine = self.mode == CrushMode::SineCrush;
            for (hold, x) in self.hold.iter_mut().zip(src) {
                *hold = crush_sample(x, levels, sine);
            }
        }
        let mut wet = self.hold;
        if self.mode == CrushMode::HighCrush {
            for (w, low) in wet.iter_mut().zip(self.low) {
                *w += low;
            }
        }
        wet
    }
}

/// F38-BCSH: sample and hold at the RATE, then the bit depth. ACTIVE fades; a new MODE runs
/// beside the old one while the two cross ([`ON_FADE`]). RATE and BITS are not smoothed: the
/// steps they make are the unit's sound.
#[derive(Debug, Clone)]
pub struct BitcrushModule {
    crusher: Crusher,
    /// The crusher in the MODE before, and the samples left of the crossing from it.
    old: Crusher,
    cross: usize,
    /// The hold phase, both crushers'.
    phase: f64,
    sm_mix: Smooth,
    sm_level: Smooth,
    on: OnFade,
    primed: bool,
}

impl Default for BitcrushModule {
    fn default() -> Self {
        Self {
            crusher: Crusher::default(),
            old: Crusher::default(),
            cross: 0,
            phase: 1.0,
            sm_mix: Smooth::default(),
            sm_level: Smooth::default(),
            on: OnFade::default(),
            primed: false,
        }
    }
}

impl RackModule for BitcrushModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = 0;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.bitcrush.enabled || on_cabled
    }

    /// The crushed signal's peak goes to `acc`, for the LEDs.
    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        let s = &bank.bitcrush;
        let enabled = s.enabled;
        let step = s.rate_hz() / SAMPLE_RATE;
        let levels = 2.0f64.powf((s.bits as f64).clamp(1.0, 16.0));
        let mix_t = (s.mix as f64).clamp(0.0, 1.0);
        let level_t = 10.0f64.powf((s.level_db as f64).clamp(-24.0, 6.0) / 20.0);
        let lp_k = 1.0 - (-2.0 * PI * HIGH_CRUSH_HZ / SAMPLE_RATE).exp();
        if !self.primed {
            self.sm_mix.cur = mix_t;
            self.sm_level.cur = level_t;
            self.primed = true;
        }
        let back = !self.on.is_unused();
        let now = [inp[0][0], inp[1][0]];
        if self.on.begin(enabled) {
            // the hold takes the next sample
            self.crusher = Crusher {
                mode: s.mode,
                hold: [0.0; 2],
                low: if back { now } else { [0.0; 2] },
            };
            self.phase = 1.0;
            self.cross = 0;
        }
        if enabled && self.cross == 0 && s.mode != self.crusher.mode {
            // the new MODE starts holding the signal as it is
            self.old = self.crusher;
            self.crusher = Crusher {
                mode: s.mode,
                hold: [0.0; 2],
                low: now,
            };
            // the loop takes this sample again: `low` moves twice on it, while the fade is at 0
            self.crusher.process(now, true, levels, lp_k);
            self.cross = ON_FADE;
        }
        for i in 0..ctx.n {
            let on = self.on.step(enabled);
            let mix = self.sm_mix.step(mix_t, ctx.smooth_k);
            let level = self.sm_level.step(level_t, ctx.smooth_k);
            let dry = [inp[0][i], inp[1][i]];
            let mut wet = dry;
            if on > 0.0 {
                self.phase += step;
                let take = self.phase >= 1.0;
                if take {
                    self.phase -= self.phase.floor();
                }
                wet = self.crusher.process(dry, take, levels, lp_k);
                if self.cross > 0 {
                    self.cross -= 1;
                    let share = fade_curve(ON_FADE - self.cross);
                    let old = self.old.process(dry, take, levels, lp_k);
                    wet = [0, 1].map(|ch| fade_to(old[ch], wet[ch], share));
                }
                acc.max = acc.max.max(wet[0].abs().max(wet[1].abs()) as f32);
            }
            for ch in 0..2 {
                let y = (dry[ch] + mix * (wet[ch] - dry[ch])) * level;
                out[ch][i] = if on > 0.0 {
                    fade_to(dry[ch], y, on)
                } else {
                    dry[ch]
                };
            }
        }
    }
}

/// ORB-Rotary: the rotary speaker cabinet.
#[derive(Debug, Clone, Default)]
pub struct RotaryModule {
    pub rotary: Rotary,
    was_on: bool,
}

impl RackModule for RotaryModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = ROTARY_DELAY;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.rotary.enabled || on_cabled
    }

    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        // switched off by a cable: still in the path, dry at unity (mix and volume glide); by
        // hand the crossing takes it out
        let mut rs = bank.rotary;
        if !rs.enabled && ctx.path != Path::Leaving {
            rs.mix = 0.0;
            rs.volume_db = 0.0;
        }
        let p = RotaryParams::new(&rs);
        let on = ctx.path != Path::Out;
        if on && !self.was_on {
            // a unit switched on starts clean; for the crossing its delay lines have the signal
            // up to now, but after a bypass or a plan change, when that is stale
            if ctx.path == Path::Entering {
                self.rotary.start_warm(&p, ctx.smooth_k);
            } else {
                self.rotary = Rotary::default();
            }
        }
        self.was_on = on;
        if on {
            self.rotary.process(inp, out, ctx.n, &p, ctx.smooth_k);
        } else {
            self.rotary.feed(inp, ctx.n);
        }
        ctx.cross_path(inp, out);
    }
}

/// SATURATION: tape / transformer saturation (anti-aliased, level compensated). Its knobs glide
/// and its switch fades ([`Saturator`], [`OnFade`]); DRIVE at 0 is off too.
#[derive(Debug, Clone, Default)]
pub struct SaturationModule {
    sat: Saturator,
    dc: [DcBlock; 2],
    sm_mix: Smooth,
    on: OnFade,
    primed: bool,
}

impl RackModule for SaturationModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = 0;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.saturation.enabled || on_cabled
    }

    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        let s = &bank.saturation;
        let enabled = s.enabled && s.drive > 0.01;
        let knobs = [
            (s.drive as f64).clamp(0.0, 20.0),
            (s.warmth as f64).clamp(0.0, 1.0),
        ];
        let mix_t = (s.mix as f64).clamp(0.0, 1.0);
        if !self.primed {
            self.sm_mix.cur = mix_t;
            self.primed = true;
        }
        if self.on.begin(enabled) {
            self.sat.start(knobs);
            self.dc = [DcBlock::default(); 2];
        }
        for i in 0..ctx.n {
            let on = self.on.step(enabled);
            let mix = self.sm_mix.step(mix_t, ctx.smooth_k) * on;
            let mut l = inp[0][i];
            let mut r = inp[1][i];
            if on > 0.0 {
                let [wet_l, wet_r] = self.sat.process([l, r], knobs);
                let wet_l = self.dc[0].process(wet_l);
                let wet_r = self.dc[1].process(wet_r);
                l = (1.0 - mix) * l + mix * wet_l;
                r = (1.0 - mix) * r + mix * wet_r;
            }
            out[0][i] = l;
            out[1][i] = r;
        }
    }
}

/// COMPRESSOR: the VCA-style bus compressor.
#[derive(Debug, Clone)]
pub struct CompressorModule {
    sidechain_l: Biquad,
    sidechain_r: Biquad,
    /// The smoothed gain reduction in dB (positive).
    gr: f64,
    /// A slow average of the gain reduction, for the auto release.
    slow: f64,
    sm_makeup: Smooth,
    sm_mix: Smooth,
    on: OnFade,
    primed: bool,
    /// The sidechain frequency the filters were computed for.
    filters_for: f32,
}

impl Default for CompressorModule {
    fn default() -> Self {
        Self {
            sidechain_l: Biquad::default(),
            sidechain_r: Biquad::default(),
            gr: 0.0,
            slow: 0.0,
            sm_makeup: Smooth::default(),
            sm_mix: Smooth::default(),
            on: OnFade::default(),
            primed: false,
            filters_for: BusCompressorSettings::default().sidechain_hz,
        }
    }
}

impl RackModule for CompressorModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = 0;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.compressor.enabled || on_cabled
    }

    fn reset(&mut self) {
        self.sidechain_l.reset();
        self.sidechain_r.reset();
        self.gr = 0.0;
        self.slow = 0.0;
        self.on = OnFade::default();
        self.primed = false;
    }

    fn set_filters(&mut self, bank: &MasterRackSettings, force: bool) {
        let hz = bank.compressor.sidechain_hz;
        if force || self.filters_for != hz {
            let sc_fc = (hz as f64).clamp(20.0, 300.0);
            self.sidechain_l.set_highpass(sc_fc);
            self.sidechain_r.set_highpass(sc_fc);
        }
        self.filters_for = hz;
    }

    /// The gain reduction goes to `acc`.
    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        let s = &bank.compressor;
        let enabled = s.enabled;
        let thresh = s.threshold_db as f64;
        let ratio = (s.ratio as f64).max(1.0);
        let knee = (s.knee_db as f64).clamp(0.0, 24.0);
        let makeup_t = 10.0f64.powf(s.makeup_db as f64 / 20.0);
        let mix_t = (s.mix as f64).clamp(0.0, 1.0);
        let att = (-1.0 / ((s.attack_ms as f64).max(0.1) * 0.001 * SAMPLE_RATE)).exp();
        let auto = s.release_ms < 0.0;
        let rel_fixed = (-1.0 / ((s.release_ms as f64).max(10.0) * 0.001 * SAMPLE_RATE)).exp();
        // auto release: 60 ms for a transient, up to 900 ms after sustained compression
        let rel_fast = (-1.0 / (0.060 * SAMPLE_RATE)).exp();
        let rel_slow = (-1.0 / (0.900 * SAMPLE_RATE)).exp();
        let slow_k = 1.0 - (-1.0 / (2.0 * SAMPLE_RATE)).exp();
        let sc_hpf = s.sidechain_hpf;
        if !self.primed {
            self.sm_makeup.cur = makeup_t;
            self.sm_mix.cur = mix_t;
            self.primed = true;
        }
        if self.on.begin(enabled) {
            // the gain reduction and the sidechain of when it was switched off are stale
            (self.gr, self.slow) = (0.0, 0.0);
            self.sidechain_l.reset();
            self.sidechain_r.reset();
        }
        for i in 0..ctx.n {
            let on = self.on.step(enabled);
            let makeup = self.sm_makeup.step(makeup_t, ctx.smooth_k);
            let mix = self.sm_mix.step(mix_t, ctx.smooth_k);
            let mut l = inp[0][i];
            let mut r = inp[1][i];
            if on > 0.0 {
                let (sc_l, sc_r) = if sc_hpf {
                    (self.sidechain_l.process(l), self.sidechain_r.process(r))
                } else {
                    (l, r)
                };
                let det = sc_l.abs().max(sc_r.abs());
                let det_db = 20.0 * (det + EPSILON).log10();
                let gr_target = gain_reduction_db(det_db, thresh, ratio, knee);

                if gr_target > self.gr {
                    self.gr = att * self.gr + (1.0 - att) * gr_target;
                } else {
                    let rel = if auto {
                        let t = (self.slow / 8.0).clamp(0.0, 1.0);
                        rel_fast + (rel_slow - rel_fast) * t
                    } else {
                        rel_fixed
                    };
                    self.gr = rel * self.gr + (1.0 - rel) * gr_target;
                }
                self.slow += (self.gr - self.slow) * slow_k;
                acc.max = acc.max.max(self.gr as f32);

                let gain = 10.0f64.powf(-self.gr / 20.0) * makeup;
                l = fade_to(l, (1.0 - mix) * l + mix * (l * gain), on);
                r = fade_to(r, (1.0 - mix) * r + mix * (r * gain), on);
            }
            out[0][i] = l;
            out[1][i] = r;
        }
    }
}

/// ORB-ClassComp, with its internal key: MASTER IN's TR-808 or TR-909 bus, delayed as long
/// as the audio before it (`SliceCtx::key_delay`), so the key stays in time with what it
/// compresses. Its audio and its KEY IN wait for each other on compensation lines, as a mixer's
/// inputs do (`SliceCtx::in_delay`); without a cable in KEY IN the audio waits for nothing.
#[derive(Debug, Clone)]
pub struct ClassCompModule {
    classcomp: ClassComp,
    sm_in: Smooth,
    sm_out: Smooth,
    on: OnFade,
    primed: bool,
    /// [`COMP_LINE`] stereo samples each, on the heap (built off the audio thread, reset in
    /// place): the internal keys, and the audio and the KEY IN, input after input. They take
    /// every sample, with or without a cable.
    key_line: Box<[[f64; 2]; COMP_LINE]>,
    lines: Box<[[f64; 2]]>,
    key_pos: usize,
}

impl Default for ClassCompModule {
    fn default() -> Self {
        Self {
            classcomp: ClassComp::default(),
            sm_in: Smooth::default(),
            sm_out: Smooth::default(),
            on: OnFade::default(),
            primed: false,
            key_line: vec![[0.0; 2]; COMP_LINE]
                .into_boxed_slice()
                .try_into()
                .unwrap_or_else(|_| unreachable!()),
            lines: vec![[0.0; 2]; Self::INPUTS * COMP_LINE].into_boxed_slice(),
            key_pos: 0,
        }
    }
}

impl RackModule for ClassCompModule {
    const INPUTS: usize = 2;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = 0;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.classcomp.enabled || on_cabled
    }

    /// In place: the default allocates its line, which the audio thread must not. A line that
    /// took no sample since its last reset is clear: the rack resets every slot, used or not.
    fn reset(&mut self) {
        self.classcomp = ClassComp::default();
        self.sm_in = Smooth::default();
        self.sm_out = Smooth::default();
        self.on = OnFade::default();
        if self.primed {
            self.key_line.fill([0.0; 2]);
            self.lines.fill([0.0; 2]);
        }
        self.primed = false;
        self.key_pos = 0;
    }

    /// The gain reduction goes to `acc`. The lines take every sample, also while off.
    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        acc: &mut ModuleAcc,
    ) {
        let out = &mut outs[0];
        let enabled = bank.classcomp.enabled;
        let cc = ClassCompParams::new(&bank.classcomp);
        if !self.primed {
            self.sm_in.cur = cc.input_target();
            self.sm_out.cur = cc.output_target();
            self.primed = true;
        }
        if self.on.begin(enabled) {
            // the gain reduction of when it was switched off is stale
            self.classcomp = ClassComp::default();
        }
        self.classcomp.begin(&cc);
        let [old_delay, new_delay] = ctx.key_delay;
        for i in 0..ctx.n {
            let on = self.on.step(enabled);
            // the sidechain key: in, and out delayed
            self.key_line[self.key_pos] = [ctx.key[0][i], ctx.key[1][i]];
            let at = |d: usize| self.key_line[(self.key_pos + COMP_LINE - d) % COMP_LINE];
            let mut ext_key = at(new_delay);
            if old_delay != new_delay {
                for (k, old) in ext_key.iter_mut().zip(at(old_delay)) {
                    *k = fade_to(old, *k, ctx.share[i]);
                }
            }
            // the audio and the KEY IN, each after its own wait
            let mut x = [[0.0f64; 2]; Self::INPUTS];
            for (c, x) in x.iter_mut().enumerate() {
                let line = &mut self.lines[c * COMP_LINE..(c + 1) * COMP_LINE];
                line[self.key_pos] = [ins[c][0][i], ins[c][1][i]];
                let [old, new] = ctx.in_delay.map(|d| d[c].min(COMP_LINE - 1));
                *x = line[(self.key_pos + COMP_LINE - new) % COMP_LINE];
                if old != new {
                    let old = line[(self.key_pos + COMP_LINE - old) % COMP_LINE];
                    *x = [0, 1].map(|side| fade_to(old[side], x[side], ctx.share[i]));
                }
            }
            self.key_pos = (self.key_pos + 1) % COMP_LINE;

            let cc_in = self.sm_in.step(cc.input_target(), ctx.smooth_k);
            let cc_out = self.sm_out.step(cc.output_target(), ctx.smooth_k);
            let [mut l, mut r] = x[0];
            if on > 0.0 {
                let keys = Keys {
                    drums: ext_key,
                    cable: x[1],
                };
                let (wl, wr, gr) = self.classcomp.process(l, r, keys, &cc, cc_in, cc_out);
                l = fade_to(l, wl, on);
                r = fade_to(r, wr, on);
                acc.max = acc.max.max(gr as f32);
            }
            out[0][i] = l;
            out[1][i] = r;
        }
    }
}

/// ORB-LIMAX: the lookahead brickwall limiter and maximizer.
///
/// Its switch has two halves, one after the other, so the BOOST is never heard without the
/// limiter: on, the gain stage fades in first and then the BOOST and the soft clip; off, those
/// go first. CEILING and the soft clip's amount glide.
#[derive(Debug, Clone)]
pub struct LimiterModule {
    audio_l: [f64; LOOKAHEAD_SAMPLES + 1],
    audio_r: [f64; LOOKAHEAD_SAMPLES + 1],
    /// The ceiling each sample of the audio line came in with.
    ceilings: [f64; LOOKAHEAD_SAMPLES + 1],
    audio_pos: usize,
    /// The share of the gain stage, and of the BOOST and the soft clip.
    limit: OnFade,
    push: OnFade,
    clip: OnFade,
    ceiling: Glide,
    clip_amount: Glide,
    target: [f64; LIMITER_WINDOW],
    smooth: [f64; LIMITER_WINDOW],
    pos: usize,
    env: f64,
    hist_l: [f64; ISP_TAPS],
    hist_r: [f64; ISP_TAPS],
    isp: IspFir,
    sm_boost: Smooth,
    primed: bool,
}

impl Default for LimiterModule {
    fn default() -> Self {
        Self {
            audio_l: [0.0; LOOKAHEAD_SAMPLES + 1],
            audio_r: [0.0; LOOKAHEAD_SAMPLES + 1],
            ceilings: [1.0; LOOKAHEAD_SAMPLES + 1],
            audio_pos: 0,
            limit: OnFade::default(),
            push: OnFade::default(),
            clip: OnFade::default(),
            ceiling: Glide::default(),
            clip_amount: Glide::default(),
            target: [1.0; LIMITER_WINDOW],
            smooth: [1.0; LIMITER_WINDOW],
            pos: 0,
            env: 1.0,
            hist_l: [0.0; ISP_TAPS],
            hist_r: [0.0; ISP_TAPS],
            isp: IspFir::new(),
            sm_boost: Smooth::default(),
            primed: false,
        }
    }
}

impl RackModule for LimiterModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = LOOKAHEAD_SAMPLES;

    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool {
        bank.limiter.enabled || on_cabled
    }

    fn reset(&mut self) {
        // the interpolator's taps are constants
        let isp = self.isp;
        *self = Self {
            isp,
            ..Self::default()
        };
    }

    /// The gain reduction goes to `acc`.
    ///
    /// The audio is delayed by LOOKAHEAD_SAMPLES. Each sample gets the gain it needs
    /// (ceiling / peak); the gain is the minimum over the lookahead window, released slowly,
    /// then averaged over the window, so it ramps down over the lookahead and reaches its full
    /// reduction exactly when the peak is at the output. The delay line is fed even while the
    /// limiter is off, so that switching it on does not replay stale audio.
    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        acc: &mut ModuleAcc,
    ) {
        let (inp, out) = (ins[0], &mut outs[0]);
        let s = &bank.limiter;
        // off by a cable, the lookahead delay stays, without the gain; out of the path the
        // switch has nothing to fade
        let enabled = s.enabled && ctx.path != Path::Out;
        if ctx.path == Path::Out {
            self.limit.cut();
            self.push.cut();
        }
        let true_peak = s.true_peak;
        let boost_t = 10.0f64.powf(s.boost_db as f64 / 20.0);
        let ceiling_t = 10.0f64.powf(s.ceiling_db as f64 / 20.0);
        let rel = (-1.0 / ((s.release_ms as f64).max(5.0) * 0.001 * SAMPLE_RATE)).exp();
        let amount_t = s.soft_clip_amount as f64;
        let k = glide_k();
        if !self.primed {
            self.sm_boost.cur = boost_t;
            self.ceiling = Glide::at(ceiling_t);
            self.clip_amount = Glide::at(amount_t);
            self.ceilings.fill(ceiling_t);
            self.primed = true;
        }
        if self.limit.begin(enabled) {
            self.start_gain();
        }
        self.push.begin(enabled);
        self.clip.begin(s.soft_clip);
        for i in 0..ctx.n {
            let limit = self.limit.step(enabled || !self.push.is_out());
            let push = self.push.step(enabled && self.limit.is_full());
            let clip = self.clip.step(s.soft_clip) * push;
            let lim_boost = self.sm_boost.step(boost_t, ctx.smooth_k);
            let ceiling = self.ceiling.step(ceiling_t, k);
            let amount = self.clip_amount.step(amount_t, k);

            let boost = fade_to(1.0, lim_boost, push);
            let mut boosted_l = inp[0][i] * boost;
            let mut boosted_r = inp[1][i] * boost;
            if clip > 0.0 {
                boosted_l = fade_to(boosted_l, soft_clip(boosted_l, ceiling, amount), clip);
                boosted_r = fade_to(boosted_r, soft_clip(boosted_r, ceiling, amount), clip);
            }

            let pa = self.audio_pos;
            self.audio_l[pa] = boosted_l;
            self.audio_r[pa] = boosted_r;
            self.ceilings[pa] = ceiling;
            let next = (pa + 1) % (LOOKAHEAD_SAMPLES + 1);
            self.audio_pos = next;
            // the oldest entry: the sample from LOOKAHEAD_SAMPLES steps ago
            let delayed_l = self.audio_l[next];
            let delayed_r = self.audio_r[next];
            let mut l = delayed_l;
            let mut r = delayed_r;

            if limit > 0.0 {
                self.hist_l.rotate_left(1);
                self.hist_r.rotate_left(1);
                self.hist_l[ISP_TAPS - 1] = boosted_l;
                self.hist_r[ISP_TAPS - 1] = boosted_r;
                // The peak of the sample ISP_DELAY samples back (and of the stretch of
                // signal up to it): rated late because the interpolator needs what follows.
                let rated = ISP_TAPS - 1 - ISP_DELAY;
                let peak = if true_peak {
                    self.isp.peak(&self.hist_l).max(self.isp.peak(&self.hist_r))
                } else {
                    self.hist_l[rated].abs().max(self.hist_r[rated].abs())
                };
                let target = if peak > ceiling {
                    ceiling / (peak + EPSILON)
                } else {
                    1.0
                };

                let pt = self.pos;
                self.target[pt] = target;
                let min = self
                    .target
                    .iter()
                    .fold(1.0f64, |m, &t| if t < m { t } else { m });
                // instant attack, exponential release
                if min < self.env {
                    self.env = min;
                } else {
                    self.env = rel * self.env + (1.0 - rel) * min;
                }
                self.smooth[pt] = self.env;
                self.pos = (pt + 1) % LIMITER_WINDOW;
                let gain = self.smooth.iter().sum::<f64>() / LIMITER_WINDOW as f64;

                let gr_db = -20.0 * (gain + EPSILON).log10();
                acc.max = acc.max.max(gr_db as f32);

                // Absolute safety ceiling clamp. While CEILING glides down, the sample was rated
                // against the one it came in with: the lower one of now would cut its top off.
                let top = ceiling.max(self.ceilings[next]);
                l = fade_to(l, (delayed_l * gain).clamp(-top, top), limit);
                r = fade_to(r, (delayed_r * gain).clamp(-top, top), limit);
            }
            out[0][i] = l;
            out[1][i] = r;
        }
        ctx.cross_path(inp, out);
    }
}

impl LimiterModule {
    /// The gain stage as new, with the signal up to now for its peaks.
    fn start_gain(&mut self) {
        self.target.fill(1.0);
        self.smooth.fill(1.0);
        self.pos = 0;
        self.env = 1.0;
        let len = LOOKAHEAD_SAMPLES + 1;
        for (i, (l, r)) in self.hist_l.iter_mut().zip(&mut self.hist_r).enumerate() {
            let at = (self.audio_pos + len - ISP_TAPS + i) % len;
            (*l, *r) = (self.audio_l[at], self.audio_r[at]);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Routing modules (task-213)

/// The splitter: its input to both outputs, `out_a` and `out_b`, as exact copies. No
/// controls, no state, no latency (docs/modular_rack.md 1.5).
#[derive(Debug, Clone, Default)]
pub struct SplitterModule;

impl RackModule for SplitterModule {
    const INPUTS: usize = 1;
    const OUTPUTS: usize = 2;
    const LATENCY: usize = 0;

    fn in_path(_bank: &MasterRackSettings, _on_cabled: bool) -> bool {
        true
    }

    fn process(
        &mut self,
        ctx: &SliceCtx,
        _bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
        let inp = ins[0];
        for out in outs.iter_mut() {
            for (o, x) in out.iter_mut().zip(inp) {
                o[..ctx.n].copy_from_slice(&x[..ctx.n]);
            }
        }
    }
}

/// Below this a mixer gain gliding to 0.0 is set to an exact zero (a channel at
/// [`MIXER_OFF_DB`]).
const MIXER_SNAP_ABS: f64 = 1e-30;

/// One step of a mixer gain's smoother toward `target`, snapped to it at the end of the
/// glide: within [`MIXER_SNAP_ABS`] of it, or when the one-pole step no longer moves the gain
/// (it stalls some 5e-14 short of a nonzero target, where `(target - cur) * k` is below half
/// an ulp: a channel back at 0 dB is exactly 1.0 again).
#[inline]
fn mixer_gain_step(sm: &mut Smooth, target: f64, k: f64) -> f64 {
    let before = sm.cur;
    let g = sm.step(target, k);
    if g == before || (target - g).abs() <= MIXER_SNAP_ABS {
        sm.cur = target;
    }
    sm.cur
}

/// The 4-channel mixer: `out = in1·g1 + in2·g2 + in3·g3 + in4·g4` per side, in f64, in that
/// order, each `g` a channel's level times its balance ([`MixerChannel::gains`]), smoothed per
/// sample. At 0 dB and centered every gain is exactly 1.0 (the exact sum); at
/// [`MIXER_OFF_DB`] exactly 0.0. Each input waits on its own compensation line of
/// [`COMP_LINE`] samples by `SliceCtx::in_delay`, so paths of different latency meet in time
/// (docs/modular_rack.md 5.1, 5.6). The lines take every sample, with or without a cable.
#[derive(Debug, Clone)]
pub struct MixerModule {
    /// Per channel, the left and the right gain.
    sm: [[Smooth; 2]; MIXER_CHANNELS],
    primed: bool,
    /// The compensation lines, input after input, [`COMP_LINE`] stereo samples each: 512 KiB,
    /// on the heap (built off the audio thread, reset in place).
    lines: Box<[[f64; 2]]>,
    pos: usize,
}

impl Default for MixerModule {
    fn default() -> Self {
        Self {
            sm: [[Smooth::default(); 2]; MIXER_CHANNELS],
            primed: false,
            lines: vec![[0.0; 2]; MIXER_CHANNELS * COMP_LINE].into_boxed_slice(),
            pos: 0,
        }
    }
}

impl RackModule for MixerModule {
    const INPUTS: usize = MIXER_CHANNELS;
    const OUTPUTS: usize = 1;
    const LATENCY: usize = 0;

    fn in_path(_bank: &MasterRackSettings, _on_cabled: bool) -> bool {
        true
    }

    /// In place, the lines only if they took a sample (as [`ClassCompModule`]'s).
    fn reset(&mut self) {
        self.sm = [[Smooth::default(); 2]; MIXER_CHANNELS];
        if self.primed {
            self.lines.fill([0.0; 2]);
        }
        self.primed = false;
        self.pos = 0;
    }

    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        _acc: &mut ModuleAcc,
    ) {
        let out = &mut outs[0];
        let targets = bank.mixer.ch.map(|c| c.gains());
        if !self.primed {
            for (sm, t) in self.sm.iter_mut().zip(&targets) {
                sm[0].cur = t[0];
                sm[1].cur = t[1];
            }
            self.primed = true;
        }
        // the longest path is shorter than a line (the const assert by `COMP_LINE`): a wait
        // past it is a broken bound, loud in the tests, clamped in a release build
        debug_assert!(
            ctx.in_delay.iter().flatten().all(|&d| d < COMP_LINE),
            "a compensation wait past the line: {:?}",
            ctx.in_delay
        );
        let [old_delays, delays] = ctx.in_delay.map(|d| d.map(|d| d.min(COMP_LINE - 1)));
        for i in 0..ctx.n {
            let mut g = [[0.0f64; 2]; MIXER_CHANNELS];
            let mut x = [[0.0f64; 2]; MIXER_CHANNELS];
            for c in 0..MIXER_CHANNELS {
                for side in 0..2 {
                    g[c][side] =
                        mixer_gain_step(&mut self.sm[c][side], targets[c][side], ctx.smooth_k);
                }
                let line = &mut self.lines[c * COMP_LINE..(c + 1) * COMP_LINE];
                line[self.pos] = [ins[c][0][i], ins[c][1][i]];
                x[c] = line[(self.pos + COMP_LINE - delays[c]) % COMP_LINE];
                if old_delays[c] != delays[c] {
                    let old = line[(self.pos + COMP_LINE - old_delays[c]) % COMP_LINE];
                    x[c] = [0, 1].map(|side| fade_to(old[side], x[c][side], ctx.share[i]));
                }
            }
            self.pos = (self.pos + 1) % COMP_LINE;
            for side in 0..2 {
                out[side][i] = x[0][side] * g[0][side]
                    + x[1][side] * g[1][side]
                    + x[2][side] * g[2][side]
                    + x[3][side] * g[3][side];
            }
        }
    }
}
