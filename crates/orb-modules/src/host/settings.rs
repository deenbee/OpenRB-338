//! Every setting, budget and limit of the host, in one place: they come from measurements on
//! x86_64 Windows (docs/third_party_modules.md 1.3), and task-247's on the other systems may
//! change them.

use orb_engine::master_rack::SLICE;
use wasmtime::Config;
use wasmtime::wasmparser::WasmFeatures;

/// `orb_init`'s sample rate: the rack always runs at it.
pub const SAMPLE_RATE: f64 = 44_100.0;
/// `orb_init`'s `max_block`: a slice of the rack.
pub const MAX_BLOCK: usize = SLICE;

/// The fuel of one `orb_process`: this much, and [`FUEL_PER_FRAME`] for each frame.
pub const FUEL_PROCESS: u64 = 10_000;
pub const FUEL_PER_FRAME: u64 = 20_000;
/// The fuel of one `orb_controls`.
pub const FUEL_CONTROLS: u64 = 500_000;
/// The fuel of one `orb_reset`.
pub const FUEL_RESET: u64 = 2_000_000;
/// The fuel of a whole load: the start function, `_initialize`, `orb_abi`, `orb_init` and
/// `orb_layout`.
pub const FUEL_LOAD: u64 = 1_000_000_000;

/// The most modules the host remembers, compiled or refused, and the most bytes of compiled code.
/// Those that an instance or a load uses stay beyond these.
pub const MAX_CACHED: usize = 64;
pub const MAX_CACHED_BYTES: usize = 128 << 20;

/// The most bytes of an instance's memory (256 pages).
pub const MAX_MEMORY: usize = 16 << 20;
/// The most elements of all of an instance's tables together.
pub const MAX_TABLE: usize = 10_000;
/// The native stack a module's calls may use: an audio thread's can be small.
pub const WASM_STACK: usize = 64 << 10;
/// The stack of the threads that compile and prepare modules. The compiler's own needs do not
/// depend on the caller this way.
pub const LOAD_STACK: usize = 16 << 20;

/// What bounds the time and the memory of a compile, beside the size of the file
/// ([`super::check`] counts them before anything is compiled).
pub const MAX_FUNCTIONS: u32 = 20_000;
/// The most function types.
pub const MAX_TYPES: u32 = 5_000;
/// The most data segments, and the most element segments.
pub const MAX_SEGMENTS: u32 = 5_000;
/// The most bytes of one function.
pub const MAX_FUNCTION_BYTES: usize = 128 << 10;
/// The most parameters and locals of one function.
pub const MAX_LOCALS: u32 = 2_000;
/// The most work of all the functions together, in the units of [`super::check`]. orb's whole
/// rack of built-in modules, compiled to WebAssembly, is a fifth of it.
pub const MAX_WORK: u64 = 16_000_000;
/// The most work of one function: the compiler's memory grows with it.
pub const MAX_FUNCTION_WORK: u64 = 5_000_000;

/// What a module may use beyond WebAssembly 1.0 (3.1): nothing else is accepted.
pub const FEATURES: WasmFeatures = WasmFeatures::FLOATS
    .union(WasmFeatures::MUTABLE_GLOBAL)
    .union(WasmFeatures::SIGN_EXTENSION)
    .union(WasmFeatures::SATURATING_FLOAT_TO_INT)
    .union(WasmFeatures::MULTI_VALUE)
    .union(WasmFeatures::BULK_MEMORY)
    .union(WasmFeatures::REFERENCE_TYPES)
    .union(WasmFeatures::SIMD);

/// The settings of 1.4, which says why each one is there.
pub fn config() -> Config {
    let mut c = Config::new();
    c.wasm_features(WasmFeatures::all().difference(FEATURES), false)
        .wasm_features(FEATURES, true)
        .signals_based_traps(false)
        .consume_fuel(true)
        .memory_reservation(MAX_MEMORY as u64)
        .memory_reservation_for_growth(0)
        .memory_guard_size(0)
        .memory_may_move(false)
        .memory_init_cow(false)
        .max_wasm_stack(WASM_STACK)
        .wasm_backtrace_max_frames(None)
        .cranelift_nan_canonicalization(false);
    c
}
