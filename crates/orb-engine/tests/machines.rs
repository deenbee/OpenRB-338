//! The machines' clean outputs (task-275, docs/modular_rack.md 13): what a machine out of the
//! mix gives and leaves behind, on corpus songs, and the engine and the rack together while its
//! cable or POWER moves, the way the player and the export run them.

mod common;

use std::f64::consts::PI;
use std::sync::Arc;

use common::{manifest, samples, song};
use orb_engine::frame::export::{export_song, export_song_keyed, export_song_routed};
use orb_engine::frame::{
    BLOCK, Block, BlockContext, Bypass, CHANNELS, ChannelDevice, DIRECT_FADE, Devices, Engine,
    IdleSend, Route, Silent, SongDevice,
};
use orb_engine::master_rack::{
    CLASSCOMP_KEY_IN, MachineIn, MasterRack, ModuleKind, ModuleRef, PortRef, RackPatch,
    RackSettings, RackUpdate, SWAP_FADE, SongTransport, process_interleaved_i16,
    process_interleaved_i16_routed,
};
use orb_engine::song::Song;
use orb_engine::tables::Tables;

/// Songs of the diag corpus with every machine, insert, the send and the mixer's automation.
const SONGS: &[&str] = &[
    "full_mix",
    "303_two_voices",
    "drums_kit",
    "comp_ch_a100_t10",
    "comp_master_a100_t10",
    "dist_drums",
    "pcf_on_909",
    "mixer_pan_sweep_303",
    "mixer_level_sweep_808",
    "mixer_delay_send_sweep",
    "mixer_master_low",
];

fn engine() -> Engine {
    Engine::new(
        Arc::new(Tables::new()),
        Devices::implemented(Some(samples())),
    )
}

/// The engine without inserts and without a delay.
fn dry_engine() -> Engine {
    let mut e = engine();
    let d = &mut e.frame.devices;
    (d.dist, d.pcf, d.comp) = (Box::new(Bypass), Box::new(Bypass), Box::new(Bypass));
    d.delay = Box::new(IdleSend);
    e
}

fn songs() -> impl Iterator<Item = (&'static str, Song, u32)> {
    let m = manifest();
    SONGS.iter().map(move |name| {
        let e = &m["diag"][*name];
        (*name, song(e), e["idle_blocks"].as_u64().unwrap() as u32)
    })
}

fn only(c: usize) -> [Route; CHANNELS] {
    std::array::from_fn(|k| direct(k == c))
}

fn direct(out: bool) -> Route {
    if out { Route::Direct } else { Route::Mix }
}

/// An export with one machine out: its output is, at every sample, the song played by that
/// machine alone with no insert and no delay (so with the panel's level, pan and mute and the
/// master level), and the mix is bit for bit the song without the machine. The key does not
/// change.
#[test]
fn an_output_is_the_machine_alone_and_the_mix_is_the_rest() {
    for (name, s, idle) in songs() {
        let (_, keys) = export_song_keyed(&mut engine(), &s, idle).unwrap();
        let mut heard = 0;
        for c in 0..CHANNELS {
            let (mix, stems) = export_song_routed(&mut engine(), &s, idle, only(c)).unwrap();
            let mut alone = dry_engine();
            for k in (0..CHANNELS).filter(|&k| k != c) {
                alone.frame.devices.channels[k] = Box::new(Silent);
            }
            let want = export_song(&mut alone, &s, idle).unwrap();
            let got = &stems.machines[c];
            assert_eq!(2 * got.len(), want.len(), "{name} machine {c}");
            for (i, (&g, &w)) in got.iter().flatten().zip(&want).enumerate() {
                // to the truncation to 16 bits: the mix bus starts at 1e-6, not at 0
                // (the outputs are floats: over full scale they do not clip)
                let d = ((g as f64 * 32768.0).clamp(-32768.0, 32767.0) - w as f64).abs();
                assert!(
                    d < 1.05,
                    "{name}: the output of machine {c}, sample {i}: {g} {w}"
                );
            }
            heard += want.iter().any(|&x| x != 0) as usize;
            for k in (0..CHANNELS).filter(|&k| k != c) {
                assert!(stems.machines[k].is_empty());
            }

            let mut without = engine();
            without.frame.devices.channels[c] = Box::new(Silent);
            let rest = export_song(&mut without, &s, idle).unwrap();
            assert!(mix == rest, "{name}: the mix without machine {c}");
            assert!(stems.keys == keys, "{name}: the key with machine {c} out");
        }
        assert!(heard > 0, "{name} plays nothing");
    }
}

/// All four out: nothing is left for the mix.
#[test]
fn with_all_four_out_the_mix_is_silent() {
    for (name, s, idle) in songs() {
        let all = [Route::Direct; CHANNELS];
        let (mix, stems) = export_song_routed(&mut engine(), &s, idle, all).unwrap();
        assert!(mix.iter().all(|&x| x == 0), "{name}");
        assert!(stems.machines.iter().all(|m| 2 * m.len() == mix.len()));
    }
}

/// No machine out: the export is the plain one, and so is a live engine asked for none.
#[test]
fn with_none_out_nothing_changes() {
    let (_, s, idle) = songs().next().unwrap();
    let want = export_song(&mut engine(), &s, idle).unwrap();
    let none = [Route::Mix; CHANNELS];
    let (mix, stems) = export_song_routed(&mut engine(), &s, idle, none).unwrap();
    assert!(mix == want);
    assert!(stems.machines.iter().all(Vec::is_empty));
}

/// A machine that is only listened to (task-283): the mix is the plain one, bit for bit, and
/// what is listened to is the output it would have on its own.
#[test]
fn a_tap_changes_no_sample_of_the_mix_and_is_the_clean_output() {
    let (_, s, idle) = songs().next().unwrap();
    let (want, keys) = export_song_keyed(&mut engine(), &s, idle).unwrap();
    let all = |r: Route| export_song_routed(&mut engine(), &s, idle, [r; CHANNELS]).unwrap();
    let ((mix, taps), (_, outs)) = (all(Route::Tap), all(Route::Direct));
    assert!(mix == want && taps.keys == keys);
    assert!(taps.machines == outs.machines);
    let heard = |m: &Vec<[f32; 2]>| m.iter().flatten().any(|&x| x != 0.0);
    assert!(taps.machines.iter().any(heard));
}

/// The song in calls of `n` frames as the player renders them, `direct` asked before each:
/// the mix and the outputs, silence where the engine wrote none.
fn live(
    e: &mut Engine,
    calls: usize,
    n: usize,
    mut direct: impl FnMut(usize) -> [Route; CHANNELS],
) -> (Vec<i16>, [Vec<f32>; CHANNELS]) {
    let mut mix = Vec::new();
    let mut outs: [Vec<f32>; CHANNELS] = Default::default();
    for call in 0..calls {
        e.set_direct(direct(call));
        let mut buf = vec![0i16; 2 * n];
        let mut b = vec![[[0.0f32; 1024]; 2]; CHANNELS];
        let mut it = b.iter_mut();
        let to = std::array::from_fn(|_| it.next().unwrap().each_mut().map(|x| &mut x[..n]));
        let wrote = e.render_routed(&mut buf, n, None, Some(to));
        for c in 0..CHANNELS {
            for i in 0..n {
                outs[c].extend(b[c].each_ref().map(|x| if wrote[c] { x[i] } else { 0.0 }));
            }
        }
        mix.extend(buf);
    }
    (mix, outs)
}

fn playing(mut e: Engine, s: &Song) -> Engine {
    e.load(s).unwrap();
    e.play();
    e
}

/// A machine that leaves and comes back while the song plays is at every sample in one place:
/// without inserts and delay, the mix and the outputs together are the whole mix, to the
/// rounding of 16 bits. Any call length.
#[test]
fn a_machine_is_never_twice_nor_missing() {
    let (_, s, _) = songs().next().unwrap();
    for n in [1024, 735, 100] {
        let calls = 60_000 / n;
        let (want, _) = live(&mut playing(dry_engine(), &s), calls, n, |_| {
            [Route::Mix; CHANNELS]
        });
        // each machine out and in at its own times, one turned back halfway through its fade
        let at = |call: usize, c: usize| (call * n / (3_000 + 700 * c)) % 2 == 1;
        let (mix, outs) = live(&mut playing(dry_engine(), &s), calls, n, |call| {
            std::array::from_fn(|c| direct(at(call, c)))
        });
        assert!(outs.iter().all(|o| o.iter().any(|&x| x != 0.0)));
        for i in 0..want.len() {
            let sum = mix[i] as f64 + outs.iter().map(|o| o[i] as f64 * 32768.0).sum::<f64>();
            let d = (sum - want[i] as f64).abs();
            // both mixes are truncated to 16 bits
            assert!(d < 2.01, "{n} frames a call, sample {i}: off by {d}");
        }
    }
}

/// The delay's echoes of a machine that left go on until they end. The song has one hit, at its
/// start; the machine leaves right after it.
#[test]
fn the_delay_rings_out() {
    let m = manifest();
    let e = &m["diag"]["delay_straight_fb64"];
    let s = song(e);
    let energy = |x: &[i16]| x.iter().map(|&x| (x as f64).powi(2)).sum::<f64>();
    let calls = 172;
    let out_at = 2;
    let (mix, _) = live(&mut playing(engine(), &s), calls, 1024, |call| {
        [direct(call >= out_at); CHANNELS]
    });
    let part = |from: usize| energy(&mix[2 * 1024 * from..2 * 1024 * (from + 20)]);
    assert!(part(out_at + 1) > 1e6, "no echo: {}", part(out_at + 1));
    assert!(part(150) < 1e-3 * part(out_at + 1), "no end");
}

/// A steady tone as a machine: every step in it shows.
struct Tone {
    hz: f64,
    n: usize,
}

impl SongDevice for Tone {}
impl ChannelDevice for Tone {
    fn process(&mut self, bus: &mut Block, _ctx: &BlockContext) {
        for x in bus.iter_mut() {
            *x = (0.2 * (2.0 * PI * self.hz * self.n as f64 / 44_100.0).sin()) as f32;
            self.n += 1;
        }
    }
}

const TONES: [f64; CHANNELS] = [55.0, 82.0, 110.0, 147.0];

fn tones() -> Engine {
    let mut d = Devices::placeholders();
    for (c, hz) in d.channels.iter_mut().zip(TONES) {
        *c = Box::new(Tone { hz, n: 0 });
    }
    Engine::new(Arc::new(Tables::new()), d)
}

const MIX: ModuleRef = ModuleRef::new(ModuleKind::Mixer, 0);

/// A rack that is on with a MIXER and nothing else: MIX OUT into its first input.
fn mixer_rack() -> RackSettings {
    let mut s = RackSettings {
        active: true,
        ..RackSettings::default()
    };
    let movable: Vec<ModuleRef> = s.patch.modules().to_vec();
    for m in movable {
        s.patch.remove(m).unwrap();
    }
    s.insert(ModuleKind::Mixer, 0).unwrap();
    s
}

/// Machine `c` into the mixer's input 2, 3 or 4.
fn cabled(mut s: RackSettings, c: usize) -> RackSettings {
    let to = MIX.input(c as u8 % 3 + 1);
    s.patch
        .connect(ModuleRef::machine(c).output(0), to)
        .unwrap();
    s
}

const N: usize = 1024;

/// A rack that is on with the four machines in a MIXER's four inputs, MIX OUT in none.
fn four() -> RackSettings {
    let mut s = mixer_rack();
    s.patch.disconnect(MIX.input(0)).unwrap();
    for c in 0..CHANNELS {
        let to = MIX.input(c as u8);
        s.patch
            .connect(ModuleRef::machine(c).output(0), to)
            .unwrap();
    }
    s
}

/// The left side of [`run_on`] with the tones.
fn run(updates: &[(usize, RackSettings)], calls: usize) -> Vec<f32> {
    let [left, _] = run_on(&mut tones(), updates, calls);
    left
}

/// The engine and the rack as the player runs them, an update before the call it is for.
fn run_on(e: &mut Engine, updates: &[(usize, RackSettings)], calls: usize) -> [Vec<f32>; 2] {
    let mut rack = MasterRack::with_settings(updates[0].1).unwrap();
    let mut out = [Vec::new(), Vec::new()];
    for call in 0..calls {
        for (_, s) in updates[1..].iter().filter(|u| u.0 == call) {
            rack.update(RackUpdate::new(*s).unwrap());
        }
        e.set_direct(rack.direct());
        let mut buf = vec![0i16; 2 * N];
        // the outputs, and the taps
        let mut b = [[[[0.0f32; N]; 2]; CHANNELS]; 2];
        let to = b.each_mut().map(|b| {
            let to = b.each_mut().map(|m| m.each_mut().map(|x| &mut x[..]));
            Some(to)
        });
        let wrote = e.render_tapped(&mut buf, N, None, to);
        let side = |k: usize| -> Vec<f32> {
            buf.iter()
                .skip(k)
                .step_by(2)
                .map(|&x| x as f32 / 32768.0)
                .collect()
        };
        let (mut l, mut r) = (side(0), side(1));
        if rack.running() {
            let ins = |k: usize| -> MachineIn {
                std::array::from_fn(|m| wrote[k][m].then(|| b[k][m].each_ref().map(|x| &x[..])))
            };
            rack.process_stereo_tapped(&mut l, &mut r, None, ins(0), ins(1));
        } else {
            rack.pass();
        }
        out[0].extend(l);
        out[1].extend(r);
    }
    out
}

/// The largest second difference (moving.rs's measure), past the start.
fn click(x: &[f32]) -> f64 {
    x[4 * N..]
        .windows(3)
        .map(|w| (w[2] as f64 - 2.0 * w[1] as f64 + w[0] as f64).abs())
        .fold(0.0, f64::max)
}

/// Cables of the machines into free inputs of a mixer, plugged and pulled while it plays, one
/// pulled a call after it was plugged: the sum is the same throughout, with no duck.
#[test]
fn cabling_into_a_mixer_changes_no_sample() {
    let base = mixer_rack();
    let still = run(&[(0, base)], 40);
    let (one, two) = (cabled(base, 2), cabled(cabled(base, 2), 0));
    let updates = [
        (0, base),
        (6, one),
        (10, two),
        (14, base),
        (20, one),
        (21, base),
        (22, one),
        (30, cabled(base, 1)),
    ];
    let moved = run(&updates, 40);
    for (i, (a, b)) in still.iter().zip(&moved).enumerate() {
        assert!((a - b).abs() < 4.0 / 32768.0, "sample {i}: {a} {b}");
    }
}

/// POWER with machines cabled, a cable moved to another input or module, all of it in quick
/// succession: a dip of a few milliseconds, no step.
#[test]
fn power_and_plan_changes_do_not_click() {
    let base = mixer_rack();
    let one = cabled(base, 0);
    let off = |mut s: RackSettings| {
        s.active = false;
        s
    };
    let mut moved = one;
    moved.patch.disconnect(MIX.input(1)).unwrap();
    let mut other = cabled(moved, 3);
    moved
        .patch
        .connect(ModuleRef::machine(0).output(0), MIX.input(3))
        .unwrap();
    other.insert(ModuleKind::Eq, 0).unwrap();
    let still = click(&run(&[(0, base)], 40));
    for (what, updates) in [
        ("POWER off", vec![(0, one), (8, off(one))]),
        ("POWER on", vec![(0, off(one)), (8, one)]),
        (
            "POWER, nothing cabled",
            vec![(0, base), (8, off(base)), (12, base)],
        ),
        (
            "off and on in one call",
            vec![(0, one), (8, off(one)), (9, one), (10, off(one))],
        ),
        ("another input", vec![(0, one), (8, moved)]),
        (
            "another module",
            vec![(0, one), (8, other), (9, one), (10, off(other))],
        ),
    ] {
        let x = run(&updates, 40);
        let c = click(&x);
        println!("{what}: {c:.5} (still {still:.5})");
        assert!(c < still + 0.002, "{what}: {c} (still {still})");
        // the fades never last: no silence longer than the duck's turn
        let longest = x[4 * N..]
            .split(|v| v.abs() > 0.002)
            .map(<[f32]>::len)
            .max()
            .unwrap();
        assert!(longest < 2 * SWAP_FADE, "{what}: {longest} silent samples");
    }
    // and in bypass the mix is the engine's, whatever is cabled
    let plain = run(&[(0, off(base))], 40);
    for on in [one, four()] {
        let x = run(&[(0, on), (8, off(on))], 40);
        let at = 12 * N;
        assert_eq!(x[at..], plain[at..]);
    }
}

/// POWER in bypass with the four machines cabled: the original's output, bit for bit, live and
/// in the export, over the corpus songs. Songs with inserts and with the delay in use are among
/// them.
#[test]
fn in_bypass_four_cabled_machines_change_nothing() {
    let on = four();
    let off = RackSettings {
        active: false,
        ..on
    };
    assert_eq!(on.direct(), [Route::Direct; CHANNELS]);
    assert_eq!(off.direct(), [Route::Mix; CHANNELS]);
    const CALLS: usize = 100;
    // the engine's plain call, that knows nothing of the rack
    let plain = |mut e: Engine| -> Vec<i16> {
        let mut out = vec![0i16; 2 * N * CALLS];
        out.chunks_mut(2 * N).for_each(|b| e.render(b, N));
        out
    };
    let (mut inserts, mut delay) = (0, 0);
    for (name, s, idle) in songs() {
        let want = plain(playing(engine(), &s));
        assert!(want.iter().any(|&x| x != 0), "{name} plays nothing");
        let [l, r] = run_on(&mut playing(engine(), &s), &[(0, off)], CALLS);
        assert_eq!(2 * l.len(), want.len());
        for (i, (w, (&l, &r))) in want
            .as_chunks::<2>()
            .0
            .iter()
            .zip(l.iter().zip(&r))
            .enumerate()
        {
            let w = w.map(|x| (x as f32 / 32768.0).to_bits());
            assert_eq!([l.to_bits(), r.to_bits()], w, "{name}, frame {i}");
        }
        let mut e = playing(engine(), &s);
        let d = &mut e.frame.devices;
        (d.dist, d.pcf, d.comp) = (Box::new(Bypass), Box::new(Bypass), Box::new(Bypass));
        inserts += (plain(e) != want) as usize;
        let mut e = playing(engine(), &s);
        e.frame.devices.delay = Box::new(IdleSend);
        delay += (plain(e) != want) as usize;

        let want = export_song(&mut engine(), &s, idle).unwrap();
        let (mix, stems) = export_song_routed(&mut engine(), &s, idle, off.direct()).unwrap();
        let machines = stems.machines.each_ref().map(|m| &m[..]);
        let t = SongTransport::default();
        let got = process_interleaved_i16_routed(&off, &mix, &stems.keys, machines, t);
        assert!(got == want, "{name}: the export");
    }
    println!("{inserts} songs use inserts, {delay} the delay");
    assert!(inserts >= 2 && delay >= 2, "{inserts} {delay}");
}

/// The export with machines out runs them through the same rack: a transparent mixer gives
/// the song back. In bypass nothing is out.
#[test]
fn an_export_mixes_the_cabled_machines() {
    let m = manifest();
    let e = &m["diag"]["drums_kit"];
    let s = song(e);
    let mut dry = s.clone();
    dry = common::without_delay(dry);
    let base = mixer_rack();
    let set = cabled(cabled(base, 2), 3);
    assert_eq!(set.direct(), [false, false, true, true].map(direct));
    let want = process_interleaved_i16(&base, &export_song(&mut engine(), &dry, 0).unwrap());
    let (mix, stems) = export_song_routed(&mut engine(), &dry, 0, set.direct()).unwrap();
    let machines = stems.machines.each_ref().map(|m| &m[..]);
    let got =
        process_interleaved_i16_routed(&set, &mix, &stems.keys, machines, SongTransport::default());
    assert!(want.iter().any(|&x| x.unsigned_abs() > 1000));
    for (a, b) in want.iter().zip(&got) {
        assert!((*a as i32 - *b as i32).abs() <= 2, "{a} {b}");
    }
    let mut off = set;
    off.active = false;
    assert_eq!(off.direct(), [Route::Mix; CHANNELS]);
}

const CLASS: ModuleRef = ModuleRef::new(ModuleKind::ClassComp, 0);

/// The mixer's rack with an ORB-ClassComp after the mixer, `ratio` to one.
fn comp_rack(ratio: f32) -> RackSettings {
    let mut s = mixer_rack();
    s.insert(ModuleKind::ClassComp, 1).unwrap();
    let c = &mut s.banks[0].classcomp;
    (c.enabled, c.ratio, c.threshold_db) = (true, ratio, -20.0);
    s
}

/// Machine `c`'s output moved to `to`, or pulled, the KEY after it.
fn moved(mut s: RackSettings, c: usize, to: Option<PortRef>) -> RackSettings {
    let (from, was) = (ModuleRef::machine(c).output(0), s.patch);
    s.patch.disconnect_output(from);
    if let Some(to) = to {
        s.patch.connect(from, to).unwrap();
    }
    s.follow_key_ins(&was);
    s
}

/// A machine from the mix to the KEY IN, on to an audio input, back and out, one after the
/// other and in quick succession (task-283). With a ratio of 1:1 nothing of it is heard: it is
/// in one place at every sample, with no duck. With 4:1 there is no click.
#[test]
fn a_machine_between_the_mix_the_key_in_and_an_audio_input_does_not_click() {
    let steps = |base: RackSettings| {
        let key = moved(base, 2, Some(CLASS.input(CLASSCOMP_KEY_IN)));
        let audio = moved(key, 2, Some(MIX.input(1)));
        assert_eq!(key.direct()[2], Route::Tap);
        assert_eq!(audio.direct()[2], Route::Direct);
        assert!(key.banks[0].classcomp.key_in && !audio.banks[0].classcomp.key_in);
        [
            (0, base),
            (6, key),
            (12, audio),
            (18, key),
            (24, base),
            (30, audio),
            (31, key),
            (32, audio),
            (33, base),
        ]
    };
    let base = comp_rack(1.0);
    let still = run(&[(0, base)], 40);
    for (i, (a, b)) in still.iter().zip(&run(&steps(base), 40)).enumerate() {
        assert!((a - b).abs() < 4.0 / 32768.0, "sample {i}: {a} {b}");
    }
    let base = comp_rack(4.0);
    let still = click(&run(&[(0, base)], 40));
    let x = run(&steps(base), 40);
    let c = click(&x);
    println!("4:1: {c:.5} (still {still:.5})");
    assert!(c < still + 0.002, "{c} (still {still})");
}

/// The same through a splitter, whose second output takes the machine to an audio input too:
/// that changes the plan, so it ducks, and before and after it the machine is heard once.
#[test]
fn a_splitter_from_the_key_in_to_the_audio_does_not_click_nor_change_the_level() {
    let mut key = comp_rack(1.0);
    key.insert(ModuleKind::Splitter, key.patch.len()).unwrap();
    let split = ModuleRef::new(ModuleKind::Splitter, 0);
    let p = &mut key.patch;
    p.disconnect(split.input(0)).unwrap();
    p.disconnect(ModuleRef::MASTER_OUT.input(0));
    p.connect(CLASS.output(0), ModuleRef::MASTER_OUT.input(0))
        .unwrap();
    p.connect(split.output(0), CLASS.input(CLASSCOMP_KEY_IN))
        .unwrap();
    let key = moved(key, 2, Some(split.input(0)));
    let mut both = key;
    both.patch.connect(split.output(1), MIX.input(1)).unwrap();
    assert_eq!(key.direct()[2], Route::Tap);
    assert_eq!(both.direct()[2], Route::Direct);
    let still = run(&[(0, key)], 40);
    let x = run(&[(0, key), (10, both), (20, key), (21, both)], 40);
    let (c, s) = (click(&x), click(&still));
    println!("{c:.5} (still {s:.5})");
    assert!(c < s + 0.002, "{c} (still {s})");
    for at in [0..10 * N, 14 * N..20 * N, 25 * N..40 * N] {
        for i in at {
            let d = (still[i] - x[i]).abs();
            assert!(d < 4.0 / 32768.0, "sample {i}: {d}");
        }
    }
}

/// The fade is whole blocks, shorter than the player's call: a machine that leaves its cable
/// is back in the mix when the next call starts.
#[test]
fn the_fade_ends_within_a_call() {
    assert_eq!(DIRECT_FADE % BLOCK, 0);
    const { assert!(DIRECT_FADE < N) };
    assert_eq!(RackPatch::default().machines(), [false; CHANNELS]);
}

/// The cost of the outputs, with none and with four cabled into a mixer.
///
/// `cargo test --release -p orb-engine --test machines -- --ignored --nocapture cost`
#[test]
#[ignore = "a measurement, not a check"]
fn cost() {
    let (_, s, _) = songs().next().unwrap();
    let (base, four) = (mixer_rack(), four());
    for (what, set) in [
        ("none", base),
        ("four", four),
        ("none", base),
        ("four", four),
    ] {
        let mut best = f64::MAX;
        for _ in 0..5 {
            let mut e = playing(engine(), &s);
            let mut rack = MasterRack::with_settings(set).unwrap();
            let mut buf = [0i16; 2 * N];
            let mut b = [[[0.0f32; N]; 2]; CHANNELS];
            let (mut l, mut r) = ([0.0f32; N], [0.0f32; N]);
            let t = std::time::Instant::now();
            for _ in 0..400 {
                e.set_direct(rack.direct());
                let to = b.each_mut().map(|m| m.each_mut().map(|x| &mut x[..]));
                let wrote = e.render_routed(&mut buf, N, None, Some(to));
                for i in 0..N {
                    l[i] = buf[2 * i] as f32 / 32768.0;
                    r[i] = buf[2 * i + 1] as f32 / 32768.0;
                }
                let ins =
                    std::array::from_fn(|m| wrote[m].then(|| b[m].each_ref().map(|x| &x[..])));
                rack.process_stereo_routed(&mut l, &mut r, None, ins);
            }
            best = best.min(t.elapsed().as_secs_f64() / 400.0);
        }
        println!("{what}: {:.1} us a call of {N}", best * 1e6);
    }
}
