//! Third-party modules on the audio thread (task-250): the rack allocates and frees nothing
//! while they come in, play, move, change with cables, fail, are stopped by the guard, go
//! through POWER and a song change, and leave; every box comes back. Only the public API, as the
//! player and the host use it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use orb_engine::master_rack::params::{ControlSpec, ExtControl, ExtParam};
use orb_engine::master_rack::{
    CvOutput, CvSource, ExtFault, ExtHold, ExtId, ExtInfo, ExtIo, ExtModule, ExtReason,
    ExtSettings, ExtShape, ExtSlot, ExtSlots, ExtStatus, MasterRack, ModuleKind, ModuleRef,
    RackCvCable, RackSettings, RackUpdate, SPLITTER_OUT_B,
};

struct Counting;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
    static NOW: Cell<u64> = const { Cell::new(0) };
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

/// Runs `f` with the counter on; the allocations and frees it made.
fn armed(f: impl FnOnce()) -> usize {
    let before = EVENTS.get();
    ARMED.set(true);
    f();
    ARMED.set(false);
    EVENTS.get() - before
}

/// How a [`Gain`] ends.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Never,
    Reset,
    Controls,
    /// This call of `process`.
    Process(usize),
    /// Not a number in this call.
    Nan(usize),
    /// 40 ms per call.
    Slow,
}

/// Every input times the first control, into every output.
struct Gain {
    gain: f64,
    end: End,
    calls: usize,
}

impl ExtModule for Gain {
    fn reset(&mut self) -> Result<(), ExtFault> {
        match self.end {
            End::Reset => Err(ExtFault::Trap),
            _ => Ok(()),
        }
    }

    fn controls(&mut self, values: &[f64], _changed: u64) -> Result<(), ExtFault> {
        self.gain = values[0];
        match self.end {
            End::Controls => Err(ExtFault::Returned(-1)),
            _ => Ok(()),
        }
    }

    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault> {
        self.calls += 1;
        for out in io.outputs.iter_mut() {
            for (side, out) in out.iter_mut().enumerate() {
                for (i, out) in out[..io.frames].iter_mut().enumerate() {
                    *out = self.gain * io.inputs.iter().map(|x| x[side][i]).sum::<f64>();
                }
            }
        }
        io.meters[0] = self.gain;
        match self.end {
            End::Process(at) if at == self.calls => return Err(ExtFault::OutOfFuel),
            End::Nan(at) if at == self.calls => io.outputs[0][0][0] = f64::NAN,
            End::Slow => NOW.set(NOW.get() + 40_000_000),
            _ => {}
        }
        Ok(())
    }
}

fn info(id: u32) -> ExtInfo {
    ExtInfo {
        shape: ExtShape::new(ExtId(id), 2, 2, 700).unwrap(),
        controls: vec![ControlSpec::SWITCH; 3],
        meters: vec![ExtHold::Max],
    }
}

fn instance(id: u32, end: End) -> Box<ExtSlot> {
    let module = Gain {
        gain: 0.0,
        end,
        calls: 0,
    };
    ExtSlot::new(&info(id), Box::new(module)).unwrap()
}

/// The rack, the armed calls on it and what it gave back.
struct Rig {
    rack: MasterRack,
    events: usize,
    back: Vec<Box<RackUpdate>>,
}

impl Rig {
    /// Sends `u` and plays 5 calls, as the player's callback does.
    fn play(&mut self, u: Box<RackUpdate>) {
        let (mut l, mut r) = ([0.0f32; 1024], [0.0f32; 1024]);
        for (i, (l, r)) in l.iter_mut().zip(&mut r).enumerate() {
            (*l, *r) = ((i % 100) as f32 * 0.002, 0.125);
        }
        let Self { rack, events, back } = self;
        *events += armed(|| {
            rack.update(u);
            collect(rack, back);
            for _ in 0..5 {
                let (mut l, mut r) = (l, r);
                rack.process_stereo(&mut l, &mut r);
                collect(rack, back);
                assert!(l.iter().chain(&r).all(|x| x.is_finite()));
            }
        });
        assert_eq!(self.events, 0, "allocated or freed");
    }

    fn set(&mut self, s: RackSettings) {
        self.play(RackUpdate::new(s).unwrap());
    }

    fn bring(&mut self, s: RackSettings, m: ModuleRef, slot: Box<ExtSlot>) {
        let mut set = ExtSlots::default();
        set[m.inst as usize] = Some(slot);
        self.play(RackUpdate::with_ext(s, set).unwrap());
    }

    fn reason(&self, m: ModuleRef) -> Option<ExtReason> {
        match self.rack.meters.modules.ext[m.inst as usize].status {
            ExtStatus::Stopped(s) => Some(s.reason),
            _ => None,
        }
    }
}

fn collect(rack: &mut MasterRack, back: &mut Vec<Box<RackUpdate>>) {
    while let Some(u) = rack.take_spent() {
        assert!(back.len() < back.capacity());
        back.push(u);
    }
}

/// A caller that never asks for the used boxes: the rack keeps them all, frees none in the
/// audio call, and gives them back when it is asked.
#[test]
fn boxes_nobody_asks_for_are_kept_and_not_freed() {
    const N: usize = 1000;
    let mut s = RackSettings {
        active: true,
        ..RackSettings::default()
    };
    let panel = ExtSettings::new(true, &[1.0]);
    let a = s.insert_ext(info(1).shape, panel, 2).unwrap().module;
    let mut rack = MasterRack::with_settings(s).unwrap();
    while rack.take_spent().is_some() {}
    // a new instance each time: every box but the last ones takes one back out
    let updates: Vec<_> = (0..N)
        .map(|_| {
            let mut set = ExtSlots::default();
            set[a.inst as usize] = Some(instance(1, End::Never));
            RackUpdate::with_ext(s, set).unwrap()
        })
        .collect();
    let mut updates = updates.into_iter();
    let (mut l, mut r) = ([0.1f32; 256], [0.1f32; 256]);
    let n = armed(|| {
        // (`by_ref`: the vector's own memory is freed after the count)
        for (k, u) in updates.by_ref().enumerate() {
            rack.update(u);
            // some wait for their duck, some are replaced before it, some meet a reset
            if k % 3 == 0 {
                rack.process_stereo(&mut l, &mut r);
            }
            if k % 50 == 0 {
                rack.reset();
            }
        }
        rack.process_stereo(&mut l, &mut r);
    });
    assert_eq!(n, 0, "allocated or freed");
    assert!(!rack.swap_pending());
    let (mut boxes, mut instances) = (0, 0);
    while let Some(u) = rack.take_spent() {
        boxes += 1;
        instances += u.into_ext().iter().flatten().count();
    }
    assert_eq!((boxes, instances), (N, N - 1), "one instance plays");
    // those left in it go with the rack, without a nested call for each (a stack overflow)
    for _ in 0..4000 {
        rack.update(RackUpdate::new(s).unwrap());
    }
    let rack = Box::new(rack);
    let small = std::thread::Builder::new().stack_size(128 << 10);
    small.spawn(move || drop(rack)).unwrap().join().unwrap();
}

#[test]
fn the_rack_allocates_nothing_with_third_party_modules() {
    assert_eq!(armed(|| drop(std::hint::black_box(Box::new(1)))), 2);
    let mut s = RackSettings {
        active: true,
        ..RackSettings::default()
    };
    let mut rack = MasterRack::with_settings(s).unwrap();
    while rack.take_spent().is_some() {}
    rack.set_clock(Some(|| NOW.get()));
    let mut rig = Rig {
        rack,
        events: 0,
        back: Vec::with_capacity(200),
    };
    let panel = ExtSettings::new(true, &[1.0]);
    // it comes in, moves, and its second ports get cables
    let a = s.insert_ext(info(1).shape, panel, 2).unwrap().module;
    rig.bring(s, a, instance(1, End::Never));
    assert_eq!(rig.rack.meters.modules.ext[0].values[0], 1.0);
    s.move_to(a, 5).unwrap();
    rig.set(s);
    let sp = s.insert(ModuleKind::Splitter, 0).unwrap().module;
    s.patch
        .connect(sp.output(SPLITTER_OUT_B), a.input(1))
        .unwrap();
    rig.set(s);
    // CV cables on a control and on the ON switch, and the panel's switch
    s.insert(ModuleKind::Lfo, 0).unwrap();
    s.banks[0].lfo.lfo[0].on = true;
    s.banks[0].lfo.lfo[0].rate_hz = 25.0;
    for (out, control) in [(0, ExtControl::Nth(0)), (1, ExtControl::Active)] {
        let cable = RackCvCable {
            from: CvSource::first(CvOutput::from_index(out).unwrap()),
            to: ExtParam {
                slot: a.inst,
                control,
            }
            .into(),
            trim: 1.0,
        };
        s.cv.plug(cable).unwrap();
    }
    rig.set(s);
    s.cv = Default::default();
    for on in [false, true] {
        s.ext[a.inst as usize].as_mut().unwrap().active = on;
        rig.set(s);
    }
    // every way to fail, each with a new instance in the same slot
    for end in [
        End::Reset,
        End::Controls,
        End::Process(1),
        End::Process(70),
        End::Nan(90),
        End::Slow,
    ] {
        rig.bring(s, a, instance(1, end));
        let guard = rig.reason(a) == Some(ExtReason::Guard);
        assert!(rig.reason(a).is_some() && guard == (end == End::Slow));
    }
    // POWER and a song change, with one that works and with an update that waits
    rig.bring(s, a, instance(1, End::Never));
    for on in [false, true] {
        s.active = on;
        rig.set(s);
    }
    let b = s.insert_ext(info(2).shape, panel, 1).unwrap().module;
    let mut set = ExtSlots::default();
    set[b.inst as usize] = Some(instance(2, End::Never));
    let wait = RackUpdate::with_ext(s, set).unwrap();
    let Rig { rack, back, .. } = &mut rig;
    let n = armed(|| {
        rack.update(wait);
        collect(rack, back);
        rack.reset();
        collect(rack, back);
    });
    assert_eq!(n, 0, "the song change allocated or freed");
    rig.set(s);
    assert_eq!(rig.reason(b), None);
    // both leave; everything that went in came out: a, its 6 failing ones, the working one, b
    s.remove(a).unwrap();
    s.remove(b).unwrap();
    rig.set(s);
    let slots = rig.back.drain(..).map(|u| u.into_ext());
    let n: usize = slots.map(|s| s.iter().flatten().count()).sum();
    assert_eq!(n, 9);
}
