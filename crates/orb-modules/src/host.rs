//! Runs a module's `dsp.wasm` (docs/third_party_modules.md 1.4, 2.2 to 2.4 and 3): the Cargo
//! feature `host`, over wasmtime.
//!
//! [`Host::load`] compiles a module and prepares an [`Instance`], off the audio thread: it can
//! take seconds, and [`Host::begin`] does it without making the caller wait. The instance is
//! orb-engine's [`ExtModule`](orb_engine::master_rack::ExtModule), which the caller puts in an
//! `ExtSlot` and sends to the rack.
//!
//! The module's code is not trusted. Its imports are none, its memory and its instructions are
//! limited ([`settings`]), and whatever it returns is checked before it is used, so it can only
//! give a [`Problem`] or a fault. The compiler is another matter: if it runs out of memory or
//! overflows its stack, the process ends, and only the limits on the code stand against that.
//! Compiled code stays in memory and is never written to disk (1.5). There is no unsafe code
//! here: orb copies in and out of the module's memory with checked ranges.

mod check;
mod describe;
mod instance;
pub mod settings;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};
use wasmtime::{Engine, Module as Code};

pub use describe::{ext_info, shape_of, spec};
pub use instance::{FaultNote, FaultText, Instance};

use crate::files::{self, FileError};
use crate::problem::{Problem, Severity, clip_to};
use crate::{MAX_WASM_BYTES, Manifest, Module};

/// The file every problem of this part is in.
const FILE: &str = "dsp.wasm";
/// The most characters shown of a module's message.
const MAX_TEXT: usize = 255;

/// The runtime and the modules it compiled. One for the whole application, shared by its worker
/// threads.
pub struct Host {
    engine: Engine,
    compiled: Mutex<Cache>,
}

impl Host {
    /// An error, as a text, on a system the runtime does not support.
    pub fn new() -> Result<Self, String> {
        let engine = Engine::new(&settings::config()).map_err(|e| format!("{e:#}"))?;
        Ok(Self {
            engine,
            compiled: Mutex::default(),
        })
    }

    /// Sets up what the runtime keeps per thread. The audio thread calls it in its first callback,
    /// before any module.
    pub fn prepare_audio_thread() {
        Engine::tls_eager_initialize();
    }

    /// A new instance of `module`, ready for the rack: reads `dsp.wasm`, compiles it unless that
    /// was done before, and makes every check of 3.4. The problem names the first one that
    /// failed. For a worker thread.
    pub fn load(&self, module: &Module) -> Result<Instance, Problem> {
        self.load_file(module.dir(), module.manifest())
    }

    /// [`Host::load`] on a thread of its own, which the caller may stop waiting for.
    pub fn begin(self: &Arc<Self>, module: &Module) -> Loading {
        self.begin_source(&Source::of(module))
    }

    /// [`Host::begin`] for a module whose registry may be gone.
    pub fn begin_source(self: &Arc<Self>, source: &Source) -> Loading {
        let (host, source) = (self.clone(), source.clone());
        let (send, result) = mpsc::channel();
        let failed = send.clone();
        let work = move || {
            // If nobody waits any more the instance is freed here.
            let _ = send.send(host.load_file(&source.0.dir, &source.0.manifest));
        };
        let worker = thread::Builder::new().name(LOAD_THREAD.to_string());
        if let Err(e) = worker.spawn(work) {
            let _ = failed.send(Err(no_help(&e)));
        }
        Loading {
            result,
            given: false,
        }
    }

    fn load_file(&self, dir: &Path, manifest: &Manifest) -> Result<Instance, Problem> {
        let wasm = files::read(dir, FILE, MAX_WASM_BYTES).map_err(|e| match e {
            FileError::Missing => wasm_problem("$", "no file", "the file"),
            FileError::Bad(found, expected) => wasm_problem("$", &found, &expected),
        })?;
        self.instance(manifest, &wasm)
    }

    /// [`Host::load`] with the bytes of `dsp.wasm`.
    pub fn instance(&self, manifest: &Manifest, wasm: &[u8]) -> Result<Instance, Problem> {
        let key = Sha256::digest(wasm).into();
        let slot = lock(&self.compiled).slot(key);
        // Two threads that need the same module compile it once; other modules do not wait.
        let code = fill(&slot, || on_own_thread(|| self.compile(wasm)));
        let bytes = code.as_ref().map_or(0, code_bytes);
        let old = lock(&self.compiled).trim(key, bytes);
        drop(old); // with the cache unlocked
        let code = code?;
        on_own_thread(|| Ok(Instance::new(&self.engine, &code, manifest, slot)))
            .unwrap_or_else(|e| Err(no_help(&e)))
    }

    /// An `io::Error` is the system's trouble and says nothing of the module.
    fn compile(&self, wasm: &[u8]) -> io::Result<Result<Code, Problem>> {
        if let Err(problem) = check::check(wasm) {
            return Ok(Err(problem));
        }
        match Code::from_binary(&self.engine, wasm) {
            Ok(code) => Ok(Ok(code)),
            Err(e) => match e.downcast_ref::<io::Error>() {
                Some(system) => Err(io::Error::new(system.kind(), format!("{e:#}"))),
                None => {
                    let found = format!("{e:#}");
                    Ok(Err(wasm_problem("$", &found, "a module that compiles")))
                }
            },
        }
    }
}

/// What a load needs of a module, for a caller that does not keep its [`Module`]. It is made from
/// one, so the drawings were checked. A clone is cheap.
#[derive(Clone, Debug)]
pub struct Source(Arc<Files>);

#[derive(Debug)]
struct Files {
    dir: PathBuf,
    manifest: Manifest,
}

impl Source {
    pub fn of(module: &Module) -> Self {
        Self(Arc::new(Files {
            dir: module.dir().to_path_buf(),
            manifest: module.manifest().clone(),
        }))
    }

    pub fn manifest(&self) -> &Manifest {
        &self.0.manifest
    }
}

/// A load that [`Host::begin`] started. A load cannot be cancelled: dropping this only stops the
/// waiting. The thread goes on to the end of the load, and what it made is freed. A module that
/// it compiled stays in the cache.
pub struct Loading {
    result: Receiver<Result<Instance, Problem>>,
    given: bool,
}

impl Loading {
    /// The result, once; `None` while there is none yet and after it was given.
    pub fn poll(&mut self) -> Option<Result<Instance, Problem>> {
        self.wait(Duration::ZERO)
    }

    /// [`Loading::poll`] that waits at most so long for it.
    pub fn wait(&mut self, most: Duration) -> Option<Result<Instance, Problem>> {
        if self.given {
            return None;
        }
        let result = match self.result.recv_timeout(most) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => return None,
            Err(RecvTimeoutError::Disconnected) => Err(broken()),
        };
        self.given = true;
        Some(result)
    }
}

/// A module compiled once, or why it cannot be; empty until then. Whoever uses it has a clone:
/// the loads that run and every instance.
type Slot<T> = Arc<Mutex<Option<Result<T, Problem>>>>;

struct Entry {
    /// The SHA-256 of the file.
    key: [u8; 32],
    slot: Slot<Code>,
    /// Of the compiled code; 0 of a refused module, of which only the problem is kept.
    bytes: usize,
}

/// The modules compiled or refused so far, so that none is compiled again and again.
struct Cache {
    /// The one that was asked for longest ago is first.
    entries: Vec<Entry>,
    most: usize,
    most_bytes: usize,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            most: settings::MAX_CACHED,
            most_bytes: settings::MAX_CACHED_BYTES,
        }
    }
}

impl Cache {
    fn slot(&mut self, key: [u8; 32]) -> Slot<Code> {
        let entry = match self.entries.iter().position(|e| e.key == key) {
            Some(k) => self.entries.remove(k),
            None => Entry {
                key,
                slot: Slot::default(),
                bytes: 0,
            },
        };
        let slot = entry.slot.clone();
        self.entries.push(entry);
        slot
    }

    /// Notes the size of one, then takes the oldest out until the limits are kept. One that is in
    /// use stays: its slot has another owner, and only [`Cache::slot`] makes new ones.
    fn trim(&mut self, key: [u8; 32], bytes: usize) -> Vec<Entry> {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.key == key) {
            entry.bytes = bytes;
        }
        let mut total: usize = self.entries.iter().map(|e| e.bytes).sum();
        let mut old = Vec::new();
        let mut k = 0;
        while let Some(entry) = self.entries.get(k) {
            let helps =
                self.entries.len() > self.most || total > self.most_bytes && entry.bytes > 0;
            if helps && Arc::strong_count(&entry.slot) == 1 {
                total -= entry.bytes;
                old.push(self.entries.remove(k));
            } else {
                k += 1;
            }
        }
        old
    }
}

/// What the slot holds, made first if it is empty. If `make` could not run, the slot stays empty
/// and the next one tries again.
fn fill<T: Clone>(
    slot: &Slot<T>,
    make: impl FnOnce() -> io::Result<Result<T, Problem>>,
) -> Result<T, Problem> {
    let mut kept = lock(slot);
    if let Some(done) = &*kept {
        return done.clone();
    }
    let done = make().map_err(|e| no_help(&e))?;
    *kept = Some(done.clone());
    done
}

fn code_bytes(code: &Code) -> usize {
    let image = code.image_range();
    image.end as usize - image.start as usize
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `f` on a thread of its own with [`settings::LOAD_STACK`]. A panic in it, which would be a bug
/// of the compiler, is a problem of the module and not of the caller. An `io::Error` if there is
/// no thread.
fn on_own_thread<T: Send>(
    f: impl FnOnce() -> io::Result<Result<T, Problem>> + Send,
) -> io::Result<Result<T, Problem>> {
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .name(LOAD_THREAD.to_string())
            .stack_size(settings::LOAD_STACK)
            .spawn_scoped(scope, f)?;
        worker.join().unwrap_or_else(|_| Ok(Err(broken())))
    })
}

/// The name of the threads that compile and prepare modules. A panic there does not leave them,
/// so an application's panic hook should let it pass.
pub const LOAD_THREAD: &str = "orb-module-load";

/// The runtime panicked on the module.
fn broken() -> Problem {
    let found = "a failure inside the runtime";
    wasm_problem("$", found, "a module this runtime can take")
}

/// The system did not give what a load needs.
fn no_help(e: &io::Error) -> Problem {
    let found = format!("the system could not load it now: {e}");
    wasm_problem(
        "$",
        &found,
        "a free thread and memory; the module may be good",
    )
}

/// A problem of `dsp.wasm`. `found` can hold text of the module.
fn wasm_problem(key: &str, found: &str, expected: &str) -> Problem {
    Problem {
        severity: Severity::Error,
        file: FILE.to_string(),
        key: key.to_string(),
        // (a module's text after orb's own words)
        found: clip_to(found, 2 * MAX_TEXT),
        expected: expected.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wasm(n: usize) -> Vec<u8> {
        wat::parse_str(format!("(module (func (result i32) (i32.const {n})))")).unwrap()
    }

    /// Compiles `wasm` as a load does. The slot is what a load or an instance holds.
    fn compile(host: &Host, wasm: &[u8]) -> Slot<Code> {
        let key = Sha256::digest(wasm).into();
        let slot = lock(&host.compiled).slot(key);
        let code = fill(&slot, || on_own_thread(|| host.compile(wasm)));
        lock(&host.compiled).trim(key, code.as_ref().map_or(0, code_bytes));
        slot
    }

    fn keys(host: &Host) -> Vec<[u8; 32]> {
        lock(&host.compiled).entries.iter().map(|e| e.key).collect()
    }

    fn key(wasm: &[u8]) -> [u8; 32] {
        Sha256::digest(wasm).into()
    }

    #[test]
    fn the_cache_forgets_the_oldest() {
        let host = Host::new().unwrap();
        lock(&host.compiled).most = 3;
        let used = compile(&host, &wasm(0));
        for n in 1..3 {
            compile(&host, &wasm(n));
        }
        compile(&host, &wasm(1)); // asked for again: 2 is older now
        compile(&host, b"not wasm");
        let refused = key(b"not wasm");
        assert_eq!(keys(&host), [key(&wasm(0)), key(&wasm(1)), refused]);
        // all in use: beyond the limit, until they are not
        let more: Vec<_> = (3..6).map(|n| compile(&host, &wasm(n))).collect();
        assert_eq!(keys(&host).len(), 4);
        drop((used, more));
        compile(&host, &wasm(9));
        assert_eq!(keys(&host), [4, 5, 9].map(|n| key(&wasm(n))));
    }

    #[test]
    fn the_cache_is_bounded_in_bytes() {
        let host = Host::new().unwrap();
        compile(&host, b"not wasm");
        compile(&host, &wasm(0));
        let one = lock(&host.compiled).entries[1].bytes;
        assert!(one > 0);
        lock(&host.compiled).most_bytes = 2 * one;
        for n in 1..5 {
            compile(&host, &wasm(n));
        }
        // a refused module takes no code, so nothing is won without it
        let refused = key(b"not wasm");
        assert_eq!(keys(&host), [refused, key(&wasm(3)), key(&wasm(4))]);
        let total: usize = lock(&host.compiled).entries.iter().map(|e| e.bytes).sum();
        assert!(total <= 2 * one);
    }

    /// Without a thread the module is not to blame: the next load tries again.
    #[test]
    fn the_systems_trouble_is_not_remembered() {
        let slot = Slot::<u8>::default();
        let e = fill(&slot, || Err(io::ErrorKind::WouldBlock.into())).unwrap_err();
        assert!(e.expected.contains("may be good"), "{e}");
        assert_eq!(fill(&slot, || Ok(Ok(7))), Ok(7));
        assert_eq!(fill(&slot, || unreachable!()), Ok(7));
        // the module's own problem is
        let slot = Slot::<u8>::default();
        assert_eq!(fill(&slot, || Ok(Err(broken()))), Err(broken()));
        assert_eq!(fill(&slot, || unreachable!()), Err(broken()));
    }

    #[test]
    fn a_panic_is_the_modules_problem() {
        let result = on_own_thread(|| -> io::Result<Result<u8, Problem>> { panic!("a bug") });
        assert_eq!(result.unwrap(), Err(broken()));
    }
}
