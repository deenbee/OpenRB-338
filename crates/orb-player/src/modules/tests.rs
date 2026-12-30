//! The order of events between a load, the rack and the audio thread, with a made-up loader that
//! ends a load when the test says so. The audio side runs on a thread of its own name, and every
//! instance says on which thread it was freed. (The real host: tests/modules.rs.)

use std::path::Path;
use std::sync::{Arc, Mutex};

use orb_engine::master_rack::{ExtIo, ExtSettings, ModuleRef};
use orb_engine::tables::Tables;
use orb_modules::read_module;

use super::*;
use crate::{Audio, CALL_FRAMES, COMMANDS, Command, GARBAGE, Player};

const AUDIO: &str = "audio";

/// What happened to the loads and the instances, by the order of the loads.
#[derive(Default)]
struct World {
    /// Whether a load may end: with an instance that breaks off after so many calls, or not at
    /// all.
    ends: Vec<Option<Result<usize, ()>>>,
    /// Loads that run now, and the most at one time.
    running: usize,
    most_running: usize,
    made: usize,
    freed: usize,
    freed_on_audio: usize,
}

type Shared = Arc<Mutex<World>>;

struct Probe {
    world: Shared,
    left: usize,
}

impl Drop for Probe {
    fn drop(&mut self) {
        let mut w = self.world.lock().unwrap();
        w.freed += 1;
        w.freed_on_audio += usize::from(std::thread::current().name() == Some(AUDIO));
    }
}

impl ExtModule for Probe {
    fn reset(&mut self) -> Result<(), ExtFault> {
        Ok(())
    }

    fn controls(&mut self, _: &[f64], _: u64) -> Result<(), ExtFault> {
        Ok(())
    }

    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault> {
        self.left = self.left.checked_sub(1).ok_or(ExtFault::Returned(-9))?;
        io.outputs[0] = *io.inputs[0];
        Ok(())
    }
}

fn loader(world: Shared) -> Loader {
    Box::new(move |_| {
        let k = {
            let mut w = world.lock().unwrap();
            w.ends.push(None);
            w.running += 1;
            w.most_running = w.most_running.max(w.running);
            w.ends.len() - 1
        };
        let world = world.clone();
        Box::new(move || {
            let mut w = world.lock().unwrap();
            let end = w.ends[k].take()?;
            w.running -= 1;
            Some(match end {
                Ok(left) => {
                    w.made += 1;
                    let world = world.clone();
                    Ok((Box::new(Probe { world, left }) as _, Arc::default()))
                }
                Err(()) => Err(refusal("this one".into(), "a better one")),
            })
        })
    })
}

struct Bench {
    player: Player,
    audio: Audio,
    world: Shared,
    rack: RackSettings,
}

fn source() -> Source {
    let dir = "../orb-modules/tests/fixtures/acme.tapedelay";
    let entry = read_module(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir));
    Source::of(&entry.checked().unwrap())
}

impl Bench {
    /// A player with the modules 0 to 3 installed.
    fn new() -> Self {
        let (mut player, audio) = Player::new(Arc::new(Tables::new()), None);
        let world = Shared::default();
        player.modules.loader = Some(loader(world.clone()));
        let source = source();
        for id in 0..4 {
            player.modules.install(ExtId(id), source.clone());
        }
        let rack = RackSettings {
            active: true,
            ..RackSettings::default()
        };
        Self {
            player,
            audio,
            world,
            rack,
        }
    }

    fn insert(&mut self, id: u32) -> ModuleRef {
        let shape = shape_of(id as usize, source().manifest()).unwrap();
        let on = ExtSettings::new(true, &[]);
        self.rack.insert_ext(shape, on, 1).unwrap().module
    }

    fn send(&mut self) {
        assert!(self.player.set_rack(self.rack).is_ok());
    }

    /// `calls` engine calls on the audio thread.
    fn run(&mut self, calls: usize) {
        let audio = &mut self.audio;
        std::thread::scope(|s| {
            let work = move || {
                let mut buf = [0i16; 2 * CALL_FRAMES];
                for _ in 0..calls {
                    audio.render_i16(&mut buf);
                }
            };
            let thread = std::thread::Builder::new().name(AUDIO.into());
            thread.spawn_scoped(s, work).unwrap();
        });
    }

    /// The load `k` ends.
    fn end(&mut self, k: usize, how: Result<usize, ()>) {
        self.world.lock().unwrap().ends[k] = Some(how);
    }

    fn loads(&self) -> usize {
        self.world.lock().unwrap().ends.len()
    }

    /// Made and freed; nothing on the audio thread, and never two loads at a time.
    fn count(&mut self) -> (usize, usize) {
        self.player.collect_garbage();
        let w = self.world.lock().unwrap();
        assert_eq!(w.freed_on_audio, 0);
        assert!(w.most_running <= 1);
        (w.made, w.freed)
    }

    fn state(&mut self, m: ModuleRef) -> ModuleState {
        self.player.module_state(m.inst)
    }
}

const GOOD: Result<usize, ()> = Ok(usize::MAX);

#[test]
fn one_after_the_other_and_then_in() {
    let mut b = Bench::new();
    let (x, y) = (b.insert(0), b.insert(1));
    assert_eq!(b.state(x), ModuleState::Empty);
    b.send();
    assert_eq!((b.loads(), b.state(x)), (1, ModuleState::Loading));
    b.run(3);
    assert!(b.player.poll_modules());
    b.end(0, GOOD);
    assert!(b.player.poll_modules(), "the second one loads");
    assert_eq!(b.loads(), 2);
    assert_eq!(b.state(x), ModuleState::Loading, "on its way");
    b.run(3);
    assert_eq!(b.state(x), ModuleState::Running);
    assert_eq!(b.state(y), ModuleState::Loading);
    b.end(1, Err(()));
    assert!(!b.player.poll_modules());
    b.run(3);
    assert!(matches!(b.state(y), ModuleState::Refused(p) if p.found == "this one"));
    // a control or a move is nothing new
    b.rack.move_to(x, 5).unwrap();
    b.send();
    b.run(3);
    assert_eq!((b.loads(), b.state(x)), (2, ModuleState::Running));
    // installed again (a RESCAN), what was refused is tried again and what runs goes on
    for id in 0..2 {
        b.player.modules.install(ExtId(id), source());
    }
    assert_eq!((b.loads(), b.state(y)), (3, ModuleState::Loading));
    b.end(2, GOOD);
    assert!(!b.player.poll_modules());
    b.run(3);
    assert_eq!(b.state(y), ModuleState::Running);
    assert_eq!(b.count(), (2, 0));
}

#[test]
fn missing_until_it_is_installed() {
    let mut b = Bench::new();
    let x = b.insert(9);
    b.send();
    assert!(!b.player.poll_modules());
    b.run(2);
    assert_eq!((b.loads(), b.state(x)), (0, ModuleState::Missing));
    assert!(!b.player.restart_module(x.inst));
    b.player.modules.install(ExtId(9), source());
    assert_eq!((b.loads(), b.state(x)), (1, ModuleState::Loading));
    // another version, with a latency: the rack has another shape than this
    let mut other = Bench::new();
    let shape = ExtShape::new(ExtId(0), 1, 1, 64).unwrap();
    let on = ExtSettings::new(true, &[]);
    let x = other.rack.insert_ext(shape, on, 0).unwrap().module;
    other.send();
    assert_eq!((other.loads(), other.state(x)), (0, ModuleState::Missing));
}

/// The load goes on when its module leaves the rack, and the next one waits for its end.
#[test]
fn a_load_ends_after_its_module_left() {
    let mut b = Bench::new();
    let x = b.insert(0);
    b.send();
    b.rack.remove(x).unwrap();
    b.send();
    assert!(!b.player.poll_modules(), "nothing in the rack waits for it");
    assert_eq!(b.state(x), ModuleState::Empty);
    // the same slot again, and what loads is not for it
    let y = b.insert(0);
    assert_eq!(x, y);
    b.send();
    assert_eq!(b.loads(), 1);
    b.end(0, GOOD);
    assert!(b.player.poll_modules());
    assert_eq!((b.loads(), b.count()), (2, (1, 1)));
    b.end(1, GOOD);
    assert!(!b.player.poll_modules());
    b.run(2);
    assert_eq!((b.state(x), b.count()), (ModuleState::Running, (2, 1)));
}

/// Removed and put back, before and after the audio thread saw it: it runs in the end.
#[test]
fn an_undo_in_one_drain_and_in_two() {
    for calls in [0, 2] {
        let mut b = Bench::new();
        let x = b.insert(0);
        b.send();
        b.end(0, GOOD);
        b.player.poll_modules();
        b.run(2);
        let with = b.rack;
        b.rack.remove(x).unwrap();
        b.send();
        b.run(calls);
        b.rack = with;
        b.send();
        b.run(calls);
        b.end(1, GOOD);
        assert!(!b.player.poll_modules());
        b.run(2);
        assert_eq!((b.state(x), b.count()), (ModuleState::Running, (2, 1)));
    }
}

/// An instance in an update that another one replaces before the swap.
#[test]
fn an_update_is_replaced_before_its_swap() {
    let mut b = Bench::new();
    let x = b.insert(0);
    b.send();
    b.run(2);
    b.end(0, GOOD);
    assert!(!b.player.poll_modules());
    // it is in the queue: a change of the settings takes it over
    b.rack.move_to(x, 3).unwrap();
    b.send();
    b.run(2);
    assert_eq!((b.state(x), b.count()), (ModuleState::Running, (1, 0)));
    // and a change that has no place for it gives it back
    assert!(b.player.restart_module(x.inst));
    b.end(1, GOOD);
    b.player.poll_modules();
    b.rack.remove(x).unwrap();
    b.send();
    b.run(2);
    assert_eq!((b.state(x), b.count()), (ModuleState::Empty, (2, 2)));
}

#[test]
fn restart_after_a_fault() {
    let mut b = Bench::new();
    let x = b.insert(0);
    b.send();
    b.end(0, Ok(10));
    b.player.poll_modules();
    b.run(3);
    let ModuleState::Stopped(stop) = b.state(x) else {
        panic!("{:?}", b.state(x));
    };
    assert_eq!(stop.reason, ExtReason::Fault(ExtFault::Returned(-9)));
    assert_eq!(stop.text, "it returned the error -9");
    // settings alone do not start it again
    b.send();
    b.run(2);
    assert_eq!((b.loads(), b.state(x)), (1, ModuleState::Stopped(stop)));
    assert!(b.player.restart_module(x.inst));
    assert_eq!(b.state(x), ModuleState::Loading);
    b.end(1, GOOD);
    b.player.poll_modules();
    // the meters are still the old instance's, and its stop is not taken for the new one's
    assert_eq!(b.state(x), ModuleState::Loading);
    b.run(2);
    assert_eq!((b.state(x), b.count()), (ModuleState::Running, (2, 1)));
    // a rack just opened: a new one, though the module is the same
    assert!(b.player.open_rack(b.rack).is_ok());
    assert_eq!((b.loads(), b.state(x)), (3, ModuleState::Loading));
}

/// A song that becomes current switches the rack off. An instance that comes after it does not
/// switch it on.
#[test]
fn a_song_change_while_it_loads() {
    let mut b = Bench::new();
    let x = b.insert(0);
    b.send();
    b.run(2);
    let song = b.player.build_new(None);
    assert!(b.player.send(Command::Load(song)).is_ok());
    b.end(0, GOOD);
    b.player.poll_modules();
    b.run(3);
    assert!(!b.audio.master_rack().settings.active);
    assert_eq!((b.state(x), b.count()), (ModuleState::Running, (1, 0)));
    b.send();
    b.run(2);
    assert!(b.audio.master_rack().settings.active);
    // and with the song after it in the same drain, while it waits for its duck
    b.player.restart_module(x.inst);
    b.end(1, GOOD);
    b.player.poll_modules();
    let song = b.player.build_new(None);
    assert!(b.player.send(Command::Load(song)).is_ok());
    b.run(3);
    assert!(!b.audio.master_rack().settings.active);
    assert_eq!((b.state(x), b.count()), (ModuleState::Running, (2, 1)));
}

/// With the command queue full nothing is sent and nothing lost.
#[test]
fn a_full_queue() {
    let mut b = Bench::new();
    let x = b.insert(0);
    b.send();
    b.end(0, GOOD);
    for _ in 1..COMMANDS {
        assert!(b.player.send(Command::Tempo(120_000)).is_ok());
    }
    assert!(b.player.poll_modules(), "it is ready and cannot go");
    let mut without = b.rack;
    without.remove(x).unwrap();
    let Err(Command::MasterRack(back)) = b.player.set_rack(without) else {
        panic!("the queue was full");
    };
    assert!(back.into_ext().iter().all(Option::is_none));
    assert_eq!(b.state(x), ModuleState::Loading, "nothing changed");
    b.run(1);
    assert!(!b.player.poll_modules());
    b.run(2);
    assert_eq!((b.state(x), b.count()), (ModuleState::Running, (1, 0)));
}

/// The application does not collect: the audio thread stops taking commands before the queue
/// back is full, so every instance that left still comes back.
#[test]
fn nobody_collects() {
    let mut b = Bench::new();
    let x = b.insert(0);
    let n = 2 * GARBAGE;
    for k in 0..n {
        assert!(b.player.modules.restart(x.inst) || k == 0);
        b.player.modules.take(&b.rack, false);
        b.end(k, GOOD);
        b.player.modules.work();
        let slots = b.player.modules.send_ready();
        let update = orb_engine::master_rack::RackUpdate::with_ext(b.rack, slots).unwrap();
        assert!(b.player.push(Command::MasterRack(update)).is_ok());
        b.run(1);
    }
    {
        let w = b.world.lock().unwrap();
        assert_eq!((w.made, w.freed), (n, 0));
    }
    for _ in 0..4 {
        b.run(2);
        b.player.collect_garbage();
    }
    assert_eq!((b.state(x), b.count()), (ModuleState::Running, (n, n - 1)));
}

/// The player closes with an instance in every place it can be, whichever side goes first.
#[test]
fn the_player_closes() {
    for audio_first in [false, true] {
        let mut b = Bench::new();
        for id in 0..4 {
            b.insert(id);
        }
        b.send();
        // one in the rack, one waiting for its duck there, one in the queue, one that loads
        b.end(0, GOOD);
        b.player.poll_modules();
        b.run(3);
        for k in 1..3 {
            b.end(k, GOOD);
            b.player.poll_modules();
            if k == 1 {
                let audio = &mut b.audio;
                audio.render_i16(&mut [0; 2]);
            }
        }
        // a ready one that was not sent
        b.end(3, GOOD);
        b.player.modules.work();
        assert_eq!(b.count(), (4, 0));
        let world = b.world.clone();
        if audio_first {
            drop(b.audio);
            drop(b.player);
        } else {
            drop(b.player);
            // it plays on without the player
            let mut audio = b.audio;
            audio.render_i16(&mut [0; 2 * CALL_FRAMES]);
            drop(audio);
        }
        assert_eq!(world.lock().unwrap().freed, 4);
    }
}

/// Every order that comes: what the rack wants runs in the end, one instance per module is
/// left, and all the others were freed on this side.
#[test]
fn any_order_of_events() {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut random = move |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 33) as usize % n
    };
    for round in 0..60 {
        let mut b = Bench::new();
        let mut before = b.rack;
        for _ in 0..80 {
            let modules: Vec<_> = b.rack.patch.modules().to_vec();
            let ext: Vec<_> = modules
                .iter()
                .copied()
                .filter(|m| *m == ModuleRef::ext(m.inst))
                .collect();
            let old = b.rack;
            match random(12) {
                0 | 1 if ext.len() < 6 => {
                    // (a module fits four times)
                    let id = ExtId(random(2) as u32);
                    let of = |m: &&ModuleRef| b.rack.patch.ext(m.inst).unwrap().shape.module();
                    if ext.iter().filter(|m| of(m) == id).count() < 4 {
                        b.insert(id.0);
                    }
                }
                2 if !ext.is_empty() => {
                    b.rack.remove(ext[random(ext.len())]).unwrap();
                }
                3 => b.rack = before,
                4 => b.rack.active = !b.rack.active,
                5 if !ext.is_empty() => {
                    b.player.restart_module(ext[random(ext.len())].inst);
                }
                6 => {
                    let song = b.player.build_new(None);
                    assert!(b.player.send(Command::Load(song)).is_ok());
                }
                7 => assert!(b.player.open_rack(b.rack).is_ok()),
                8 if b.loads() > 0 => {
                    let last = b.loads() - 1;
                    b.end(last, GOOD);
                }
                9 => {
                    b.player.poll_modules();
                }
                _ => b.run(random(3)),
            }
            if b.rack != old {
                before = old;
                b.send();
            }
        }
        // to rest
        b.rack.active = true;
        b.send();
        while b.player.poll_modules() {
            let last = b.loads() - 1;
            b.end(last, GOOD);
        }
        b.run(4);
        let mut here = 0;
        for m in b.rack.patch.modules().to_vec() {
            if m == ModuleRef::ext(m.inst) {
                here += 1;
                assert_eq!(b.state(m), ModuleState::Running, "round {round}");
            }
        }
        let (made, freed) = b.count();
        assert_eq!(made - freed, here, "round {round}");
    }
}
