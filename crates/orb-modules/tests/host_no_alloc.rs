//! A WebAssembly module on the audio thread allocates and frees nothing, alone and in a slot of
//! the rack; a trap makes at most 4 allocator events in the call that fails, and none after it
//! (docs/third_party_modules.md 2.4).

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::*;
use orb_engine::master_rack::{
    ExtFault, ExtModule, ExtReason, ExtSettings, ExtSlot, ExtSlots, ExtStatus, MasterRack,
    ModuleRef, RackSettings, RackUpdate,
};
use orb_modules::host::Host;

struct Counting;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if ARMED.try_with(Cell::get).unwrap_or(false) {
        let _ = EVENTS.try_with(|e| e.set(e.get() + 1));
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

/// What `f` returns, and the allocations and frees it made.
fn armed<R>(f: impl FnOnce() -> R) -> (R, usize) {
    let before = EVENTS.get();
    ARMED.set(true);
    let r = f();
    ARMED.set(false);
    (r, EVENTS.get() - before)
}

/// The most allocator events of the call in which wasmtime traps.
const TRAP_EVENTS: usize = 4;

/// Runs `f` on a new thread, set up as the audio thread sets itself up.
fn on_audio_thread<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|s| {
        let thread = s.spawn(|| {
            Host::prepare_audio_thread();
            f()
        });
        thread.join().unwrap()
    })
}

const GROW: &str = "(drop (memory.grow (i32.const 1)))
  (drop (table.grow $t (ref.null func) (i32.const 1)))";

/// [`GAIN`] that breaks off in its `at`th block.
fn breaks_at(at: usize, code: &str) -> Vec<u8> {
    let count = "(global.set $calls (i32.add (global.get $calls) (i32.const 1)))";
    let code = format!(
        "{count} (if (i32.eq (global.get $calls) (i32.const {at})) (then {code})) {IN_PROCESS}"
    );
    gain_with(&[
        (
            "(module",
            "(module (table $t 1 funcref) (global $calls (mut i32) (i32.const 0))
              (func $deep (call $deep))",
        ),
        (IN_PROCESS, &code),
    ])
}

/// How a module can break off.
const TRAPS: [(&str, ExtFault); 6] = [
    ("(unreachable)", ExtFault::Trap),
    ("(drop (i32.load (i32.const -1)))", ExtFault::Trap),
    ("(call $deep)", ExtFault::Trap),
    (
        "(drop (i32.div_u (i32.const 1) (i32.const 0)))",
        ExtFault::Trap,
    ),
    ("(loop (br 0))", ExtFault::OutOfFuel),
    ("(return (i32.const -9))", ExtFault::Returned(-9)),
];

#[test]
fn an_instance_allocates_nothing() {
    assert_eq!(armed(|| drop(std::hint::black_box(Box::new(1)))).1, 2);
    // growing is refused, also in each block, and that allocates nothing either
    let mut m = load(&breaks_at(usize::MAX >> 40, "")).unwrap();
    let mut grows = load(&gain_with(&[
        ("(module", "(module (table $t 1 funcref)"),
        (IN_PROCESS, &format!("{GROW} {IN_PROCESS}")),
        (IN_RESET, &format!("{GROW} {IN_RESET}")),
    ]))
    .unwrap();
    for m in [&mut m, &mut grows] {
        let n = on_audio_thread(|| {
            armed(|| {
                for _ in 0..3 {
                    start(m);
                    for k in 0..200 {
                        m.controls(&[1.0, f64::from(k)], 2).unwrap();
                        play(m).unwrap();
                    }
                }
            })
            .1
        });
        assert_eq!(n, 0);
    }
}

#[test]
fn a_trap_allocates_at_most_four_times() {
    for (code, fault) in TRAPS {
        let mut m = load(&breaks_at(5, code)).unwrap();
        let (last, after) = on_audio_thread(|| {
            let ((), n) = armed(|| {
                start(&mut m);
                for _ in 0..4 {
                    play(&mut m).unwrap();
                }
            });
            assert_eq!(n, 0);
            let (end, n) = armed(|| play(&mut m).err());
            assert_eq!(end, Some(fault), "{code}");
            let (_, after) = armed(|| {
                for _ in 0..10 {
                    let _ = play(&mut m);
                }
            });
            (n, after)
        });
        println!("{code}: {last} allocator events, then {after}");
        assert!(last <= TRAP_EVENTS, "{code}: {last}");
        assert_eq!(after, 0, "{code}");
    }
}

/// The same through the rack, call by call: the instance comes in, plays, breaks off, stays dry,
/// and leaves with its box, which is freed on another thread.
#[test]
fn in_a_slot_of_the_rack() {
    let mut s = RackSettings {
        active: true,
        ..RackSettings::default()
    };
    let panel = ExtSettings::new(true, &[1.0, 1.0]);
    let place: ModuleRef = s.insert_ext(info(1).shape, panel, 0).unwrap().module;
    let i = place.inst as usize;
    for (code, fault) in TRAPS {
        let mut rack = MasterRack::with_settings(s).unwrap();
        while rack.take_spent().is_some() {}
        // a call is 8 slices of 32 frames: it breaks off in the sixth, or later with the duck
        let module = load(&breaks_at(40, code)).unwrap();
        let mut ext = ExtSlots::default();
        ext[i] = Some(ExtSlot::new(&info(1), Box::new(module)).unwrap());
        let update = RackUpdate::with_ext(s, ext).unwrap();
        let mut gone = s;
        gone.remove(place).unwrap();
        let leave = RackUpdate::new(gone).unwrap();

        let mut back = Vec::with_capacity(8);
        let (events, stopped) = on_audio_thread(|| {
            let mut events = [0; 40];
            let mut stopped = None;
            let (mut update, mut leave) = (Some(update), Some(leave));
            for (call, events) in events.iter_mut().enumerate() {
                let (mut l, mut r) = ([0.25f32; 256], [0.25f32; 256]);
                *events = armed(|| {
                    // (`take`: nothing is freed here)
                    let u = match call {
                        0 => update.take(),
                        30 => leave.take(),
                        _ => None,
                    };
                    if let Some(u) = u {
                        rack.update(u);
                    }
                    rack.process_stereo(&mut l, &mut r);
                    while let Some(u) = rack.take_spent() {
                        back.push(u);
                    }
                })
                .1;
                assert!(l.iter().chain(&r).all(|x| x.is_finite()));
                if let ExtStatus::Stopped(stop) = rack.meters.modules.ext[i].status
                    && stopped.is_none()
                {
                    stopped = Some((call, stop.reason));
                }
            }
            (events, stopped)
        });
        let (call, reason) = stopped.expect("it did not stop");
        assert_eq!(reason, ExtReason::Fault(fault), "{code}");
        println!(
            "{code}: {} allocator events in the rack's call",
            events[call]
        );
        for (k, n) in events.iter().enumerate() {
            let most = if k == call { TRAP_EVENTS } else { 0 };
            assert!(*n <= most, "{code}: call {k}: {n}, it stopped in {call}");
        }
        let slots = back.into_iter().map(|u| u.into_ext());
        let n: usize = slots.map(|s| s.iter().flatten().count()).sum();
        assert_eq!(n, 1, "the instance came back");
    }
}
