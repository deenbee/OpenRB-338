//! AC #2 of task-043: the audio callback allocates and frees nothing.
//!
//! This test binary's global allocator counts the allocations, reallocations and frees made on
//! a thread while that thread is "armed"; the test arms itself only around the callback's work
//! ([`Audio::render_i16`] and [`Output::fill`]) and sends every kind of command from the
//! unarmed UI side in between: transport, song and pattern mode, loop, tempo, shuffle, Vintage,
//! device controllers, the mixer's master and mutes, a data block, the panel's device and
//! pattern messages (task-055, a whole pattern's box included), the mod change (task-056),
//! the preview player's startup sound, its replacement, stop and end (task-074), songs loaded over
//! a stopped song, over a playing one (pending) and switched to by Play, the Master Rack active
//! while playing (task-203: every unit on, CV cables, new settings twice; task-204: patch
//! changes, insert, move, remove and hand cables, and a plan change with settings after it in
//! one drain; task-250: third-party modules, in a test of their own; task-251: those in
//! WebAssembly, in another, with the one exception: the call in which such a module breaks off
//! makes at most [`TRAP_EVENTS`] allocator events), through the direct 44.1
//! kHz path and the resampled one, with stereo, mono and six-channel devices. The callback's songs
//! play the drum machines, the 303s and every effect (the corpus song `full_mix`).
//!
//! Locks: the callback's code uses no `Mutex`, `RwLock` or `Condvar` (the engine's process
//! globals are atomics, `orb_engine::process`; the queues are `rtrb`'s and `triple_buffer`'s
//! lock-free ones), which `the_callback_crates_hold_no_lock` checks in the sources. That check is
//! textual and its scope is narrow: it greps `crates/orb-player/src` and `crates/orb-engine/src`
//! (skipping the unit-test files `tests.rs` and `test_cell.rs`) for the words `Mutex`, `RwLock`,
//! `Condvar`, `Barrier`, `Once` (also `OnceLock`), `mpsc` and `parking_lot`; it does not see a
//! lock under another name (`output::Health` is atomics only: the data callback's `h.data()`
//! reads the clock and stores atomics; the error callback allocates for `e.to_string()`, on the
//! error path only, which is not the render path), a spin loop, or the dependencies' code (rtrb,
//! triple_buffer and rubato's `process_into_buffer` are lock-free by their documentation).

mod common;
#[path = "common/wasm.rs"]
mod wasm;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::{kit, manifest, samples, send, song, tables};
use orb_engine::frame::Route;
use orb_engine::master_rack::params::ParamId;
use orb_engine::master_rack::{
    CLASSCOMP_KEY_IN, CvCable, CvOutput, CvPatch, ExtFault, ExtId, ExtInfo, ExtIo, ExtModule,
    ExtReason, ExtSettings, ExtShape, ExtSlot, ExtSlots, ExtStatus, MASTER_IN_KEY909, MIXER_OFF_DB,
    MasterRackSettings, ModuleKind, ModuleRef, RackSettings, RackUpdate, SPLITTER_OUT_B,
};
use orb_engine::samples::Sample;
use orb_engine::song::Device;
use orb_player::modules::ModuleState;
use orb_player::output::Output;
use orb_player::{Audio, CALL_FRAMES, Command, Player, Preview};
use wasm::text::{IN_PROCESS, gain_with};

struct Counting;

// per thread: the tests of this binary run beside each other
thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if ARMED.try_with(|a| a.get()).unwrap_or(false) {
        let _ = EVENTS.try_with(|e| e.set(e.get() + 1));
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

/// Runs `f` armed and returns the allocator events it caused.
fn armed(f: impl FnOnce()) -> usize {
    let before = EVENTS.get();
    ARMED.with(|a| a.set(true));
    f();
    ARMED.with(|a| a.set(false));
    EVENTS.get() - before
}

/// The counter works: an allocation made armed is counted.
#[test]
fn the_counter_counts() {
    let n = armed(|| drop(std::hint::black_box(vec![1u8; 10])));
    assert_eq!(n, 2);
}

fn param(key: &str) -> ParamId {
    ParamId::from_key(key).unwrap_or_else(|| panic!("no control {key}"))
}

fn set(s: &mut MasterRackSettings, key: &str, value: f64) {
    param(key).param().set(s, value);
}

fn plug(s: &mut MasterRackSettings, from: CvOutput, to: &str) {
    let cable = CvCable {
        from,
        to: param(to),
        trim: 0.8,
    };
    assert!(s.cables.plug(cable).is_ok(), "{to}");
}

/// The rack on with every unit and both LFOs on.
fn rack_all_on() -> MasterRackSettings {
    let mut s = MasterRackSettings {
        active: true,
        ..MasterRackSettings::default()
    };
    for unit in [
        // SUB CLEAN's switch is ORB-EQ1's (task-235)
        "eq.sub_clean",
        "eq",
        "stereo",
        "vinyl",
        "bitcrush",
        "rotary",
        "saturation",
        "compressor",
        "classcomp",
        "limiter",
    ] {
        set(&mut s, &format!("{unit}.enabled"), 1.0);
    }
    set(&mut s, "lfo.lfo1.on", 1.0);
    set(&mut s, "lfo.lfo2.on", 1.0);
    set(&mut s, "eq.band3.enabled", 1.0);
    set(&mut s, "eq.band3.gain_db", 6.0);
    set(&mut s, "saturation.drive", 6.0);
    set(&mut s, "classcomp.key", 1.0);
    s
}

/// `calls` engine calls through `render_i16`, armed; returns the events.
fn render(a: &mut Audio, buf: &mut [i16], calls: usize) -> usize {
    armed(|| {
        for _ in 0..calls {
            a.render_i16(&mut buf[..2 * CALL_FRAMES]);
        }
    })
}

#[test]
fn the_callback_does_not_allocate() {
    let m = manifest();
    let mix = song(&m["diag"]["full_mix"]);
    let other = song(&m["diag"]["delay_automated"]);
    let (mut p, mut a) = Player::new(tables(), Some(samples()));
    let mut buf = vec![0i16; 2 * CALL_FRAMES];
    let mut events = render(&mut a, &mut buf, 4);
    // a song over the stopped empty song: it becomes current at once
    assert!(p.load(&mix, Some(samples())).is_ok());
    send(&mut p, Command::Play);
    events += render(&mut a, &mut buf, 40);
    assert!(p.snapshot().playing && p.snapshot().generation == 1);
    let mixer = |ctrl, value| Command::Param {
        device: Device::Mixer,
        ctrl,
        value,
    };
    let cmds = vec![
        Command::Tempo(150_000),
        Command::Shuffle(100),
        Command::Vintage(true),
        Command::LoopOn(true),
        Command::LoopStart(768),
        Command::LoopEnd(3 * 768),
        Command::Param {
            device: Device::Tb303_1,
            ctrl: 3,
            value: 20,
        },
        Command::Param {
            device: Device::Tr808,
            ctrl: 1,
            value: 2,
        },
        Command::Param {
            device: Device::Delay,
            ctrl: 3,
            value: 100,
        },
        mixer(7, 0),
        mixer(1, 1),
        Command::Master(90),
        Command::ChannelEnabled {
            channel: 2,
            on: false,
        },
        Command::DeviceData {
            device: Device::Tb303_2,
            payload: other.device_payload(Device::Tb303_2).into_boxed_slice(),
        },
        // the panel's device messages (task-055)
        Command::DeviceParam {
            device: Device::Tb303_1,
            ctrl: 4,
            value: 30,
        },
        Command::DeviceParam {
            device: Device::Pcf,
            ctrl: 1,
            value: 50,
        },
        Command::MixerGlobal { id: 0, value: 80 },
        Command::MixerGlobal { id: 2, value: 1 },
        Command::MixerChannel {
            channel: 1,
            field: 2,
            value: 20,
        },
        Command::PatternField {
            device: Device::Tr909,
            pattern: 0,
            field: 1,
            value: 8,
        },
        Command::PatternHeader {
            device: Device::Tb303_2,
            pattern: 1,
            header: [1, 12],
        },
        Command::Pattern {
            device: Device::Tr808,
            pattern: 0,
            bytes: vec![1u8; 194].into_boxed_slice(),
        },
        Command::StepField {
            device: Device::Tb303_1,
            pattern: 0,
            step: 2,
            field: 0,
            value: 7,
        },
        Command::Step {
            device: Device::Tr909,
            pattern: 0,
            step: 3,
            bytes: [2; 12],
        },
        Command::Locate(2 * 768),
    ];
    for c in cmds {
        send(&mut p, c);
        events += render(&mut a, &mut buf, 3);
    }
    // the Master Rack active while playing (task-203): every unit on, ORB-LFO2000 on with CV
    // cables (one on the limiter's ON, which keeps it in the path), then new settings with
    // other cables, as the window sends them
    let mut rack = rack_all_on();
    plug(&mut rack, CvOutput::normal(0, 0), "eq.band3.gain_db");
    plug(&mut rack, CvOutput::inverted(1, 0), "limiter.enabled");
    assert!(p.set_master_rack(rack).is_ok());
    events += render(&mut a, &mut buf, 20);
    let meters = p.snapshot().master_rack_meters;
    assert!(meters.output_peak_l > 0.0 && meters.cv.iter().any(|c| c.is_some()));
    plug(&mut rack, CvOutput::SUM, "rotary.drive");
    rack.cables.unplug_input(param("limiter.enabled"));
    set(&mut rack, "vinyl.wow", 0.9);
    let update = RackUpdate::new(RackSettings::from_panel(&rack)).unwrap();
    send(&mut p, Command::MasterRack(update));
    events += render(&mut a, &mut buf, 20);
    // patch changes while playing (task-204): each swaps the plan with a duck, the modules
    // that stay keep their state, those that come in start in slots reserved up front
    let mut rs = RackSettings::from_panel(&rack);
    let eq2 = rs.insert(ModuleKind::Eq, 6).unwrap().module;
    rs.banks[1].eq = rs.banks[0].eq;
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert!(p.snapshot().master_rack_meters.output_peak_l > 0.0);
    let rotary = ModuleRef::new(ModuleKind::Rotary, 0);
    rs.move_to(rotary, 2).unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    rs.remove(ModuleRef::new(ModuleKind::Vinyl, 0)).unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    // hand cables: the second EQ out of the chain and fed from the TR-909's bus instead
    let from = rs.patch.disconnect(eq2.input(0)).unwrap();
    let to = rs.patch.disconnect_output(eq2.output(0)).unwrap();
    rs.patch.connect(from, to).unwrap();
    rs.patch
        .connect(ModuleRef::MASTER_IN.output(MASTER_IN_KEY909), eq2.input(0))
        .unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    // a plan change and settings after it in one drain: the last update wins, nothing lost
    let limiter2 = rs.insert(ModuleKind::Limiter, 0).unwrap().module;
    assert!(p.set_rack(rs).is_ok());
    rs.banks[1].limiter.boost_db = 3.0;
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    rs.remove(limiter2).unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert!(p.snapshot().master_rack_meters.output_peak_l > 0.0);
    // parallel paths (task-213): a splitter and a mixer come in (the mixer's compensation
    // lines reset in place), the second path by hand through a limiter into `in2` (paths of
    // different latency, the lines in use), the mixer's levels and pans moved, then both out
    let sp = rs.insert(ModuleKind::Splitter, 3).unwrap().module;
    let mx = rs.insert(ModuleKind::Mixer, 4).unwrap().module;
    let lim3 = rs
        .insert(ModuleKind::Limiter, rs.patch.len())
        .unwrap()
        .module;
    let from = rs.patch.disconnect(lim3.input(0)).unwrap();
    let to = rs.patch.disconnect_output(lim3.output(0)).unwrap();
    rs.patch.connect(from, to).unwrap();
    rs.patch
        .connect(sp.output(SPLITTER_OUT_B), lim3.input(0))
        .unwrap();
    rs.patch.connect(lim3.output(0), mx.input(1)).unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert!(p.snapshot().master_rack_meters.output_peak_l > 0.0);
    let bank = &mut rs.banks[mx.inst as usize];
    bank.mixer.ch[0].level_db = -6.0;
    bank.mixer.ch[1].pan = 0.5;
    bank.mixer.ch[2].level_db = MIXER_OFF_DB;
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    // the machines out of the mix (task-275): two cabled into the mixer, one pulled while the
    // other stays, POWER off and on over them, then the last one out with its mixer
    for (c, port) in [(2, 2), (0, 3)] {
        let to = mx.input(port);
        rs.patch.disconnect(to);
        rs.patch
            .connect(ModuleRef::machine(c).output(0), to)
            .unwrap();
    }
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    let (inm, own) = (Route::Mix, Route::Direct);
    assert_eq!(a.master_rack().direct(), [own, inm, own, inm]);
    rs.patch.disconnect(mx.input(2)).unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert_eq!(a.master_rack().direct(), [own, inm, inm, inm]);
    // a KEY IN (task-283): the 909 into it from the mix, from there into the mixer and back,
    // then pulled
    let before = rs;
    let key_in = ModuleRef::new(ModuleKind::ClassComp, 0).input(CLASSCOMP_KEY_IN);
    for (to, want) in [
        (key_in, [own, inm, inm, Route::Tap]),
        (mx.input(2), [own, inm, inm, own]),
        (key_in, [own, inm, inm, Route::Tap]),
    ] {
        let (from, was) = (ModuleRef::machine(3).output(0), rs.patch);
        rs.patch.disconnect_output(from);
        rs.patch.connect(from, to).unwrap();
        rs.follow_key_ins(&was);
        assert_eq!(rs.banks[0].classcomp.key_in, to == key_in);
        assert!(p.set_rack(rs).is_ok());
        events += render(&mut a, &mut buf, 5);
        assert_eq!(a.master_rack().direct(), want);
    }
    rs = before;
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert_eq!(a.master_rack().direct(), [own, inm, inm, inm]);
    for on in [false, true] {
        rs.active = on;
        assert!(p.set_rack(rs).is_ok());
        events += render(&mut a, &mut buf, 5);
        let first = if on { own } else { inm };
        assert_eq!(a.master_rack().direct(), [first, inm, inm, inm]);
    }
    rs.remove(mx).unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert_eq!(a.master_rack().direct(), [inm; 4]);
    rs.remove(sp).unwrap();
    rs.remove(lim3).unwrap();
    assert!(p.set_rack(rs).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert!(p.snapshot().master_rack_meters.output_peak_l > 0.0);
    // back to the panel's default patch; no cable: the panel's settings in one pass
    rack.cables = CvPatch::default();
    assert!(p.set_master_rack(rack).is_ok());
    events += render(&mut a, &mut buf, 5);
    // recording (task-057) in song mode over the two-bar loop above: knobs, switches and the
    // mixer recorded while playing, through two loop wraps (each merges), then record off
    // (merges and chases)
    send(&mut p, Command::SongMode(true));
    send(&mut p, Command::Record(true));
    events += render(&mut a, &mut buf, 1);
    assert!(p.snapshot().recording);
    let before = a.current().frame.seq.events(1).len();
    for k in 0..300u32 {
        let v = (k % 128) as u8;
        send(
            &mut p,
            Command::DeviceParam {
                device: Device::Tb303_1,
                ctrl: 2 + (k % 6) as u8,
                value: v,
            },
        );
        send(
            &mut p,
            Command::DeviceParam {
                device: Device::Tr909,
                ctrl: (k % 30) as u8,
                value: v % 4,
            },
        );
        send(
            &mut p,
            Command::MixerChannel {
                channel: (k % 4) as u8,
                field: 1 + (k % 4) as u8,
                value: v,
            },
        );
        events += render(&mut a, &mut buf, 1);
    }
    send(&mut p, Command::Record(false));
    events += render(&mut a, &mut buf, 1);
    assert!(!p.snapshot().recording);
    let seq = &a.current().frame.seq;
    assert!(seq.events(1).len() > before, "nothing was recorded");
    assert!((0..9).all(|t| seq.recorded(t).is_empty()));
    // the callback copied the recorded tracks for the UI (`Player::tracks`)
    let copy = p.tracks();
    assert!(copy.merges > 0);
    for t in 0..9 {
        assert_eq!(&copy.events[t], seq.events(t));
    }
    // the Mods menu's change on the playing song (task-056), twice: the second lets go of a
    // kit only the song held (its table and the samples its voices played), which would be
    // freed if the callback dropped it
    assert!(p.set_mod(kit(|x| x / 2)).is_ok());
    events += render(&mut a, &mut buf, 20);
    assert!(p.set_mod(kit(|x| x / 3)).is_ok());
    events += render(&mut a, &mut buf, 1);
    // the first kit is freed here, on the UI side; the voices that played it must not hold it
    // when the next renders retrigger them
    assert_eq!(p.collect_garbage(), 1);
    events += render(&mut a, &mut buf, 40);
    // the preview player (task-074): the startup sound over the playing song, then another one
    // replacing it (its box goes back), msg 57's stop, and one played to its end
    let short = Sample::from_audio(&[1000; 3000]);
    assert!(p.startup_sound(&samples()).is_ok());
    events += render(&mut a, &mut buf, 2);
    assert!(a.preview_position().is_some());
    assert!(p.startup_sound(&kit(|x| x / 2)).is_ok());
    events += render(&mut a, &mut buf, 2);
    assert_eq!(p.collect_garbage(), 1);
    send(&mut p, Command::PreviewStop);
    events += render(&mut a, &mut buf, 1);
    assert!(a.preview_position().is_none());
    send(
        &mut p,
        Command::Preview(Box::new(Preview::new(std::sync::Arc::new(short)))),
    );
    events += render(&mut a, &mut buf, 4);
    assert!(a.preview_position().is_none());
    // a song over the playing one: pending, then Play switches
    assert!(p.load(&other, Some(samples())).is_ok());
    events += render(&mut a, &mut buf, 3);
    assert!(p.snapshot().pending);
    send(&mut p, Command::Play);
    events += render(&mut a, &mut buf, 20);
    assert!(!p.snapshot().pending && p.snapshot().generation == 2);
    // pattern mode and back, stop, a song over the stopped one
    send(&mut p, Command::SongMode(false));
    events += render(&mut a, &mut buf, 20);
    send(&mut p, Command::SongMode(true));
    send(&mut p, Command::Stop);
    events += render(&mut a, &mut buf, 3);
    assert!(p.load(&mix, Some(samples())).is_ok());
    send(&mut p, Command::Play);
    events += render(&mut a, &mut buf, 20);
    assert_eq!(p.snapshot().generation, 3);
    assert_eq!(events, 0, "the callback allocated or freed {events} times");
    // what it handed back (the last replaced song) is dropped here; the boxes of the data block
    // and the pattern went back while the commands were sent
    assert_eq!(p.collect_garbage(), 1);

    // the device paths: resampled to 48 kHz and direct, odd sizes, other formats and layouts
    let mut out = Output::new(a, 2, 48_000).unwrap();
    let mut f = vec![0f32; 2 * 3000];
    let n = armed(|| {
        for k in [1, 512, 3000, 7, 2048, 1000] {
            out.fill(&mut f[..2 * k]);
        }
    });
    assert_eq!(n, 0, "the resampled callback allocated or freed {n} times");
    // the resampler's error path
    assert!(out.inject_resampler_error());
    let n = armed(|| out.fill(&mut f[..2 * 512]));
    assert_eq!(
        n, 0,
        "the failing resampled callback allocated or freed {n} times"
    );
    let (mut p2, a2) = Player::new(tables(), Some(samples()));
    assert!(p2.load(&mix, Some(samples())).is_ok());
    send(&mut p2, Command::Play);
    let mut six = Output::new(a2, 6, 44_100).unwrap();
    let mut s = vec![0i16; 6 * 5000];
    let n = armed(|| {
        for k in [5000, 1, 4096, 333] {
            six.fill(&mut s[..6 * k]);
        }
    });
    assert_eq!(
        n, 0,
        "the six-channel callback allocated or freed {n} times"
    );
    let (_p3, a3) = Player::new(tables(), Some(samples()));
    let mut mono = Output::new(a3, 1, 22_050).unwrap();
    let mut u = vec![0u16; 4000];
    let n = armed(|| mono.fill(&mut u[..]));
    assert_eq!(n, 0, "the mono callback allocated or freed {n} times");
}

/// A third-party module: its input, until it fails after `left` more calls. It counts its drops,
/// which must all be on the UI's side.
struct Through {
    left: usize,
    dropped: std::rc::Weak<Cell<usize>>,
}

// the test runs both sides on one thread
unsafe impl Send for Through {}

impl Drop for Through {
    fn drop(&mut self) {
        assert!(!ARMED.get(), "an instance freed in the callback");
        if let Some(n) = self.dropped.upgrade() {
            n.set(n.get() + 1);
        }
    }
}

impl ExtModule for Through {
    fn reset(&mut self) -> Result<(), ExtFault> {
        Ok(())
    }

    fn controls(&mut self, _values: &[f64], _changed: u64) -> Result<(), ExtFault> {
        Ok(())
    }

    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault> {
        self.left = self.left.checked_sub(1).ok_or(ExtFault::Trap)?;
        io.outputs[0] = *io.inputs[0];
        Ok(())
    }
}

/// Third-party modules through the player's queues (task-250): in, playing, moving, failing,
/// POWER, a song change over an update that waits, and out, with nothing allocated or freed in
/// the callback and every instance back on this side.
#[test]
fn third_party_modules_come_and_go_without_an_allocation() {
    let m = manifest();
    let mix = song(&m["diag"]["full_mix"]);
    let (mut p, mut a) = Player::new(tables(), Some(samples()));
    let mut buf = vec![0i16; 2 * CALL_FRAMES];
    assert!(p.load(&mix, Some(samples())).is_ok());
    send(&mut p, Command::Play);
    let mut events = render(&mut a, &mut buf, 10);
    let dropped = std::rc::Rc::new(Cell::new(0));
    let shape = ExtShape::new(ExtId(0), 1, 1, 64).unwrap();
    let info = ExtInfo {
        shape,
        controls: Vec::new(),
        meters: Vec::new(),
    };
    let bring = |slot: u8, left| {
        let module = Through {
            left,
            dropped: std::rc::Rc::downgrade(&dropped),
        };
        let mut set = ExtSlots::default();
        set[slot as usize] = Some(ExtSlot::new(&info, Box::new(module)).unwrap());
        set
    };
    let with = |s, set| Command::MasterRack(RackUpdate::with_ext(s, set).unwrap());
    let mut s = RackSettings {
        active: true,
        ..RackSettings::default()
    };
    let panel = ExtSettings::new(true, &[]);
    let x = s.insert_ext(shape, panel, 1).unwrap().module;
    send(&mut p, with(s, bring(x.inst, usize::MAX)));
    events += render(&mut a, &mut buf, 5);
    let status = |p: &mut Player| p.snapshot().master_rack_meters.modules.ext[x.inst as usize];
    assert_eq!(status(&mut p).status, ExtStatus::Ready);
    assert!(p.snapshot().master_rack_meters.output_peak_l > 0.0);
    s.move_to(x, 4).unwrap();
    assert!(p.set_rack(s).is_ok());
    events += render(&mut a, &mut buf, 5);
    // a new instance of it, which fails while it plays
    send(&mut p, with(s, bring(x.inst, 50)));
    events += render(&mut a, &mut buf, 5);
    assert!(matches!(status(&mut p).status, ExtStatus::Stopped(_)));
    assert!(p.snapshot().master_rack_meters.output_peak_l > 0.0);
    p.collect_garbage();
    assert_eq!(dropped.get(), 1, "the first one came back");
    for on in [false, true] {
        s.active = on;
        assert!(p.set_rack(s).is_ok());
        events += render(&mut a, &mut buf, 5);
    }
    // two updates and a song in one drain: Play switches songs and takes in the last update
    assert!(p.load(&mix, Some(samples())).is_ok());
    events += render(&mut a, &mut buf, 1);
    assert!(p.snapshot().pending);
    send(&mut p, with(s, bring(x.inst, usize::MAX)));
    send(&mut p, with(s, bring(x.inst, usize::MAX)));
    send(&mut p, Command::Play);
    events += render(&mut a, &mut buf, 5);
    assert!(!p.snapshot().pending);
    assert!(p.set_rack(s).is_ok());
    events += render(&mut a, &mut buf, 5);
    assert_eq!(status(&mut p).status, ExtStatus::Ready);
    s.remove(x).unwrap();
    assert!(p.set_rack(s).is_ok());
    events += render(&mut a, &mut buf, 5);
    p.collect_garbage();
    assert_eq!(dropped.get(), 4, "all of them came back");
    assert_eq!(events, 0, "the callback allocated or freed {events} times");
}

/// How many allocator events the call of a WebAssembly module that breaks off may make: the
/// runtime's error value (docs/third_party_modules.md 2.4).
const TRAP_EVENTS: usize = 4;

/// The same with modules in WebAssembly, as an application brings them (task-251): installed from
/// a folder, loaded beside the callback, playing, moving, breaking off in every way there is,
/// RESTART, POWER, a song change, and out. Only the call that breaks off allocates.
#[test]
fn webassembly_modules_come_and_go_without_an_allocation() {
    let m = manifest();
    let mix = song(&m["diag"]["full_mix"]);
    let ends = [
        ("(unreachable)", ExtFault::Trap),
        ("(drop (i32.load (i32.const -1)))", ExtFault::Trap),
        ("(call $deep)", ExtFault::Trap),
        ("(loop (br 0))", ExtFault::OutOfFuel),
        ("(return (i32.const -9))", ExtFault::Returned(-9)),
        ("(global.set $gain (f64.const nan))", ExtFault::NotFinite),
    ];
    for (code, fault) in ends {
        // it breaks off when OTHER is turned up
        let turned = "(f64.gt (f64.load (i32.const 0xc08)) (f64.const 1.5))";
        let wasm = gain_with(&[
            ("(module", "(module (func $deep (call $deep))"),
            (
                IN_PROCESS,
                &format!("(if {turned} (then {code})) {IN_PROCESS}"),
            ),
        ]);
        let (mut p, mut a) = Player::new(tables(), Some(samples()));
        let mut buf = vec![0i16; 2 * CALL_FRAMES];
        assert!(p.load(&mix, Some(samples())).is_ok());
        send(&mut p, Command::Play);
        let mut events = render(&mut a, &mut buf, 10);
        let module = wasm::install(&mut p, 0, &wasm);
        let mut s = RackSettings {
            active: true,
            ..RackSettings::default()
        };
        let x = wasm::insert(&mut s, &module, 0.5, 1);
        assert!(p.set_rack(s).is_ok());
        events += render(&mut a, &mut buf, 3);
        assert_eq!(p.module_state(x.inst), ModuleState::Loading);
        wasm::load_all(&mut p);
        events += render(&mut a, &mut buf, 5);
        assert_eq!(p.module_state(x.inst), ModuleState::Running);
        s.move_to(x, 4).unwrap();
        assert!(p.set_rack(s).is_ok());
        events += render(&mut a, &mut buf, 5);
        // a second one beside it, which plays on
        let y = wasm::insert(&mut s, &module, 1.0, 2);
        assert!(p.set_rack(s).is_ok());
        wasm::load_all(&mut p);
        events += render(&mut a, &mut buf, 5);
        assert_eq!(events, 0, "{code}: before it broke off");

        s.ext[x.inst as usize].as_mut().unwrap().controls[1] = 2.0;
        assert!(p.set_rack(s).is_ok());
        let calls: Vec<usize> = (0..10).map(|_| render(&mut a, &mut buf, 1)).collect();
        println!("{code}: allocator events by call: {calls:?}");
        let mut faulting = calls.iter().filter(|n| **n > 0);
        assert!(faulting.next().is_none_or(|n| *n <= TRAP_EVENTS));
        assert_eq!(faulting.next(), None, "{code}: more than one call");
        let ModuleState::Stopped(stop) = p.module_state(x.inst) else {
            panic!("{code}: {:?}", p.module_state(x.inst));
        };
        assert_eq!(stop.reason, ExtReason::Fault(fault), "{code}");
        assert_eq!(p.module_state(y.inst), ModuleState::Running);

        s.ext[x.inst as usize].as_mut().unwrap().controls[1] = 0.0;
        assert!(p.set_rack(s).is_ok());
        assert!(p.restart_module(x.inst));
        wasm::load_all(&mut p);
        let mut events = render(&mut a, &mut buf, 5);
        assert_eq!(p.module_state(x.inst), ModuleState::Running);
        p.collect_garbage();
        for on in [false, true] {
            s.active = on;
            assert!(p.set_rack(s).is_ok());
            events += render(&mut a, &mut buf, 5);
        }
        assert!(p.load(&mix, Some(samples())).is_ok());
        assert!(p.open_rack(s).is_ok());
        wasm::load_all(&mut p);
        send(&mut p, Command::Play);
        events += render(&mut a, &mut buf, 5);
        assert_eq!(p.module_state(x.inst), ModuleState::Running);
        for m in [x, y] {
            s.remove(m).unwrap();
            assert!(p.set_rack(s).is_ok());
            events += render(&mut a, &mut buf, 5);
            assert_eq!(p.module_state(m.inst), ModuleState::Empty);
        }
        p.collect_garbage();
        assert_eq!(events, 0, "{code}: after it broke off");
    }
}

/// No lock type in the code the callback runs: the player's sources and the engine's.
#[test]
fn the_callback_crates_hold_no_lock() {
    let root = common::root();
    let mut bad = Vec::new();
    for dir in ["crates/orb-player/src", "crates/orb-engine/src"] {
        let mut stack = vec![root.join(dir)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy();
                // the unit tests' shared logs are a Mutex, outside the render path
                if name == "tests.rs" || name == "test_cell.rs" {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                for w in [
                    "Mutex",
                    "RwLock",
                    "Condvar",
                    "Barrier",
                    "Once",
                    "mpsc",
                    "parking_lot",
                ] {
                    if text.contains(w) {
                        bad.push(format!("{}: {w}", p.display()));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
