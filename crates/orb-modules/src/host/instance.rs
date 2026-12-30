//! One instance of a module: made and checked off the audio thread (docs/third_party_modules.md
//! 3.2 to 3.4), then called by the rack.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use orb_engine::master_rack::{ExtFault, ExtIo, ExtModule};
use wasmtime::{
    Engine, Error, ExternType, FuncType, Memory, Module as Code, ResourceLimiter, Store, Trap,
    TypedFunc, WasmParams, WasmResults,
};

use super::settings::{
    FUEL_CONTROLS, FUEL_LOAD, FUEL_PER_FRAME, FUEL_PROCESS, FUEL_RESET, MAX_BLOCK, MAX_MEMORY,
    MAX_TABLE, SAMPLE_RATE,
};
use super::{MAX_TEXT, Slot, wasm_problem};
use crate::Manifest;
use crate::manifest::ABI;
use crate::problem::{Problem, clip_to};

/// The functions a module must export (3.2).
const EXPORTS: [(&str, &str); 6] = [
    ("orb_abi", "() -> i32"),
    ("orb_init", "(f64, i32) -> i32"),
    ("orb_layout", "() -> i32"),
    ("orb_reset", "() -> ()"),
    ("orb_controls", "(i64) -> ()"),
    ("orb_process", "(i32) -> i32"),
];
/// The one it may export.
const INITIALIZE: (&str, &str) = ("_initialize", "() -> ()");

/// The bytes of the layout in ABI 1.0, of the transport and of the message (3.3).
const LAYOUT_BYTES: usize = 48;
const TRANSPORT_BYTES: usize = 32;
const MESSAGE_BYTES: usize = 256;
/// The bytes of one channel of a port.
const CHANNEL_BYTES: usize = 8 * MAX_BLOCK;
/// The memory is touched at this distance before the audio thread gets it: the smallest page of
/// the systems orb runs on.
const SYSTEM_PAGE: usize = 4096;

/// What an instance may take of the computer. No request over a limit is granted; once `fixed`,
/// none at all.
#[derive(Default)]
struct Limits {
    fixed: bool,
    /// The elements of all the tables.
    elements: usize,
}

impl ResourceLimiter for Limits {
    fn memory_growing(&mut self, _: usize, to: usize, _: Option<usize>) -> Result<bool, Error> {
        Ok(!self.fixed && to <= MAX_MEMORY)
    }

    fn table_growing(&mut self, from: usize, to: usize, max: Option<usize>) -> Result<bool, Error> {
        let elements = self.elements.saturating_sub(from).saturating_add(to);
        // past its own maximum the runtime refuses it after this
        let good = !self.fixed && elements <= MAX_TABLE && max.is_none_or(|max| to <= max);
        if good {
            self.elements = elements;
        }
        Ok(good)
    }
}

/// Where the shared buffers are in the module's memory: checked once, and the memory never gets
/// smaller. A part that the module does not have is at 0 and never used.
#[derive(Clone, Copy, Default)]
struct Places {
    audio_in: usize,
    audio_out: usize,
    controls: usize,
    meters: usize,
    transport: Option<usize>,
    message: Option<usize>,
}

/// A module ready to play: an [`ExtModule`] for an
/// [`ExtSlot`](orb_engine::master_rack::ExtSlot).
///
/// Nothing in it allocates, except that a trap makes wasmtime allocate its error (at most 4
/// allocator events). The error stays here, so the thread that drops the instance frees it.
pub struct Instance {
    store: Store<Limits>,
    memory: Memory,
    reset: TypedFunc<(), ()>,
    controls: TypedFunc<i64, ()>,
    process: TypedFunc<i32, i32>,
    at: Places,
    inputs: usize,
    outputs: usize,
    n_controls: usize,
    n_meters: usize,
    /// After a fault it is not called again, even if the rack did.
    fault: Option<ExtFault>,
    error: Option<Error>,
    note: Arc<FaultNote>,
    /// Keeps the compiled code in the host's cache while the instance lives.
    _slot: Slot<Code>,
}

impl Instance {
    /// Checks 2 to 5 of 3.4.
    pub(super) fn new(
        engine: &Engine,
        code: &Code,
        m: &Manifest,
        slot: Slot<Code>,
    ) -> Result<Self, Problem> {
        check_exports(code)?;
        let mut store = Store::new(engine, Limits::default());
        store.limiter(|limits| limits);
        set_fuel(&mut store, FUEL_LOAD)?;
        // The segments are copied here, and then the start function runs.
        let instance = wasmtime::Instance::new(&mut store, code, &[]).map_err(|e| {
            let (key, expected) = match e.downcast_ref::<Trap>() {
                // the runtime does not say which of the two it was
                Some(Trap::MemoryOutOfBounds | Trap::TableOutOfBounds) => (
                    "segments or start function",
                    "segments inside the memory and the tables, and a start function that ends",
                ),
                Some(_) => ("start function", "a start function that ends"),
                None => ("$", "at most 256 pages of memory and 10000 table elements"),
            };
            wasm_problem(key, &reason(&e), expected)
        })?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(no_memory)?;

        if code.get_export(INITIALIZE.0).is_some() {
            call::<(), ()>(&mut store, &instance, INITIALIZE.0, ())?;
        }
        let abi: i32 = call(&mut store, &instance, "orb_abi", ())?;
        let abi = abi as u32;
        let version = (abi >> 16, abi & 0xffff);
        // Check 3 asks for orb's major, a minor not above orb's and the manifest's version. The
        // manifest was checked: its `abi` is `ABI`. So all three are this one comparison. When orb
        // has a minor above 0, this must compare with the manifest's `abi`, which can then be an
        // older minor.
        if version != ABI {
            return Err(wasm_problem(
                "orb_abi",
                &format!("ABI {}.{} (0x{abi:08x})", version.0, version.1),
                &format!("{}.{}, as module.toml says", ABI.0, ABI.1),
            ));
        }

        let init = (SAMPLE_RATE, MAX_BLOCK as i32);
        let result: i32 = call(&mut store, &instance, "orb_init", init)?;
        if result < 0 {
            let mut found = format!("{result}{}", meaning(result));
            if let Some(text) = message_after_init(&mut store, &instance, &memory) {
                found = format!("{found}: {text}");
            }
            return Err(wasm_problem("orb_init", &found, "0"));
        }
        store.data_mut().fixed = true;
        let layout: i32 = call(&mut store, &instance, "orb_layout", ())?;
        let at = read_layout(memory.data(&store), layout as u32, m)?;

        // The first touch of new memory is slow, so it is not left to the audio thread.
        for byte in memory.data_mut(&mut store).iter_mut().step_by(SYSTEM_PAGE) {
            *byte = std::hint::black_box(*byte);
        }
        Ok(Self {
            reset: function(&mut store, &instance, "orb_reset")?,
            controls: function(&mut store, &instance, "orb_controls")?,
            process: function(&mut store, &instance, "orb_process")?,
            store,
            memory,
            at,
            inputs: m.inputs.len(),
            outputs: m.outputs.len(),
            n_controls: m.controls.len(),
            n_meters: m.meters.len(),
            fault: None,
            error: None,
            note: Arc::default(),
            _slot: slot,
        })
    }

    /// Where the instance writes what it knows of its fault. Take it before the instance goes
    /// into a slot.
    pub fn fault_note(&self) -> Arc<FaultNote> {
        self.note.clone()
    }

    /// The end of a call: the first error is kept, with the module's message.
    fn end<R>(&mut self, result: Result<R, Error>) -> Result<R, ExtFault> {
        result.map_err(|e| {
            let trap = e.downcast_ref::<Trap>().copied();
            self.error = Some(e);
            self.fail(
                match trap {
                    Some(Trap::OutOfFuel) => ExtFault::OutOfFuel,
                    _ => ExtFault::Trap,
                },
                trap,
            )
        })
    }

    fn fail(&mut self, fault: ExtFault, trap: Option<Trap>) -> ExtFault {
        self.fault = Some(fault);
        let data = self.memory.data(&self.store);
        let message = self
            .at
            .message
            .and_then(|at| data.get(at..at + MESSAGE_BYTES));
        self.note.write(trap, message.unwrap_or_default());
        fault
    }
}

impl ExtModule for Instance {
    fn reset(&mut self) -> Result<(), ExtFault> {
        self.fault.map_or(Ok(()), Err)?;
        let result = self
            .store
            .set_fuel(FUEL_RESET)
            .and_then(|()| self.reset.call(&mut self.store, ()));
        self.end(result)
    }

    fn controls(&mut self, values: &[f64], changed: u64) -> Result<(), ExtFault> {
        self.fault.map_or(Ok(()), Err)?;
        let data = self.memory.data_mut(&mut self.store);
        for (k, value) in values.iter().enumerate().take(self.n_controls) {
            if changed & (1 << k) != 0 {
                write(data, self.at.controls + 8 * k, &[*value]);
            }
        }
        let result = self
            .store
            .set_fuel(FUEL_CONTROLS)
            .and_then(|()| self.controls.call(&mut self.store, changed as i64));
        self.end(result)
    }

    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault> {
        self.fault.map_or(Ok(()), Err)?;
        let n = io.frames.min(MAX_BLOCK);
        let data = self.memory.data_mut(&mut self.store);
        let inputs = io.inputs.iter().take(self.inputs).flat_map(|p| p.iter());
        for (c, samples) in inputs.enumerate() {
            write(data, self.at.audio_in + c * CHANNEL_BYTES, &samples[..n]);
        }
        if let Some(at) = self.at.transport {
            let t = &io.transport;
            if let Some(to) = data.get_mut(at..at + 8) {
                to.copy_from_slice(&u64::from(t.playing).to_le_bytes());
            }
            write(data, at + 8, &[t.tempo, t.ticks, 0.0]);
        }
        let result = self
            .store
            .set_fuel(FUEL_PROCESS + FUEL_PER_FRAME * n as u64)
            .and_then(|()| self.process.call(&mut self.store, n as i32));
        let code = self.end(result)?;
        if code < 0 {
            return Err(self.fail(ExtFault::Returned(code), None));
        }
        // The rack checks the samples (`ExtFault::NotFinite`).
        let data = self.memory.data(&self.store);
        let outputs = io.outputs.iter_mut().take(self.outputs).flatten();
        for (c, samples) in outputs.enumerate() {
            read(
                data,
                self.at.audio_out + c * CHANNEL_BYTES,
                &mut samples[..n],
            );
        }
        let meters = self.n_meters.min(io.meters.len());
        read(data, self.at.meters, &mut io.meters[..meters]);
        Ok(())
    }
}

/// Copies `values` into the module's memory. The places were checked, so the range is there.
fn write(data: &mut [u8], at: usize, values: &[f64]) {
    let to = data.get_mut(at..at + 8 * values.len()).unwrap_or_default();
    for (to, x) in to.as_chunks_mut().0.iter_mut().zip(values) {
        *to = x.to_le_bytes();
    }
}

/// Copies out of the module's memory.
fn read(data: &[u8], at: usize, values: &mut [f64]) {
    let from = data.get(at..at + 8 * values.len()).unwrap_or_default();
    for (from, x) in from.as_chunks().0.iter().zip(values) {
        *x = f64::from_le_bytes(*from);
    }
}

/// What a module says when it stops: written once on the audio thread, without a lock, and read
/// by any other.
#[derive(Debug)]
pub struct FaultNote {
    written: AtomicBool,
    trap: AtomicU8,
    text: [AtomicU8; MESSAGE_BYTES],
}

/// No trap: the module returned an error.
const NO_TRAP: u8 = 0xff;

impl Default for FaultNote {
    fn default() -> Self {
        Self {
            written: AtomicBool::new(false),
            trap: AtomicU8::new(NO_TRAP),
            text: [const { AtomicU8::new(0) }; MESSAGE_BYTES],
        }
    }
}

/// What is in a [`FaultNote`], beside the number in the meters
/// ([`ExtReason::Fault`](orb_engine::master_rack::ExtReason)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaultText {
    /// Of a trap, what it was, for example `out of bounds memory access`.
    pub cause: Option<String>,
    /// The module's own text (3.3), if it has one.
    pub message: Option<String>,
}

impl FaultNote {
    fn write(&self, trap: Option<Trap>, message: &[u8]) {
        let trap = trap.map_or(NO_TRAP, |t| t as u8);
        self.trap.store(trap, Ordering::Relaxed);
        for (to, from) in self.text.iter().zip(message) {
            to.store(*from, Ordering::Relaxed);
        }
        self.written.store(true, Ordering::Release);
    }

    /// `None` while the module did not fail in a call. (A sample that is not finite is found by
    /// the rack: there is no text for it.)
    pub fn read(&self) -> Option<FaultText> {
        if !self.written.load(Ordering::Acquire) {
            return None;
        }
        let bytes = self.text.each_ref().map(|b| b.load(Ordering::Relaxed));
        let trap = Trap::from_u8(self.trap.load(Ordering::Relaxed));
        Some(FaultText {
            cause: trap.map(trap_text),
            message: message_text(&bytes),
        })
    }
}

fn trap_text(trap: Trap) -> String {
    let text = trap.to_string();
    text.strip_prefix("wasm trap: ")
        .unwrap_or(&text)
        .to_string()
}

/// The text of a message's bytes: up to its zero byte, at most 255, on one line. `None` if it is
/// empty.
fn message_text(bytes: &[u8]) -> Option<String> {
    let bytes = &bytes[..bytes.len().min(MESSAGE_BYTES - 1)];
    let text = bytes.split(|b| *b == 0).next()?;
    let text = clip_to(&String::from_utf8_lossy(text), MAX_TEXT);
    Some(text).filter(|t| !t.is_empty())
}

/// An error of the runtime on one line, a trap in its own words.
fn reason(e: &Error) -> String {
    match e.downcast_ref::<Trap>() {
        Some(Trap::OutOfFuel) => {
            format!(
                "out of fuel: the start function, _initialize, orb_abi, orb_init and orb_layout \
                 have {FUEL_LOAD} units together"
            )
        }
        Some(trap) => trap_text(*trap),
        None => e.root_cause().to_string(),
    }
}

/// The standard errors (3.5).
fn meaning(result: i32) -> &'static str {
    match result {
        -1 => " (this sample rate is not supported)",
        -2 => " (this block size is not supported)",
        -3 => " (not enough memory)",
        -4 => " (an internal error)",
        _ => "",
    }
}

fn no_memory() -> Problem {
    wasm_problem("memory", "no memory", "an exported memory")
}

/// The exports and their types, before any code of the module runs.
fn check_exports(code: &Code) -> Result<(), Problem> {
    match code.get_export("memory") {
        Some(ExternType::Memory(_)) => {}
        _ => return Err(no_memory()),
    }
    for (name, expected) in EXPORTS {
        let found = match code.get_export(name) {
            Some(ExternType::Func(f)) => signature(&f),
            Some(_) => "an export that is no function".to_string(),
            None => "no export".to_string(),
        };
        if found != expected {
            return Err(wasm_problem(name, &found, expected));
        }
    }
    match code.get_export(INITIALIZE.0) {
        Some(ExternType::Func(f)) if signature(&f) != INITIALIZE.1 => {
            Err(wasm_problem(INITIALIZE.0, &signature(&f), INITIALIZE.1))
        }
        Some(ExternType::Func(_)) | None => Ok(()),
        Some(_) => Err(wasm_problem(
            INITIALIZE.0,
            "an export that is no function",
            INITIALIZE.1,
        )),
    }
}

/// A function's type as [`EXPORTS`] writes it.
fn signature(f: &FuncType) -> String {
    let params: Vec<String> = f.params().map(|t| t.to_string()).collect();
    let results: Vec<String> = f.results().map(|t| t.to_string()).collect();
    let results = match &results[..] {
        [one] => one.clone(),
        all => format!("({})", all.join(", ")),
    };
    format!("({}) -> {results}", params.join(", "))
}

fn set_fuel(store: &mut Store<Limits>, fuel: u64) -> Result<(), Problem> {
    let failed = |e: Error| wasm_problem("$", &reason(&e), "a runtime with fuel");
    store.set_fuel(fuel).map_err(failed)
}

/// The export `name`, whose type [`check_exports`] found right.
fn function<P: WasmParams, R: WasmResults>(
    store: &mut Store<Limits>,
    instance: &wasmtime::Instance,
    name: &str,
) -> Result<TypedFunc<P, R>, Problem> {
    let wrong = |e: Error| wasm_problem(name, &reason(&e), "a function of ABI 1.0");
    instance.get_typed_func(store, name).map_err(wrong)
}

/// One call while loading, with the fuel that is left.
fn call<P: WasmParams, R: WasmResults>(
    store: &mut Store<Limits>,
    instance: &wasmtime::Instance,
    name: &str,
    args: P,
) -> Result<R, Problem> {
    let f = function::<P, R>(store, instance, name)?;
    let failed = |e: Error| wasm_problem(name, &reason(&e), "a call that returns");
    f.call(store, args).map_err(failed)
}

/// The text of a failed `orb_init`. Nothing of the layout was checked, so it is read only if the
/// structure and the message are inside the memory.
fn message_after_init(
    store: &mut Store<Limits>,
    instance: &wasmtime::Instance,
    memory: &Memory,
) -> Option<String> {
    let layout: i32 = call(store, instance, "orb_layout", ()).ok()?;
    let data = memory.data(&*store);
    let fields = layout_fields(data, layout as u32)?;
    let at = fields[MESSAGE_FIELD];
    let bytes = (at != 0).then(|| part(data, at, MESSAGE_BYTES))??;
    message_text(bytes)
}

/// `bytes` bytes of the memory from `at` on. (Added in 64 bits, so it cannot wrap.)
fn part(data: &[u8], at: u32, bytes: usize) -> Option<&[u8]> {
    let end = u64::from(at) + bytes as u64;
    data.get(at as usize..usize::try_from(end).ok()?)
}

const MESSAGE_FIELD: usize = 6;

/// The twelve fields of the layout (3.3), if they are inside the memory.
fn layout_fields(data: &[u8], at: u32) -> Option<[u32; LAYOUT_BYTES / 4]> {
    let mut fields = [0; LAYOUT_BYTES / 4];
    let words = part(data, at, LAYOUT_BYTES)?.as_chunks().0;
    for (field, word) in fields.iter_mut().zip(words) {
        *field = u32::from_le_bytes(*word);
    }
    Some(fields)
}

/// Check 5: the structure and every region it names are inside the memory, aligned, and apart.
fn read_layout(data: &[u8], at: u32, m: &Manifest) -> Result<Places, Problem> {
    let wrong = |what: &str, found: &str, expected: &str| {
        Err(wasm_problem(&format!("layout.{what}"), found, expected))
    };
    let inside = format!("a place inside the memory of {} bytes", data.len());
    if !at.is_multiple_of(4) {
        return wrong("pointer", &at.to_string(), "a multiple of 4");
    }
    let Some(fields) = layout_fields(data, at) else {
        return wrong("pointer", &at.to_string(), &inside);
    };
    let [
        size,
        audio_in,
        audio_out,
        controls,
        meters,
        transport,
        message,
        ..,
    ] = fields;
    if (size as usize) < LAYOUT_BYTES {
        return wrong("size", &size.to_string(), "at least 48");
    }
    // name, pointer, bytes, whether the module must have it
    let ports = |n: usize| 2 * n * CHANNEL_BYTES;
    let declared = |bytes: usize| (bytes, bytes > 0);
    let given = |pointer: u32, bytes: usize| (if pointer == 0 { 0 } else { bytes }, false);
    let regions = [
        ("audio_in", audio_in, declared(ports(m.inputs.len()))),
        ("audio_out", audio_out, declared(ports(m.outputs.len()))),
        ("controls", controls, declared(8 * m.controls.len())),
        ("meters", meters, declared(8 * m.meters.len())),
        ("transport", transport, given(transport, TRANSPORT_BYTES)),
        ("message", message, given(message, MESSAGE_BYTES)),
    ];
    const LAYOUT: &str = "the layout";
    let mut taken = vec![(at, LAYOUT_BYTES, LAYOUT)];
    for (name, pointer, (bytes, required)) in regions {
        // what the manifest does not declare is not read, whatever its pointer says
        if bytes == 0 {
            continue;
        }
        let shown = pointer.to_string();
        if required && pointer == 0 {
            return wrong(name, "0", "a pointer: module.toml declares it");
        }
        if name != "message" && !pointer.is_multiple_of(8) {
            return wrong(name, &shown, "a multiple of 8");
        }
        if part(data, pointer, bytes).is_none() {
            return wrong(name, &format!("{bytes} bytes at {shown}"), &inside);
        }
        taken.push((pointer, bytes, name));
    }
    taken.sort_unstable();
    for pair in taken.windows(2) {
        let [(first, bytes, a), (second, _, b)] = pair else {
            continue;
        };
        if u64::from(*first) + *bytes as u64 > u64::from(*second) {
            let found = format!("{b} at {second}, inside {a} ({bytes} bytes at {first})");
            let of = if *b == LAYOUT { a } else { b };
            return wrong(of, &found, "regions that do not overlap");
        }
    }
    let optional = |pointer: u32| (pointer != 0).then_some(pointer as usize);
    Ok(Places {
        audio_in: audio_in as usize,
        audio_out: audio_out as usize,
        controls: controls as usize,
        meters: meters as usize,
        transport: optional(transport),
        message: optional(message),
    })
}
