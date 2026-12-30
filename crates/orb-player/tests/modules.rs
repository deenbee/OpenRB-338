//! Third-party modules through the player with the real runtime and the real clock (task-251):
//! coming in while the audio plays, and the overload guard.
//!
//! **The margins of the guard's tests.** A slice of 32 frames pays 0.726 ms, and the guard stops a
//! module at a debt of 200 ms (docs/third_party_modules.md 2.3). The callback runs here without a
//! device, as fast as it can, so only the time inside the modules counts.
//!
//! - The heavy module ([`heavy`]) makes 595,200 loads per slice, each of which needs the one before
//!   it and misses the caches. 0.726 ms would take a computer that does one in 1.2 ns. On the
//!   computer of the measurements a slice takes 12 to 41 ms, 16 times the audio or more
//!   ([`measure_heavy`]); a cache of 16 MiB as near as a second-level cache (4 to 5 ns) would still
//!   give 2.5 ms. A slower or a busier computer only stops it sooner.
//! - The two that overrun together are made to last a fixed time ([`Padded`]), which does not
//!   depend on the computer: 0.45 ms each, 0.9 together. A busy computer can make them last longer,
//!   never less, so one is always stopped. The other one would be stopped too, rightly, if the
//!   system took 200 ms from it soon after. Every instance writes down what it lost that way. So
//!   the test knows when "it keeps up alone" was not the case, at 150 ms, and starts again: two
//!   calls after the stop (29 ms of work) are enough for a verdict, and it tries for two minutes.

mod common;
#[path = "common/wasm.rs"]
mod wasm;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use common::{manifest, run, samples, send, song, tables};
use orb_engine::master_rack::{
    EXT_SLOTS, ExtFault, ExtIo, ExtModule, ExtReason, ExtSettings, ExtSlot, ExtSlots, ExtStatus,
    MasterRack, ModuleRef, RackSettings, RackUpdate,
};
use orb_player::modules::{Host, ModuleState};
use orb_player::{Audio, CALL_FRAMES, Command, Player};
use wasm::text::{self, GAIN, IN_PROCESS, gain_with};

const SLICES_PER_CALL: u64 = CALL_FRAMES as u64 / 32;
const GUARD_TEXT: &str = "the modules need more time than there is";

/// A player that plays a song.
fn playing() -> (Player, Audio) {
    let (mut p, mut a) = Player::new(tables(), Some(samples()));
    let mix = song(&manifest()["diag"]["full_mix"]);
    assert!(p.load(&mix, Some(samples())).is_ok());
    send(&mut p, Command::Play);
    run(&mut a, 4);
    (p, a)
}

fn rack() -> RackSettings {
    RackSettings {
        active: true,
        ..RackSettings::default()
    }
}

/// [`GAIN`] after `rounds` times 600 loads per frame, which go through 14 MiB in a random order:
/// each reads the address of the next.
fn heavy(rounds: usize) -> Vec<u8> {
    let chain = "i32.load ".repeat(600);
    // 2^18 places of 56 bytes, 128 KiB into the memory. The step visits all of them.
    let link = r#"(func $init (export "orb_init") (param f64 i32) (result i32)
      (local $x i32) (local $y i32) (local $left i32)
      (local.set $left (i32.const 262144))
      (loop
        (local.set $y (i32.and (i32.const 262143)
          (i32.add (i32.mul (local.get $x) (i32.const 1664525)) (i32.const 1013904223))))
        (i32.store
          (i32.add (i32.mul (local.get $x) (i32.const 56)) (i32.const 0x20000))
          (i32.add (i32.mul (local.get $y) (i32.const 56)) (i32.const 0x20000)))
        (local.set $x (local.get $y))
        (br_if 0 (local.tee $left (i32.sub (local.get $left) (i32.const 1)))))
      (i32.const 0))"#;
    let process = format!(
        "(global.set $left (i32.mul (local.get $n) (i32.const {rounds})))
         (loop
           global.get $at {chain} global.set $at
           (global.set $left (i32.sub (global.get $left) (i32.const 1)))
           (br_if 0 (global.get $left)))
         {IN_PROCESS}"
    );
    gain_with(&[
        (
            "(module",
            "(module (global $at (mut i32) (i32.const 0x20000))
              (global $left (mut i32) (i32.const 0))",
        ),
        (
            r#"(memory (export "memory") 2)"#,
            r#"(memory (export "memory") 230)"#,
        ),
        (
            r#"(func $init (export "orb_init") (param f64 i32) (result i32) (i32.const 0))"#,
            link,
        ),
        (IN_PROCESS, &process),
    ])
}

/// The most rounds per frame that stay inside the fuel: 18,600 loads, of 20,000 units.
const HEAVY: usize = 31;

/// Until its instance is there a module passes the audio, sample for sample; then it comes in,
/// and nothing of this makes the callback wait.
#[test]
fn a_module_that_loads_passes_the_audio_and_then_comes_in() {
    let (mut with, mut with_audio) = playing();
    let (mut without, mut without_audio) = playing();
    let module = wasm::install(&mut with, 0, &wat::parse_str(GAIN).unwrap());
    let mut s = rack();
    assert!(without.set_rack(s).is_ok());
    let x = wasm::insert(&mut s, &module, 0.25, 1);
    let t = Instant::now();
    assert!(with.set_rack(s).is_ok());
    println!("set_rack with the first load: {:?}", t.elapsed());
    let dry = run(&mut without_audio, 40);
    assert!(dry.iter().any(|x| x.unsigned_abs() > 1000));
    // nothing polls: that the load ends meanwhile changes nothing
    assert_eq!(run(&mut with_audio, 40), dry);
    assert_eq!(with.module_state(x.inst), ModuleState::Loading);
    wasm::load_all(&mut with);
    assert_eq!(
        with.module_state(x.inst),
        ModuleState::Loading,
        "on its way"
    );
    // the duck of the change, and the rack's own meters and filters at rest again
    run(&mut with_audio, 2);
    run(&mut without_audio, 2);
    assert_eq!(with.module_state(x.inst), ModuleState::Running);
    let [with, without] = [&mut with_audio, &mut without_audio].map(|a| {
        let squares = run(a, 20)
            .iter()
            .map(|x| f64::from(*x).powi(2))
            .sum::<f64>();
        squares.sqrt()
    });
    // (not to the sample: the units after it are not all linear)
    let gain = with / without;
    assert!((gain - 0.25).abs() < 0.01, "{gain}");
}

/// The player closes while a load runs, which goes on alone on its thread. Another player's loads
/// know nothing of it.
#[test]
fn the_player_closes_while_a_load_runs() {
    let (mut p, mut a) = playing();
    // a start that takes a while: nine tenths of the budget of a load
    let long = "(func $init (export \"orb_init\") (param f64 i32) (result i32)
      (local $k i32) (loop (br_if 0 (i32.lt_u
        (local.tee $k (i32.add (local.get $k) (i32.const 1))) (i32.const 150000000))))
      (i32.const 0))";
    let init = r#"(func $init (export "orb_init") (param f64 i32) (result i32) (i32.const 0))"#;
    let module = wasm::install(&mut p, 0, &gain_with(&[(init, long)]));
    let mut s = rack();
    wasm::insert(&mut s, &module, 1.0, 1);
    assert!(p.set_rack(s).is_ok());
    run(&mut a, 3);
    let (mut q, _b) = playing();
    let small = wasm::install(&mut q, 0, &wat::parse_str(GAIN).unwrap());
    let mut s = rack();
    wasm::insert(&mut s, &small, 1.0, 1);
    assert!(q.set_rack(s).is_ok());
    // (on a very busy computer it may have ended by now)
    println!("a load runs: {}", p.poll_modules());
    drop(p);
    drop(a);
    wasm::load_all(&mut q);
}

/// A module that returns from every call, inside its fuel, but needs many times the audio's
/// duration: the guard stops it, and the light one beside it plays on.
#[test]
fn the_guard_stops_a_module_that_is_too_slow() {
    let (mut p, mut a) = playing();
    let slow = wasm::install(&mut p, 0, &heavy(HEAVY));
    let light = wasm::install(&mut p, 1, &wat::parse_str(GAIN).unwrap());
    let mut s = rack();
    let slow = wasm::insert(&mut s, &slow, 1.0, 1);
    let light = wasm::insert(&mut s, &light, 0.5, 2);
    assert!(p.set_rack(s).is_ok());
    wasm::load_all(&mut p);
    // at twice the audio's duration, the slowest that counts as many times, 9 calls do it
    let t = Instant::now();
    let mut calls = 0;
    let stop = loop {
        run(&mut a, 1);
        calls += 1;
        match p.module_state(slow.inst) {
            ModuleState::Stopped(stop) => break stop,
            state => assert!(calls < 20, "{state:?} after {calls} calls"),
        }
        assert_eq!(p.module_state(light.inst), ModuleState::Running);
    };
    println!("stopped in call {calls}, after {:?}", t.elapsed());
    assert_eq!(stop.reason, ExtReason::Guard);
    assert_eq!(stop.text, GUARD_TEXT);
    let out = run(&mut a, 40);
    assert!(out.iter().any(|x| x.unsigned_abs() > 100));
    assert!(matches!(p.module_state(slow.inst), ModuleState::Stopped(_)));
    assert_eq!(p.module_state(light.inst), ModuleState::Running);
}

/// A module whose every `process` lasts [`Padded::NS`] at least, however fast the computer is.
struct Padded {
    inner: Box<dyn ExtModule>,
    times: Times,
}

/// The calls of a [`Padded`], and the nanoseconds that the system made them longer, together.
type Times = Arc<[AtomicU64; 2]>;

impl Padded {
    const NS: u64 = 450_000;
}

impl ExtModule for Padded {
    fn reset(&mut self) -> Result<(), ExtFault> {
        self.inner.reset()
    }

    fn controls(&mut self, values: &[f64], changed: u64) -> Result<(), ExtFault> {
        self.inner.controls(values, changed)
    }

    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault> {
        let t = Instant::now();
        let result = self.inner.process(io);
        while t.elapsed() < Duration::from_nanos(Self::NS) {
            std::hint::spin_loop();
        }
        let over = t.elapsed().as_nanos() as u64 - Self::NS;
        self.times[0].fetch_add(1, Relaxed);
        self.times[1].fetch_add(over, Relaxed);
        result
    }
}

/// Two modules that keep up alone and not together: one is stopped, the other plays on.
#[test]
fn the_guard_stops_one_of_two_that_overrun_together() {
    /// The most calls after the stop. A debt that the stop left as it was would show in the first.
    const AFTER: u64 = 10;
    let wasm = wat::parse_str(GAIN).unwrap();
    let info = text::info(1);
    let mut s = rack();
    let places = [1, 2].map(|at| {
        let panel = ExtSettings::new(true, &[1.0, 0.0]);
        s.insert_ext(info.shape, panel, at).unwrap().module
    });
    let host = Host::new().unwrap();
    // how many calls the other one was in after the stop, as long as it kept up
    let attempt = || {
        let (mut p, mut a) = playing();
        let times = [(); 2].map(|()| Times::default());
        let mut ext = ExtSlots::default();
        for (place, times) in places.iter().zip(&times) {
            let inner = Box::new(host.instance(&text::manifest(1), &wasm).unwrap());
            let times = times.clone();
            let slot = ExtSlot::new(&info, Box::new(Padded { inner, times }));
            ext[place.inst as usize] = Some(slot.unwrap());
        }
        let update = RackUpdate::with_ext(s, ext).unwrap();
        send(&mut p, Command::MasterRack(update));
        let stopped = |p: &mut Player| {
            let meters = &p.snapshot().master_rack_meters.modules.ext;
            places.map(|m| match meters[m.inst as usize].status {
                ExtStatus::Stopped(stop) => {
                    assert_eq!(stop.reason, ExtReason::Guard);
                    true
                }
                _ => false,
            })
        };
        // 0.174 ms too much per slice: 1147 slices, 36 calls
        let now = || {
            times
                .each_ref()
                .map(|t| t.each_ref().map(|n| n.load(Relaxed)))
        };
        let mut calls = 0;
        let (first, before) = loop {
            let before = now();
            run(&mut a, 1);
            calls += 1;
            let stopped = stopped(&mut p);
            if stopped != [false; 2] {
                break (stopped, before);
            }
            assert!(calls < 40, "nothing was stopped");
        };
        if first == [true; 2] {
            return 0;
        }
        let still = usize::from(first[0]);
        let at_stop = now();
        for after in 1..=AFTER {
            run(&mut a, 1);
            // since the call of the stop began: the debt was 0 somewhere in it
            let lost = now()[still][1] - before[still][1];
            if lost > 150_000_000 {
                return after - 1;
            }
            assert_eq!(
                stopped(&mut p),
                first,
                "the other one plays on ({lost} ns lost)"
            );
            let [turns, _] = now()[still];
            assert_eq!(turns, at_stop[still][0] + after * SLICES_PER_CALL);
            assert_eq!(
                now()[1 - still],
                at_stop[1 - still],
                "the stopped one is not called"
            );
        }
        AFTER
    };
    // Two calls after the stop are a verdict. On a computer with nothing else to do it is ten.
    let t = Instant::now();
    loop {
        let after = attempt();
        println!("it kept up for {after} calls after the stop");
        if after >= 2 {
            break;
        }
        let long = t.elapsed() > Duration::from_secs(120);
        assert!(!long, "too busy a computer to keep up alone");
    }
}

/// What the margins above come from: `cargo test --release -p orb-player --test modules --
/// --ignored --nocapture --test-threads 1`.
#[test]
#[ignore = "prints times"]
fn measure_heavy() {
    let host = Host::new().unwrap();
    for (what, wasm) in [
        ("light", wat::parse_str(GAIN).unwrap()),
        ("heavy", heavy(HEAVY)),
    ] {
        let mut m = host.instance(&text::manifest(1), &wasm).unwrap();
        text::start(&mut m);
        let mut ns: Vec<u128> = (0..300)
            .map(|_| {
                let t = Instant::now();
                text::play(&mut m).unwrap();
                t.elapsed().as_nanos()
            })
            .collect();
        ns.sort();
        println!("{what}: {} {} {} ns per slice", ns[0], ns[150], ns[299]);
    }
}

/// The cost of a song that becomes current over a rack of 24 modules (`make_current` resets the
/// rack in the callback), and of what else an application does on its own threads.
#[test]
#[ignore = "prints times"]
fn measure_the_reset_of_24_modules() {
    let t = Instant::now();
    let host = Host::new().unwrap();
    println!("Host::new: {:?}", t.elapsed());
    // a reset that writes the most the fuel allows: 1.9 MB
    let clears = gain_with(&[
        (
            r#"(memory (export "memory") 2)"#,
            r#"(memory (export "memory") 32)"#,
        ),
        (
            "(global.set $gain (f64.const 0))",
            "(memory.fill (i32.const 0x20000) (i32.const 0) (i32.const 1900000))",
        ),
    ]);
    let info = text::info(1);
    for (what, wasm) in [
        ("small resets", wat::parse_str(GAIN).unwrap()),
        ("resets of 1.9 MB", clears),
    ] {
        let mut s = rack();
        for m in s.patch.modules().to_vec() {
            s.remove(m).unwrap();
        }
        let mut ext = ExtSlots::default();
        for k in 0..EXT_SLOTS {
            let id = orb_engine::master_rack::ExtId(k as u32 / 4);
            let shape = orb_engine::master_rack::ExtShape::new(id, 1, 1, 0).unwrap();
            let panel = ExtSettings::new(true, &[1.0, 0.0]);
            let m: ModuleRef = s.insert_ext(shape, panel, k).unwrap().module;
            let instance = host.instance(&text::manifest(1), &wasm).unwrap();
            let info = orb_engine::master_rack::ExtInfo {
                shape,
                ..info.clone()
            };
            ext[m.inst as usize] = Some(ExtSlot::new(&info, Box::new(instance)).unwrap());
        }
        Host::prepare_audio_thread();
        let mut rack = MasterRack::with_ext(s, ext).unwrap();
        let (mut l, mut r) = ([0.1f32; CALL_FRAMES], [0.1f32; CALL_FRAMES]);
        let mut worst = [Duration::ZERO; 3];
        for _ in 0..100 {
            let t = Instant::now();
            rack.reset();
            worst[0] = worst[0].max(t.elapsed());
            for w in &mut worst[1..] {
                let t = Instant::now();
                rack.process_stereo(&mut l, &mut r);
                *w = (*w).max(t.elapsed());
            }
        }
        println!(
            "24 modules, {what}, worst of 100: the reset {:?}, the call after it {:?}, the next \
             one {:?}",
            worst[0], worst[1], worst[2]
        );
    }
}
