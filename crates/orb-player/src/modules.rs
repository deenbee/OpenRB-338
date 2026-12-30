//! The rack's third-party modules on the UI's side (docs/third_party_modules.md 2.2): which
//! slot needs an instance, the loads on their threads, and what each slot does now.
//!
//! An application uses it through [`Player`](crate::Player):
//!
//! 1. [`Player::install_module`](crate::Player::install_module) says which module an [`ExtId`] is.
//! 2. [`Player::set_rack`](crate::Player::set_rack) sends the rack, as for the built-in modules.
//!    What it has of installed modules without an instance starts to load.
//!    [`Player::open_rack`](crate::Player::open_rack) is the one for a song or a file just opened:
//!    every module starts anew.
//! 3. [`Player::poll_modules`](crate::Player::poll_modules), at each turn of the application's
//!    loop, sends what is ready. While it says true, something still loads.
//! 4. [`Player::module_state`](crate::Player::module_state) is what a plate shows, and
//!    [`Player::restart_module`](crate::Player::restart_module) its RESTART button.
//!
//! None of these waits for a load.
//!
//! **One load at a time**, because a compile can take more than a gigabyte. A load cannot be
//! stopped: if its module left the rack meanwhile, the next one still waits for its end.
//!
//! **Every instance has a number**, which the engine gives back with its meters. So a load that
//! ends late is recognized and freed, and the fault of an instance is never taken for one of the
//! instance that replaces it. A slot whose module changed or left always gets a new instance,
//! also when the change is undone at once: whether the audio thread saw the change is not known
//! here, and the old instance may be on its way back.

use std::collections::HashMap;
use std::sync::Arc;

use orb_engine::master_rack::{
    EXT_SLOTS, ExtFault, ExtId, ExtInfo, ExtMeter, ExtModule, ExtPlace, ExtReason, ExtShape,
    ExtSlot, ExtSlots, ExtStatus, ExtStop, RackSettings,
};
use orb_modules::host::{FaultNote, ext_info, shape_of};
use orb_modules::{Problem, Severity};

pub use orb_modules::host::{Host, LOAD_THREAD, Source};

#[cfg(test)]
mod tests;

/// What a slot of the rack does ([`Player::module_state`](crate::Player::module_state)).
#[derive(Clone, Debug, PartialEq)]
pub enum ModuleState {
    /// No third-party module is in the slot.
    Empty,
    /// Its module is not installed, or not with the ports and the latency the rack has. It passes
    /// the audio.
    Missing,
    /// Its instance is not in the rack yet: it loads, or it is on its way. The slot passes the
    /// audio, or what was in it before goes on.
    Loading,
    /// Its instance is in the rack. (Switched off, it is too.)
    Running,
    /// It could not be loaded. It passes the audio, unless an earlier instance is still in the
    /// slot: that one goes on.
    Refused(Problem),
    /// It stopped and passes the audio, until
    /// [`Player::restart_module`](crate::Player::restart_module).
    Stopped(ModuleStop),
}

/// Why and where a module stopped.
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleStop {
    /// Its own fault, or the overload guard.
    pub reason: ExtReason,
    /// Where the song was, in ticks.
    pub ticks: f64,
    /// The reason in words, to go after "stopped: ". It can end with the module's own message.
    pub text: String,
}

/// A prepared instance, and where it writes the text of its fault.
type Prepared = (Box<dyn ExtModule>, Arc<FaultNote>);
/// Asks a load for its result, without waiting: once, and `None` until then.
type Load = Box<dyn FnMut() -> Option<Result<Prepared, Problem>> + Send>;
/// Starts a load.
#[cfg(test)]
type Loader = Box<dyn FnMut(&Source) -> Load + Send>;

/// How far the instance of a slot is.
#[derive(Default)]
enum Stage {
    #[default]
    Missing,
    /// It waits for its load, or for the end of it.
    Waiting,
    Ready(Box<ExtSlot>, Arc<FaultNote>),
    /// It was sent to the rack, once.
    Sent(Arc<FaultNote>),
    Refused(Problem),
}

#[derive(Default)]
struct Slot {
    /// The module the rack has here.
    place: Option<ExtPlace>,
    /// Of the instance this slot waits for or sent: no two have the same. 0 is none.
    number: u32,
    stage: Stage,
}

/// The load that runs.
struct Running {
    number: u32,
    info: ExtInfo,
    load: Load,
}

/// The UI's side of the third-party modules.
#[derive(Default)]
pub(crate) struct Modules {
    host: Option<Result<Arc<Host>, String>>,
    installed: HashMap<ExtId, Source>,
    /// The rack as it was last sent.
    rack: Option<Box<RackSettings>>,
    slots: [Slot; EXT_SLOTS],
    running: Option<Running>,
    last_number: u32,
    /// In place of the host.
    #[cfg(test)]
    loader: Option<Loader>,
}

impl Modules {
    /// The runtime, made at its first use.
    pub fn host(&mut self) -> Result<Arc<Host>, String> {
        self.host
            .get_or_insert_with(|| Host::new().map(Arc::new))
            .clone()
    }

    pub fn install(&mut self, id: ExtId, source: Source) {
        self.installed.insert(id, source);
        for i in 0..EXT_SLOTS {
            let place = self.slots[i].place;
            let without = matches!(self.slots[i].stage, Stage::Missing | Stage::Refused(_));
            if without && place.is_some_and(|p| p.shape.module() == id) {
                self.start(i, place);
            }
        }
        self.work();
    }

    /// The installed module that is `shape`.
    fn source(&self, shape: ExtShape) -> Option<&Source> {
        let id = shape.module();
        let source = self.installed.get(&id)?;
        (shape_of(id.0 as usize, source.manifest()) == Some(shape)).then_some(source)
    }

    /// Slot `i` has the module `place` now and needs a new instance of it.
    fn start(&mut self, i: usize, place: Option<ExtPlace>) {
        let installed = place.is_some_and(|p| self.source(p.shape).is_some());
        // (0 is no instance)
        self.last_number = self.last_number.checked_add(1).unwrap_or(1);
        self.slots[i] = Slot {
            place,
            number: self.last_number,
            stage: if installed {
                Stage::Waiting
            } else {
                Stage::Missing
            },
        };
    }

    /// The rack is `settings` from now on. The modules that come in need an instance; `anew`,
    /// all of them do.
    pub fn take(&mut self, settings: &RackSettings, anew: bool) {
        for i in 0..EXT_SLOTS {
            let place = settings.patch.ext(i as u8);
            if anew || self.slots[i].place != place {
                self.start(i, place);
            }
        }
        match &mut self.rack {
            Some(rack) => **rack = *settings,
            None => self.rack = Some(Box::new(*settings)),
        }
        self.work();
    }

    pub fn restart(&mut self, slot: u8) -> bool {
        let i = slot as usize;
        let place = self.slots.get(i).and_then(|s| s.place);
        let installed = place.is_some_and(|p| self.source(p.shape).is_some());
        if installed {
            self.start(i, place);
            self.work();
        }
        installed
    }

    /// Takes the result of the load that ended and starts the next one.
    pub fn work(&mut self) {
        loop {
            if let Some(running) = &mut self.running {
                let Some(result) = (running.load)() else {
                    return;
                };
                if let Some(running) = self.running.take() {
                    self.end(running, result);
                }
            }
            let mut waiting = self.slots.iter().filter_map(|s| {
                let place = s.place.filter(|_| matches!(s.stage, Stage::Waiting))?;
                Some((s.number, place.shape))
            });
            let Some((number, shape)) = waiting.next() else {
                return;
            };
            let Some(source) = self.source(shape).cloned() else {
                // it was installed when the slot began to wait, in another version
                self.set(number, Stage::Missing);
                continue;
            };
            self.running = Some(Running {
                number,
                info: ext_info(shape, source.manifest()),
                load: self.load(&source),
            });
        }
    }

    fn load(&mut self, source: &Source) -> Load {
        #[cfg(test)]
        if let Some(loader) = &mut self.loader {
            return loader(source);
        }
        match self.host() {
            Ok(host) => {
                let mut loading = host.begin_source(source);
                Box::new(move || {
                    let instance = loading.poll()?;
                    Some(instance.map(|i| {
                        let note = i.fault_note();
                        (Box::new(i) as Box<dyn ExtModule>, note)
                    }))
                })
            }
            Err(e) => {
                let mut problem = Some(Err(refusal(e, "a system the runtime supports")));
                Box::new(move || problem.take())
            }
        }
    }

    /// A load ended. If no slot waits for it any more, its instance is freed here.
    fn end(&mut self, running: Running, result: Result<Prepared, Problem>) {
        let made = result.and_then(|(module, note)| {
            let mut slot = ExtSlot::new(&running.info, module)
                .map_err(|e| refusal(e.to_string(), "a manifest that passed its checks"))?;
            slot.number = running.number;
            Ok((slot, note))
        });
        self.set(
            running.number,
            match made {
                Ok((slot, note)) => Stage::Ready(slot, note),
                Err(problem) => Stage::Refused(problem),
            },
        );
    }

    /// The slot that waits for the instance `number`, if one still does, has `stage` now.
    fn set(&mut self, number: u32, stage: Stage) {
        let waits = |s: &&mut Slot| s.number == number && matches!(s.stage, Stage::Waiting);
        if let Some(slot) = self.slots.iter_mut().find(waits) {
            slot.stage = stage;
        }
    }

    /// Whether an instance can be sent, and the rack it is for.
    pub fn ready(&self) -> Option<RackSettings> {
        let ready = |s: &Slot| matches!(s.stage, Stage::Ready(..));
        let rack = self.rack.as_deref();
        // (17 KB, so the check comes first: the application asks at every turn)
        rack.filter(|_| self.slots.iter().any(ready)).copied()
    }

    /// The instances to send with the rack: they count as sent.
    pub fn send_ready(&mut self) -> ExtSlots {
        let mut out = ExtSlots::default();
        for (slot, out) in self.slots.iter_mut().zip(&mut out) {
            slot.stage = match std::mem::take(&mut slot.stage) {
                Stage::Ready(instance, note) => {
                    *out = Some(instance);
                    Stage::Sent(note)
                }
                other => other,
            };
        }
        out
    }

    /// Whether a slot still waits for an instance.
    pub fn busy(&self) -> bool {
        let waits = |s: &Slot| matches!(s.stage, Stage::Waiting | Stage::Ready(..));
        self.slots.iter().any(waits)
    }

    /// What `slot` does, with its meter of the last snapshot.
    pub fn state(&self, slot: u8, meter: Option<&ExtMeter>) -> ModuleState {
        let Some(slot) = self.slots.get(slot as usize).filter(|s| s.place.is_some()) else {
            return ModuleState::Empty;
        };
        let note = match &slot.stage {
            Stage::Missing => return ModuleState::Missing,
            Stage::Waiting | Stage::Ready(..) => return ModuleState::Loading,
            Stage::Refused(problem) => return ModuleState::Refused(problem.clone()),
            Stage::Sent(note) => note,
        };
        match meter.filter(|m| m.number == slot.number).map(|m| m.status) {
            None | Some(ExtStatus::Absent) => ModuleState::Loading,
            Some(ExtStatus::Ready) => ModuleState::Running,
            Some(ExtStatus::Stopped(stop)) => ModuleState::Stopped(ModuleStop {
                reason: stop.reason,
                ticks: stop.ticks,
                text: stop_text(&stop, note),
            }),
        }
    }
}

fn refusal(found: String, expected: &str) -> Problem {
    Problem {
        severity: Severity::Error,
        file: "dsp.wasm".to_string(),
        key: "$".to_string(),
        found,
        expected: expected.to_string(),
    }
}

/// A stop in words.
fn stop_text(stop: &ExtStop, note: &FaultNote) -> String {
    let ExtReason::Fault(fault) = stop.reason else {
        return "the modules need more time than there is".to_string();
    };
    let note = note.read();
    let (cause, message) = note.map_or((None, None), |n| (n.cause, n.message));
    let text = match fault {
        ExtFault::OutOfFuel => "it ran too long".to_string(),
        ExtFault::Trap => format!("it broke off: {}", cause.as_deref().unwrap_or("a trap")),
        ExtFault::Returned(code) => format!("it returned the error {code}"),
        ExtFault::NotFinite => "it put out a sample that is not a number".to_string(),
    };
    match message {
        Some(message) => format!("{text} ({message})"),
        None => text,
    }
}
